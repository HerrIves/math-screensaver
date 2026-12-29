"""Tests for the read-only, non-binding resource receipt reporter."""
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

import perf_gate as gate
from perf_gate_receipt import (COMMON, ALL_CASES, apply_gate_outcome, classify_receipt,
                               expected_metrics, metric_state, summarize)
from perf_gate_backtest import replay


BASE = "a" * 40
HEAD = "b" * 40
CPU = "scene_process/cpu_seconds"
RSS = "scene_process/rss_kib"


def metric_row(metric):
    suffix = metric.rsplit("/", 1)[-1]
    result = {"baseline": 100.0, "candidate": 99.0, "verdict": "not_increased"}
    if suffix in {"submitted_segments", "submitted_vertices"}:
        return result
    result["aa_resolution_percent"] = 1.0
    if suffix in {"cold_prepare_ms", "prepare_p50_ms", "prepare_p95_ms"}:
        result["verdict"] = "diagnostic_only"
    return result


def series(metrics, count, candidate):
    """Raw blocks as the gate stores them. candidate(metric, block) is that block's value."""
    return [[{"variant": variant, "result": {"adapter": "llvmpipe (test)", "metrics": {
                m: 100.0 if variant == "base" else candidate(m, i) for m in metrics}}}
             for variant in gate.block_order(i)] for i in range(count)]


def complete(cases=ALL_CASES, first=True, noise=None, changed=None, again=None):
    """A receipt whose summaries the real gate computes from raw blocks.

    noise: A/A difference in percent. changed/again: candidate values of the
    five blocks of the first and the second series. Everything else measures
    100 before and 99 after, with 1% noise.
    """
    noise, changed, again = noise or {}, changed or {}, again or {}
    metrics = expected_metrics(cases, first)

    def aa(metric, block):
        exact = metric.endswith(gate.EXACT_SUFFIX)
        return 100.0 if exact or block else 100.0 + noise.get(metric, 1.0)

    def ab(values):
        return lambda metric, block: values[metric][block] if metric in values else 99.0

    aa_runs = series(metrics, 3, aa)
    calibration = gate.calibrate_blocks(aa_runs)
    runs = series(metrics, 5 if changed else 2, ab(changed))
    summary = gate.compare_calibrated(runs, calibration)
    comparisons = {
        "base": {"cases": sorted(cases), "first_images": first,
                 "calibration": "base_calibration_aa", "runs": runs},
        "base_calibration_aa": {"calibration": calibration, "runs": aa_runs},
    }
    suspected = gate.needs_second_series(summary)
    if suspected:
        second = series(metrics, 5, ab({**changed, **again}))
        second_summary = gate.compare_calibrated(second, calibration)
        comparisons["base_second_series"] = {
            "repeats": "base", "metrics": suspected, "runs": second,
            "second_series_summary": second_summary}
        summary = gate.apply_second_series(summary, second_summary)
    comparisons["base"]["summary"] = summary
    failures = ["base:" + m for m, v in summary.items() if v["verdict"] == "confirmed_regression"]
    unclear = ["base:" + m for m, v in summary.items() if v["verdict"] in (
        "inconclusive_regression", "measurement_unreliable", "not_reproduced")]
    return {"target_base": BASE, "base": BASE, "head": HEAD, "frames": 48, "warmup": 8,
            "status": ("confirmed_regression" if failures else
                       "inconclusive_regression" if unclear else "no_confirmed_regression"),
            "failures": failures, "inconclusive": unclear, "comparisons": comparisons}


GREEN = {}
YELLOW = {"noise": {RSS: 3.2}, "changed": {RSS: [100.1] * 5}}
RED = {"changed": {CPU: [112.0] * 5}}


