"""Tests for the read-only, non-binding resource receipt reporter."""
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from perf_gate_receipt import COMMON, ALL_CASES, expected_metrics, classify_receipt, summarize
from perf_gate_backtest import replay


BASE = "a" * 40
HEAD = "b" * 40


def metric_row(metric):
    suffix = metric.rsplit("/", 1)[-1]
    result = {"baseline": 100.0, "candidate": 99.0, "verdict": "not_increased"}
    if suffix in {"submitted_segments", "submitted_vertices"}:
        return result
    result["aa_resolution_percent"] = 1.0
    if suffix in {"cold_prepare_ms", "prepare_p50_ms", "prepare_p95_ms"}:
        result["verdict"] = "diagnostic_only"
    return result


def blocks(metrics, count):
    return [[{"variant": variant, "result": {"adapter": "llvmpipe (test)",
                                             "metrics": {m: 100.0 for m in metrics}}}
             for variant in (("base", "candidate", "candidate", "base") if i % 2 == 0 else
                             ("candidate", "base", "base", "candidate"))]
            for i in range(count)]


def complete(cases=ALL_CASES, first=True):
    metric_names = expected_metrics(cases, first)
    rows = {m: metric_row(m) for m in metric_names}
    return {"target_base": BASE, "base": BASE, "head": HEAD, "frames": 48, "warmup": 8,
            "status": "no_confirmed_regression", "failures": [], "inconclusive": [],
            "comparisons": {
                "base": {"cases": sorted(cases), "first_images": first,
                         "calibration": "base_calibration_aa", "summary": rows,
                         "runs": blocks(metric_names, 2)},
                "base_calibration_aa": {"calibration": {
                    m: {"resolution_percent": 1.0} for m in metric_names},
                    "runs": blocks(metric_names, 3)},
            }}


def replace_row(receipt, metric, verdict, resolution=1.0, candidate=101.0, baseline=100.0):
    comparison = receipt["comparisons"]["base"]
    row = comparison["summary"][metric]
    row.update(verdict=verdict, aa_resolution_percent=resolution, candidate=candidate,
               baseline=baseline)
    receipt["comparisons"]["base_calibration_aa"]["calibration"][metric][
        "resolution_percent"] = resolution
    return row


class MetricTests(unittest.TestCase):
    def test_green_detectable_boundary_and_diagnostic(self):
        r = complete()
        replace_row(r, "scene_process/cpu_seconds", "not_detectable_with_current_runner",
                    resolution=10.0, candidate=101.0)
        replace_row(r, "scene_process/rss_kib", "not_detectable_with_current_runner",
                    resolution=2.0, candidate=100.3)
        replace_row(r, "tree-chase16/prepare_p95_ms", "diagnostic_only",
                    resolution=35.0, candidate=150.0)
        verdict = classify_receipt(r, BASE, HEAD)
        self.assertEqual(verdict["color"], "green")
        self.assertEqual(verdict["counts"], {"red": 0, "yellow": 0, "green": 72, "diagnostic": 30})
        self.assertFalse(verdict["release_qualified"])

    def test_yellow_above_resolution_and_noisy_memory_do_not_certify_release(self):
        for metric, cause, resolution, candidate in (
            ("scene_process/rss_kib", "measurement_unreliable", 3.2, 100.1),
            ("tree-orbit-wide/gpu_p95_ms", "inconclusive_regression", 1.0, 101.5),
            ("scene_process/wall_seconds", "not_reproduced", 2.0, 100.1),
        ):
            with self.subTest(metric=metric, cause=cause):
                r = complete()
                replace_row(r, metric, cause, resolution=resolution, candidate=candidate)
                r.update(status="inconclusive_regression", inconclusive=["base:" + metric])
                shadow = classify_receipt(r)
                self.assertEqual(shadow["color"], "yellow")
                self.assertEqual(shadow["warnings"], ["base:" + metric])
                self.assertFalse(shadow["release_qualified"])

    def test_confirmed_gpu_is_red_even_on_noisy_runner(self):
        r = complete()
        name = "tree-orbit-wide/gpu_p95_ms"
        row = replace_row(r, name, "confirmed_regression", 12.0, 112.34)
        first = copy.deepcopy(row)
        row.update(first_series=first, second_series=copy.deepcopy(first))
        other = r["comparisons"]["base"]["summary"]
        r["comparisons"]["base_second_series"] = {
            "repeats": "base", "second_series_summary": dict(other),
            "runs": blocks(set(other), 5)}
        r.update(status="confirmed_regression", failures=["base:" + name])
        self.assertEqual(classify_receipt(r)["color"], "red")

    def test_exact_geometry_growth_red_even_without_second_series(self):
        r = complete()
        metric = "tree-orbit-wide/submitted_segments"
        r["comparisons"]["base"]["summary"][metric].update(
            candidate=101, verdict="confirmed_regression")
        r.update(status="confirmed_regression", failures=["base:" + metric])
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
        self.assertFalse(v["release_qualified"])
        v = classify_receipt({"base": BASE, "head": HEAD, "status": "not_rust_affecting"})
        self.assertEqual(v["evidence_basis"], "not_applicable")
        self.assertEqual(v["counts"]["green"], 0)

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
        def remove_summary(r):
            del r["comparisons"]["base"]["summary"]["scene_process/cpu_seconds"]

        def remove_calibration(r):
            r["comparisons"]["base_calibration_aa"]["runs"].pop()

        def remove_run_metric(r):
            del r["comparisons"]["base"]["runs"][0][0]["result"]["metrics"]["scene_process/rss_kib"]

        def set_bad_verdict(r):
            replace_row(r, "scene_process/cpu_seconds", "repeat_required")

        def set_bad_accuracy(r):
            replace_row(r, "scene_process/cpu_seconds", "not_detectable_with_current_runner", 10.1)

        def set_bad_adapter(r):
            r["comparisons"]["base"]["runs"][0][0]["result"]["adapter"] = "physical"

        def false_undetectable(r):
            replace_row(r, "scene_process/cpu_seconds", "not_detectable_with_current_runner",
                        resolution=3.0, candidate=105.0)

        def false_legacy_status(r):
            r["status"] = "confirmed_regression"

        for mutant in (remove_summary, remove_calibration, remove_run_metric, set_bad_verdict,
                       set_bad_accuracy, set_bad_adapter, false_undetectable, false_legacy_status,
                       lambda r: r.update(status="incomplete"),
                       lambda r: r.update(frames=30),
                       lambda r: r["comparisons"]["base"]["cases"].remove("trefoil-orbit-fhd")):
            with self.subTest(mutant=mutant):
                r = complete()
                mutant(r)
                with self.assertRaises((ValueError, KeyError)):
                    classify_receipt(r)
        with self.assertRaises(ValueError):
            classify_receipt(complete(), BASE, "c" * 40)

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
            self.assertFalse(json.loads(dst.read_text())["release_qualified"])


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
