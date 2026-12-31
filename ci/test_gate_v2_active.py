import json
import tempfile
import shutil
import subprocess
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

    def test_single_artifact_and_multi_artifact_layout(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            for name in ("identity","materials-0"):
                (root/f"gate-v2-active-{name}-1").mkdir()
                expected={"identity"} if name=="identity" else {"identity","materials-0"}
                self.assertEqual(set(active.receipt_folders(root,1)),expected)
            with self.assertRaises(ValueError): active.receipt_folders(root,2)
            (root/"evidence.json").write_text("{}")
            with self.assertRaises(ValueError): active.receipt_folders(root,1)

    def test_identity_verifies_both_binary_hashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); group={"id":"identity","group":"identity","shard":0}
            a,b="a"*40,"b"*40
            plan={"target":a,"head":b,"groups":[group],"inventories":{a:["gold"],b:["gold"]},
                  "driver_hashes":{"perf_gate_v2_run.py":"d","perf_gate_v2_harness.rs":"h"}}
            folder=root/"gate-v2-active-identity-1"; folder.mkdir()
            receipt={"scope":"active_required_subset","status":"COMPLETE_SUBSET","target":a,"head":b,
                     "group":"identity","inventories":plan["inventories"],"driver_sha256":"d","harness_sha256":"h",
                     "toolchain":active.legacy.TOOLCHAIN,"subset_status":"NOT_APPLICABLE",
                     "binaries":{v:{"ref":ref,"app_sha256":"a"*64,"scene_sha256":"b"*64} for v,ref in (("base",a),("candidate",b))}}
            path=folder/"evidence.json";path.write_text(json.dumps(receipt))
            self.assertEqual(active.aggregate(plan,active.receipt_folders(root,1))["status"],"NOT_APPLICABLE")
            receipt["binaries"]["candidate"]["scene_sha256"]="c"*64
            path.write_text(json.dumps(receipt))
            with self.assertRaises(ValueError):active.aggregate(plan,active.receipt_folders(root,1))

    def test_real_git_plan_identity_admission_and_wrong_parent(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            def git(*args):
                return subprocess.check_output(["git",*args],cwd=root,text=True).strip()
            def commit(msg):
                git("add","-A");git("-c","user.name=test","-c","user.email=test@example.invalid","commit","-qm",msg)
                return git("rev-parse","HEAD")
            def source(names):
                return ("impl Palette { pub const ALL: [Self; "+str(len(names))+"] = ["+
                        ",".join("Self::"+n.capitalize() for n in names)+"]; "+
                        "pub fn label(self) -> &'static str { match self { "+
                        ",".join('Self::'+n.capitalize()+' => "'+n+'"' for n in names)+" } } pub fn color(self) {} }")
            git("init","-q")
            gpu=root/active.legacy.RUST/"src/gpu.rs";gpu.parent.mkdir(parents=True)
            gpu.write_text(source(["gold","teal"]))
            anchor=commit("old product")
            all_names=["gold","teal","one","two","three","four","five","six","seven"]
            gpu.write_text(source(all_names));ref=commit("approved product")
            git("checkout","-q","--detach",anchor)
            ci=root/"ci";ci.mkdir()
            for name in ("gate_v2_active.py","perf_gate.py","perf_gate_v2_driver.py","perf_gate_v2_harness.rs","perf_gate_v2.py",
                         "perf_gate_v2_run.py","gate_v2_receipt.py","loop_qualification.py","loop_adapter.py","loop_model.py","loop_harness.rs"):
                shutil.copyfile(Path(active.__file__).parent/name,ci/name)
            old={"gold","teal"}
            cases=[{"id":"material-"+n,"material":n,"state":"compare_target" if n in old else "compare_approved",
                    **policy.FIXED,**({} if n in old else {"approved_target":anchor,"reference_revision":ref})} for n in all_names]
            (ci/"perf_gate_materials.json").write_text(json.dumps({"schema":1,"cases":cases}))
            config={"schema":1,"material_admission":{"approved_product":ref,"new_materials":sorted(set(all_names)-old)},
                    "temporal_policy":"diagnostic_pending_175"}
            (ci/"perf_gate_v2_active.json").write_text(json.dumps(config))
            base=commit("gate only")
            (root/"README.md").write_text("unchanged product")
            identical=commit("docs")
            self.assertEqual(active.plan(root,base,identical)["groups"],[{"id":"identity","group":"identity","shard":0}])
            git("checkout","-q","--detach",base)
            gpu.write_text(source(all_names))
            admitted=commit("exact admitted product")
            plan=active.plan(root,base,admitted)
            self.assertEqual(sum(c["state"]=="compare_approved" for g in plan["groups"] for c in g.get("cases",[])),7)
            gpu.write_text(source(all_names)+" // product change")
            follow=commit("next product revision")
            self.assertTrue(all(c["state"]=="compare_target" for g in active.plan(root,admitted,follow)["groups"] for c in g.get("cases",[])))
            with self.assertRaises(ValueError): active.plan(root,base,follow)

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
