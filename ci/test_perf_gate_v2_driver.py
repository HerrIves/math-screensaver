import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch, call

from perf_gate_v2_driver import parse_scene, compare_blocks, baseline_kind, PILOT_REF, PILOT_SHA, PARITY_REF, PARITY_SHA, BOOTSTRAP, discover_lavapipe_icd, verify_bootstrap_lineage, block_order, calibrate_blocks, compare_calibrated, install_harness, conclude, needs_second_series, apply_second_series, run_comparison, identical_programs, has_specialized_ribbon, require_specialized_ribbon_kept, SPECIALIZED_INTERFACE, SPECIALIZED_DRAWS, timed


def program(case="x", used=0, total=38, waits="[]"):
    return f"GATE_PROGRAM {case} specialized={used}/{total} waits={waits}"


def log(cases=("x",), frames=30, gpu=1.0, submitted=60, vertices=360, programs=None):
    values = json.dumps([gpu] * frames)
    rows = [f"GATE_RAW {case} cold=2 prepare={values} wall={values} gpu={values} "
            f"submitted={submitted} vertices={vertices} total=100"
            for case in cases]
    if programs is None:
        programs = [program(case) for case in cases]
    return '\n'.join(['GATE_ADAPTER Vulkan "llvmpipe (test)"', *programs, *rows])


def block(base, candidate, submitted=100, candidate_submitted=None):
    if candidate_submitted is None:
        candidate_submitted = submitted
    return [{"variant": variant, "result": {
        "adapter": "llvmpipe (test)", "metrics": {
            "x/gpu_p95_ms": value,
            "x/submitted_segments": submitted if variant == "base" else candidate_submitted,
        }}} for variant, value in zip(
            ("base", "candidate", "candidate", "base"),
            (base[0], candidate[0], candidate[1], base[1]))]


class ParseTests(unittest.TestCase):
    def test_exact_metrics_and_adapter(self):
        r = parse_scene(log(), ["x"], frames=30)
        self.assertEqual(r["metrics"]["x/gpu_p95_ms"], 1.0)
        self.assertEqual(r["metrics"]["x/submitted_vertices"], 360)

    def test_adapter_can_follow_libtest_prefix(self):
        text = 'test gpu::gate ... ' + log()
        self.assertIn('llvmpipe', parse_scene(text, ['x'], frames=30)['adapter'])

    def test_missing_and_duplicate_case(self):
        for text, cases in ((log(), ["x", "y"]), (log(("x", "x")), ["x"])):
            with self.assertRaises(ValueError):
                parse_scene(text, cases, frames=30)

    def test_missing_metric_and_bad_adapter(self):
        for bad in (log().replace("llvmpipe", "Iris Xe"), log().replace("gpu=[", "bad=["),
                    log(gpu=0), log(gpu=float("nan")), log(frames=29), log(vertices=0)):
            with self.assertRaises(ValueError):
                parse_scene(bad, ["x"], frames=30)

    def test_missing_timestamp_not_silently_passed(self):
        with self.assertRaises(ValueError):
            parse_scene('GATE_ADAPTER Vulkan "llvmpipe"\n', ["x"], frames=30)

    def test_every_frame_must_use_the_program_of_this_renderer(self):
        ready = program(used=38, waits="[12.5]")
        r = parse_scene(log(programs=[ready]), ["x"], frames=30, specialized=True)
        self.assertEqual(r["programs"], {"x": {"specialized": True, "compilation_waits_ms": [12.5]}})
        r = parse_scene(log(), ["x"], frames=30)
        self.assertEqual(r["programs"], {"x": {"specialized": False, "compilation_waits_ms": []}})
        for programs, specialized in (
                ([], True), ([], False), ([ready, ready], True),
                ([program()], True),  # only the shared program was measured
                ([program(used=37, waits="[12.5]")], True),
                ([program(used=38)], True),  # ready without a compilation
                ([program(used=30, total=30, waits="[12.5]")], True),
                ([program(used=38, waits="[0]")], True),
                ([ready], False), ([ready, program("y")], True),
                ([ready, program(waits="broken")], True),  # malformed, but not silently
                ([ready, "GATE_PROGRAM x"], True)):
            with self.subTest(programs=programs, specialized=specialized), \
                    self.assertRaises(ValueError):
                parse_scene(log(programs=programs), ["x"], frames=30, specialized=specialized)


