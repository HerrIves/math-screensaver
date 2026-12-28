#!/usr/bin/env python3
"""Hosted experiment for reduced-precision candidates. Not the required resource gate.

  lab.py pairs   BASE_TREE CANDIDATE_TREE   matched frames of the real program
  lab.py timing  BASE_TREE CANDIDATE_TREE   A/A then A/B at 3840x2160
  lab.py memory  BASE_TREE CANDIDATE_TREE   peak memory of the gate's own scene list (Linux)
  lab.py fp16    BASE_TREE                  f32 / control / f16 on wgpu 27

Calibration, block order and verdicts are imported from the gate of the base tree and
used unchanged. Software adapters say nothing about energy or about a physical card.
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
OUT = Path(os.environ.get("LAB_OUT", "lab-out")).resolve()
OUT.mkdir(parents=True, exist_ok=True)
SYSTEM = platform.system()
BACKEND = {"Linux": "vulkan", "Darwin": "metal", "Windows": "dx12"}[SYSTEM]
EXE = ".exe" if SYSTEM == "Windows" else ""
TOOLCHAIN = "+1.101.0"
RUST = "native/rust-prototype"
FRAMES = 48 if SYSTEM == "Linux" else 30
ENV = {**os.environ, "WGPU_BACKEND": BACKEND, "CARGO_TARGET_DIR": str(OUT.parent / "lab-target")}


def load_gate(base):
    spec = importlib.util.spec_from_file_location("gate", base / "ci/perf_gate.py")
    gate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(gate)
    return gate


def head(tree):
    return subprocess.check_output(["git", "-C", str(tree), "rev-parse", "HEAD"], text=True).strip()


def summary(text):
    print(text, flush=True)
    with open(os.environ.get("GITHUB_STEP_SUMMARY", OUT / "summary.md"), "a", encoding="utf-8") as f:
        f.write(text + "\n")


def setup_linux(base):
    if SYSTEM != "Linux":
        return
    affinity = sorted(os.sched_getaffinity(0))[:2]
    os.sched_setaffinity(0, set(affinity))
    icd = str(load_gate(base).discover_lavapipe_icd())
    ENV.update(VK_DRIVER_FILES=icd, VK_ICD_FILENAMES=icd, LP_NUM_THREADS="2", LC_ALL="C")


def build(work, binary, dest):
    subprocess.run(["cargo", TOOLCHAIN, "build", "--release", "--bin", binary]
                   + (["--locked"] if (work / "Cargo.lock").exists() else []),
                   cwd=work, env=ENV, check=True)
    target = OUT.parent / "lab-bin" / (dest + EXE)
    target.parent.mkdir(exist_ok=True)
    shutil.copy2(Path(ENV["CARGO_TARGET_DIR"]) / "release" / (binary + EXE), target)
    return target


def windows_usage(handle):
    import ctypes
    from ctypes import wintypes

    class Memory(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (n, ctypes.c_size_t) for n in ("peak", "now", "a", "b", "c", "d", "e", "f")]
    memory = Memory()
    memory.cb = ctypes.sizeof(memory)
    call = ctypes.WinDLL("psapi").GetProcessMemoryInfo
    call.argtypes = [wintypes.HANDLE, ctypes.POINTER(Memory), wintypes.DWORD]
    if not call(int(handle), ctypes.byref(memory), memory.cb):
        raise ctypes.WinError()
    times = [wintypes.FILETIME() for _ in range(4)]
    call = ctypes.WinDLL("kernel32").GetProcessTimes
    call.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    if not call(int(handle), *map(ctypes.byref, times)):
        raise ctypes.WinError()
    ticks = sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:])
    return ticks / 1e7, memory.peak / 1024


def measured(cmd, cwd, env, log):
    start = time.monotonic()
    p = subprocess.Popen([str(c) for c in cmd], cwd=cwd, env=env, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True)
    text = p.stdout.read()
    if SYSTEM == "Windows":
        p.wait()
        cpu, rss = windows_usage(p._handle)
    else:
        _, status, usage = os.wait4(p.pid, 0)
        p.returncode = os.waitstatus_to_exitcode(status)
        cpu = usage.ru_utime + usage.ru_stime
        rss = usage.ru_maxrss / (1024 if SYSTEM == "Darwin" else 1)
    wall = time.monotonic() - start
    log.write_text(text, encoding="utf-8")
    if p.returncode:
        raise RuntimeError(f"{cmd[0]} exited {p.returncode}:\n{text[-3000:]}")
    return text, {"cpu_seconds": cpu, "rss_kib": rss, "wall_seconds": wall}


# ---------------------------------------------------------------- matched frames
#  name: (formula, palette, effect, extra arguments, size, interface shown, frames)
STILLS = {
    "trefoil-orbit-4k-interface": ("Trefoil", "Gold", "Comet", ["--capture-phase", "165", "--capture-zoom", "1"], "3840x2160", True, 1),
    "orbit-crossings-4k": ("Orbit", "Gold", "Comet", ["--capture-phase", "432", "--capture-zoom", "1"], "3840x2160", False, 1),
    "orbit-xz-crossings": ("Orbit", "Neon Arc", "Star", ["--capture-phase", "432", "--capture-xz", "--capture-zoom", "4"], "1920x1080", False, 1),
    "rose-chase16": ("Rose", "Gold", "Comet", ["--chase", "--capture-phase", "432", "--capture-zoom", "16"], "1920x1080", False, 1),
    "trefoil-chase16-small": ("Trefoil", "Gold", "Comet", ["--chase", "--capture-phase", "432", "--capture-zoom", "16"], "640x360", False, 1),
    "tree-center16": ("Christmas tree", "Garland", "Comet", ["--follow", "--capture-phase", "348", "--capture-zoom", "16"], "1920x1080", False, 1),
    "tree-center64-4k": ("Christmas tree", "Garland", "Comet", ["--follow", "--capture-phase", "348", "--capture-zoom", "64"], "3840x2160", False, 1),
    "tree-chase64-4k": ("Christmas tree", "Garland", "Star", ["--chase", "--capture-phase", "320", "--capture-zoom", "64"], "3840x2160", False, 1),
    "tree-chase64-4k-christmas-star": ("Christmas tree", "Garland", "Christmas Star", ["--chase", "--capture-phase", "320", "--capture-zoom", "64"], "3840x2160", False, 1),
    "map-chase16": ("Sin-Cos Map", "Gold", "Star", ["--chase", "--capture-phase", "719", "--capture-zoom", "16"], "1920x1080", False, 1),
    "mercury-center64-4k": ("Christmas tree", "Silver Mercury", "Comet", ["--follow", "--capture-phase", "348", "--capture-zoom", "64"], "3840x2160", False, 1),
    "nebula-orbit-4k": ("Trefoil", "Stardust Nebula", "Comet", ["--capture-phase", "165", "--capture-zoom", "1"], "3840x2160", False, 1),
}
MOTION = {
    "motion-trefoil-orbit-4k": ("Trefoil", "Gold", "Comet", ["--capture-phase", "165", "--capture-zoom", "1"], "3840x2160", True, 24),
    "motion-tree-chase64-4k": ("Christmas tree", "Garland", "Comet", ["--chase", "--capture-phase", "320", "--capture-zoom", "64"], "3840x2160", False, 24),
    "motion-tree-center64-4k-star": ("Christmas tree", "Gold", "Star", ["--follow", "--capture-phase", "348", "--capture-zoom", "64"], "3840x2160", False, 24),
}


def app_capture(exe, tag, spec):
    formula, palette, effect, extra, size, interface, frames = spec
    folder = OUT.parent / "lab-frames" / tag
    shutil.rmtree(folder, ignore_errors=True)
    profile = folder / "profile"
    profile.mkdir(parents=True)
    config = profile / "curves.json"
    config.write_text(json.dumps({"curves": [], "palette": palette, "point_effect": effect, "speed": 0.6}))
    (profile / "tour-seen").write_bytes(b"")
    before = config.read_bytes()
    cmd = [exe, "--profile", profile, "--curve", formula, "--capture", folder / "f.ppm",
           "--capture-size", size, "--capture-frames", frames, *extra]
    if not interface:
        cmd.append("--focus")
    text, stats = measured(cmd, folder, ENV, OUT / f"{tag}.log")
    assert config.read_bytes() == before, "the program rewrote the prepared profile"
    return sorted(folder.glob("f*.ppm")), stats, re.search(r"Offscreen adapter: .*", text).group(0)


def pixels(path):
    import numpy as np
    from PIL import Image
    return np.asarray(Image.open(path).convert("RGB")).astype("int16")


def difference(a, b):
    import numpy as np
    d = np.abs(a - b)
    changed = d.max(axis=2) > 0
    out = {"pixels": int(changed.size), "changed": int(changed.sum()), "max_delta": int(d.max()),
           "over_1": int((d.max(axis=2) > 1).sum()), "over_4": int((d.max(axis=2) > 4).sum()),
           "mean_delta": float(d.mean()), "net_brightness": float((b - a).mean())}
    if changed.any():
        y, x = np.unravel_index(int(d.max(axis=2).argmax()), changed.shape)
        out.update(worst_xy=[int(x), int(y)], worst_a=a[y, x].tolist(), worst_b=b[y, x].tolist())
    return out


def compare_frames(name, first, second, labels, record):
    """first and second are equal lists of image files."""
    from PIL import Image
    import numpy as np
    assert len(first) == len(second) > 0
    rows, strip = [], []
    for i, (x, y) in enumerate(zip(first, second)):
        a, b = pixels(x), pixels(y)
        assert a.shape == b.shape
        row = {"sha_a": hashlib.sha256(x.read_bytes()).hexdigest(),
               "sha_b": hashlib.sha256(y.read_bytes()).hexdigest(), **difference(a, b)}
        rows.append(row)
        images = OUT / "images"
        images.mkdir(exist_ok=True)
        if i == 0:
            Image.fromarray(a.astype("uint8")).save(images / f"{name}-{labels[0]}.png")
            Image.fromarray(b.astype("uint8")).save(images / f"{name}-{labels[1]}.png")
        if len(first) > 1:
            h, w = a.shape[:2]
            cut = (slice(h // 2 - 270, h // 2 + 270), slice(w // 2 - 320, w // 2 + 320))
            delta = np.clip(np.abs(a[cut] - b[cut]) * 64, 0, 255)
            strip.append(Image.fromarray(np.concatenate([a[cut], b[cut], delta], axis=1).astype("uint8")))
        if row["changed"]:
            old = record.get("worst_delta", 0)
            if row["max_delta"] > old:
                record["worst_delta"] = row["max_delta"]
                delta = np.clip(np.abs(a - b) * 64, 0, 255).astype("uint8")
                Image.fromarray(delta).save(images / f"{name}-{labels[1]}-difference-x64.png")
    if strip:
        strip[0].save(OUT / "images" / f"{name}-{labels[0]}-{labels[1]}-difference.webp", save_all=True,
                      append_images=strip[1:], duration=50, loop=0, lossless=True)
    record["frames"] = rows
    worst = max(rows, key=lambda r: r["max_delta"])
    same = sum(r["changed"] == 0 for r in rows)
    summary(f"| {name} | {labels[1]} | {same}/{len(rows)} | {max(r['changed'] for r in rows)} | "
            f"{worst['max_delta']} | {max(r['over_1'] for r in rows)} | {max(r['over_4'] for r in rows)} | "
            f"{max(r['mean_delta'] for r in rows):.6f} |")


HEADER = ("| Scene | Compared | Identical frames | Most changed pixels | Largest difference (of 255) | "
          "Pixels over 1 | Pixels over 4 | Mean difference |\n|---|---|---:|---:|---:|---:|---:|---:|")


def pairs(base, candidate):
    exes = {k: build(t / RUST, "math-saver-native", f"app-{k}") for k, t in (("base", base), ("candidate", candidate))}
    setup_linux(base)
    receipt = {"base": head(base), "candidate": head(candidate), "system": platform.platform(), "scenes": {}}
    summary(f"### Matched frames, {SYSTEM}, base `{receipt['base'][:8]}`, candidate `{receipt['candidate'][:8]}`\n\n" + HEADER)
    for name, spec in {**STILLS, **MOTION}.items():
        a, _, adapter = app_capture(exes["base"], "base", spec)
        b, _, other = app_capture(exes["candidate"], "candidate", spec)
        assert adapter == other
        receipt["adapter"] = adapter
        entry = receipt["scenes"][name] = {"spec": spec}
        if spec[-1] == 1:
            again, _, _ = app_capture(exes["base"], "base-again", spec)
            entry["base_repeats_exactly"] = again[0].read_bytes() == a[0].read_bytes()
        compare_frames(name, a, b, ("base", "candidate"), entry)
        (OUT / "frames.json").write_text(json.dumps(receipt, indent=1))
    summary("\n" + receipt["adapter"] + "\n\nBase repeats itself exactly: "
            + str(all(s.get("base_repeats_exactly", True) for s in receipt["scenes"].values())))


# ---------------------------------------------------------------- paired resources
BIG = ["--capture-size", "3840x2160"]
FIRST = {
    "4k-orbit": ["--curve", "Trefoil", "--capture-phase", "165", "--capture-zoom", "1", *BIG],
    "4k-center64": ["--curve", "Christmas tree", "--garland", "--follow", "--capture-phase", "348", "--capture-zoom", "64", *BIG],
    "4k-chase64": ["--curve", "Christmas tree", "--garland", "--chase", "--capture-phase", "320", "--capture-zoom", "64", *BIG],
}
CASES_4K = ["trefoil-orbit-4k", "tree-center64-4k", "tree-chase64-4k"]
RUST_CASES = '''"trefoil-orbit-4k" => ("Trefoil", Follow::Orbit, 1., 3840,2160, Palette::Gold, PointEffect::Comet, 165.),
            "tree-center64-4k" => ("Christmas tree", Follow::Center, 64., 3840,2160, Palette::Garland, PointEffect::Comet, 348.),
            "tree-chase64-4k" => ("Christmas tree", Follow::Chase, 64., 3840,2160, Palette::Garland, PointEffect::Star, 320.),
            '''


def once(text, old, new):
    assert text.count(old) == 1, (text.count(old), old)
    return text.replace(old, new)


def scene_harness(base):
    """The gate's own timing loop with three extra scenes; elsewhere also another adapter."""
    text = (base / "ci/perf_gate_harness.rs").read_text(encoding="utf-8")
    text = once(text, '"trefoil-orbit-fhd" =>', RUST_CASES + '"trefoil-orbit-fhd" =>')
    if SYSTEM != "Linux":
        name, variant = {"Darwin": ("METAL", "Metal"), "Windows": ("DX12", "Dx12")}[SYSTEM]
        text = once(text, "wgpu::Backends::VULKAN", f"wgpu::Backends::{name}")
        text = once(text, "wgpu::Backend::Vulkan", f"wgpu::Backend::{variant}")
        text = once(text, "    assert_eq!(info.device_type, wgpu::DeviceType::Cpu);\n", "")
        text = once(text, '    assert!(info.name.to_lowercase().contains("llvmpipe"), "{info:?}");\n', "")
    if SYSTEM == "Darwin":
        # The hosted Mac has no GPU timestamps: report whole-frame time as "gpu" too.
        text = without_timestamps(text)
    return text


