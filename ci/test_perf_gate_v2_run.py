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
            paths={}
            def first(build,options,root,env,out,label,name):
                v=build["ref"]; cache=Path(env["MESA_SHADER_CACHE_DIR"])
                self.assertEqual(env["MESA_SHADER_CACHE_DISABLE"],"false")
                if label.startswith("report-cold"):
                    self.assertFalse(list(cache.iterdir()))
                    paths[v]=cache
                    entry=cache/"aa"/("b"*38)
                    entry.parent.mkdir(); entry.write_bytes(b"cache")
                    return {"wall_seconds":2.5,"rss_kib":500000,"cpu_seconds":.3,"adapter":"llvmpipe"}
                self.assertEqual(paths[v],cache)
                raw[v]+=1
                return {"wall_seconds": 1.01 if v=="candidate" and raw[v] in (1,21,22) else .4,
                        "rss_kib":100000,"cpu_seconds":.3,"adapter":"llvmpipe"}
            r={"absolute":{"startup":{}},"qualification_adapter":"llvmpipe"}
            with patch.object(run,"first_image",side_effect=first):
                result=run.collect_first({"base":{"ref":"base"},"candidate":{"ref":"candidate"}},
                    "test",[],out,{},out,r)
            self.assertNotEqual(paths["base"],paths["candidate"])
            self.assertEqual(result["cold_report"]["candidate"]["wall_seconds"],2.5)
            self.assertEqual(result["cold_report"]["candidate"]["cache_entries"],1)
            self.assertEqual(raw,{"base":20,"candidate":40})
            self.assertEqual(result["candidate"]["latency"]["status"],"FAIL")
            self.assertEqual(result["base"]["latency"]["status"],"PASS")

    def test_confirm_scene(self):
        with tempfile.TemporaryDirectory() as d:
            out=Path(d); counts={"base":0,"candidate":0}
            paths={}
            def measure(builds,v,cases,root,env,out,label,with_first):
                self.assertEqual(cases,run.ORIGINAL)
                self.assertNotIn("PERF_GATE_WARM_CPU",env)
                self.assertNotIn("PERF_GATE_REQUIRE_PREWARM",env)
                self.assertFalse(with_first)
                self.assertEqual(env["MESA_SHADER_CACHE_DISABLE"],"false")
                cache=Path(env["MESA_SHADER_CACHE_DIR"])
                if label.startswith("report-cold"):
                    self.assertFalse(list(cache.iterdir()))
                    paths[v]=cache
                    entry=cache/"aa"/("b"*38)
                    entry.parent.mkdir(); entry.write_bytes(b"cache")
                    (out/f"{label}-scene.log").write_text("disk shader cache:  hits = 0, misses = 3\n")
                    return {"adapter":"llvmpipe","scene_process":{"rss_kib":500000}}
                self.assertEqual(cache,paths[v])
                counts[v]+=1
                (out/f"{label}-scene.log").write_text("disk shader cache:  hits = 3, misses = 0\n")
                return {"adapter":"llvmpipe","scene_process":{"rss_kib":307201 if v=="candidate" and counts[v] in (1,11) else 300000}}
            r={"absolute":{},"qualification_adapter":"llvmpipe"}
            with patch.object(run.legacy,"measure",side_effect=measure):
                result=run.scene_caps({},out,{"PERF_GATE_WARM_CPU":"1","PERF_GATE_REQUIRE_PREWARM":"1"},out,r)
            self.assertNotEqual(paths["base"],paths["candidate"])
            self.assertEqual(result["cold_report"]["candidate"]["rss_kib"],500000)
            self.assertEqual(result["cold_report"]["candidate"]["cache_entries"],1)
            self.assertEqual(counts,{"base":10,"candidate":20})
            self.assertEqual(result["candidate"]["status"],"FAIL")
            self.assertEqual(result["base"]["status"],"PASS")

    def test_transition_program_sequence(self):
        def record(programs):
            import json
            wall=json.dumps([10.0]*len(programs))
            used=8+programs.count("specialized") if "general" not in programs else 0
            return ("GATE_TRANSITION transition-material-teal wall="+wall+" programs="+json.dumps(programs)+
                    "\nGATE_MATERIAL transition-material-teal palette=teal"+
                    f"\nGATE_PROGRAM transition-material-teal specialized={used}/56 waits=[1.0]"+
                    f"\nGATE_RAW transition-material-teal cold=1 prepare={wall} wall={wall} gpu={wall} submitted=48 vertices=288 total=100")

        self.assertEqual(run.parse_transition(record(["shared"]*3+["specialized"]*45),
                                              "transition-material-teal",True)["ready_frame"],3)
        for bad in (["shared"]*48,["specialized"]*47+["shared"],["general"]*48):
            with self.assertRaises(ValueError):
                run.parse_transition(record(bad),"transition-material-teal",True)
        self.assertIsNone(run.parse_transition(record(["general"]*48).replace("waits=[1.0]","waits=[]"),
                                              "transition-material-teal",False)["ready_frame"])
        with self.assertRaises(ValueError):
            run.parse_transition(record(["shared"]*3+["specialized"]*45).replace("palette=teal","palette=gold"),
                                 "transition-material-teal",True)
        with self.assertRaises(ValueError):
            run.parse_transition(record(["shared"]*3+["specialized"]*45).replace("specialized=53/56","specialized=56/56"),
                                 "transition-material-teal",True)

    def test_leak_records_and_bounded_control(self):
        import json
        rows=[f"GATE_LEAK {i} rss_kib={20000+i} cache_entries=8 specialized=26/26 objects="+
              json.dumps([[1,2,0]]*7+[[0,1,1]]+[[1,2,0]]*8) for i in range(1,run.LEAK_CYCLES+1)]
        data=run.parse_leak("\n".join(rows),26,True)
        self.assertEqual(len(data),run.LEAK_CYCLES)
        with self.assertRaises(ValueError): run.parse_leak("\n".join(rows[:-1]),26,True)
        with self.assertRaises(ValueError): run.parse_leak("\n".join(rows).replace("cache_entries=8","cache_entries=9"),26,True)
        self.assertEqual(run.leak_delta(data),run.LEAK_CYCLES-9)
        with self.assertRaises(ValueError): run.parse_leak("\n".join(rows).replace("[1, 2, 0]","[1, 2, 1]"),26,True)

    def test_reference_budget_normalization_preserves_raw(self):
        names=("warm_cpu_seconds","gpu_p50_ms","gpu_p95_ms","wall_p50_ms","wall_p95_ms",
               "submitted_segments","submitted_vertices")
        limits={k:2 for k in names}
        original={"adapter":"llvmpipe","metrics":{f"material-new/{k}":4 for k in names}}
        result=run.reference_metrics(original,"material-new","material-new",limits)
        self.assertEqual(original["metrics"]["material-new/gpu_p50_ms"],4)
        self.assertEqual(result["metrics"]["material-new/gpu_p50_ms"],2)
        with self.assertRaises(ValueError):
            run.reference_metrics(original,"material-missing","material-new",limits)

    def test_reference_only_one_material_slow(self):
        old={"adapter":"llvmpipe","metrics":{f"material-gold/{k}":10 for k in run.policy.BUDGET_METRICS}}
        new={"adapter":"llvmpipe","metrics":{f"material-other/{k}":10 for k in run.policy.BUDGET_METRICS}}
        new["metrics"]["material-other/gpu_p50_ms"]=30
        limits={k:1.0 for k in run.policy.BUDGET_METRICS}
        def b(a,c,i):
            names=run.legacy.block_order(i)
            return [{"variant":v,"result":a if v=="base" else c} for v in names]
        a=run.reference_metrics(old,"material-gold","material-other",None)
        c=run.reference_metrics(new,"material-other","material-other",limits)
        calibration=run.legacy.calibrate_blocks([b(a,a,i) for i in range(3)])
        summary=run.legacy.compare_calibrated([b(a,c,i) for i in range(5)],calibration)
        self.assertEqual([k for k,v in summary.items() if v["verdict"]=="confirmed_regression"],
                         ["material-other/gpu_p50_ms"])

    def test_leak_calibration_and_negative_control(self):
        def series(growth=0):
            return [{"cycle":i,"rss_kib":100000+(i%2)*10+growth*i} for i in range(1,run.LEAK_CYCLES+1)]
        bounded=[series(),series()]
        spread=run.bounded_spread(bounded)
        self.assertEqual(spread,10)
        self.assertEqual(run.leak_verdict(bounded,spread),"PASS")
        self.assertEqual(run.leak_verdict([series(1024),series(1024)],spread),"FAIL")
        self.assertEqual(run.leak_verdict([series(1024),series(1024)],4536),"FAIL")
        self.assertEqual(run.leak_verdict([series(),series(1024)],spread),"WARNING")
        # A single allocator step in both fresh processes is not sustained
        # growth. It still produces a warning if the total rise exceeds A/A.
        stepped=[]
        for shift in (8,16):
            trace=series()
            for row in trace[shift:]: row["rss_kib"]+=4800
            stepped.append(trace)
        self.assertEqual(run.bounded_spread(stepped),spread)
        self.assertEqual(run.leak_verdict(stepped,spread),"WARNING")
        self.assertEqual(run.leak_verdict([series(1024),series(1024)],4536),"FAIL")

        # A step in one fresh process does not turn a two-series criterion
        # into a stricter one-series failure, nor expand the early spread.
        first=series(); first[7:]=[{**r,"rss_kib":r["rss_kib"]+4800} for r in first[7:]]
        self.assertEqual(run.bounded_spread([first,series()]),10)
        self.assertEqual(run.leak_verdict([first,series()],10),"WARNING")
        with self.assertRaises(ValueError): run.bounded_spread([series(1024),series(1024)])

    def test_transition_control(self):
        good={"worst_ms":20}
        bad={"worst_ms":502}
        limits={"excess_ms":100,"multiple":10}
        self.assertEqual(run.transition_verdict([good,good],[15,15],limits),"PASS")
        self.assertEqual(run.transition_verdict([good,bad],[15,15],limits),"WARNING")
        self.assertEqual(run.transition_verdict([bad,bad],[15,15],limits),"FAIL")

    def test_auto_full_cycle_and_fault_integrity(self):
        def log(inject=False):
            rows=["GATE_AUTO_BEGIN rate=30 interval=5 warm_frames=8 width=1920 height=1080 palette=gold warm_ms=100 warm_cpu_ns=1000000 warm_wait_ms=10"]
            i=0
            for follow,n,active_count in (("orbit",150,0),("center",150,45),("chase",150,45),("orbit",53,45)):
                for j in range(n):
                    active=j<active_count
                    fault=inject and i==150
                    rows.append(f"GATE_AUTO_FRAME {i} follow={follow} transition={int(active)} ready=1 program={'transition' if active else 'specialized'} wall_ms={520 if fault else 20} poll_ms=1 ribbon_poll_ms=1 cpu_ns=100 segments=10 vertices=60 fault={int(fault)} key=0/0/{("orbit","center","chase").index(follow)}/0 path=direct")
                    i+=1
            rows.append(f"GATE_AUTO_END frames={i} flights=3 ready_elapsed_ms=10 elapsed_ms=11000 fault_injected={int(inject)}")
            return "\n".join(rows)
        good=run.parse_auto(log(),False)
        bad=run.parse_auto(log(True),True)
        self.assertEqual(len(good["phases"]),4)
        self.assertEqual(run.auto_violations(good,{"excess_ms":100,"multiple":10}),[])
        self.assertEqual(run.auto_violations(bad,{"excess_ms":100,"multiple":10}),["center"])
        for invalid in (log().replace("GATE_AUTO_FRAME 150 follow=center","GATE_AUTO_FRAME 151 follow=center"),
                        log().replace("transition=1 ready=1 program=transition","transition=1 ready=1 program=shared",1),
                        log().replace("flights=3","flights=2"),log(True).replace("wall_ms=520","wall_ms=20")):
            with self.assertRaises(ValueError):
                run.parse_auto(invalid,"fault_injected=1" in invalid)

if __name__=="__main__":
    unittest.main()
