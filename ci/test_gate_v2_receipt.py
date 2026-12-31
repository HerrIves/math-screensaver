import copy
import unittest

import gate_v2_receipt as receipt
import perf_gate as legacy
import perf_gate_v2 as policy

class ReceiptReplay(unittest.TestCase):
    def make(self,slow=False):
        keys=receipt.expected_metrics(["material-gold"])
        def block(i,candidate):
            results=[]
            for v in legacy.block_order(i):
                slow=candidate and v=="candidate"
                gpu=[1]*44+[2]*4 if slow else [1]*legacy.FRAMES
                raw={"cold":1,"prepare":[1]*legacy.FRAMES,"wall":[1]*legacy.FRAMES,"gpu":gpu,
                     "submitted_segments":1,"submitted_vertices":1,"total_segments":1}
                metrics={k:(2 if slow and k.endswith("/gpu_p95_ms") else 1) for k in keys}
                results.append({"variant":v,"result":{"adapter":"llvmpipe","metrics":metrics,
                  "cases":{"material-gold":raw},"programs":{"material-gold":{"specialized":False,"compilation_waits_ms":[]}},
                  "scene_process":{"cpu_seconds":1,"wall_seconds":1,"rss_kib":1}}})
            return results
        aa=[block(i,False) for i in range(3)]
        first=[block(i,slow) for i in range(5)]
        calibration=legacy.calibrate_blocks(aa)
        summary=legacy.compare_calibrated(first,calibration)
        records={"aa":{"runs":aa},"materials":{"cases":["material-gold"],"calibration":"aa","runs":first}}
        if slow:
            second=[block(i,True) for i in range(5)]
            records["materials_second_series"]={"runs":second}
            summary=legacy.apply_second_series(summary,legacy.compare_calibrated(second,calibration))
        records["materials"]["summary"]=summary
        normalized={("extended_scene/rss_kib" if k=="scene_process/rss_kib" else k):v for k,v in summary.items()}
        records["materials"]["v2_classification"]=policy.classify_relative_summary(normalized)
        return {"comparisons":records,"binaries":{v:{"specialized_ribbon":False} for v in ("base","candidate")}}

    def test_exact_replay(self):
        for slow,expected in ((False,"PASS"),(True,"FAIL")):
            self.assertEqual(receipt.replay_pair(self.make(slow),"materials")["status"],expected)

    def test_summary_tampering_invalid(self):
        raw=self.make(True)
        raw["comparisons"]["materials"]["summary"]["material-gold/gpu_p95_ms"]["verdict"]="not_increased"
        with self.assertRaises(ValueError): receipt.replay_pair(raw,"materials")

    def test_raw_frame_tampering_invalid(self):
        raw=self.make(False)
        raw["comparisons"]["materials"]["runs"][0][0]["result"]["cases"]["material-gold"]["gpu"]=[99]*legacy.FRAMES
        with self.assertRaises(ValueError): receipt.replay_pair(raw,"materials")
        raw=self.make(False)
        raw["comparisons"]["materials"]["summary"]["material-gold/gpu_p95_ms"]["candidate"]=99
        with self.assertRaises(ValueError): receipt.replay_pair(raw,"materials")

    def test_missing_and_unapproved_second_series(self):
        raw=self.make(True); del raw["comparisons"]["materials_second_series"]
        with self.assertRaises((ValueError,KeyError)): receipt.replay_pair(raw,"materials")
        raw=self.make(False); raw["comparisons"]["materials_second_series"]={"runs":[]}
        with self.assertRaises(ValueError): receipt.replay_pair(raw,"materials")
        raw=self.make(False)
        del raw["comparisons"]["materials"]["runs"][0][0]["result"]["metrics"]["material-gold/warm_cpu_seconds"]
        with self.assertRaises(ValueError):receipt.replay_pair(raw,"materials")

if __name__=="__main__":
    unittest.main()