class BaselineSelectionTests(unittest.TestCase):
    def test_exact_pilot_migration_only(self):
        self.assertEqual(baseline_kind(PILOT_REF, PILOT_SHA, True), "exact_pilot_migration")
        self.assertEqual(baseline_kind("other", PILOT_SHA, True), "actual_target")
        self.assertEqual(baseline_kind(PILOT_REF, "f" * 40, True), "actual_target")

    def test_exact_parity_integration_only(self):
        self.assertEqual(baseline_kind(PARITY_REF, PARITY_SHA, True), "exact_parity_integration")
        self.assertEqual(baseline_kind("other", PARITY_SHA, True), "actual_target")
        self.assertEqual(baseline_kind(PARITY_REF, "f" * 40, True), "actual_target")
        with self.assertRaises(ValueError):
            baseline_kind(PARITY_REF, PARITY_SHA, False)

    def test_exact_parity_bootstrap_proves_both_ancestors_and_baseline_lineage(self):
        with patch("perf_gate_v2_driver.command") as cmd:
            verify_bootstrap_lineage(".", PARITY_SHA, BOOTSTRAP, "candidate", "exact_parity_integration")
            self.assertEqual(cmd.call_args_list, [
                call(["git", "merge-base", "--is-ancestor", PARITY_SHA, "candidate"], "."),
                call(["git", "merge-base", "--is-ancestor", BOOTSTRAP, "candidate"], "."),
                call(["git", "merge-base", "--is-ancestor", PARITY_SHA, BOOTSTRAP], "."),
            ])

    def test_first_main_only_without_rust(self):
        self.assertEqual(baseline_kind("main", "a" * 40, False), "first_main")
        self.assertEqual(baseline_kind("main", "a" * 40, True), "actual_target")
        with self.assertRaises(ValueError):
            baseline_kind(PILOT_REF, PILOT_SHA, False)


class LavapipeDiscoveryTests(unittest.TestCase):
    def manifest(self, directory, name, library="libvulkan_lvp.so", arch="64"):
        path = directory / name
        path.write_text(json.dumps({"ICD": {"library_path": library,
                                           "library_arch": arch}}))
        return path

    def test_both_distro_names_single_native_install(self):
        for name in ("lvp_icd.json", "lvp_icd.x86_64.json"):
            with tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp)
                self.manifest(directory, "lvp_icd.i686.json", arch="32")
                self.manifest(directory, "radeon_icd.x86_64.json", library="libvulkan_radeon.so")
                path = self.manifest(directory, name)
                self.assertEqual(discover_lavapipe_icd(directory, "x86_64"), path.resolve())

    def test_missing_or_hardware_only_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            self.manifest(directory, "intel_icd.x86_64.json", library="libvulkan_intel.so")
            with self.assertRaises(ValueError):
                discover_lavapipe_icd(directory, "x86_64")

    def test_ambiguous_distinct_native_manifests_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            self.manifest(directory, "lvp_icd.json")
            self.manifest(directory, "lvp_icd.x86_64.json")
            with self.assertRaises(ValueError):
                discover_lavapipe_icd(directory, "x86_64")

    def test_symlink_alias_is_one_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            target = self.manifest(directory, "lvp_icd.json")
            (directory / "lvp_icd.x86_64.json").symlink_to(target)
            self.assertEqual(discover_lavapipe_icd(directory, "amd64"), target.resolve())

    def test_non_lvp_and_wrong_arch_fail(self):
        for lib, arch, machine in (("libvulkan_intel.so", "64", "x86_64"),
                                   ("libvulkan_lvp.so", "32", "x86_64"),
                                   ("libvulkan_lvp.so", "64", "arm64")):
            with tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp)
                self.manifest(directory, "lvp_icd.json", lib, arch)
                with self.assertRaises(ValueError):
                    discover_lavapipe_icd(directory, machine)


