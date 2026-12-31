"""Replay archived evidence, not substitute for new release qualification."""
from pathlib import Path
import json
import unittest
from perf_gate import calibrate_blocks, compare_calibrated, apply_second_series

FIXTURES=Path(__file__).with_name("fixtures")/"release-gate-v2"
POSITIVE=(52474273198,52474279089,52554150592,52563621249,52856777268,52870668592,52882575233)
NEGATIVE=52539626042

def read(run):
    return json.loads((FIXTURES/f"{run}.json").read_text())

def blocks(fixture,name):
    cols=fixture["nearest_rank_columns"]
    result=[]
    for block in fixture["comparisons"][name]["blocks"]:
        rows=[]
        for row in block:
            data=dict(zip(fixture["row_fields"],row,strict=True))
            metrics={k:v for k,v in zip(cols,data["nearest_rank_quantiles"],strict=True)
                     if k.endswith(("/gpu_p50_ms","/gpu_p95_ms","/wall_p50_ms","/wall_p95_ms"))}
            if len(metrics)!=40 or any(v is None for v in metrics.values()):
                raise ValueError("incomplete historical frame timings")
            rows.append({"variant":data["variant"],"result":{"adapter":data["adapter"],"metrics":metrics}})
        result.append(rows)
    return result

def replay(fixture):
    calibration=calibrate_blocks(blocks(fixture,"base_calibration_aa"))
    first=compare_calibrated(blocks(fixture,"base"),calibration)
    if "base_second_series" in fixture["comparisons"]:
        second=compare_calibrated(blocks(fixture,"base_second_series"),calibration)
        return apply_second_series(first,second)
    return first

class HistoricalReplay(unittest.TestCase):
    def test_fixed_relative_good_controls(self):
        for run in POSITIVE:
            with self.subTest(run=run):
                fixture=read(run)
                results=replay(fixture)
                self.assertEqual(len(results),40)
                self.assertFalse(any(v["verdict"]=="confirmed_regression" for v in results.values()))
                self.assertEqual(fixture["retrospective_expected"]["qualification_status"],"UNQUALIFIED")

    def test_slow_shader_control_fails_all_frame_metrics(self):
        f=read(NEGATIVE)
        results=replay(f)
        self.assertEqual(len(results),40)
        self.assertTrue(all(v["verdict"]=="confirmed_regression" for v in results.values()))
        self.assertEqual(f["retrospective_expected"]["qualification_status"],"UNQUALIFIED")

    def test_unconfirmed_memory_excursion_not_erased(self):
        f=read(52563621249)
        ix=f["metric_columns"].index("scene_process/rss_kib")
        values={v:[r[3][ix] for b in f["comparisons"]["base"]["blocks"] for r in b if r[1]==v]
                for v in ("base","candidate")}
        self.assertEqual(max(values["base"]),307476)
        self.assertEqual(max(values["candidate"]),308300)
        self.assertNotIn("base_second_series",f["comparisons"])

if __name__=="__main__":
    unittest.main()
