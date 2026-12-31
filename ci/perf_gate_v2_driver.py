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
# Which ribbon program drew the scene, and every wait for its compilation in ms.
PROGRAM = re.compile(
    r"^GATE_PROGRAM (\S+) specialized=(\d+)/(\d+) waits=(\[[^\]]*\])$", re.MULTILINE)
WARMUP = 8  # the same fixed count as in the harness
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
            p.startswith(("collections/", "ci/", ".cargo/", ".github/workflows/"))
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


SPECIALIZED_INTERFACE = (
    "mod ribbon_program;",
    "pub fn poll_specialized_ribbon(&mut self, device: &Arc<wgpu::Device>) {",
    "fn specialized_ribbon(&self) -> Option<&wgpu::RenderPipeline> {",
)
# Every place where the renderer chooses the program of its ribbon, and how often.
SPECIALIZED_DRAWS = {
    "pass.set_pipeline(specialized.unwrap_or(compact_core));": 2,
    "pass.set_pipeline(specialized.unwrap_or(core));": 1,
}


def has_specialized_ribbon(gpu):
    """Does this renderer compile a ribbon program for the current material and camera?

    Only the exact reviewed interface counts as one. Any other sign of such a
    program stops the gate, because the shared program would be measured
    without anyone noticing: a related name in the code, or a program that is
    chosen with a fallback where it is drawn.
    """
    code = re.sub(r"//[^\n]*", "", gpu)
    known = (all(part in code for part in SPECIALIZED_INTERFACE)
             and all(code.count(draw) == count for draw, count in SPECIALIZED_DRAWS.items()))
    sign = (re.search(r"specializ|ribbon_program|RibbonKey", code, re.IGNORECASE)
            or re.search(r"set_pipeline\([^;]*\b(?:\w*unwrap_or\w*|map_or\w*|if|match)\b", code))
    if sign and not known:
        raise ValueError("unknown specialized ribbon interface: update reviewed measurement adapter")
    return known


def require_specialized_ribbon_kept(base, candidate):
    """A renamed or removed interface must not turn back into the shared program."""
    if has_specialized_ribbon(base) and not has_specialized_ribbon(candidate):
        raise ValueError("candidate has no recognized specialized ribbon program, but the target "
                         "has one; reviewed migration required")


SPECIALIZED_READY = '''
    scene.poll_specialized_ribbon(device);
    if request_only { return 0.; }
    if scene.specialized_ribbon().is_some() { return 0.; }
    let begin = std::time::Instant::now();
    while scene.specialized_ribbon().is_none() {
        assert!(begin.elapsed().as_secs() < 60, "specialized ribbon program did not become ready");
        std::thread::sleep(std::time::Duration::from_millis(1));
        scene.poll_specialized_ribbon(device);
    }
    begin.elapsed().as_secs_f64()*1000.'''


