import copy
import json
from pathlib import Path
import tempfile
import unittest

import gate_v2_receipt as receipt
import perf_gate_v2_driver as legacy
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

    def test_replay_raw_steady_logs_and_reject_manipulation(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder=Path(tmp); label="original-1-1-base"
            case="material-gold"; vector=json.dumps([1]*48)
            raw="\n".join([
                'GATE_ADAPTER Vulkan "llvmpipe"',
                "GATE_INVENTORY gold",
                "GATE_PREWARM material-gold frames=56 paths=1 wall_ms=2 cpu_ns=100",
                "GATE_MATERIAL material-gold palette=gold",
                "GATE_CPU material-gold warm_cpu_ns=1000000000",
                "GATE_PROGRAM material-gold specialized=0/56 waits=[]",
                f"GATE_RAW material-gold cold=1 prepare={vector} wall={vector} gpu={vector} submitted=1 vertices=6 total=1",
            ])
            stats={"cpu_seconds":1.0,"rss_kib":1.0,"wall_seconds":1.0,"time_reported_seconds":1.0}
            data=legacy.parse_warm_scene(raw,[case],False,["gold"])
            data["metrics"].update({"scene_process/"+k:stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
            data.update(scene_process=stats,first_images={})
            log=folder/f"{label}-scene.log"
            log.write_text(raw)
            (folder/f"{label}-scene-process.json").write_text(json.dumps(stats))
            receipt.replay_scene_log(folder,label,data,[case],False,["gold"])
            changed=copy.deepcopy(data); changed["metrics"][case+"/warm_cpu_seconds"]=0.5
            with self.assertRaises(ValueError):
                receipt.replay_scene_log(folder,label,changed,[case],False,["gold"])
            for bad in (raw.replace("palette=gold","palette=teal"),raw.replace("GATE_PREWARM","MISSING_PREWARM")):
                log.write_text(bad)
                with self.assertRaises(ValueError):
                    receipt.replay_scene_log(folder,label,data,[case],False,["gold"])

    def test_exact_admission_needs_both_binary_hashes(self):
        ref="a"*40
        cases=[{"id":"material-neon-tube","state":"compare_approved","reference_revision":ref}]
        binary={"ref":ref,"specialized_ribbon":True,"app_sha256":"b"*64,"scene_sha256":"c"*64}
        data={"group":"materials","comparisons":{},"approved_reference":dict(binary),
              "binaries":{"candidate":dict(binary)},"approved_reference_cases":["material-neon-tube"],
              "approved_reference_status":"NOT_APPLICABLE"}
        self.assertEqual(receipt.grade_materials(data,cases),"NOT_APPLICABLE")
        for key in ("app_sha256","scene_sha256"):
            mutant=copy.deepcopy(data);mutant["binaries"]["candidate"][key]="d"*64
            with self.assertRaises(ValueError): receipt.grade_materials(mutant,cases)

    def test_replay_absolute_startup_from_per_run_evidence(self):
        from perf_gate_v2_run import series_order
        with tempfile.TemporaryDirectory() as tmp:
            folder=Path(tmp); n=policy.STARTUP_SAMPLES
            stats={"adapter":"llvmpipe","sha256":"a"*64,"wall_seconds":.4,"rss_kib":100000.0,
                   "cpu_seconds":.2,"time_reported_seconds":.4,"cache_hits":3,"cache_misses":0}
            cold={**stats,"wall_seconds":2.5,"cache_entries":1,"cache_hits":0,"cache_misses":3}
            row={"raw":{"base":[dict(stats) for _ in range(n)],"candidate":[dict(stats) for _ in range(n)]},
                 "cold_report":{"base":dict(cold),"candidate":dict(cold)},
                 "protocol":"isolated_prefilled_mesa_cache_v1",
                 "candidate":policy.absolute_startup([.4]*n,[100000.0]*n)}
            data={"qualification_adapter":"llvmpipe","absolute":{"startup":{name:copy.deepcopy(row) for name in legacy.FIRST}}}
            for name in legacy.FIRST:
                for v in ("base","candidate"):
                    label=f"report-cold-start-{v}-{name}"
                    (folder/f"{label}-process.json").write_text(json.dumps(cold))
                    (folder/f"{label}.log").write_text('Offscreen adapter: AdapterInfo { name: "llvmpipe", device_type: Cpu, backend: Vulkan }\ndisk shader cache:  hits = 0, misses = 3\n')
                for i,v in enumerate(series_order(n)):
                    label=f"absolute-start-1-{i+1}-{v}-{name}"
                    (folder/f"{label}-process.json").write_text(json.dumps(stats))
                    (folder/f"{label}.log").write_text('Offscreen adapter: AdapterInfo { name: "llvmpipe", device_type: Cpu, backend: Vulkan }\ndisk shader cache:  hits = 3, misses = 0\n')
            self.assertTrue(all(x=="PASS" for x in receipt.replay_absolute_startup(data,folder)))
            name=next(iter(legacy.FIRST))
            mutated=copy.deepcopy(data)
            mutated["absolute"]["startup"][name]["raw"]["candidate"][0]["cache_hits"]=0
            with self.assertRaises(ValueError): receipt.replay_absolute_startup(mutated,folder)
            mutated=copy.deepcopy(data)
            del mutated["absolute"]["startup"][name]["cold_report"]
            with self.assertRaises((ValueError,KeyError)): receipt.replay_absolute_startup(mutated,folder)
            data["absolute"]["startup"][name]["raw"]["candidate"][0]["rss_kib"]=90000
            with self.assertRaises(ValueError): receipt.replay_absolute_startup(data,folder)

    def test_replay_original_rss_from_per_process_files(self):
        from perf_gate_v2_run import ORIGINAL, series_order
        with tempfile.TemporaryDirectory() as tmp:
            folder=Path(tmp);n=policy.SCENE_SAMPLES
            vector=json.dumps([1]*legacy.FRAMES)
            log='GATE_ADAPTER Vulkan "llvmpipe"\n'+"\n".join(
                f"GATE_PROGRAM {c} specialized=0/56 waits=[]\nGATE_RAW {c} cold=1 prepare={vector} wall={vector} gpu={vector} submitted=1 vertices=6 total=1" for c in ORIGINAL)
            stats={"rss_kib":100000,"cache_hits":3,"cache_misses":0,
                   "cpu_seconds":1.0,"wall_seconds":1.0,"time_reported_seconds":1.0}
            cold={**stats,"rss_kib":500000,"cache_hits":0,"cache_misses":3,"cache_entries":1}
            data={"qualification_adapter":"llvmpipe","binaries":{v:{"specialized_ribbon":False} for v in ("base","candidate")},
                  "absolute":{"scene":{"raw":{v:[dict(stats) for _ in range(n)] for v in ("base","candidate")},
                  "cold_report":{v:dict(cold) for v in ("base","candidate")},
                  "base":policy.absolute_scene([100000]*n),"candidate":{**policy.absolute_scene([100000]*n),"observed_median_delta_percent":0.0},"protocol":"original_8_plus_48_no_rehearsal_prefilled_cache_v1"}}}
            for v in ("base","candidate"):
                label=f"report-cold-scene-{v}"
                (folder/f"{label}-scene.log").write_text(log+"\ndisk shader cache:  hits = 0, misses = 3\n")
                (folder/f"{label}-scene-process.json").write_text(json.dumps(cold))
            for i,v in enumerate(series_order(n)):
                label=f"absolute-scene-1-{i+1}-{v}"
                (folder/f"{label}-scene.log").write_text(log+"\ndisk shader cache:  hits = 3, misses = 0\n")
                (folder/f"{label}-scene-process.json").write_text(json.dumps(stats))
            self.assertEqual(receipt.replay_scene_cap(data,folder),"PASS")
            for key in ("mean","maximum","hard_cap","hard_breaches","first_mean","rss_policy"):
                mutated=copy.deepcopy(data)
                mutated["absolute"]["scene"]["candidate"][key]="tampered"
                with self.assertRaises(ValueError): receipt.replay_scene_cap(mutated,folder)
            mutated=copy.deepcopy(data)
            mutated["absolute"]["scene"]["raw"]["candidate"][0]["cache_hits"]=0
            with self.assertRaises(ValueError): receipt.replay_scene_cap(mutated,folder)
            mutated=copy.deepcopy(data)
            mutated["absolute"]["scene"]["cold_report"]["candidate"]["rss_kib"]=100000
            with self.assertRaises(ValueError): receipt.replay_scene_cap(mutated,folder)
            data["absolute"]["scene"]["raw"]["candidate"][0]["rss_kib"]=90000
            with self.assertRaises(ValueError): receipt.replay_scene_cap(data,folder)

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