def without_timestamps(text):
    def cut(text, start, end, new):
        a = text.index(start)
        return text[:a] + new + text[text.index(end, a) + len(end):]
    text = cut(text, "    assert!(adapter.features().contains(", 'resource gate");\n', "")
    text = once(text, "required_features: wgpu::Features::TIMESTAMP_QUERY", "required_features: wgpu::Features::empty()")
    text = cut(text, "    let queries = device.create_query_set(", "});\n", "")
    text = cut(text, "timestamp_writes:Some(", "}), occlusion_query_set:None", "timestamp_writes:None, occlusion_query_set:None")
    text = once(text, "            enc.resolve_query_set(&queries,0..2,&resolved,0);\n", "")
    text = cut(text, "let gpu_ms=b.checked_sub(a)", ";\n", "let _=(a,b);let gpu_ms=wall_ms;\n")
    return text


def paired(gate, builds, cases, first, run_scene, run_first, title):
    adapters = re.compile(r'GATE_ADAPTER (\S+ "[^"]+")')

    def measure(chosen, variant, cases, root, env, output, label, with_first=True):
        b = chosen[variant]
        text, stats = run_scene(b, label)
        found = set(adapters.findall(text))
        assert len(found) == 1, text[-2000:]
        metrics, raw = {}, {}
        for case, cold, prepare, wall, gpu, segments, vertices, _ in gate.RAW.findall(text):
            raw[case] = {"wall": json.loads(wall), "gpu": json.loads(gpu)}
            assert len(raw[case]["gpu"]) == FRAMES
            metrics[f"{case}/submitted_segments"] = int(segments)
            metrics[f"{case}/submitted_vertices"] = int(vertices)
            for key, values in raw[case].items():
                metrics[f"{case}/{key}_p50_ms"] = gate.percentile(values, .5)
                metrics[f"{case}/{key}_p95_ms"] = gate.percentile(values, .95)
        assert set(raw) == set(cases), (set(raw), cases)
        metrics.update({f"scene_process/{k}": v for k, v in stats.items()})
        for name in first:
            _, stats = run_first(b, name, label)
            metrics.update({f"first/{name}/{k}": v for k, v in stats.items()})
        return {"adapter": found.pop(), "metrics": metrics, "raw": raw}
    gate.measure = measure
    receipt = {"title": title, "system": platform.platform(), "frames": FRAMES,
               "comparisons": {"aa": {}, "ab": {}}, "builds": {k: str(v) for k, v in builds.items()}}
    same = {"base": builds["base"], "candidate": builds["base"]}
    blocks = []
    for _ in range(gate.CALIBRATION_BLOCKS):
        gate.collect_block(same, cases, None, None, OUT, "aa", True, receipt, blocks)
    calibration = gate.calibrate_blocks(blocks)
    failed = gate.run_comparison(builds, cases, None, None, OUT, "ab", True, receipt, calibration)
    result = receipt["comparisons"]["ab"]["summary"]
    receipt["failed"] = failed
    (OUT / "evidence.json").write_text(json.dumps(receipt, indent=1))
    summary(f"### Paired resources, {title}\n\nAdapter: {blocks[0][0]['result']['adapter']}. "
            f"{len(receipt['comparisons']['ab']['runs'])} A/B blocks, {FRAMES} frames each.\n\n"
            "| Metric | A | B | Change | A/A noise | Blocks higher | Verdict |\n|---|---:|---:|---:|---:|---:|---|")
    for metric, v in result.items():
        if "aa_resolution_percent" in v:
            summary(f"| {metric} | {v['baseline']:.3f} | {v['candidate']:.3f} | {v['delta_percent']:+.2f} % | "
                    f"±{v['aa_resolution_percent']:.2f} % | {v['upward_blocks']}/{len(v['blocks'])} | {v['verdict']} |")
    print("CONFIRMED GROWTH:", failed["confirmed"], "\nUNCLEAR:", failed["inconclusive"])


