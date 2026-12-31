"""Measure driver integration without consuming GPU runner time."""
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch
import perf_gate_v2_run as run

class RunnerTests(unittest.TestCase):
    def test_inventory(self):
        src='''impl Palette {
        pub const ALL: [Self; 2] = [Self::Gold, Self::NeonTube];
        pub fn label(self) -> &'static str { match self {
          Self::Gold => "Gold", Self::NeonTube => "Neon Tube", Self::Retired => "Retired" } }
        pub fn color(self) {} }'''
        self.assertEqual(run.material_inventory(src),{"gold","neon-tube"})
        for bad in (src.replace("Self; 2","Self; 3"),src.replace("Neon Tube","Gold"),
                    src.replace("pub const ALL","pub const DIFFERENT")):
            with self.assertRaises(ValueError): run.material_inventory(bad)

    def test_fixed_order(self):
        for size in (10,20):
            order=run.series_order(size)
            self.assertEqual(order.count("base"),size)
            self.assertEqual(order.count("candidate"),size)

    def test_confirm_absolute_startup(self):
        with tempfile.TemporaryDirectory() as d:
            out=Path(d); raw={"base":0,"candidate":0}
            def first(build,*args):
                v=build["ref"]; raw[v]+=1
                return {"wall_seconds": 1.01 if v=="candidate" and raw[v] in (1,21,22) else .4,
                        "rss_kib":100000,"cpu_seconds":.3}
            r={"absolute":{"startup":{}}}
            with patch.object(run,"first_image",side_effect=first):
                result=run.collect_first({"base":{"ref":"base"},"candidate":{"ref":"candidate"}},
                    "test",[],out,{},out,r)
            self.assertEqual(raw,{"base":20,"candidate":40})
            self.assertEqual(result["candidate"]["latency"]["status"],"FAIL")
            self.assertEqual(result["base"]["latency"]["status"],"PASS")

    def test_confirm_scene(self):
        with tempfile.TemporaryDirectory() as d:
            out=Path(d); counts={"base":0,"candidate":0}
            def measure(builds,v,*args):
                counts[v]+=1
                return {"scene_process":{"rss_kib":307201 if v=="candidate" and counts[v] in (1,11) else 300000}}
            r={"absolute":{}}
            with patch.object(run.legacy,"measure",side_effect=measure):
                result=run.scene_caps({},out,{},out,r)
            self.assertEqual(counts,{"base":10,"candidate":20})
            self.assertEqual(result["candidate"]["status"],"FAIL")

if __name__=="__main__":
    unittest.main()
