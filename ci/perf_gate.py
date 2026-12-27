#!/usr/bin/env python3
"""Compare exact Git trees on one Linux software-Vulkan runner, never a remote service."""
import argparse
import hashlib
import json
import math
import os
import platform
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import time

# Explicit owner-approved first Rust release baseline, never a floating branch.
BOOTSTRAP = "07ab82ee8f86e2d89fc010ad631cec3177177b55"
# Exact pre-module pilot, reviewed separately. It has Cargo but cannot run the
# parity harness (no camera.rs/gpu.rs). This is not a general fallback.
PILOT_REF = "experiment/rust-wgpu"
PILOT_SHA = "0e6ac2956a453f2942a3994f3ec855ec6060e824"
# One-time integration of the already owner-approved R37–R44 renderer from
# the exact older parity branch. See the hosted integration receipt.
PARITY_REF = "feat/rust-full-parity"
PARITY_SHA = "0e190c334021a21de5a153cfb98664beb99da805"
RUST = "native/rust-prototype"
TOOLCHAIN = "1.101.0"
COMMON = [
    "trefoil-orbit-fhd", "tree-orbit-wide", "tree-center16",
    "tree-chase3-wide", "tree-chase16", "map-chase16",
]
EXTREME = ["tree-center32-wide", "tree-chase64", "tree-chase64-wide"]
CHRISTMAS = ["tree-christmas64"]
FRAMES = 48
RAW = re.compile(
    r"^GATE_RAW (\S+) cold=(\S+) prepare=(\[[^\]]*\]) wall=(\[[^\]]*\]) "
    r"gpu=(\[[^\]]*\]) submitted=(\d+) vertices=(\d+) total=(\d+)$",
    re.MULTILINE,
)
ADAPTER = re.compile(r'(?:^| )GATE_ADAPTER Vulkan "([^"]+)"$', re.MULTILINE)
EXACT_SUFFIX = ("/submitted_segments", "/submitted_vertices")
# Fixed full-program first-image workload; timings include init, warmup, readback and file write.
FIRST = {
    "fhd-orbit": ["--curve", "Trefoil", "--capture-phase", "165", "--capture-zoom", "1",
                  "--capture-size", "1920x1080"],
    "fhd-center16": ["--curve", "Christmas tree", "--garland", "--follow",
                     "--capture-phase", "348", "--capture-zoom", "16",
                     "--capture-size", "1920x1080"],
    "fhd-chase16": ["--curve", "Christmas tree", "--garland", "--chase",
                    "--capture-phase", "320", "--capture-zoom", "16",
                    "--capture-size", "1920x1080"],
}


def command(args, cwd, **kwargs):
    return subprocess.run(args, cwd=cwd, check=True, text=True, **kwargs)


def git(repo, *args):
    return command(["git", *args], repo, capture_output=True).stdout.strip()