def supports_auto_flight(gpu, camera):
    return has_specialized_ribbon(gpu) and all(marker in gpu for marker in (
        "transition_core: Option<RibbonPipelines>", "transition_active: bool",
        "pub fn poll_auto_pipeline(", "let (core, compact_core) = if self.transition_active {"
    )) and all(marker in camera for marker in (
        "pub fn enable_auto_tracking_from_current", "pub fn set_auto_interval",
        "pub fn set_auto_pipeline_ready", "pub fn advance"
    ))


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
    specialized = has_specialized_ribbon(original)
    auto=False
    begin,end="// __AUTO_BODY_BEGIN__","// __AUTO_BODY_END__"
    if begin in fixed or end in fixed:
        if fixed.count(begin)!=1 or fixed.count(end)!=1:
            raise ValueError("invalid Auto harness markers")
        camera=src/"camera.rs"
        auto=supports_auto_flight(original,camera.read_text() if camera.exists() else "")
        if auto:
            fixed=fixed.replace(begin,"").replace(end,"")
        else:
            start=fixed.index(begin); stop=fixed.index(end)+len(end)
            fixed=fixed[:start]+'panic!("GATE_AUTO_UNSUPPORTED: reviewed live Auto renderer not available");'+fixed[stop:]
    ready = SPECIALIZED_READY if "__CACHE_COUNT__" in fixed else SPECIALIZED_READY.replace(
        "    if request_only { return 0.; }\n", "")
    cache_count = "0"
    if "__CACHE_COUNT__" in fixed and specialized:
        ribbon = src / "ribbon_program.rs"
        source = ribbon.read_text()
        marker = "impl<T> RibbonCache<T> {"
        if source.count(marker) != 1 or "gate_ready_len" in source:
            raise ValueError("unknown ribbon cache layout")
        source = source.replace(marker, marker + "\n    pub(super) fn gate_ready_len(&self) -> usize { self.ready.len() }", 1)
        ribbon.write_text(source)
        cache_count = "scene.specialized.gate_ready_len()"
    warm_path = ("if scene.packed_enabled { 2 } else if scene.indexed_enabled { 1 } else { 0 }"
                 if "packed_enabled: bool" in original and "indexed_enabled: bool" in original else "0")
    (src / "perf_gate_harness.rs").write_text(fixed.replace("__WARM_PATH__", warm_path).replace("__GEOMETRY__", geometry)
                                             .replace("__CACHE_COUNT__", cache_count)
                                             .replace("__SPECIALIZED__",
                                                      ready if specialized else "0.")
                                             .replace("__CHRISTMAS_CASE__", christmas))
    # The harness counts which program each ribbon draw really selects.
    counted = original
    if "__CACHE_COUNT__" in fixed:
        write = "queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));"
        if counted.count(write) != 1:
            raise ValueError("unrecognized palette uniform write")
        material = "palette.material_id()" if "fn material_id(self) -> f32" in original else "0."
        verification = "assert_eq!(v.tint, palette.rgb()); assert_eq!(v.geometry[3], " + material + "); "
        counted = counted.replace(write, verification + write)
    for draw in SPECIALIZED_DRAWS if specialized else ():
        if auto:
            fallback="compact_core" if "compact_core" in draw else "core"
            replacement=f"pass.set_pipeline(perf_gate_harness::drawn_auto(specialized, {fallback}, self.transition_core.as_ref()));"
        else:
            replacement=draw.replace("specialized.unwrap_or(", "perf_gate_harness::drawn(specialized, ")
        counted=counted.replace(draw,replacement)
    gpu.write_text(counted + '\n#[path = "perf_gate_harness.rs"]\nmod perf_gate_harness;\n'
                   'pub(crate) fn resource_gate_entry() { perf_gate_harness::performance_gate_render(); }\n')
    # Cargo auto-discovers this ephemeral binary. No libtest, application,
    # storage, tour, or UI modules are linked into the timed scene process.
    entry = src / "bin" / "math-saver-resource-gate.rs"
    if entry.exists():
        raise ValueError("unexpected checked-in gate binary")
    entry.parent.mkdir(exist_ok=True)
    entry.write_text('#![allow(dead_code)]\n'
                     '#[path = "../camera.rs"]\nmod camera;\n'
                     '#[path = "../curve.rs"]\nmod curve;\n'
                     '#[path = "../gpu.rs"]\nmod gpu;\n'
                     'fn main() { gpu::resource_gate_entry(); }\n')
    return specialized


def finite_positive(value, label):
    x = float(value)
    if x <= 0 or not math.isfinite(x):
        raise ValueError(f"missing/invalid metric {label}={value!r}")
    return x


def percentile(values, q):
    ordered = sorted(values)
    return ordered[math.ceil((len(ordered) - 1) * q)]


def parse_programs(text, cases, frames, specialized):
    """Every frame must be drawn with the program that this renderer uses when running."""
    programs = {}
    records = PROGRAM.findall(text)
    if text.count("GATE_PROGRAM") != len(records):
        raise ValueError("malformed ribbon program record")
    for case, used, total, waits in records:
        if case in programs or case not in cases:
            raise ValueError(f"unexpected/duplicate ribbon program record {case}")
        if int(total) != frames + WARMUP or int(used) != (int(total) if specialized else 0):
            raise ValueError(f"{case}: specialized ribbon program in {used} of {total} frames")
        waits = [finite_positive(wait, f"{case}/program wait") for wait in json.loads(waits)]
        if bool(waits) != specialized:
            raise ValueError(f"{case}: unexpected ribbon program compilations {waits}")
        programs[case] = {"specialized": specialized, "compilation_waits_ms": waits}
    if set(programs) != set(cases):
        raise ValueError(f"missing ribbon program records: {set(cases) - set(programs)}")
    return programs


