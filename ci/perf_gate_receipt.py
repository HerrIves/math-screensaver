#!/usr/bin/env python3
"""Read the trusted resource-gate receipt; report a separate, non-binding verdict.

The existing measurement, calibration, required check and exit decision are not
changed. This reporter does not run or change the renderer.
"""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import re
import statistics

VERSION = 1
COMMON = {"trefoil-orbit-fhd", "tree-orbit-wide", "tree-center16",
          "tree-chase3-wide", "tree-chase16", "map-chase16"}
EXTREME = {"tree-center32-wide", "tree-chase64", "tree-chase64-wide"}
ALL_CASES = COMMON | EXTREME | {"tree-christmas64"}
EXACT = {"submitted_segments", "submitted_vertices"}
DIAGNOSTIC = {"cold_prepare_ms", "prepare_p50_ms", "prepare_p95_ms"}
TIMING = {"gpu_p50_ms", "gpu_p95_ms", "wall_p50_ms", "wall_p95_ms"}
PROCESS = {"cpu_seconds", "wall_seconds", "rss_kib"}
FIRST = {"fhd-orbit", "fhd-center16", "fhd-chase16"}
YELLOW_VERDICTS = {"measurement_unreliable", "inconclusive_regression", "not_reproduced"}
# PROPOSAL ONLY: never changes the reported colour or exit decision.
RSS_PREVIEW_MAX_KIB = 8 * 1024
RSS_PREVIEW_MAX_PERCENT = 5.0
RSS_RESOLUTION_TARGET_PERCENT = 2.0
TIMING_RESOLUTION_TARGET_PERCENT = 10.0
MEASURED_NOTE = "No growth detected within the approved A/A resolution; not proof of zero change."
UNMEASURED_NOTES = {
    "byte_identical": "Both programs are byte-identical. Nothing was measured, "
                      "so there is no A/A resolution.",
    "not_applicable": "No Rust change to compare. Nothing was measured, "
                      "so there is no A/A resolution.",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def number(value, label, *, positive=False):
    require(type(value) in (int, float) and math.isfinite(value)
            and (value > 0 if positive else value >= 0), f"invalid {label}")
    return value


def sha(value, length):
    require(isinstance(value, str) and re.fullmatch(f"[0-9a-f]{{{length}}}", value),
            f"missing/invalid {length}-character SHA")
    return value


def expected_metrics(cases, first):
    return ({f"{case}/{metric}" for case in cases
             for metric in EXACT | DIAGNOSTIC | TIMING}
            | {f"scene_process/{metric}" for metric in PROCESS}
            | ({f"first/{mode}/{metric}" for mode in FIRST for metric in PROCESS}
               if first else set()))


def metric_state(metric, value):
    """Classify a completed summary row, without recalibrating or relaxing it."""
    suffix = metric.rsplit("/", 1)[-1]
    require(suffix in EXACT | DIAGNOSTIC | TIMING | PROCESS, f"unknown metric {metric}")
    baseline = number(value["baseline"], metric, positive=True)
    candidate = number(value["candidate"], metric, positive=True)
    verdict = value["verdict"]
    if suffix in EXACT:
        require(verdict == ("confirmed_regression" if candidate > baseline else "not_increased"),
                f"inconsistent deterministic geometry {metric}")
        return "red" if candidate > baseline else "green"
    resolution = number(value["aa_resolution_percent"], f"{metric} resolution")
    if suffix in DIAGNOSTIC:
        require(verdict == "diagnostic_only", f"unexpected diagnostic verdict {metric}")
        return "diagnostic"
    if verdict == "confirmed_regression":
        require(candidate > baseline, f"inconsistent confirmed increase {metric}")
        return "red"
    if verdict in YELLOW_VERDICTS:
        return "yellow"
    accuracy_limit = (RSS_RESOLUTION_TARGET_PERCENT if suffix == "rss_kib"
                      else TIMING_RESOLUTION_TARGET_PERCENT)
    require(resolution <= accuracy_limit, f"unreliable verdict marked adequate {metric}")
    if verdict == "not_detectable_with_current_runner":
        # The approved measurement can resolve changes up to its A/A envelope.
        # It did not resolve growth, not proof of mathematically zero change.
        return "green"
    require(verdict == "not_increased", f"missing, unfinished or unknown verdict {metric}: {verdict}")
    require(candidate <= baseline, f"inconsistent non-growth {metric}")
    return "green"


def bounded_rss_preview(metric, value):
    """Only identify candidates for a future owner decision, never allow them."""
    if not metric.endswith("/rss_kib") or value["verdict"] != "confirmed_regression":
        return False
    # Both independent full series must establish a small sustained increase.
    # Peak RSS cannot prove absence of a long-running leak. That still needs a
    # separate check and an explicit owner decision, even if this returns True.
    for series in (value.get("first_series"), value.get("second_series")):
        if not isinstance(series, dict) or series.get("verdict") != "confirmed_regression":
            return False
        b, c = series.get("baseline"), series.get("candidate")
        if (type(b) not in (int, float) or type(c) not in (int, float)
                or not math.isfinite(b) or not math.isfinite(c) or b <= 0):
            return False
        resolution = series.get("aa_resolution_percent")
        if (type(resolution) not in (int, float) or not math.isfinite(resolution)
                or not 0 <= resolution <= RSS_RESOLUTION_TARGET_PERCENT
                or not 0 < c-b <= RSS_PREVIEW_MAX_KIB
                or not (c-b) <= b*RSS_PREVIEW_MAX_PERCENT/100):
            return False
    return True


def summarize(rows, *, legacy_status, evidence_basis, identical=()):
    counts = Counter({k: 0 for k in ("red", "yellow", "green", "diagnostic")})
    warnings = []
    regressions = []
    preview = []
    verdict_counts = Counter()
    for metric, value in sorted(rows.items()):
        state = metric_state(metric, value)
        counts[state] += 1
        verdict_counts[value["verdict"]] += 1
        if state == "red":
            regressions.append(metric)
            if bounded_rss_preview(metric, value):
                preview.append(metric)
        elif state == "yellow":
            warnings.append(metric)
    colour = "red" if regressions else "yellow" if warnings else "green"
    return {
        "schema_version": VERSION, "mode": "shadow_only", "color": colour,
        "legacy_status": legacy_status, "evidence_basis": evidence_basis,
        "counts": dict(counts), "verdict_counts": dict(verdict_counts),
        "green_note": UNMEASURED_NOTES.get(evidence_basis, MEASURED_NOTE),
        "regressions": regressions, "warnings": warnings,
        "identical_comparisons": list(identical),
        "rss_policy_preview": {
            "active": False, "max_increase_kib": RSS_PREVIEW_MAX_KIB,
            "max_increase_percent": RSS_PREVIEW_MAX_PERCENT,
            "eligible_for_review_not_exemption": preview,
            "requires": ["explicit owner approval", "sustained memory/leak test",
                         "no other regression or unresolved warning for release"],
        },
        "release_qualified": False,
        "release_note": "Software Vulkan evidence alone does not qualify a release; "
                        "visual and physical CPU/GPU/power acceptance remain separate.",
    }


def validate_blocks(blocks, metrics, allowed_lengths, adapter=None):
    """Check one raw series. Returns its adapter, which every other series must share."""
    require(isinstance(blocks, list) and len(blocks) in allowed_lengths,
            "missing/incomplete measurement series")
    adapter = adapter or blocks[0][0]["result"]["adapter"]
    for i, block in enumerate(blocks):
        order = ["base", "candidate", "candidate", "base"]
        if i % 2:
            order = ["candidate", "base", "base", "candidate"]
        require(isinstance(block, list) and len(block) == 4, "incomplete ABBA/BAAB block")
        require([entry["variant"] for entry in block] == order, "changed measurement order")
        for entry in block:
            data = entry["result"]
            require("llvmpipe" in data["adapter"].lower() and data["adapter"] == adapter,
                    "unexpected or changed measurement adapter")
            require(set(data["metrics"]) == metrics, "missing/unexpected raw metrics")
            for metric, value in data["metrics"].items():
                number(value, metric, positive=True)
    return adapter


def same(a, b):
    return math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12)


