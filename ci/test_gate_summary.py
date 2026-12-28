import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from gate_summary import change_bar, render, run_chart
from perf_gate import apply_second_series, block_order, calibrate_blocks, compare_calibrated

MEMORY = "first/fhd-chase16/rss_kib"
FRAME = "tree-chase16/gpu_p95_ms"


def blocks(count, memory, frame, segments=(100, 100)):
    """`memory` and `frame` are (main, PR) pairs of functions of the run number."""
    result = []
    for i in range(count):
        block = []
        for j, variant in enumerate(block_order(i)):
            side = variant == "candidate"
            block.append({"variant": variant, "result": {"adapter": "llvmpipe (test)", "metrics": {
                MEMORY: memory[side](j), FRAME: frame[side](j),
                "tree-chase16/submitted_segments": segments[side]}}})
        result.append(block)
    return result


def flat(value):
    return lambda j: value + j * value / 10000


def evidence(memory=(160000, 160000), status="no_confirmed_regression", segments=(100, 100), same_program=(30, 30)):
    noise = calibrate_blocks(blocks(3, (flat(160000),) * 2, tuple(flat(x) for x in same_program)))
    pair = tuple(flat(m) for m in memory)
    summary = compare_calibrated(blocks(5, pair, (flat(30), flat(31 if same_program[0] != same_program[1] else 30)), segments), noise)
    return {"base": "a" * 40, "head": "b" * 40, "status": status, "comparisons": {
        "base_calibration_aa": {"calibration": noise}, "base": {"summary": summary}}}


class SummaryTests(unittest.TestCase):
    def test_growth_names_the_value_and_shows_every_run(self):
        text = render(evidence((160000, 160800), status="confirmed_regression"))
        self.assertIn("🔴 stopped", text)
        self.assertIn("first image, fhd-chase16: peak memory", text)
        self.assertIn("+800 KiB (+0.50%). Higher in 5 of 5 rounds", text)
        main, new = [line for line in text.splitlines() if line.startswith(("main     ", "this PR  "))]
        # Growth beyond noise: the last run of main is left of the first run of the PR.
        self.assertLess(max(i for i, c in enumerate(main[:57]) if c in "○23456789"),
                        min(i for i, c in enumerate(new[:57]) if c in "●23456789"))

    def test_pass_has_no_problem_section(self):
        text = render(evidence())
        self.assertIn("🟢 passed", text)
        for word in ("🔴", "🟡", "```text"):
            self.assertNotIn(word, text)

    def test_noisy_runner_is_not_called_growth(self):
        # Two runs of one program already differ by 20%, so +3% cannot be judged.
        text = render(evidence(same_program=(30, 36), status="inconclusive_regression"))
        self.assertIn("🟡 no confirmed growth, some values unclear", text)
        self.assertIn("Too noisy to judge", text)
        self.assertNotIn("🔴", text)

    def test_unclear_value_that_did_not_grow_is_not_called_growth(self):
        data = evidence(status="inconclusive_regression")
        value = data["comparisons"]["base"]["summary"][MEMORY]
        value.update(verdict="inconclusive_regression", median_delta=-20, delta_percent=-0.01, upward_blocks=4)
        text = render(data)
        self.assertIn("The middle value did not grow. Higher in 4 of 5 rounds", text)
        self.assertIn("1 value(s) are unclear and 0 were too noisy", text)
        self.assertNotIn("grew", text)

    def test_growth_that_did_not_repeat_is_a_warning(self):
        data = evidence((160000, 160800), status="inconclusive_regression")
        summary = data["comparisons"]["base"]["summary"]
        again = evidence()["comparisons"]["base"]["summary"][MEMORY]
        summary[MEMORY].update(verdict="not_reproduced", second_series=again)
        text = render(data)
        self.assertIn("🟡 Grew in only one of the two series", text)
        self.assertIn("The second series, measured right after it, shows +0 KiB (+0.00%). Only one of them confirms growth", text)
        self.assertIn("1 value(s) grew in only one of the two series", text)
        self.assertNotIn("🔴", text)

    def test_growth_only_in_the_second_series_shows_that_series(self):
        data = evidence(status="inconclusive_regression")
        grown = evidence((160000, 160800))["comparisons"]["base"]["summary"]
        summary = data["comparisons"]["base"]["summary"]
        data["comparisons"]["base"]["summary"] = {
            m: apply_second_series({m: v}, {m: grown[m]})[m] for m, v in summary.items()}
        text = render(data)
        self.assertIn("+0 KiB (+0.00%) in the first series", text)
        self.assertIn("shows +800 KiB (+0.50%). Only one of them confirms growth", text)
        self.assertIn("\n".join(run_chart(grown[MEMORY], "rss_kib")), text)
        self.assertNotIn("🔴", text)

    def test_identical_programs_need_no_measurement(self):
        same = {"status": "identical_programs"}
        text = render({"status": "no_confirmed_regression", "comparisons": {"base": same}})
        self.assertIn("🟢 Resource gate: not needed", text)
        self.assertIn("byte for byte the same", text)
        # Another comparison that was measured is still shown.
        mixed = evidence()
        mixed["comparisons"]["new_modes_r44"] = same
        self.assertIn("🟢 passed", render(mixed))

    def test_exact_count_needs_no_noise(self):
        text = render(evidence(segments=(100, 101), status="confirmed_regression"))
        self.assertIn("This count is exact", text)

    def test_unfinished_and_unneeded_runs(self):
        text = render({"status": "incomplete", "error": "missing adapter", "comparisons": {"base": {}}})
        self.assertIn("🔴 not finished", text)
        self.assertIn("missing adapter", text)
        self.assertIn("🔴 not finished", render({"status": "running"}))
        self.assertIn("🟢 Resource gate: not needed", render({"status": "not_rust_affecting"}))

    def test_bar_is_always_the_same_width(self):
        for delta in (-1e9, -5, -1, -0.001, 0, 0.001, 1, 5, 1e9):
            for noise in (0, 0.1, 1, 50):
                bar = change_bar(delta, noise)
                self.assertEqual((len(bar), bar[10]), (21, "│"), (delta, noise))
                self.assertEqual("█" in bar[11:], delta > 0)
                self.assertEqual("█" in bar[:10], delta < 0)
        self.assertEqual(change_bar(1, 1), "·····░░░░░│█████·····")

    def test_equal_and_extreme_runs_stay_on_the_axis(self):
        for base, new in (([5, 5], [5, 5]), ([1, 1e9], [1, 1]), ([1e-6, 2e-6], [3e-6, 1e-6])):
            chart = run_chart({"blocks": [{"base": base, "candidate": new}]}, "rss_kib")
            self.assertEqual({line.index("  median") for line in chart[1:3]}, {57})

    def test_writes_to_the_run_page_and_survives_missing_evidence(self):
        script = Path(__file__).with_name("gate_summary.py")
        with tempfile.TemporaryDirectory() as folder:
            page, data = Path(folder) / "page.md", Path(folder) / "evidence.json"
            env = {**os.environ, "GITHUB_STEP_SUMMARY": str(page), "PYTHONIOENCODING": "utf-8"}
            subprocess.run([sys.executable, str(script), str(data)], env=env, check=True)
            data.write_text(json.dumps(evidence()))
            subprocess.run([sys.executable, str(script), str(data)], env=env, check=True)
            text = page.read_text(encoding="utf-8")
        self.assertIn("Nothing was measured", text)
        self.assertIn("🟢 passed", text)


if __name__ == "__main__":
    unittest.main()
