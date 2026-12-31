"""Policy-v2 deterministic tests; no GPU or personal machine required."""
import unittest

from perf_gate_v2 import (
    absolute_startup, absolute_scene, classify_metric, classify_relative_summary,
    nearest_rank, parse_warm_records, validate_manifest, metric_class,
    aggregate_required, status_for,
)


class AbsoluteTests(unittest.TestCase):
    def test_nearest_rank(self):
        for n, expected in ((4,4),(10,10),(20,19),(40,38),(48,46)):
            self.assertEqual(nearest_rank(range(1,n+1), .95), expected)

    def test_exact_caps_pass(self):
        result = absolute_startup([1.0]*20, [204800]*20)
        self.assertEqual(result["latency"]["status"], "WARNING") # median target
        self.assertEqual(result["rss"]["status"], "PASS")
        self.assertEqual(absolute_scene([307200]*10)["status"], "PASS")

    def test_latency_zero_to_three_breaches(self):
        for count in (1,2,3):
            result = absolute_startup([.4]*19+[1.00001], [100]*20,
                                      [.4]*(21-count)+[1.00001]*(count-1), [100]*20)
            self.assertEqual(result["latency"]["status"], "FAIL" if count==3 else "WARNING")
        self.assertEqual(absolute_startup([.4]*20,[100]*20)["latency"]["status"],"PASS")

    def test_rss_requires_both_series(self):
        a=[204800]*19+[204801]
        self.assertEqual(absolute_startup([.4]*20,a,[.4]*20,[100]*20)["rss"]["status"],"WARNING")
        self.assertEqual(absolute_startup([.4]*20,a,[.4]*20,a)["rss"]["status"],"FAIL")
        b=[307200]*9+[307201]
        self.assertEqual(absolute_scene(b,[300000]*10)["status"],"WARNING")
        self.assertEqual(absolute_scene(b,b)["status"],"FAIL")

    def test_scene_mean_budget_and_hard_max(self):
        # Warm peak excursions around 302 MiB do not conceal a higher mean.
        normal=[270*1024]*9+[302*1024]
        report=absolute_scene(normal)
        self.assertEqual(report["status"],"WARNING")
        self.assertEqual(report["mean"],sum(normal)/10)
        self.assertEqual(report["breaches"],1)
        self.assertEqual(report["hard_breaches"],0)
        boundary=[(300*1024*10-320*1024)//9]*9+[320*1024]
        self.assertEqual(absolute_scene(boundary)["status"],"WARNING")
        sharp=[1]*9+[320*1024+1]
        self.assertEqual(absolute_scene(sharp)["status"],"FAIL")
        self.assertEqual(absolute_scene(sharp)["hard_breaches"],1)
        high=[301*1024]*10
        self.assertEqual(absolute_scene(high,sharp)["status"],"FAIL")
        self.assertEqual(absolute_scene(high,[299*1024]*10)["status"],"WARNING")
        self.assertEqual(absolute_scene(high,high)["status"],"FAIL")
        with self.assertRaises(ValueError):
            absolute_scene(normal,normal)
        with self.assertRaises(ValueError):
            absolute_scene(sharp,normal)

    def test_previous_scene_excursions_new_policy_only(self):
        # Actual warm candidate peaks, run 52984515971, job 164051629354.
        # Its old-policy FAIL is historical and not rewritten by this test.
        series = ([276752,276376,276652,276428,276552,276668,276972,309248,270740,276624], [276532,307040,276992,276568,276812,276676,276608,276796,308580,306868])
        for samples in series:
            result=absolute_scene(samples)
            self.assertEqual(result["status"],"WARNING")
            self.assertEqual(result["breaches"],1)
            self.assertFalse(result["hard_breaches"])
            self.assertFalse(result["second"])

    def test_missing_and_invalid_fail_closed(self):
        for bad in ([.4]*19,[.4]*19+[float("nan")],[.4]*19+[0]):
            with self.assertRaises(ValueError):
                absolute_startup(bad,[100]*20)
        with self.assertRaises(ValueError):
            absolute_startup([.4]*19+[1.1],[100]*20)
        with self.assertRaises(ValueError):
            absolute_scene([307201]*10)
        with self.assertRaises(ValueError):
            absolute_scene([1]*10,[1]*10) # unsolicited extra series not allowed


class ClassificationTests(unittest.TestCase):
    def test_metric_class(self):
        expected = {"x/warm_cpu_seconds":"relative","x/gpu_p95_ms":"relative","x/wall_p50_ms":"relative",
                    "x/submitted_segments":"exact","first/fhd-orbit/wall_seconds":"absolute",
                    "first/fhd-orbit/cpu_seconds":"diagnostic","scene_process/rss_kib":"absolute",
                    "scene_process/cpu_seconds":"diagnostic","x/prepare_p50_ms":"diagnostic",
                    "extended_scene/rss_kib":"diagnostic"}
        for k,v in expected.items(): self.assertEqual(metric_class(k),v)
        with self.assertRaises(ValueError): metric_class("x/unknown")

    def test_growth_classification(self):
        entry={"verdict":"confirmed_regression","baseline":1,"candidate":2,"delta_percent":100}
        self.assertEqual(classify_metric("x/gpu_p95_ms",entry),"FAIL")
        self.assertEqual(classify_metric("scene_process/rss_kib",entry),"WARNING")
        self.assertEqual(classify_metric("first/fhd-orbit/cpu_seconds",entry),"WARNING")
        self.assertEqual(classify_metric("x/submitted_segments",entry),"FAIL")
        self.assertEqual(classify_relative_summary({"x/gpu_p95_ms":entry})["status"],"FAIL")

    def test_aggregate(self):
        for bad in ("cancelled","skipped","failure","timed_out",None):
            self.assertEqual(aggregate_required(["rust","package"],{"rust":"success","package":bad}),"FAIL")
        self.assertEqual(aggregate_required(["rust"],{"rust":"success"}),"PASS")
        self.assertEqual(status_for(["PASS","WARNING"]),"WARNING")
        self.assertEqual(status_for(["PASS","FAIL","WARNING"]),"FAIL")
        with self.assertRaises(ValueError): status_for(["bogus"])


class WarmRecordsTests(unittest.TestCase):
    def test_exact_records(self):
        text="GATE_CPU material-gold warm_cpu_ns=1000000\nGATE_MATERIAL material-gold palette=gold"
        self.assertEqual(parse_warm_records(text,{"material-gold":"gold"}),{"material-gold":.001})
        for bad in (text+"\nGATE_CPU material-gold warm_cpu_ns=1",
                    text.replace("palette=gold","palette=teal"),text.replace("1000000","0"),
                    text+"\nGATE_CPU partial",text.splitlines()[0]):
            with self.assertRaises(ValueError): parse_warm_records(bad,{"material-gold":"gold"})


class ManifestTests(unittest.TestCase):
    def case(self, name="gold", **kwargs):
        return {"id":"material-"+name,"material":name,"state":"compare_target","shape":"Trefoil",
                "camera":"Orbit","width":1920,"height":1080,"zoom":1,"phase":165,
                "effect":"Comet","frames":48, **kwargs}
    def test_inventory_and_duplicate(self):
        m={"schema":1,"cases":[self.case()]}
        self.assertEqual(validate_manifest(m,{"gold"},{"gold"},"a"*40),m["cases"])
        for bad in ({"schema":1,"cases":[self.case(),self.case()]},{"schema":1,"cases":[]},
                    {"schema":1,"cases":[self.case(frames=1)]}):
            with self.assertRaises(ValueError): validate_manifest(bad,{"gold"},{"gold"},"a"*40)
        with self.assertRaises(ValueError): validate_manifest(m,{"gold"},{"gold","new"},"a"*40)
    def test_new_requires_reference_and_budget(self):
        gold=self.case()
        new=self.case("new",state="compare_reference",reference="material-gold",
                      approved_target="a"*40,limits={"warm_cpu_seconds":2,"gpu_p50_ms":2,
                      "gpu_p95_ms":2,"wall_p50_ms":2,"wall_p95_ms":2,
                      "submitted_segments":1,"submitted_vertices":1})
        m={"schema":1,"cases":[gold,new]}
        self.assertEqual(len(validate_manifest(m,{"gold"},{"gold","new"},"a"*40)),2)
        self.assertEqual(len(validate_manifest(m,{"gold"},{"gold","new"},"c"*40,
                                             approved_target_equivalent=lambda prior: prior=="a"*40)),2)
        with self.assertRaises(ValueError):
            validate_manifest(m,{"gold"},{"gold","new"},"c"*40,
                              approved_target_equivalent=lambda prior: False)
        for changes in ({"approved_target":"b"*40},{"reference":"material-missing"},{"limits":{}},
                        {"state":"compare_target"}):
            with self.assertRaises(ValueError):
                validate_manifest({"schema":1,"cases":[gold,{**new,**changes}]},{"gold"},{"gold","new"},"a"*40)


if __name__=="__main__":
    unittest.main()