def parse_scene(text, cases, frames=FRAMES, specialized=False):
    adapters = ADAPTER.findall(text)
    if len(adapters) != 1 or "llvmpipe" not in adapters[0].lower():
        raise ValueError("expected exactly one llvmpipe Vulkan adapter")
    raw, metrics = {}, {}
    rows = RAW.findall(text)
    if text.count("GATE_RAW") != len(rows):
        raise ValueError("malformed scene record")
    for case, cold, prepare, wall, gpu, submitted, vertices, total in rows:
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
    return {"adapter": adapters[0], "cases": raw, "metrics": metrics,
            "programs": parse_programs(text, cases, frames, specialized)}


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
            # The reason must be in the job log: the artifact may be missing.
            print((e.stdout or "")[-2000:], flush=True)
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
                expected_name = ("math-saver-resource-gate" if target_kind == "scene"
                                 else "math-saver-native")
                if t["name"] == expected_name and not item["profile"].get("test"):
                    found.append(Path(item["executable"]))
        if len(found) != 1:
            raise ValueError(f"expected exactly one {target_kind} binary, got {found}")
        dest = root / f"{ref[:12]}-{target_kind}"
        shutil.copy2(found[0], dest)
        return dest
    # Build the untouched full app before injecting the isolated scene harness.
    app = executable(["build", "--bin", "math-saver-native"], "app")
    specialized = install_harness(tree, fixed)
    scene = executable(["build", "--bin", "math-saver-resource-gate"], "scene")
    return {"tree": tree, "scene": scene, "app": app, "ref": ref,
            "specialized_ribbon": specialized,
            "scene_sha256": hashlib.sha256(scene.read_bytes()).hexdigest(),
            "app_sha256": hashlib.sha256(app.read_bytes()).hexdigest()}


def identical_programs(a, b):
    """Byte-identical executables cannot use different resources: nothing to measure."""
    return all(a[key] == b[key] for key in ("scene_sha256", "app_sha256"))


def parse_warm_scene(text, cases, specialized, materials, require_prewarm=True):
    record = parse_scene(text, cases, specialized=specialized)
    from perf_gate_v2 import parse_warm_records, nearest_rank
    inventory = re.findall(r"^GATE_INVENTORY ([a-z0-9,-]+)$", text, re.MULTILINE)
    expected_inventory = ",".join(sorted(materials))
    if text.count("GATE_INVENTORY") != 1 or inventory != [expected_inventory]:
        raise ValueError("missing/mismatched material inventory")
    expected_materials = {c: (c.removeprefix("material-") if c.startswith("material-")
                              else "gold" if c in ("trefoil-orbit-fhd", "map-chase16")
                              else "garland") for c in cases}
    for c, cpu in parse_warm_records(text, expected_materials).items():
        record["metrics"][f"{c}/warm_cpu_seconds"] = cpu
    if "GATE_PREWARM" in text:
        entries=re.findall(r"^GATE_PREWARM (\S+) frames=(\d+) paths=(\d+) wall_ms=(\S+) cpu_ns=(\d+)$",text,re.M)
        if text.count("GATE_PREWARM")!=len(entries) or len(entries)!=len(cases) or {e[0] for e in entries}!=set(cases):
            raise ValueError("missing or malformed prewarm records")
        record["prewarm"]={}
        for c,n,p,w,cpu in entries:
            if int(n)!=FRAMES+WARMUP or not 1<=int(p)<=3 or int(cpu)<=0:
                raise ValueError("invalid full-trajectory prewarm")
            record["prewarm"][c]={"frames":int(n),"paths":int(p),"wall_ms":finite_positive(w,c),"cpu_ns":int(cpu)}
    elif require_prewarm:
        raise ValueError("missing required full-trajectory prewarm")
    for c, values in record["cases"].items():
        for kind in ("prepare", "wall", "gpu"):
            for q in (.5, .95):
                record["metrics"][f"{c}/{kind}_p{int(q*100)}_ms"] = nearest_rank(values[kind],q)
    return record