def timing(base, candidate):
    gate = load_gate(base)
    fixed = scene_harness(base)
    builds = {}
    for key, tree in (("base", base), ("candidate", candidate)):
        app = build(tree / RUST, "math-saver-native", f"app-{key}")
        gate.install_harness(tree, fixed)
        scene = build(tree / RUST, "math-saver-resource-gate", f"scene-{key}")
        builds[key] = {"app": app, "scene": scene, "commit": head(tree)}
    setup_linux(base)
    env = {**ENV, "PERF_GATE_CASES": ",".join(CASES_4K), "PERF_GATE_FRAMES": str(FRAMES)}

    def run_first(b, name, label):
        folder = OUT.parent / "lab-frames" / "first"
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        return measured([b["app"], "--profile", folder / "profile", "--capture", folder / "first.ppm",
                         "--capture-frames", "1", *FIRST[name]], folder, ENV, OUT / f"{label}-{name}.log")
    paired(gate, builds, CASES_4K, list(FIRST), lambda b, label: measured([b["scene"]], OUT, env, OUT / f"{label}.log"),
           run_first, f"{SYSTEM}, base {builds['base']['commit'][:8]}, candidate {builds['candidate']['commit'][:8]}")


# ---------------------------------------------------------------- why peak memory jumps
GATE_CASES = ["trefoil-orbit-fhd",
              "tree-orbit-wide",
              "tree-center16",
              "tree-chase3-wide",
              "tree-chase16",
              "map-chase16",
              "tree-center32-wide",
              "tree-chase64",
              "tree-chase64-wide",
              "tree-christmas64"]