def validate_summary(rows, blocks, label):
    """The summary must come from exactly these raw blocks. Verdicts stay with the gate."""
    for metric, row in rows.items():
        raw = [{side: [entry["result"]["metrics"][metric] for entry in block
                       if entry["variant"] == side] for side in ("base", "candidate")}
               for block in blocks]
        require([{side: block[side] for side in ("base", "candidate")} for block in row["blocks"]]
                == raw, f"{label} summary blocks differ from the raw runs: {metric}")
        for side, name in (("base", "baseline"), ("candidate", "candidate")):
            require(same(row[name], statistics.median(x for block in raw for x in block[side])),
                    f"{label} {name} differs from the raw runs: {metric}")


def validate_calibration(calibration, blocks, adapter):
    """The A/A resolution must come from exactly these raw A/A blocks."""
    validate_summary({m: value["raw_summary"] for m, value in calibration.items()}, blocks, "A/A")
    for metric, value in calibration.items():
        require(value["adapter"] == adapter, f"A/A adapter differs: {metric}")
        raw = value["raw_summary"]
        ratios = [statistics.median(block["candidate"]) / statistics.median(block["base"])
                  for block in raw["blocks"]] + [raw["candidate"] / raw["baseline"]]
        envelope = max(abs(math.log(ratio)) for ratio in ratios)
        require(same(value["resolution_percent"], 100 * math.expm1(envelope)),
                f"A/A resolution differs from the raw runs: {metric}")


