import unittest
from gate_v2_controls import ANCHOR,inject_shader,check_fault

class FaultTests(unittest.TestCase):
    def test_exact_mutation(self):
        new=inject_shader(ANCHOR)
        self.assertIn("key.material == 1",new)
        self.assertIn("i<6u",new)
        for bad in ("not the shader",ANCHOR+ANCHOR,new):
            with self.assertRaises(ValueError): inject_shader(bad)
    def test_intended_failure_not_incomplete(self):
        metrics={"material-neon-tube/gpu_p50_ms":"FAIL","material-teal/gpu_p50_ms":"PASS"}
        r={"status":"COMPLETE_SUBSET","subset_status":"FAIL","group":"materials",
           "comparisons":{"materials":{"v2_classification":{"metrics":metrics}}}}
        self.assertEqual(check_fault(r),["material-neon-tube/gpu_p50_ms"])
        for bad in ({**r,"status":"INCOMPLETE"},{**r,"subset_status":"PASS"}):
            with self.assertRaises(ValueError): check_fault(bad)
        metrics["material-teal/gpu_p50_ms"]="FAIL"
        with self.assertRaises(ValueError):check_fault(r)

if __name__=="__main__":
    unittest.main()