def memory(base, candidate):
    """Same scenes as the gate, with glibc's adaptive mmap threshold on and off.

    A fixed threshold returns every freed large block to the system, so the peak no longer
    depends on which freed blocks the heap happens to reuse.
    """
    gate = load_gate(base)
    fixed = scene_harness(base)
    scenes = {}
    for key, tree in (("base", base), ("candidate", candidate)):
        gate.install_harness(tree, fixed)
        scenes[key] = build(tree / RUST, "math-saver-resource-gate", f"scene-{key}")
    setup_linux(base)
    lists = {"all": GATE_CASES, **{c: [c] for c in ("trefoil-orbit-fhd", "tree-orbit-wide")}}
    record = {"base": head(base), "candidate": head(candidate), "rss_mib": {}}
    for malloc, extra in (("adaptive", {}), ("fixed", {"MALLOC_MMAP_THRESHOLD_": "131072"})):
        for name, cases in lists.items():
            env = {**ENV, **extra, "PERF_GATE_CASES": ",".join(cases), "PERF_GATE_FRAMES": "48"}
            values = {"base": [], "candidate": []}
            for i in range(10 if name == "all" else 6):
                for key in (("base", "candidate") if i % 2 == 0 else ("candidate", "base")):
                    _, stats = measured([scenes[key]], OUT, env, OUT / f"{malloc}-{name}-{key}-{i}.log")
                    values[key].append(round(stats["rss_kib"] / 1024, 1))
            record["rss_mib"][f"{malloc}/{name}"] = values
            summary(f"- {malloc}/{name}: base {values['base']} candidate {values['candidate']}")
            (OUT / "memory.json").write_text(json.dumps(record, indent=1))