def classify_receipt(receipt, expected_base=None, expected_head=None):
    """Fail closed on a partial/malformed receipt. Do not infer withheld samples."""
    status = receipt["status"]
    head = sha(receipt["head"], 40)
    target = sha(receipt.get("target_base", receipt["base"]), 40)
    require(expected_base is None or target == expected_base, "receipt target differs from CI")
    require(expected_head is None or head == expected_head, "receipt head differs from CI")
    if status in {"not_rust_affecting", "no_rust_either_tree"}:
        require(not receipt.get("comparisons"), "unexpected measurements for skipped comparison")
        result = summarize({}, legacy_status=status, evidence_basis="not_applicable")
    else:
        require(status in {"no_confirmed_regression", "inconclusive_regression",
                           "confirmed_regression"}, f"gate incomplete or unknown: {status}")
        require(receipt["frames"] == 48 and receipt["warmup"] == 8,
                "unexpected fixed workload")
        comparisons = receipt["comparisons"]
        require("base" in comparisons, "missing base comparison")
        names = {name for name in comparisons if not name.endswith(
            ("_calibration_aa", "_second_series"))}
        require(names <= {"base", "new_modes_r44"}, "unknown comparison")
        rows, identical, seen_cases, consumed = {}, [], set(), set()
        adapter = None  # one runner, so one adapter in every series
        for name in sorted(names):
            comparison = comparisons[name]
            cases = comparison["cases"]
            require(isinstance(cases, list) and cases and len(set(cases)) == len(cases)
                    and set(cases) <= ALL_CASES and not seen_cases.intersection(cases),
                    f"invalid workloads in {name}")
            require(name != "base" or COMMON <= set(cases), "missing common workloads")
            require(not (set(cases) & EXTREME) or EXTREME <= set(cases),
                    "missing extreme workload")
            seen_cases.update(cases)
            consumed.add(name)
            if comparison.get("status") == "identical_programs":
                sha(comparison["scene_sha256"], 64)
                sha(comparison["app_sha256"], 64)
                identical.append(name)
                continue
            require(comparison["first_images"] is (name == "base"), "changed first-image workload")
            metrics = expected_metrics(cases, name == "base")
            summary = comparison["summary"]
            require(set(summary) == metrics, f"missing/unexpected summary metrics in {name}")
            calibration_name = name + "_calibration_aa"
            require(comparison["calibration"] == calibration_name, "missing A/A reference")
            calibration = comparisons[calibration_name]
            require(set(calibration["calibration"]) == metrics, "missing A/A metrics")
            adapter = validate_blocks(calibration["runs"], metrics, {3}, adapter)
            validate_blocks(comparison["runs"], metrics, {2, 3, 4, 5}, adapter)
            validate_calibration(calibration["calibration"], calibration["runs"], adapter)
            validate_summary(summary, comparison["runs"], "A/B")
            consumed.add(calibration_name)
            second_name = name + "_second_series"
            repeated = {metric for metric, value in summary.items()
                        if "first_series" in value or "second_series" in value}
            if repeated or second_name in comparisons:
                second = comparisons[second_name]
                require(second["repeats"] == name and set(second["second_series_summary"]) == metrics,
                        "missing second-series evidence")
                validate_blocks(second["runs"], metrics, {5}, adapter)
                validate_summary(second["second_series_summary"], second["runs"], "second A/B")
                for metric in repeated:
                    require("first_series" in summary[metric] and "second_series" in summary[metric],
                            "missing repeated summary")
                    validate_summary({metric: summary[metric]["first_series"]},
                                     comparison["runs"], "first A/B")
                    require(summary[metric]["second_series"] == second["second_series_summary"][metric],
                            f"second series differs from its summary: {metric}")
                consumed.add(second_name)
            for metric, value in summary.items():
                suffix = metric.rsplit("/", 1)[-1]
                if suffix not in EXACT:
                    if value["verdict"] == "confirmed_regression":
                        require(metric in repeated and all(
                            value[key]["verdict"] == "confirmed_regression"
                            for key in ("first_series", "second_series")),
                            "unconfirmed non-deterministic regression")
                    for v in [value, *([value["first_series"], value["second_series"]]
                                      if metric in repeated else [])]:
                        require(v["aa_resolution_percent"] == calibration["calibration"][metric]["resolution_percent"],
                                f"mismatched A/A summary {metric}")
                        if v["verdict"] == "not_detectable_with_current_runner":
                            b = number(v["baseline"], metric, positive=True)
                            c = number(v["candidate"], metric, positive=True)
                            upper = 1.0 + v["aa_resolution_percent"]/100
                            require(c/b <= upper or math.isclose(c/b, upper, rel_tol=1e-12),
                                    f"outside measured A/A resolution {metric}")
                rows[f"{name}:{metric}"] = value
        require(set(comparisons) == consumed, "orphan or missing evidence series")
        result = summarize(rows, legacy_status=status,
                           evidence_basis="paired_software_vulkan" if rows else "byte_identical",
                           identical=identical)
        require(set(receipt["failures"]) == set(result["regressions"]),
                "legacy confirmed failures disagree with summaries")
        require((status == "confirmed_regression") == bool(result["regressions"]),
                "legacy status disagrees with summaries")
        warnings = set(receipt["inconclusive"])
        require(warnings <= set(result["warnings"]), "legacy unresolved signals disagree with summaries")
        require(bool(warnings) == (status == "inconclusive_regression") or bool(result["regressions"]),
                "legacy warning status disagrees with summaries")
    result.update(target_base=target, head=head)
    return result