def exists(repo, ref, file):
    return subprocess.run(["git", "cat-file", "-e", f"{ref}:{file}"], cwd=repo,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def rust_affected(repo, base, head):
    paths = git(repo, "diff", "--name-only", base, head).splitlines()
    def relevant(p):
        return (
            p.startswith(("collections/", "ci/perf", ".github/workflows/"))
            or p in ("rust-toolchain.toml", "rust-toolchain", "Cargo.toml", "Cargo.lock")
            or p.startswith(RUST + "/") and not (
                p.endswith((".md", ".png", ".gif")) or "/PERFORMANCE-" in p
            )
        )
    return any(map(relevant, paths))


def baseline_kind(base_ref, base_sha, rust_present):
    if not rust_present:
        if base_ref != "main":
            raise ValueError("missing Rust baseline outside explicit first-main bootstrap")
        return "first_main"
    if base_ref == PILOT_REF and base_sha == PILOT_SHA:
        return "exact_pilot_migration"
    if base_ref == PARITY_REF and base_sha == PARITY_SHA:
        return "exact_parity_integration"
    return "actual_target"


def verify_bootstrap_lineage(repo, original_base, pinned, head, migration):
    # Both the actual target and approved rendering snapshot must be ancestors
    # of the candidate. For the parity migration, also prove R44 descends
    # from that exact target (not an unrelated baseline substitution).
    command(["git", "merge-base", "--is-ancestor", original_base, head], repo)
    command(["git", "merge-base", "--is-ancestor", pinned, head], repo)
    if migration == "exact_parity_integration":
        command(["git", "merge-base", "--is-ancestor", original_base, pinned], repo)


def discover_lavapipe_icd(directory=Path("/usr/share/vulkan/icd.d"), machine=None):
    """Recognize Mesa's native x64 Lavapipe manifests without any hardware fallback."""
    machine = (machine or platform.machine()).lower()
    if machine not in ("x86_64", "amd64"):
        raise ValueError(f"unsupported gate architecture: {machine}")
    directory = Path(directory)
    # Ubuntu/Debian package naming changed from architecture-qualified to
    # generic. Ignore explicitly non-native names; refuse ambiguous installs.
    names = ("lvp_icd.x86_64.json", "lvp_icd.json")
    candidates = []
    for name in names:
        path = directory / name
        if not path.is_file():
            continue
        manifest = json.loads(path.read_text())
        driver = manifest.get("ICD")
        if not isinstance(driver, dict):
            raise ValueError(f"invalid lavapipe ICD manifest: {path}")
        library = driver.get("library_path")
        if not isinstance(library, str) or not re.fullmatch(
                r"libvulkan_lvp\.so(?:\.\d+)*", Path(library).name):
            raise ValueError(f"ICD manifest does not declare lavapipe: {path}")
        # A generic manifest can explicitly declare the wrong library
        # architecture. Reject that, and obvious foreign multiarch paths.
        if str(driver.get("library_arch", "64")) != "64" or any(
                arch in library for arch in ("i386-linux-gnu", "i686-linux-gnu",
                                             "aarch64-linux-gnu", "arm-linux-gnueabihf")):
            raise ValueError(f"ICD manifest does not declare native x64 lavapipe: {path}")
        if Path(library).is_absolute() and not Path(library).is_file():
            raise ValueError(f"lavapipe library not installed: {library}")
        # Same symlink/manifest is one install. Do not select arbitrarily
        # between multiple distinct native manifests.
        if path.resolve() not in candidates:
            candidates.append(path.resolve())
    if len(candidates) != 1:
        raise ValueError(f"expected exactly one native x64 lavapipe ICD in {directory}; "
                         f"found {candidates}")
    return candidates[0]


def capabilities(repo, ref):
    camera = git(repo, "show", f"{ref}:{RUST}/src/camera.rs")
    gpu = git(repo, "show", f"{ref}:{RUST}/src/gpu.rs")
    match = re.search(r"pub const MAX_ZOOM: f32 = (\d+(?:\.\d*)?)\s*;", camera)
    if not match:
        raise ValueError(f"{ref}: cannot establish supported zoom")
    maximum = float(match.group(1))
    if maximum < 16:
        raise ValueError(f"{ref}: incompatible old renderer; requires explicit reviewed migration")
    return COMMON + (EXTREME if maximum >= 64 else []) + (
        CHRISTMAS if maximum >= 64 and re.search(r"\bChristmasStar\b", gpu) else []
    )


def install_harness(tree, fixed):
    src = tree / RUST / "src"
    gpu = src / "gpu.rs"
    original = gpu.read_text()
    if "perf_gate_harness" in original:
        raise ValueError("unexpected checked-in gate module; use fixed transplanted harness")
    # These are explicit renderer layouts, not an automatic estimate based on timing.
    if "packed_enabled: bool" in original and "indexed_enabled: bool" in original:
        geometry = '''
    if scene.packed_enabled {
        let n = u64::from(scene.packed_count)+1;
        (n,n*6)
    } else {
        let n=scene.ranges.iter().map(|r|u64::from(r.end-r.start)).sum::<u64>();
        (n,n*if scene.indexed_enabled {4} else {6})
    }'''
    elif "ranges: Vec<Range<u32>>" in original:
        geometry = '''
    let n=scene.ranges.iter().map(|r|u64::from(r.end-r.start)).sum::<u64>();
    (n,n*6)'''
    elif "mesh: u32" in original and "struct PathCache" in original:
        geometry = '''
    let n=u64::from(scene.cache.segments)+1;
    (n,u64::from(scene.mesh))'''
    else:
        raise ValueError("unknown geometry layout: update reviewed measurement adapter")
    christmas = '''"tree-christmas64" => ("Christmas tree", Follow::Chase, 64., 3440,1440,
                     Palette::Garland, PointEffect::ChristmasStar, 320.),''' if re.search(
                         r"\bChristmasStar\b", original) else ""
    (src / "perf_gate_harness.rs").write_text(fixed.replace("__GEOMETRY__", geometry)
                                             .replace("__CHRISTMAS_CASE__", christmas))
    gpu.write_text(original + '\n#[cfg(test)]\n#[path = "perf_gate_harness.rs"]\nmod perf_gate_harness;\n')


def finite_positive(value, label):
    x = float(value)
    if x <= 0 or not math.isfinite(x):
        raise ValueError(f"missing/invalid metric {label}={value!r}")
    return x


def percentile(values, q):
    ordered = sorted(values)
    return ordered[math.ceil((len(ordered) - 1) * q)]


def parse_scene(text, cases, frames=FRAMES):
    adapters = ADAPTER.findall(text)
    if len(adapters) != 1 or "llvmpipe" not in adapters[0].lower():
        raise ValueError("expected exactly one llvmpipe Vulkan adapter")
    raw, metrics = {}, {}
    for case, cold, prepare, wall, gpu, submitted, vertices, total in RAW.findall(text):
        if case in raw or case not in cases:
            raise ValueError(f"unexpected/duplicate scene {case}")
        data = {"cold": finite_positive(cold, case)}
        metrics[f"{case}/cold_prepare_ms"] = data["cold"]
        for name, encoded in (("prepare", prepare), ("wall", wall), ("gpu", gpu)):
            values = json.loads(encoded)
            if not isinstance(values, list) or len(values) != frames:
                raise ValueError(f"{case}: missing {name} frame samples")
            data[name] = values = [finite_positive(v, f"{case}/{name}") for v in values]
            metrics[f"{case}/{name}_p50_ms"] = percentile(values, 0.50)
            metrics[f"{case}/{name}_p95_ms"] = percentile(values, 0.95)
        for name, value in (("submitted_segments", submitted), ("submitted_vertices", vertices),
                            ("total_segments", total)):
            data[name] = int(finite_positive(value, f"{case}/{name}"))
        if data["submitted_segments"] > data["total_segments"]:
            raise ValueError(f"{case}: impossible geometry counters")
        # Absolute work counts are deterministic; total geometry is diagnostic.
        for name in ("submitted_segments", "submitted_vertices"):
            metrics[f"{case}/{name}"] = data[name]
        raw[case] = data
    if set(raw) != set(cases):
        raise ValueError(f"missing scene results: {set(cases) - set(raw)}")
    return {"adapter": adapters[0], "cases": raw, "metrics": metrics}


def timed(args, cwd, env, log, timeout=300):
    start = time.monotonic()
    with tempfile.TemporaryDirectory() as tmp:
        timer = Path(tmp) / "time.txt"
        try:
            result = command(["/usr/bin/time", "-o", str(timer),
                              "-f", "%U %S %M %e", *args], cwd,
                             env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                             timeout=timeout)
            log.write_text(result.stdout)
        except subprocess.CalledProcessError as e:
            log.write_text(e.stdout or "")
            raise
        fields = timer.read_text().split()
        if len(fields) != 4:
            raise ValueError(f"missing process timing {fields}")
        user, system, rss, seconds = map(float, fields)
        stats = {"cpu_seconds": finite_positive(user + system, "CPU"),
                 "rss_kib": finite_positive(rss, "RSS"),
                 "wall_seconds": finite_positive(time.monotonic() - start, "wall"),
                 "time_reported_seconds": finite_positive(seconds, "time")}
        return result.stdout, stats


def build(repo, ref, root, fixed, env):
    tree = root / ref[:12]
    git(repo, "worktree", "add", "--detach", str(tree), ref)
    install_harness(tree, fixed)
    work = tree / RUST
    # Keep one shared dependency cache/target, but copy each exact executable
    # before building another source tree. No compilation time enters metrics.
    def executable(args, target_kind):
        result = command(["cargo", "+" + TOOLCHAIN, *args, "--locked", "--release",
                          "--message-format=json"], work, env=env,
                         stdout=subprocess.PIPE)
        found = []
        for line in result.stdout.splitlines():
            item = json.loads(line)
            if item.get("reason") == "compiler-artifact" and item.get("executable"):
                t = item["target"]
                if t["name"] == "math-saver-native" and (
                        target_kind == "test" and item["profile"].get("test")
                        or target_kind == "app" and not item["profile"].get("test")):
                    found.append(Path(item["executable"]))
        if len(found) != 1:
            raise ValueError(f"expected exactly one {target_kind} binary, got {found}")
        dest = root / f"{ref[:12]}-{target_kind}"
        shutil.copy2(found[0], dest)
        return dest
    test = executable(["test", "--no-run"], "test")
    app = executable(["build"], "app")
    return {"tree": tree, "test": test, "app": app, "ref": ref}


def measure(builds, variant, cases, root, env, output, label, with_first=True):
    b = builds[variant]
    scene_env = {**env, "PERF_GATE_CASES": ",".join(cases),
                 "PERF_GATE_FRAMES": str(FRAMES)}
    text, stats = timed([str(b["test"]), "--exact",
                         "gpu::perf_gate_harness::performance_gate_render",
                         "--ignored", "--nocapture", "--test-threads=1"],
                        b["tree"] / RUST, scene_env, output / f"{label}-scene.log")
    # Raw per-frame timings survive an Actions artifact quota/upload failure.
    for line in text.splitlines():
        if 'GATE_RAW ' in line or 'GATE_ADAPTER ' in line:
            print(line, flush=True)
    record = parse_scene(text, cases)
    record["metrics"].update({f"scene_process/{k}": stats[k]
                              for k in ("cpu_seconds", "rss_kib", "wall_seconds")})
    record["scene_process"] = stats
    record["first_images"] = {}
    if with_first:
        for name, args in FIRST.items():
            with tempfile.TemporaryDirectory(dir=root) as folder:
                path = Path(folder)
                img = path / "first.ppm"
                image_text, first = timed(
                    [str(b["app"]), "--profile", str(path / "profile"), "--capture", str(img),
                     "--capture-frames", "1", *args],
                    b["tree"] / RUST, env, output / f"{label}-{name}.log",
                )
                if "llvmpipe" not in image_text.lower() or "Vulkan" not in image_text:
                    raise ValueError(f"{name}: first-image adapter not software Vulkan")
                if not img.exists() or img.stat().st_size < 1920*1080*3:
                    raise ValueError(f"{name}: missing full-resolution first image")
                first["sha256"] = hashlib.sha256(img.read_bytes()).hexdigest()
                print(label, name, json.dumps(first), flush=True)
                record["first_images"][name] = first
                record["metrics"].update({f"first/{name}/{k}": first[k]
                                          for k in ("cpu_seconds", "rss_kib", "wall_seconds")})
    return record


def compare_blocks(blocks):
    """Fixed ABBA blocks; zero threshold, not a percent allowance.
    Confirmation: a robust majority (at least 4/5 paired block medians)
    is higher, at least 3/5 raw A/B ranges are disjoint in that direction,
    and the pooled median is higher. One outlier cannot hide a regression.
    A weaker upward majority and positive pooled median is inconclusive only
    when at least 3/5 ranges are disjoint-higher or the median delta exceeds
    the greater observed median absolute deviation (MAD). Otherwise report
    unconfirmed noise, not proof of exactly zero change. No fixed tolerance.
    Geometry is an exact deterministic guard.
    """
    if not blocks:
        raise ValueError("no measurements")
    summaries = {}
    expected = None
    adapter = blocks[0][0]["result"]["adapter"]
    for block in blocks:
        if [r["variant"] for r in block] != ["base", "candidate", "candidate", "base"]:
            raise ValueError("expected ABBA order")
        for run in block:
            result = run["result"]
            if result["adapter"] != adapter:
                raise ValueError("adapter changed across pair")
            keys = set(result["metrics"])
            if expected is None:
                expected = keys
            if not keys or keys != expected:
                raise ValueError("metric sets differ")
    for metric in sorted(expected):
        timings = []
        all_base, all_cand = [], []
        for block in blocks:
            b = [finite_positive(r["result"]["metrics"][metric], metric)
                 for r in block if r["variant"] == "base"]
            c = [finite_positive(r["result"]["metrics"][metric], metric)
                 for r in block if r["variant"] == "candidate"]
            all_base.extend(b); all_cand.extend(c)
            timings.append({"base": b, "candidate": c,
                            "higher": statistics.median(c) > statistics.median(b),
                            "disjoint_higher": min(c) > max(b)})
        b, c = statistics.median(all_base), statistics.median(all_cand)
        delta = c - b
        base_mad = statistics.median(abs(x - b) for x in all_base)
        candidate_mad = statistics.median(abs(x - c) for x in all_cand)
        variation = max(base_mad, candidate_mad)
        upward = sum(t["higher"] for t in timings)
        disjoint = sum(t["disjoint_higher"] for t in timings)
        deterministic = metric.endswith(EXACT_SUFFIX)
        if deterministic:
            if len(set(all_base)) != 1 or len(set(all_cand)) != 1:
                raise ValueError(f"{metric}: fixed geometry is not deterministic")
            verdict = "confirmed_regression" if c > b else "not_increased"
        elif len(blocks) >= 5 and delta > 0 and upward >= 4 and disjoint >= 3:
            verdict = "confirmed_regression"
        elif (len(blocks) >= 5 and delta > 0 and upward >= 3
              and (disjoint >= 3 or delta > variation)):
            verdict = "inconclusive_regression"
        elif upward or delta > 0:
            verdict = "repeat_required" if len(blocks) < 5 else "not_confirmed_noise"
        else:
            verdict = "not_increased"
        summaries[metric] = {"baseline": b, "candidate": c, "delta_percent": 100*(c/b-1),
                             "median_delta": delta, "baseline_mad": base_mad,
                             "candidate_mad": candidate_mad, "robust_variation": variation,
                             "upward_blocks": upward, "disjoint_higher_blocks": disjoint,
                             "verdict": verdict, "blocks": timings}
    return summaries


def run_comparison(builds, cases, root, env, output, name, first, receipt):
    blocks = []
    for i in range(5):
        block = []
        for j, variant in enumerate(("base", "candidate", "candidate", "base")):
            label = f"{name}-{i+1}-{j+1}-{variant}"
            print(f"Running {label}", flush=True)
            result = measure(builds, variant, cases, root, env, output, label, first)
            block.append({"variant": variant, "label": label, "result": result})
            receipt["comparisons"][name]["runs"] = blocks + [block]
            (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
        blocks.append(block)
        summary = compare_blocks(blocks)
        receipt["comparisons"][name]["summary"] = summary
        (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
        if i >= 1 and not any(s["verdict"] == "repeat_required" for s in summary.values()):
            break
    failed = {
        "confirmed": [metric for metric, value in summary.items()
                      if value["verdict"] == "confirmed_regression"],
        "inconclusive": [metric for metric, value in summary.items()
                         if value["verdict"] == "inconclusive_regression"],
    }
    for metric, value in summary.items():
        print(f"{name} {metric}: {value['baseline']:.4f} -> {value['candidate']:.4f} "
              f"({value['delta_percent']:+.2f}%) {value['verdict']}; "
              f"delta={value['median_delta']:.6g}, robust MAD={value['robust_variation']:.6g}, "
              f"upward={value['upward_blocks']}, disjoint={value['disjoint_higher_blocks']}")
    return failed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--base-ref", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--harness", type=Path, default=Path(__file__).with_name("perf_gate_harness.rs"))
    parser.add_argument("--require-merge-head", action="store_true")
    args = parser.parse_args()
    repo, output = args.repo.resolve(), args.out.resolve()
    output.mkdir(parents=True, exist_ok=True)
    base = git(repo, "rev-parse", args.base + "^{commit}")
    head = git(repo, "rev-parse", args.head + "^{commit}")
    if args.require_merge_head and git(repo, "rev-parse", head+"^1") != base:
        raise ValueError("CI must compare the exact target with the PR merge result")
    if not rust_affected(repo, base, head):
        (output / "evidence.json").write_text(json.dumps(
            {"base": base, "head": head, "status": "not_rust_affecting"}, indent=2))
        print("No Rust-affecting changes in exact merge tree.")
        return
    if not exists(repo, head, RUST+"/Cargo.toml"):
        if exists(repo, base, RUST+"/Cargo.toml"):
            raise ValueError("candidate removes the Rust renderer")
        print("No Rust program in either tree; resource gate not applicable.")
        (output/"evidence.json").write_text(json.dumps(
            {"base":base,"head":head,"status":"no_rust_either_tree"}, indent=2))
        return
    original_base = base
    migration = baseline_kind(args.base_ref, base, exists(repo, base, RUST+"/Cargo.toml"))
    bootstrap = migration != "actual_target"
    if bootstrap:
        base = git(repo, "rev-parse", BOOTSTRAP+"^{commit}")
        if base != BOOTSTRAP:
            raise ValueError("approved pinned bootstrap unavailable")
        # These one-time migrations must carry the approved renderer in their
        # actual integration ancestry, not merely resemble an old target.
        verify_bootstrap_lineage(repo, original_base, base, head, migration)
        print(f"{migration}: exact approved R44 baseline", base)
    required = capabilities(repo, base)
    candidate_cases = capabilities(repo, head)
    if not set(required).issubset(candidate_cases):
        raise ValueError("candidate removes a required workload capability")
    comparisons = [("base", base, required, True)]
    extra = [c for c in candidate_cases if c not in required]
    if extra:
        # A new mode has no counterpart on an earlier branch. Compare its
        # exact workload to the approved R44 baseline, never silently omit it.
        pinned = git(repo, "rev-parse", BOOTSTRAP+"^{commit}")
        if pinned != BOOTSTRAP or not set(extra).issubset(capabilities(repo, pinned)):
            raise ValueError("new workload has no approved baseline; reviewed migration required")
        comparisons.append(("new_modes_r44", pinned, extra, False))
    fixed = args.harness.read_text()
    # Restrict both builds/runs equally; adapter/output checks fail if fallback
    # changes. Runner only uses ordinary Ubuntu packages, Rust pinned above.
    affinity = sorted(os.sched_getaffinity(0))[:2]
    if not affinity:
        raise ValueError("CPU affinity unavailable")
    os.sched_setaffinity(0, set(affinity))
    receipt = {"target_base": original_base, "base": base, "head": head,
               "bootstrap": bootstrap, "baseline_kind": migration, "toolchain": TOOLCHAIN, "affinity": affinity,
               "frames": FRAMES, "warmup": 8, "harness_sha256": hashlib.sha256(fixed.encode()).hexdigest(),
               "comparisons": {}, "status": "running"}
    try:
        icd = discover_lavapipe_icd()
        receipt["lavapipe_icd"] = str(icd)
        print(f"Selected native lavapipe ICD: {icd}", flush=True)
    except Exception as exc:
        receipt["status"] = "incomplete"
        receipt["error"] = str(exc)
        (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
        raise
    (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
    builds = {}
    with tempfile.TemporaryDirectory(prefix="rust-resource-gate-") as tmp:
        root = Path(tmp).resolve()
        runtime = root / "xdg"
        runtime.mkdir(mode=0o700)
        env = {**os.environ, "CARGO_TARGET_DIR": str(root/"target"), "CARGO_BUILD_JOBS": "2",
               "WGPU_BACKEND": "vulkan", "VK_DRIVER_FILES": str(icd),
               "VK_ICD_FILENAMES": str(icd), "LP_NUM_THREADS": str(len(affinity)),
               "XDG_RUNTIME_DIR": str(runtime), "LC_ALL": "C"}
        failures = []
        inconclusive = []
        try:
            for ref in dict.fromkeys([head] + [ref for _, ref, _, _ in comparisons]):
                builds[ref] = build(repo, ref, root, fixed, env)
            for name, ref, cases, first in comparisons:
                receipt["comparisons"][name] = {"base": ref, "cases": cases, "first_images": first}
                result = run_comparison(
                    {"base": builds[ref], "candidate": builds[head]},
                    cases, root, env, output, name, first, receipt)
                failures.extend(f"{name}:{m}" for m in result["confirmed"])
                inconclusive.extend(f"{name}:{m}" for m in result["inconclusive"])
            receipt["status"] = ("confirmed_regression" if failures else
                                 "inconclusive_regression" if inconclusive else
                                 "no_confirmed_regression")
            receipt["failures"] = failures
            receipt["inconclusive"] = inconclusive
        except Exception as exc:
            receipt["status"] = "incomplete"
            receipt["error"] = str(exc)
            raise
        finally:
            (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
            for ref in dict.fromkeys([head] + [ref for _, ref, _, _ in comparisons]):
                tree = root / ref[:12]
                if (tree / '.git').exists():
                    git(repo, "worktree", "remove", "--force", str(tree))
    if failures or inconclusive:
        problems = []
        if failures:
            problems.append("Confirmed resource increase: " + ", ".join(failures))
        if inconclusive:
            problems.append("Inconclusive upward resource signal; rerun before acceptance: "
                            + ", ".join(inconclusive))
        raise SystemExit("\n".join(problems))


if __name__ == "__main__":
    main()