# ---------------------------------------------------------------- 16-bit arithmetic
FP16_STILLS = {"trefoil-orbit-4k": 1, "tree-center64-4k": 1, "tree-chase64-4k": 24, "trefoil-orbit-fhd": 24,
               "map-chase16": 1, "mercury-center16": 1, "chrome-orbit-fhd": 1, "satin-orbit-fhd": 1,
               "arc-orbit-fhd": 1, "nebula-orbit-fhd": 1}
FP16_CASES = ["trefoil-orbit-4k", "tree-center64-4k", "tree-chase64-4k", "mercury-center16"]


def prepare_fp16(base):
    crate = base / "native/fp16-lab"
    shutil.copytree(HERE / "fp16", crate)
    src = base / RUST
    for name in ("camera.rs", "curve.rs", "trefoil.wgsl"):
        shutil.copy(src / "src" / name, crate / "src" / name)
    shutil.copy(src / "build.rs", crate / "build.rs")
    shutil.copytree(src / "collections", crate / "collections")
    half = (HERE / "fp16/trefoil_f16.wgsl").read_text(encoding="utf-8")
    (crate / "src/trefoil_f16.wgsl").write_text(half, encoding="utf-8")
    wide = half.replace("enable f16;\n", "")
    wide = re.sub(r"\bf16\b", "f32", wide)
    wide = re.sub(r"(\d)h\b", r"\1", wide)
    (crate / "src/control.wgsl").write_text(wide, encoding="utf-8")
    text = (src / "src/gpu.rs").read_text(encoding="utf-8")
    text = text[:text.index("pub async fn request_device(")]
    text = once(text, "use winit::{dpi::PhysicalSize, window::Window};\n", "use crate::egui;\n")
    text = once(text, "entry_point: vertex,", "entry_point: Some(vertex),\ncompilation_options: Default::default(),")
    text = once(text, "entry_point: fragment,", "entry_point: Some(fragment),\ncompilation_options: Default::default(),")
    text = once(text, "multiview: None,", "multiview: None,\ncache: None,")
    text = once(text, 'include_str!("trefoil.wgsl")', "crate::shader_source()")
    (crate / "src/gpu.rs").write_text(text, encoding="utf-8")
    return crate