def measure(builds, variant, cases, root, env, output, label, with_first=True):
    b = builds[variant]
    scene_env = {**env, "PERF_GATE_CASES": ",".join(cases),
                 "PERF_GATE_FRAMES": str(FRAMES)}
    text, stats = timed([str(b["scene"])],
                        b["tree"] / RUST, scene_env, output / f"{label}-scene.log")
    # Raw per-frame timings survive an Actions artifact quota/upload failure.
    warm_v2 = env.get("PERF_GATE_WARM_CPU") == "1"
    for line in text.splitlines():
        if any(tag in line for tag in ("GATE_RAW ", "GATE_ADAPTER ", "GATE_PROGRAM ",
                                       "GATE_CPU ", "GATE_MATERIAL ", "GATE_INVENTORY ", "GATE_PREWARM ")):
            print(line, flush=True)
    record = (parse_warm_scene(text,cases,b["specialized_ribbon"],b["materials"],env.get("PERF_GATE_REQUIRE_PREWARM")=="1")
              if warm_v2 else parse_scene(text,cases,specialized=b["specialized_ribbon"]))
    if warm_v2:
        (output / f"{label}-scene-process.json").write_text(json.dumps(stats))
    record["metrics"].update({f"scene_process/{k}": stats[k]
                              for k in ("cpu_seconds", "rss_kib", "wall_seconds")})
    print(label, "scene_process", json.dumps(stats), flush=True)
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


def block_order(index):
    # Fixed before measurement: 2 blocks ABBA/BAAB; if extended, 3/2.
    return ("base", "candidate", "candidate", "base") if index % 2 == 0 else (
        "candidate", "base", "base", "candidate")


def compare_blocks(blocks, start_order=0):
    """Counterbalanced ABBA/BAAB blocks; zero threshold, no percent allowance.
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
    for index, block in enumerate(blocks):
        if tuple(r["variant"] for r in block) != block_order(index + start_order):
            raise ValueError("expected counterbalanced ABBA/BAAB order")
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


CALIBRATION_BLOCKS = 3  # same fixed prefix as A/B: ABBA, BAAB, ABBA
# Maximum measurement uncertainty, NOT permissible resource growth.
# A runner unable to resolve these changes cannot qualify the candidate.
MAX_TIMING_RESOLUTION_PERCENT = 10.0
MAX_RSS_RESOLUTION_PERCENT = 2.0
DIAGNOSTIC_SUFFIX = ("/cold_prepare_ms", "/prepare_p50_ms", "/prepare_p95_ms")


def calibrate_blocks(blocks):
    """Empirical two-sided log-ratio envelope from identical executable A/A.

    Use max absolute observed paired median log-ratio (and pooled ratio) per
    metric. A ratio is scale-free and symmetric on swapping the labels; no
    fixed percent allowance. This is measured resolution, not a confidence
    interval, and does not guarantee that larger future noise is impossible.
    Geometry, adapter, metric completeness remain exact guards.
    """
    if len(blocks) != CALIBRATION_BLOCKS:
        raise ValueError("incomplete A/A calibration")
    summary = compare_blocks(blocks)
    result = {}
    for metric, value in summary.items():
        if metric.endswith(EXACT_SUFFIX) and value["baseline"] != value["candidate"]:
            raise ValueError(f"{metric}: identical executable geometry changed")
        ratios = [math.log(statistics.median(t["candidate"]) /
                           statistics.median(t["base"])) for t in value["blocks"]]
        pooled = math.log(value["candidate"] / value["baseline"])
        envelope = max(abs(x) for x in [*ratios, pooled])
        result[metric] = {"adapter": blocks[0][0]["result"]["adapter"],
                          "paired_log_ratios": ratios, "pooled_log_ratio": pooled,
                          "log_envelope": envelope, "resolution_percent": 100*math.expm1(envelope),
                          "raw_summary": {k: v for k, v in value.items() if k != "verdict"}}
    return result


def compare_calibrated(blocks, calibration):
    """Apply the same measured workload's A/A resolution to candidate A/B."""
    summary = compare_blocks(blocks)
    if set(summary) != set(calibration):
        raise ValueError("A/A and A/B metric sets differ")
    for metric, value in summary.items():
        if calibration[metric]["adapter"] != blocks[0][0]["result"]["adapter"]:
            raise ValueError(f"{metric}: adapter changed since A/A")
        noise = calibration[metric]["log_envelope"]
        if not math.isfinite(noise) or noise < 0:
            raise ValueError(f"{metric}: invalid A/A calibration")
        # No uncertainty allowance for deterministic submitted geometry.
        if metric.endswith(EXACT_SUFFIX):
            if noise != 0 or value["baseline"] != calibration[metric]["raw_summary"]["baseline"]:
                raise ValueError(f"{metric}: deterministic A/A calibration changed")
            continue
        pooled = math.log(value["candidate"] / value["baseline"])
        ratios = [math.log(statistics.median(t["candidate"]) /
                           statistics.median(t["base"])) for t in value["blocks"]]
        beyond = sum(x > noise for x in ratios)
        upward = value["upward_blocks"]
        disjoint = value["disjoint_higher_blocks"]
        value.update({"aa_log_envelope": noise, "aa_resolution_percent": 100*math.expm1(noise),
                      "paired_log_ratios": ratios, "pooled_log_ratio": pooled,
                      "beyond_resolution_blocks": beyond})
        resolution = value["aa_resolution_percent"]
        accuracy_limit = (MAX_RSS_RESOLUTION_PERCENT if metric.endswith("/rss_kib")
                          else MAX_TIMING_RESOLUTION_PERCENT)
        # Preparation is an internal stage: more work there can legitimately
        # lower total CPU, GPU and frame time. Retain the timing and resolution.
        if metric.endswith(DIAGNOSTIC_SUFFIX):
            verdict = "diagnostic_only"
        elif len(blocks) < 5 and (upward or pooled > 0):
            verdict = "repeat_required"
        elif pooled > noise and upward >= 4 and disjoint >= 3 and beyond >= 3:
            # Checked before the accuracy limit: growth beyond even a large
            # observed noise is confirmed, a noisy runner does not excuse it.
            verdict = "confirmed_regression"
        elif resolution > accuracy_limit:
            verdict = "measurement_unreliable"
        elif pooled > noise or beyond >= 3:
            # Positive effect outside observed resolution, but not enough
            # independent support to confirm. A visible warning, not a failure.
            verdict = "inconclusive_regression"
        elif upward or pooled > 0:
            verdict = "not_detectable_with_current_runner"
        else:
            verdict = "not_increased"
        value["verdict"] = verdict
    return summary