def apply_gate_outcome(result, outcome):
    """Combine the evidence with how the required step really ended.

    The gate writes its receipt before it cleans up and exits. A complete
    receipt therefore does not prove that the step finished. Only two endings
    are regular: success without a confirmed increase, failure with one.
    """
    confirmed = result["color"] == "red"
    if (outcome, confirmed) not in {("success", False), ("failure", True)}:
        failed = technical_failure(
            f"required gate step ended with {outcome!r}, its receipt says {result['legacy_status']}")
        # Kept for diagnosis only. It is not the status of this run.
        return {**failed, "gate_outcome": outcome, "unaccepted_evidence": result}
    return {**result, "gate_outcome": outcome}


def technical_failure(error):
    return {"schema_version": VERSION, "mode": "shadow_only", "color": "red",
            "evidence_basis": "technical_failure", "error": str(error),
            "release_qualified": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--expected-base")
    parser.add_argument("--expected-head")
    parser.add_argument("--gate-outcome",
                        help="outcome of the required step (CI). Leave it out only to replay an old "
                             "receipt; the result then says that the outcome is not known")
    args = parser.parse_args()
    try:
        receipt = json.loads(args.receipt.read_text())
        result = classify_receipt(receipt, args.expected_base, args.expected_head)
        if args.gate_outcome is None:
            result["gate_outcome"] = "not_provided"
        else:
            result = apply_gate_outcome(result, args.gate_outcome)
    except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError, OverflowError) as error:
        result = technical_failure(error)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
    print("SHADOW_RESOURCE_STATUS", result["color"].upper(), result["evidence_basis"],
          result.get("counts", result.get("error", "")), flush=True)
    # This optional reporting command never changes the required gate outcome.
    # Technical failures and confirmed increases return nonzero in its own step.
    raise SystemExit(1 if result["color"] == "red" else 0)


if __name__ == "__main__":
    main()