def fp16(base):
    gate = load_gate(base)
    crate = prepare_fp16(base)
    exe = build(crate, "fp16-lab", "fp16-lab")
    setup_linux(base)
    shutil.copy(crate / "Cargo.lock", OUT / "fp16-Cargo.lock")
    generated = OUT / "generated"
    generated.mkdir(exist_ok=True)
    text = subprocess.run([str(exe), "emit", str(generated)], env=ENV, check=True, text=True, stdout=subprocess.PIPE).stdout
    counts = {p.name: len(re.findall(r"\bhalf\d?\b|\bfloat16_t\d?\b", p.read_text(encoding="utf-8")))
              for p in sorted(generated.glob("*")) if p.suffix in (".metal", ".hlsl")}
    summary(f"### 16-bit arithmetic, {SYSTEM}\n\n```\n{text}\nuses of a 16-bit type in the generated text: {counts}\n```")

    def shader(kind):
        return {**ENV, "LAB_SHADER": kind, "PERF_GATE_CASES": ",".join(FP16_CASES), "PERF_GATE_FRAMES": str(FRAMES)}
    for kind in ("f32", "f16"):
        p = subprocess.run([str(exe), "probe"], env=shader(kind), text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        summary(f"```\nprobe {kind}: exit {p.returncode}\n{p.stdout[-1500:]}\n```")
    if p.returncode:
        summary("**This adapter offers no 16-bit shader arithmetic, so nothing was drawn or timed here.**")
        return
    receipt = {"base": head(base), "system": platform.platform(), "scenes": {}}
    summary(HEADER)
    for name, frames in FP16_STILLS.items():
        shots = {}
        for kind in ("f32", "control", "f16"):
            folder = OUT.parent / "lab-frames" / kind
            shutil.rmtree(folder, ignore_errors=True)
            folder.mkdir(parents=True)
            measured([exe, "capture", name, folder / "f", frames], folder, shader(kind), OUT / f"capture-{name}-{kind}.log")
            shots[kind] = sorted(folder.glob("*.ppm"))
        for kind in ("control", "f16"):
            entry = receipt["scenes"][f"{name}/{kind}"] = {}
            compare_frames(name, shots["f32"], shots[kind], ("f32", kind), entry)
        (OUT / "frames.json").write_text(json.dumps(receipt, indent=1))

    def run_scene(kind, label):
        return measured([exe, "bench"], OUT, shader(kind), OUT / f"{label}.log")
    paired(gate, {"base": "control", "candidate": "f16"}, FP16_CASES, [], run_scene, None,
           f"{SYSTEM}, same code with f32 (A) and f16 (B)")


if __name__ == "__main__":
    trees = [Path(p).resolve() for p in sys.argv[2:]]
    {"pairs": pairs, "timing": timing, "memory": memory, "fp16": fp16}[sys.argv[1]](*trees)