def collect_block(builds, cases, root, env, output, name, first, receipt, blocks):
    block = []
    for j, variant in enumerate(block_order(len(blocks))):
        label = f"{name}-{len(blocks)+1}-{j+1}-{variant}"
        print(f"Running {label}", flush=True)
        result = measure(builds, variant, cases, root, env, output, label, first)
        block.append({"variant": variant, "label": label, "result": result})
        receipt["comparisons"][name]["runs"] = blocks + [block]
        (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
    blocks.append(block)


def run_calibration(build, cases, root, env, output, name, first, receipt):
    # Identical binary paths, same worktree, same inputs and runner. A/A
    # captures empirical resolution for EVERY scenario and metric used by A/B.
    builds = {"base": build, "candidate": build}
    blocks = []
    for _ in range(CALIBRATION_BLOCKS):
        collect_block(builds, cases, root, env, output, name, first, receipt, blocks)
    calibration = calibrate_blocks(blocks)
    receipt["comparisons"][name]["calibration"] = calibration
    (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
    for metric, value in calibration.items():
        print(f"{name} {metric}: observed two-sided resolution "
              f"{value['resolution_percent']:.4f}%; "
              f"paired log-ratios={value['paired_log_ratios']}; "
              f"pooled log-ratio={value['pooled_log_ratio']:.6g}", flush=True)
    return calibration


def needs_second_series(summary):
    """Timing and memory metrics confirmed once. Exact geometry needs no repetition."""
    return [metric for metric, value in summary.items()
            if value["verdict"] == "confirmed_regression" and not metric.endswith(EXACT_SUFFIX)]


def apply_second_series(summary, again):
    """Growth is confirmed only if a fresh, complete series confirms it by the same rule.

    A run tests about 100 metrics, so one series alone confirms a random
    difference in roughly every seventh run. The second series is fixed in
    advance and automatic. Growth in only one of the two is a warning.
    Geometry is exact: the same program must submit the same work in both.
    """
    result = dict(summary)
    for metric, value in summary.items():
        if metric.endswith(EXACT_SUFFIX):
            if any(value[side] != again[metric][side] for side in ("baseline", "candidate")):
                raise ValueError(f"{metric}: fixed geometry changed between the two series")
            continue
        confirmed = [s["verdict"] == "confirmed_regression" for s in (value, again[metric])]
        if any(confirmed):
            result[metric] = {**value, "first_series": value, "second_series": again[metric],
                              "verdict": "confirmed_regression" if all(confirmed) else "not_reproduced"}
    return result


def print_summary(name, summary):
    for metric, value in summary.items():
        resolution = (f", observed A/A resolution={value['aa_resolution_percent']:.4f}%, "
                      f"beyond={value['beyond_resolution_blocks']}" if "aa_resolution_percent" in value
                      else ", deterministic geometry")
        print(f"{name} {metric}: {value['baseline']:.4f} -> {value['candidate']:.4f} "
              f"({value['delta_percent']:+.2f}%) {value['verdict']}; "
              f"delta={value['median_delta']:.6g}, robust MAD={value['robust_variation']:.6g}, "
              f"upward={value['upward_blocks']}, disjoint={value['disjoint_higher_blocks']}"
              f"{resolution}", flush=True)


def run_comparison(builds, cases, root, env, output, name, first, receipt, calibration):
    blocks = []
    for i in range(5):
        collect_block(builds, cases, root, env, output, name, first, receipt, blocks)
        summary = compare_calibrated(blocks, calibration)
        receipt["comparisons"][name]["summary"] = summary
        (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
        if i >= 1 and not any(s["verdict"] == "repeat_required" for s in summary.values()):
            break
    suspected = needs_second_series(summary)
    if suspected:
        second = name + "_second_series"
        print(f"{name}: measuring again before a verdict on {', '.join(suspected)}", flush=True)
        receipt["comparisons"][second] = {"repeats": name, "metrics": suspected}
        again_blocks = []
        for _ in range(5):
            collect_block(builds, cases, root, env, output, second, first, receipt, again_blocks)
        again = compare_calibrated(again_blocks, calibration)
        # Not under "summary": these verdicts are evidence, not results of the run.
        receipt["comparisons"][second]["second_series_summary"] = again
        summary = apply_second_series(summary, again)
        print_summary(second, {metric: again[metric] for metric, value in summary.items()
                               if "second_series" in value})
        receipt["comparisons"][name]["summary"] = summary
        (output / "evidence.json").write_text(json.dumps(receipt, indent=2))
    failed = {
        "confirmed": [metric for metric, value in summary.items()
                      if value["verdict"] == "confirmed_regression"],
        "inconclusive": [metric for metric, value in summary.items()
                         if value["verdict"] in ("inconclusive_regression", "measurement_unreliable",
                                            "not_reproduced")],
    }
    print_summary(name, summary)
    return failed


def conclude(failures, inconclusive):
    """Only confirmed growth fails. Unclear and noisy values stay visible as a warning."""
    if inconclusive:
        print("::warning title=Resource gate::Not confirmed as growth, but unclear or too noisy to judge: "
              + ", ".join(inconclusive), flush=True)
    if failures:
        raise SystemExit("Confirmed resource increase: " + ", ".join(failures))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--base-ref", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--harness", type=Path, default=Path(__file__).with_name("perf_gate_v2_harness.rs"))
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
    require_specialized_ribbon_kept(*(git(repo, "show", f"{ref}:{RUST}/src/gpu.rs")
                                      for ref in (base, head)))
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
               "frames": FRAMES, "warmup": WARMUP, "harness_sha256": hashlib.sha256(fixed.encode()).hexdigest(),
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
                if identical_programs(builds[ref], builds[head]):
                    receipt["comparisons"][name] = {
                        "base": ref, "cases": cases, "status": "identical_programs",
                        "scene_sha256": builds[head]["scene_sha256"],
                        "app_sha256": builds[head]["app_sha256"],
                    }
                    print(f"{name}: both programs are byte-identical, nothing to measure "
                          f"(scene {builds[head]['scene_sha256']}, app {builds[head]['app_sha256']})",
                          flush=True)
                    continue
                calibration_name = name + "_calibration_aa"
                receipt["comparisons"][calibration_name] = {
                    "base": ref, "candidate": ref, "cases": cases,
                    "same_scene_sha256": builds[ref]["scene_sha256"], "first_images": first,
                }
                calibration = run_calibration(builds[ref], cases, root, env, output,
                                              calibration_name, first, receipt)
                receipt["comparisons"][name] = {
                    "base": ref, "cases": cases, "first_images": first,
                    "calibration": calibration_name,
                    "baseline_scene_sha256": builds[ref]["scene_sha256"],
                    "candidate_scene_sha256": builds[head]["scene_sha256"],
                    "baseline_app_sha256": builds[ref]["app_sha256"],
                    "candidate_app_sha256": builds[head]["app_sha256"],
                    "baseline_specialized_ribbon": builds[ref]["specialized_ribbon"],
                    "candidate_specialized_ribbon": builds[head]["specialized_ribbon"],
                }
                result = run_comparison(
                    {"base": builds[ref], "candidate": builds[head]},
                    cases, root, env, output, name, first, receipt, calibration)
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
    conclude(failures, inconclusive)


if __name__ == "__main__":
    main()
