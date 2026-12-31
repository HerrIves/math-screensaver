import json
from pathlib import Path
import unittest
from unittest.mock import patch

import gate_v2_active as active
import perf_gate_v2_run as run
import perf_gate_v2 as policy


class ActiveTests(unittest.TestCase):
    def test_required_aggregate(self):
        plan={"target":"a","head":"b","groups":[{"id":"original"},{"id":"schedule"}]}
        folders={"original":Path("one"),"schedule":Path("two")}
        with patch.object(active,"verify_group",side_effect=["PASS","WARNING"]):
            self.assertEqual(active.aggregate(plan,folders)["status"],"WARNING")
        with patch.object(active,"verify_group",side_effect=["PASS","FAIL"]):
            self.assertEqual(active.aggregate(plan,folders)["status"],"FAIL")
        for invalid in ({"original":Path("one")},{**folders,"foreign":Path("3")}):
            with self.assertRaises(ValueError): active.aggregate(plan,invalid)
        plan["groups"].append({"id":"schedule"})
        with self.assertRaises(ValueError): active.aggregate(plan,folders)

    def test_exact_approved_admission_then_ordinary_target(self):
        a,b,c="a"*40,"b"*40,"c"*40
        base={"id":"material-gold","material":"gold","state":"compare_target",**policy.FIXED}
        new={"id":"material-neon-tube","material":"neon-tube","state":"compare_reference",**policy.FIXED,
             "approved_target":a,"reference":"material-gold","limits":{k:1.2 for k in policy.BUDGET_METRICS}}
        manifest={"schema":1,"cases":[base,new]}
        config={"schema":1,"material_admission":{"approved_product":b,"new_materials":["neon-tube"]},"temporal_policy":"diagnostic_pending_175"}
        def git(repo,*args):
            if args[0]=="show": return json.dumps(manifest if args[1].endswith(run.MATERIAL_MANIFEST) else config)
            raise AssertionError(args)
        with patch.object(run.legacy,"git",side_effect=git),patch.object(run,"approved_product_equivalent",return_value=True):
            _,cases,_=run.active_manifest(Path("."),a,b,{a:{"gold"},b:{"gold","neon-tube"}})
            self.assertEqual(cases[1]["state"],"compare_reference")
            _,cases,_=run.active_manifest(Path("."),b,c,{b:{"gold","neon-tube"},c:{"gold","neon-tube"}})
            self.assertEqual(cases[1]["state"],"compare_target")
            self.assertNotIn("limits",cases[1])
        with patch.object(run.legacy,"git",side_effect=git),patch.object(run,"approved_product_equivalent",return_value=False):
            with self.assertRaises(ValueError): run.active_manifest(Path("."),a,b,{a:{"gold"},b:{"gold","neon-tube"}})

if __name__=="__main__": unittest.main()