class MetricTests(unittest.TestCase):
    def test_green_detectable_boundary_and_diagnostic(self):
        r = complete(noise={CPU: 9.9, RSS: 1.9, "tree-chase16/prepare_p95_ms": 35.0},
                     changed={CPU: [101.0] * 5, RSS: [100.3] * 5,
                              "tree-chase16/prepare_p95_ms": [150.0] * 5})
        self.assertEqual(r["comparisons"]["base"]["summary"][CPU]["verdict"],
                         "not_detectable_with_current_runner")
        verdict = classify_receipt(r, BASE, HEAD)
        self.assertEqual(verdict["color"], "green")
        self.assertEqual(verdict["counts"], {"red": 0, "yellow": 0, "green": 72, "diagnostic": 30})
        self.assertFalse(verdict["release_qualified"])
        for metric, limit in ((CPU, 10.0), (RSS, 2.0)):
            row = {"baseline": 100.0, "candidate": 100.3, "aa_resolution_percent": limit,
                   "verdict": "not_detectable_with_current_runner"}
            self.assertEqual(metric_state(metric, row), "green")
            with self.assertRaises(ValueError):
                metric_state(metric, dict(row, aa_resolution_percent=limit + 0.01))

    def test_yellow_above_resolution_and_noisy_memory_do_not_certify_release(self):
        gpu, wall = "tree-orbit-wide/gpu_p95_ms", "scene_process/wall_seconds"
        for metric, cause, noise, first, again in (
            (RSS, "measurement_unreliable", 3.2, [100.1] * 5, None),
            (gpu, "inconclusive_regression", 1.0, [101.5] * 3 + [99.0] * 2, None),
            (wall, "not_reproduced", 2.0, [105.0] * 5, [99.0] * 5),
        ):
            with self.subTest(metric=metric, cause=cause):
                r = complete(noise={metric: noise}, changed={metric: first},
                             again={metric: again} if again else None)
                self.assertEqual(r["comparisons"]["base"]["summary"][metric]["verdict"], cause)
                shadow = classify_receipt(r)
                self.assertEqual(shadow["color"], "yellow")
                self.assertEqual(shadow["warnings"], ["base:" + metric])
                self.assertFalse(shadow["release_qualified"])

    def test_confirmed_gpu_is_red_even_on_noisy_runner(self):
        name = "tree-orbit-wide/gpu_p95_ms"
        shadow = classify_receipt(complete(noise={name: 12.0}, changed={name: [112.34] * 5}))
        self.assertEqual((shadow["color"], shadow["regressions"]), ("red", ["base:" + name]))

    def test_exact_geometry_growth_red_even_without_second_series(self):
        r = complete(changed={"tree-orbit-wide/submitted_segments": [101.0] * 5})
        self.assertNotIn("base_second_series", r["comparisons"])
        self.assertEqual(classify_receipt(r)["color"], "red")

    def test_rss_preview_never_changes_decision(self):
        for b, c, noise, second_growth, eligible in (
            (200000, 208192, 1.0, 8192, True),
            (100000, 105000, 1.0, 5000, True),
            (100000, 105001, 1.0, 5000, False),
            (200000, 208193, 1.0, 8192, False),
            (200000, 201000, 2.1, 1000, False),
            (200000, 201000, 1.0, 10000, False),
        ):
            with self.subTest(b=b, c=c, noise=noise, second=second_growth):
                one = {"baseline": b, "candidate": c, "aa_resolution_percent": noise,
                       "verdict": "confirmed_regression"}
                two = dict(one, candidate=b + second_growth)
                row = dict(one, first_series=one, second_series=two)
                shadow = summarize({"base:scene_process/rss_kib": row},
                                   legacy_status="confirmed_regression",
                                   evidence_basis="test")
                self.assertEqual(shadow["color"], "red")
                self.assertFalse(shadow["rss_policy_preview"]["active"])
                self.assertEqual(bool(shadow["rss_policy_preview"][
                    "eligible_for_review_not_exemption"]), eligible)
        row = {"baseline": 200000, "candidate": 201000, "aa_resolution_percent": 1.0,
               "verdict": "confirmed_regression"}
        shadow = summarize({"base:scene_process/rss_kib": row}, legacy_status="confirmed_regression",
                           evidence_basis="summary_only")
        self.assertFalse(shadow["rss_policy_preview"]["eligible_for_review_not_exemption"])