def balanced(blocks):
    return [b if i % 2 == 0 else [b[1], b[0], b[3], b[2]]
            for i, b in enumerate(blocks)]


class HarnessTests(unittest.TestCase):
    def test_ephemeral_dedicated_binary_not_libtest(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            src = tree / "native/rust-prototype/src"
            src.mkdir(parents=True)
            gpu = src / "gpu.rs"
            gpu.write_text("ranges: Vec<Range<u32>>")
            install_harness(tree, "__GEOMETRY__ __CHRISTMAS_CASE__")
            self.assertIn("resource_gate_entry", gpu.read_text())
            self.assertNotIn("#[cfg(test)]", gpu.read_text())
            entry = (src / "bin/math-saver-resource-gate.rs").read_text()
            for module in ("camera", "curve", "gpu"):
                self.assertIn(f'mod {module};', entry)
            self.assertNotIn("mod app", entry)

    def test_output_of_a_failed_program_is_in_the_job_log(self):
        failure = subprocess.CalledProcessError(101, ["scene"], output="x" * 3000 + "program never ready")
        out = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp, patch("perf_gate_v2_driver.command", side_effect=failure), \
                contextlib.redirect_stdout(out), self.assertRaises(subprocess.CalledProcessError):
            timed(["scene"], tmp, {}, Path(tmp) / "scene.log")
        self.assertTrue(out.getvalue().endswith("program never ready\n"))
        self.assertLess(len(out.getvalue()), 2100)

    SPECIALIZED = "\n".join(["ranges: Vec<Range<u32>>", *SPECIALIZED_INTERFACE,
                             *(draw for draw, count in SPECIALIZED_DRAWS.items() for _ in range(count))])
    SHARED = ("ranges: Vec<Range<u32>>\npass.set_pipeline(core);\npass.set_pipeline(&self.compact_core);\n"
              'pass.set_pipeline(self.context_pipeline.as_ref().expect("prepared context"));\n')

    def test_specialized_ribbon_is_known_completely_or_stops_the_gate(self):
        self.assertFalse(has_specialized_ribbon(self.SHARED + "// a specialized comment"))
        self.assertTrue(has_specialized_ribbon(self.SPECIALIZED))
        for part in (*SPECIALIZED_INTERFACE, *SPECIALIZED_DRAWS):
            with self.subTest(missing=part), self.assertRaises(ValueError):
                has_specialized_ribbon(self.SPECIALIZED.replace(part, "", 1))
        draw = "pass.set_pipeline(specialized.unwrap_or(compact_core));"
        for changed in (
                # One ribbon draw forgets the specialized program.
                self.SPECIALIZED.replace(draw, "pass.set_pipeline(compact_core);", 1),
                self.SPECIALIZED + "\n" + draw,
                # All known names are gone, the program is still chosen when drawing.
                self.SHARED + "pass.set_pipeline(material.unwrap_or(core));",
                self.SHARED + "pass.set_pipeline(material.map_or(core, |m| &m.program));",
                self.SHARED + "pass.set_pipeline(if ready { &self.material } else { core });"):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                has_specialized_ribbon(changed)

    def test_specialized_ribbon_of_the_target_must_stay_recognizable(self):
        require_specialized_ribbon_kept(self.SHARED, self.SHARED)
        require_specialized_ribbon_kept(self.SHARED, self.SPECIALIZED)
        require_specialized_ribbon_kept(self.SPECIALIZED, self.SPECIALIZED)
        with self.assertRaisesRegex(ValueError, "reviewed migration required"):
            require_specialized_ribbon_kept(self.SPECIALIZED, self.SHARED)

    def test_harness_waits_and_counts_draws_only_where_the_program_exists(self):
        fixed = Path(__file__).with_name("perf_gate_v2_harness.rs").read_text()
        for source, specialized in ((self.SHARED, False), (self.SPECIALIZED, True)):
            with self.subTest(specialized=specialized), tempfile.TemporaryDirectory() as tmp:
                src = Path(tmp) / "native/rust-prototype/src"
                src.mkdir(parents=True)
                (src / "gpu.rs").write_text(source + "\nqueue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));")
                if specialized:
                    (src / "ribbon_program.rs").write_text("impl<T> RibbonCache<T> { }")
                self.assertEqual(install_harness(Path(tmp), fixed), specialized)
                self.assertIn("assert_eq!(v.tint, palette.rgb());", (src / "gpu.rs").read_text())
                if specialized:
                    self.assertIn("gate_ready_len", (src / "ribbon_program.rs").read_text())
                harness = (src / "perf_gate_harness.rs").read_text()
                self.assertEqual("scene.poll_specialized_ribbon(device);" in harness, specialized)
                self.assertNotIn("__", harness)
                renderer = (src / "gpu.rs").read_text()
                self.assertEqual(renderer.count("perf_gate_harness::drawn(specialized, compact_core)"),
                                 2 * specialized)
                self.assertEqual(renderer.count("perf_gate_harness::drawn(specialized, core)"), specialized)
                self.assertNotIn("specialized.unwrap_or", renderer)


class CompareTests(unittest.TestCase):
    def test_counterbalanced_orders_and_rejection(self):
        self.assertEqual(block_order(0), ("base", "candidate", "candidate", "base"))
        self.assertEqual(block_order(1), ("candidate", "base", "base", "candidate"))
        with self.assertRaises(ValueError):
            compare_blocks([block([10, 10], [10, 10])] * 2)

    def test_aa_fluctuations_establish_symmetric_scenario_resolution(self):
        aa = balanced([block([100, 100], [108, 108]),
                       block([108, 108], [100, 100]),
                       block([100, 100], [105, 105])])
        calibration = calibrate_blocks(aa)
        self.assertAlmostEqual(calibration["x/gpu_p95_ms"]["resolution_percent"], 8)
        ab = balanced([block([100, 100], [105, 105])] * 5)
        r = compare_calibrated(ab, calibration)["x/gpu_p95_ms"]
        self.assertEqual(r["verdict"], "not_detectable_with_current_runner")
        self.assertEqual(r["beyond_resolution_blocks"], 0)

    def test_calibrated_large_regression_not_hidden_by_one_outlier(self):
        aa = balanced([block([10, 10], [10.5, 10.5])] * 3)
        bad = block([10, 10], [100, 100])
        noise = block([1000, 1000], [100, 100])
        r = compare_calibrated(balanced([bad,bad,bad,bad,noise]),
                               calibrate_blocks(aa))["x/gpu_p95_ms"]
        self.assertEqual(r["verdict"], "confirmed_regression")
        self.assertEqual(r["beyond_resolution_blocks"], 4)

    def test_above_resolution_weak_signal_is_inconclusive(self):
        cal = calibrate_blocks(balanced([block([10,10],[10.1,10.1])] * 3))
        rows = [block([10,10],[11,11])] * 3 + [block([10,10],[10,10])] * 2
        self.assertEqual(compare_calibrated(balanced(rows),cal)["x/gpu_p95_ms"]["verdict"],
                         "inconclusive_regression")

    def test_large_noise_is_marked_and_never_an_allowed_growth(self):
        aa = balanced([block([100,100],[120,120])] * 3)
        cal = calibrate_blocks(aa)
        r = compare_calibrated(balanced([block([100,100],[90,90])] * 5),cal)
        self.assertEqual(r["x/gpu_p95_ms"]["verdict"], "measurement_unreliable")
        # Growth far beyond even this noise is still confirmed, not excused by it.
        r = compare_calibrated(balanced([block([100,100],[200,200])] * 5),cal)
        self.assertEqual(r["x/gpu_p95_ms"]["verdict"], "confirmed_regression")

    def test_noisy_rise_is_measured_through_five_blocks_before_a_verdict(self):
        cal = calibrate_blocks(balanced([block([100,100],[120,120])] * 3))
        for count, verdict in ((2, "repeat_required"), (5, "confirmed_regression")):
            r = compare_calibrated(balanced([block([100,100],[200,200])] * count),cal)
            self.assertEqual(r["x/gpu_p95_ms"]["verdict"], verdict)

    def test_only_confirmed_growth_fails_and_the_rest_stays_visible(self):
        def result(*args):
            page, code = io.StringIO(), None
            with contextlib.redirect_stdout(page):
                try:
                    conclude(*args)
                except SystemExit as stop:
                    code = str(stop)
            return page.getvalue(), code
        self.assertEqual(result([], []), ("", None))
        shown, code = result([], ["base:x/gpu_p95_ms"])
        self.assertIsNone(code)
        self.assertTrue(shown.startswith("::warning "))
        self.assertIn("base:x/gpu_p95_ms", shown)
        shown, code = result(["base:x/rss_kib"], ["base:x/gpu_p95_ms"])
        self.assertEqual(code, "Confirmed resource increase: base:x/rss_kib")
        self.assertIn("base:x/gpu_p95_ms", shown)

    def test_growth_counts_only_when_an_independent_second_series_repeats_it(self):
        cal = calibrate_blocks(balanced([block([100,100],[100.1,100.1])] * 3))
        up = compare_calibrated(balanced([block([100,100],[101,101])] * 5), cal)
        flat = compare_calibrated(balanced([block([100,100],[100,100])] * 5), cal)
        self.assertEqual(needs_second_series(up), ["x/gpu_p95_ms"])
        self.assertEqual(needs_second_series(flat), [])
        for again, verdict in ((up, "confirmed_regression"), (flat, "not_reproduced")):
            result = apply_second_series(up, again)
            self.assertEqual(result["x/gpu_p95_ms"]["verdict"], verdict)
            # Both series stay in the receipt, whatever the verdict is.
            self.assertEqual(result["x/gpu_p95_ms"]["first_series"]["verdict"], "confirmed_regression")
            self.assertEqual(result["x/gpu_p95_ms"]["second_series"], again["x/gpu_p95_ms"])
        # Growth seen only by the second series is visible, but never fails the run.
        self.assertEqual(apply_second_series(flat, up)["x/gpu_p95_ms"]["verdict"], "not_reproduced")
        self.assertEqual(apply_second_series(flat, flat), flat)

    def test_geometry_growth_needs_no_second_series(self):
        cal = calibrate_blocks(balanced([block([10,10],[10,10])] * 3))
        more = compare_calibrated(balanced([block([10,10],[10,10],100,101)] * 2), cal)
        self.assertEqual(needs_second_series(more), [])
        self.assertEqual(more["x/submitted_segments"]["verdict"], "confirmed_regression")

    def second_series_run(self, first, second, same_program=None):
        cal = calibrate_blocks(balanced([same_program or block([100,100],[100.1,100.1])] * 3))
        series = {"base": balanced([first] * 5), "base_second_series": balanced([second] * 5)}
        def collect(builds, cases, root, env, output, name, first_images, receipt, blocks):
            blocks.append(series[name][len(blocks)])
            receipt["comparisons"][name]["runs"] = list(blocks)
        with tempfile.TemporaryDirectory() as tmp, patch("perf_gate_v2_driver.collect_block", collect), \
                contextlib.redirect_stdout(io.StringIO()):
            receipt = {"comparisons": {"base": {}}}
            return run_comparison({}, ["x"], None, {}, Path(tmp), "base", True, receipt, cal), receipt

    def test_run_measures_again_and_fails_only_on_repeated_growth(self):
        up, flat = block([100,100],[101,101]), block([100,100],[100,100])
        failed, receipt = self.second_series_run(up, up)
        self.assertEqual(failed, {"confirmed": ["x/gpu_p95_ms"], "inconclusive": []})
        self.assertEqual(len(receipt["comparisons"]["base_second_series"]["runs"]), 5)
        failed, receipt = self.second_series_run(up, flat)
        self.assertEqual(failed, {"confirmed": [], "inconclusive": ["x/gpu_p95_ms"]})
        failed, receipt = self.second_series_run(flat, up)
        self.assertEqual(failed, {"confirmed": [], "inconclusive": []})
        self.assertNotIn("base_second_series", receipt["comparisons"])

    def test_geometry_that_changes_between_the_series_fails(self):
        def timing(candidate, submitted):
            return block([100,100], candidate, 100, submitted)
        up, flat = [101,101], [100,100]
        # Growth only in the second series, growth only in the first one, less work
        # in the second one: the count of one program must never change.
        for first, second in ((100, 101), (101, 100), (100, 99)):
            with self.subTest(first=first, second=second), \
                    self.assertRaisesRegex(ValueError, "x/submitted_segments.*between the two series"):
                self.second_series_run(timing(up, first), timing(flat, second))
        failed, _ = self.second_series_run(timing(up, 101), timing(flat, 101))
        self.assertEqual(failed, {"confirmed": ["x/submitted_segments"], "inconclusive": ["x/gpu_p95_ms"]})
        failed, _ = self.second_series_run(timing(up, 99), timing(flat, 99))
        self.assertEqual(failed, {"confirmed": [], "inconclusive": ["x/gpu_p95_ms"]})

    def test_growth_only_in_the_second_series_is_a_warning(self):
        def two(first_metric, second_metric):
            b = block([100,100], [first_metric]*2)
            for run in b:
                run["result"]["metrics"]["x/wall_p95_ms"] = (
                    100 if run["variant"] == "base" else second_metric)
            return b
        failed, receipt = self.second_series_run(two(101, 100), two(100, 101), two(100.1, 100.1))
        self.assertEqual(failed, {"confirmed": [], "inconclusive": ["x/gpu_p95_ms", "x/wall_p95_ms"]})
        late = receipt["comparisons"]["base"]["summary"]["x/wall_p95_ms"]
        self.assertEqual(late["second_series"]["verdict"], "confirmed_regression")

    def test_only_byte_identical_programs_need_no_measurement(self):
        a = {"scene_sha256": "s", "app_sha256": "a"}
        self.assertTrue(identical_programs(a, dict(a)))
        self.assertFalse(identical_programs(a, {**a, "app_sha256": "b"}))
        self.assertFalse(identical_programs(a, {**a, "scene_sha256": "b"}))
        with self.assertRaises(KeyError):
            identical_programs(a, {"scene_sha256": "s"})

    def test_rss_accuracy_limit_and_prepare_diagnostic_only(self):
        def rename(blocks, key):
            for b in blocks:
                for run in b:
                    metrics = run["result"]["metrics"]
                    metrics[key] = metrics.pop("x/gpu_p95_ms")
            return blocks
        for key, verdict in (("x/rss_kib", "measurement_unreliable"),
                             ("x/prepare_p50_ms", "diagnostic_only")):
            aa = rename(balanced([block([100,100],[103,103]) for _ in range(3)]), key)
            ab = rename(balanced([block([100,100],[102,102]) for _ in range(5)]), key)
            r = compare_calibrated(ab, calibrate_blocks(aa))
            self.assertEqual(r[key]["verdict"], verdict)

    def test_missing_or_changed_calibration_fails_closed(self):
        aa = balanced([block([10,10],[10,10])] * 3)
        cal = calibrate_blocks(aa)
        with self.assertRaises(ValueError):
            calibrate_blocks(aa[:2])
        with self.assertRaises(ValueError):
            compare_calibrated(aa, {})
        cal["x/gpu_p95_ms"]["adapter"] = "different"
        with self.assertRaises(ValueError):
            compare_calibrated(aa, cal)

    def test_aa_geometry_mismatch_fails_and_ab_geometry_has_no_noise(self):
        with self.assertRaises(ValueError):
            calibrate_blocks(balanced([block([10,10],[10,10],100,101)]*3))
        cal = calibrate_blocks(balanced([block([10,10],[11,11])]*3))
        changed = balanced([block([10,10],[10,10],100,101)]*2)
        self.assertEqual(compare_calibrated(changed,cal)["x/submitted_segments"]["verdict"],
                         "confirmed_regression")

    def test_improvement(self):
        result = compare_blocks(balanced([block([10, 11], [8, 9])] * 2))
        self.assertEqual(result["x/gpu_p95_ms"]["verdict"], "not_increased")

    def test_small_repeatable_increase_not_a_fixed_tolerance(self):
        runs = [block([10, 10.01], [10.02, 10.03])] * 5
        self.assertEqual(compare_blocks(balanced(runs[:2]))["x/gpu_p95_ms"]["verdict"], "repeat_required")
        self.assertEqual(compare_blocks(balanced(runs))["x/gpu_p95_ms"]["verdict"], "confirmed_regression")

    def test_noisy_spike_goes_to_repeat_not_failure(self):
        a = block([10, 10], [11, 12])
        b = block([10, 10], [9, 10])
        self.assertEqual(compare_blocks(balanced([a, b]))["x/gpu_p95_ms"]["verdict"], "repeat_required")
        self.assertEqual(compare_blocks(balanced([a, b, b, b, b]))["x/gpu_p95_ms"]["verdict"],
                         "not_confirmed_noise")

    def test_four_disjoint_regressions_and_one_baseline_outlier_fail(self):
        bad = block([10, 10], [100, 100])
        noise = block([1000, 1000], [100, 100])
        result = compare_blocks(balanced([bad, bad, bad, bad, noise]))
        self.assertEqual(result["x/gpu_p95_ms"]["verdict"], "confirmed_regression")

    def test_positive_pooled_median_and_upward_majority_is_inconclusive(self):
        up = block([100, 200], [190, 190])
        same = block([100, 100], [100, 100])
        r = compare_blocks(balanced([up, up, up, same, same]))["x/gpu_p95_ms"]
        self.assertEqual(r["disjoint_higher_blocks"], 0)
        self.assertGreater(r["median_delta"], r["robust_variation"])
        self.assertEqual(r["verdict"], "inconclusive_regression")

    def test_overlapping_rss_upward_majority_within_observed_variation_is_noise(self):
        up = block([124000, 124008], [124004, 124008])
        same = block([124000, 124008], [124000, 124008])
        r = compare_blocks(balanced([up, up, up, same, same]))["x/gpu_p95_ms"]
        self.assertGreater(r["median_delta"], 0)
        self.assertEqual(r["upward_blocks"], 3)
        self.assertLessEqual(r["median_delta"], r["robust_variation"])
        self.assertEqual(r["verdict"], "not_confirmed_noise")

    def test_three_disjoint_blocks_are_inconclusive_even_with_large_variability(self):
        rows = [block([100,101],[102,103]), block([200,201],[202,203]),
                block([300,301],[302,303]), block([10,1000],[10,1000]),
                block([20,2000],[20,2000])]
        r = compare_blocks(balanced(rows))["x/gpu_p95_ms"]
        self.assertEqual(r["disjoint_higher_blocks"], 3)
        self.assertLessEqual(r["median_delta"], r["robust_variation"])
        self.assertEqual(r["verdict"], "inconclusive_regression")

    def test_two_disjoint_small_changes_are_noise_when_wider_distribution_overlaps(self):
        rows = [block([100,102],[103,104]), block([100,102],[103,104]),
                block([95,105],[98,106]), block([90,110],[90,110]),
                block([90,110],[90,110])]
        r = compare_blocks(balanced(rows))["x/gpu_p95_ms"]
        self.assertEqual(r["disjoint_higher_blocks"], 2)
        self.assertGreater(r["median_delta"], 0)
        self.assertLessEqual(r["median_delta"], r["robust_variation"])
        self.assertEqual(r["verdict"], "not_confirmed_noise")

    def test_exact_geometry_increase_fails_immediately(self):
        verdict = compare_blocks(balanced([block([10, 10], [9, 9], 100, 101)]))["x/submitted_segments"]
        self.assertEqual(verdict["verdict"], "confirmed_regression")

    def test_missing_metric_and_changed_adapter(self):
        for field in ("adapter", "metric"):
            b = block([10, 10], [9, 9])
            if field == "adapter":
                b[-1]["result"]["adapter"] = "different"
            else:
                del b[-1]["result"]["metrics"]["x/gpu_p95_ms"]
            with self.assertRaises(ValueError):
                compare_blocks(balanced([b]))

    def test_geometry_counts_are_not_noisy_timing(self):
        with self.assertRaises(ValueError):
            compare_blocks(balanced([block([10,10],[9,9],100,100), block([10,10],[9,9],100,99)]))


if __name__ == "__main__":
    unittest.main()