class ReceiptTests(unittest.TestCase):
    def test_identical_and_not_applicable_explicitly_not_measured(self):
        r = complete()
        r["comparisons"] = {"base": {"cases": sorted(ALL_CASES), "status": "identical_programs",
                                     "app_sha256": "a" * 64, "scene_sha256": "b" * 64}}
        v = classify_receipt(r)
        self.assertEqual(v["color"], "green")
        self.assertEqual(v["evidence_basis"], "byte_identical")
        self.assertIn("byte-identical. Nothing was measured", v["green_note"])
        self.assertNotIn("approved", v["green_note"])
        self.assertFalse(v["release_qualified"])
        v = classify_receipt({"base": BASE, "head": HEAD, "status": "not_rust_affecting"})
        self.assertEqual(v["evidence_basis"], "not_applicable")
        self.assertEqual(v["counts"]["green"], 0)
        self.assertIn("No Rust change to compare. Nothing was measured", v["green_note"])
        self.assertNotIn("approved", v["green_note"])
        self.assertIn("within the approved A/A resolution", classify_receipt(complete())["green_note"])

    def test_extra_modes_and_specialization_fields_do_not_change_verdict(self):
        r = complete(COMMON)
        extra = complete(ALL_CASES-COMMON, first=False)
        r["comparisons"]["new_modes_r44"] = extra["comparisons"]["base"]
        r["comparisons"]["new_modes_r44"]["calibration"] = "new_modes_r44_calibration_aa"
        r["comparisons"]["new_modes_r44_calibration_aa"] = extra["comparisons"]["base_calibration_aa"]
        r["comparisons"]["base"].update(baseline_specialized_ribbon=False,
                                         candidate_specialized_ribbon=True)
        self.assertEqual(classify_receipt(r)["color"], "green")

    def test_incomplete_bad_and_disagreeing_receipts_fail_closed(self):
        def summary(r, metric=CPU):
            return r["comparisons"]["base"]["summary"][metric]

        for name, mutant in {
            "summary metric missing": lambda r: r["comparisons"]["base"]["summary"].pop(CPU),
            "A/A block missing": lambda r: r["comparisons"]["base_calibration_aa"]["runs"].pop(),
            "raw metric missing": lambda r: r["comparisons"]["base"]["runs"][0][0]["result"][
                "metrics"].pop(RSS),
            "unfinished verdict": lambda r: summary(r).update(verdict="repeat_required"),
            "growth called undetectable": lambda r: summary(r).update(
                verdict="not_detectable_with_current_runner", candidate=105.0),
            "status without regression": lambda r: r.update(status="confirmed_regression"),
            "incomplete": lambda r: r.update(status="incomplete"),
            "other workload": lambda r: r.update(frames=30),
            "case missing": lambda r: r["comparisons"]["base"]["cases"].remove("trefoil-orbit-fhd"),
        }.items():
            with self.subTest(name):
                r = complete()
                mutant(r)
                with self.assertRaises((ValueError, KeyError)):
                    classify_receipt(r)
        with self.assertRaises(ValueError):
            classify_receipt(complete(), BASE, "c" * 40)

    def test_summaries_must_come_from_the_raw_blocks(self):
        def base(r):
            return r["comparisons"]["base"]

        def aa(r):
            return r["comparisons"]["base_calibration_aa"]

        def second(r):
            return r["comparisons"]["base_second_series"]

        def raw(runs):
            return runs[0][0]["result"]["metrics"]

        for name, mutant in {
            "raw block removed": lambda r: base(r)["runs"].pop(),
            "summary block removed": lambda r: base(r)["summary"][CPU]["blocks"].pop(),
            "raw value changed": lambda r: raw(base(r)["runs"]).update({CPU: 100.5}),
            "summary block changed": lambda r: base(r)["summary"][CPU]["blocks"][0][
                "base"].__setitem__(0, 100.5),
            "baseline changed": lambda r: base(r)["summary"][RSS].update(baseline=100.01),
            "candidate changed": lambda r: base(r)["summary"][RSS].update(candidate=98.9),
            "raw A/A value changed": lambda r: raw(aa(r)["runs"]).update({RSS: 100.5}),
            "A/A resolution changed": lambda r: (
                aa(r)["calibration"][RSS].update(resolution_percent=1.5),
                base(r)["summary"][RSS].update(aa_resolution_percent=1.5)),
            "second raw value changed": lambda r: raw(second(r)["runs"]).update({RSS: 100.5}),
            "second summary changed": lambda r: second(r)["second_series_summary"][RSS].update(
                candidate=98.9),
            "second series replaced": lambda r: base(r)["summary"][CPU]["second_series"].update(
                candidate=113.0),
        }.items():
            with self.subTest(name):
                r = complete(**RED)
                self.assertEqual(classify_receipt(r)["color"], "red")
                mutant(r)
                with self.assertRaisesRegex(ValueError, "raw runs|differs"):
                    classify_receipt(r)

    def test_one_adapter_in_every_series(self):
        other = "llvmpipe (another driver)"

        def rename(runs):
            for block in runs:
                for entry in block:
                    entry["result"]["adapter"] = other

        for name in ("base", "base_calibration_aa", "base_second_series"):
            with self.subTest(name):
                r = complete(**RED)
                rename(r["comparisons"][name]["runs"])
                with self.assertRaisesRegex(ValueError, "adapter"):
                    classify_receipt(r)
        r = complete()
        r["comparisons"]["base_calibration_aa"]["calibration"][CPU]["adapter"] = other
        with self.assertRaisesRegex(ValueError, "A/A adapter"):
            classify_receipt(r)
        r = complete()
        rename(r["comparisons"]["base"]["runs"][1:])
        with self.assertRaisesRegex(ValueError, "adapter"):
            classify_receipt(r)
        r = complete()
        for name in r["comparisons"]:
            for block in r["comparisons"][name]["runs"]:
                for entry in block:
                    entry["result"]["adapter"] = "physical"
        with self.assertRaisesRegex(ValueError, "adapter"):
            classify_receipt(r)

    def test_only_a_regular_end_of_the_required_step_is_accepted(self):
        for fixture, colour, regular in ((GREEN, "green", "success"), (YELLOW, "yellow", "success"),
                                         (RED, "red", "failure")):
            evidence = classify_receipt(complete(**fixture))
            self.assertEqual(evidence["color"], colour)
            for outcome in ("success", "failure", "cancelled", "skipped", "", "unknown"):
                with self.subTest(colour=colour, outcome=outcome):
                    result = apply_gate_outcome(evidence, outcome)
                    self.assertEqual(result["gate_outcome"], outcome)
                    if outcome == regular:
                        self.assertEqual(result, {**evidence, "gate_outcome": outcome})
                    else:
                        self.assertEqual((result["color"], result["evidence_basis"]),
                                         ("red", "technical_failure"))
                        self.assertEqual(result["unaccepted_evidence"], evidence)
                        self.assertFalse(result["release_qualified"])

    def test_workflow_passes_the_outcome_of_the_required_step(self):
        workflow = (Path(__file__).parents[1] / ".github/workflows/rust-resource.yml").read_text()
        steps = re.split(r"\n      - ", workflow)
        gate_step, = [step for step in steps if "/perf_gate.py\" \\" in step]
        report, = [step for step in steps if "--gate-outcome" in step]
        self.assertIn("\n        id: measurement\n", gate_step)
        self.assertNotIn("continue-on-error", gate_step)
        self.assertIn("GATE_OUTCOME: ${{ steps.measurement.outcome }}", report)
        self.assertIn('--gate-outcome "$GATE_OUTCOME"', report)
        self.assertIn("if: always()", report)

    def test_cli_writes_red_for_missing_and_green_for_complete(self):
        script = Path(__file__).with_name("perf_gate_receipt.py")
        with tempfile.TemporaryDirectory() as d:
            src, dst = Path(d) / "evidence.json", Path(d) / "shadow.json"
            args = [sys.executable, str(script), "--receipt", str(src), "--out", str(dst)]
            failed = subprocess.run(args, capture_output=True, text=True)
            self.assertEqual(failed.returncode, 1)
            self.assertEqual(json.loads(dst.read_text())["evidence_basis"], "technical_failure")
            src.write_text(json.dumps(complete()))
            success = subprocess.run(args, capture_output=True, text=True)
            self.assertEqual(success.returncode, 0)
            self.assertIn("SHADOW_RESOURCE_STATUS GREEN", success.stdout)
            replayed = json.loads(dst.read_text())
            self.assertFalse(replayed["release_qualified"])
            self.assertEqual(replayed["gate_outcome"], "not_provided")
            # The receipt was complete, then the required step failed or was stopped.
            for outcome in ("failure", "cancelled", "skipped", ""):
                stopped = subprocess.run([*args, "--gate-outcome", outcome],
                                         capture_output=True, text=True)
                self.assertEqual(stopped.returncode, 1, outcome)
                self.assertIn("SHADOW_RESOURCE_STATUS RED technical_failure", stopped.stdout)
                self.assertEqual(json.loads(dst.read_text())["color"], "red")
            passed = subprocess.run([*args, "--gate-outcome", "success"], capture_output=True, text=True)
            self.assertEqual(passed.returncode, 0)


class ReplayTests(unittest.TestCase):
    def test_exact_metrics_and_reject_duplicate_missing_log_rows(self):
        rows = []
        for metric in sorted(expected_metrics(ALL_CASES, True)):
            row = metric_row(metric)
            evidence = ("observed A/A resolution=1.0000%, beyond=0"
                        if "aa_resolution_percent" in row else "deterministic geometry")
            rows.append(f"2026-12-29T12:00:00Z base {metric}: 100.0000 -> 99.0000 "
                        f"(-1.00%) {row['verdict']}; delta=-1, robust MAD=0, {evidence}")
        self.assertEqual(replay("\n".join(rows))["color"], "green")
        for changed in (rows[:-1], rows + rows[:1]):
            with self.assertRaises(ValueError):
                replay("\n".join(changed))


if __name__ == "__main__":
    unittest.main()
