#!/usr/bin/env python3
"""Supplemental same-binary A/A then A/B cost of the new discharge overlay.
Run on a signed native lavapipe Vulkan environment with pinned Rust 1.101.0.
Does not replace or relax either required repository gate; geometry additions
are deliberately reported as absolute counts, not compared as regressions.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "ci"))
import perf_gate as gate

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--out", type=Path, required=True)
parser.add_argument("--affinity", default=",".join(map(str, sorted(os.sched_getaffinity(0))[:2])))
parser.add_argument("--target-dir", type=Path)
parser.add_argument("--frames", type=int, default=120, choices=[30, 60, 120])
args = parser.parse_args()
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)
cases = {
    "fork-orbit": ("Trefoil", "Orbit", 1., 1920, 1080, "ElectricFork"),
    "gap-orbit": ("Trefoil", "Orbit", 1., 1920, 1080, "ElectricGap"),
    "fork-center16": ("Trefoil", "Center", 16., 1920, 1080, "ElectricFork"),
    "gap-chase3": ("Trefoil", "Chase", 3., 1280, 720, "ElectricGap"),
    "fork-center64": ("Trefoil", "Center", 64., 1280, 720, "ElectricFork"),
}
source = ROOT / "native/rust-prototype"
target = (args.target_dir or out / "target").resolve()
env = dict(os.environ, CARGO_TARGET_DIR=str(target), WGPU_BACKEND="vulkan",
           PERF_GATE_CASES=",".join(cases), PERF_GATE_FRAMES=str(args.frames),
           LP_NUM_THREADS="2")

def prepare_harness(tree):
    src = tree / "native/rust-prototype/src"
    h = (ROOT / "ci/perf_gate_harness.rs").read_text()
    h = h.replace("            __CHRISTMAS_CASE__", "\n".join(
        f'            "{name}" => ("{curve}", Follow::{follow}, {zoom:.1f}, {w},{height}, '
        f'Palette::{palette}, PointEffect::Comet, 165.),'
        for name, (curve, follow, zoom, w, height, palette) in cases.items()))
    h = h.replace("let mut scene = SceneGpu::new(&device,format);",
        'let mut scene = SceneGpu::new(&device,format);\n'
        '        if std::env::var("ELECTRIC_BENCH_ACTIVE").unwrap()=="1" {\n'
        '            scene.prepare_electric_pipeline(&device,palette);\n'
        '        }')
    h = h.replace("__GEOMETRY__", """
        let n=if scene.packed_enabled {u64::from(scene.packed_count)+1}
            else {scene.ranges.iter().map(|r|u64::from(r.end-r.start)).sum()};
        let v=n*if scene.indexed_enabled {4}else{6};
        let e=scene.electric.as_ref().map_or(0,|x|u64::from(x.draw_edges));
        (n+e,v+e*6)
    """)
    (src / "electric_bench.rs").write_text(h)
    p = src / "gpu.rs"
    p.write_text(p.read_text()+'\n#[path = "electric_bench.rs"]\nmod electric_bench;\n'
        'pub(crate) fn electric_bench_entry() { electric_bench::performance_gate_render(); }\n')
    p = src / "bin/electric-bench.rs"
    p.parent.mkdir(exist_ok=True)
    p.write_text('#![allow(dead_code)]\n#[path="../camera.rs"]mod camera;\n'
        '#[path="../curve.rs"]mod curve;\n#[path="../gpu.rs"]mod gpu;\n'
        'fn main(){gpu::electric_bench_entry();}\n')

def run(active, label, binary):
    result_path = out / (label + ".log")
    with result_path.open("w") as log:
        begin = time.monotonic()
        proc = subprocess.Popen(["taskset", "-c", args.affinity, str(binary)],
            stdout=log, stderr=subprocess.STDOUT,
            env=dict(env, ELECTRIC_BENCH_ACTIVE="1" if active else "0"))
        _, status, usage = os.wait4(proc.pid, 0)
        elapsed = time.monotonic() - begin
        proc.returncode = os.waitstatus_to_exitcode(status)
        assert proc.returncode == 0, (label, proc.returncode, result_path)
    raw = result_path.read_text()
    adapter = gate.ADAPTER.findall(raw)
    assert len(adapter) == 1
    metrics = {}
    geometry = {}
    for case, cold, prepare, wall, gpu, submitted, vertices, total in gate.RAW.findall(raw):
        for key, values in (("prepare", prepare), ("wall", wall), ("gpu", gpu)):
            seq = json.loads(values)
            assert len(seq) == args.frames
            for pct in (.5, .95):
                metrics[f"{case}/{key}_p{int(pct*100)}_ms"] = gate.percentile(seq, pct)
        metrics[f"{case}/cold_prepare_ms"] = float(cold)
        geometry[case] = [int(submitted), int(vertices), int(total)]
    assert len(geometry) == len(cases)
    metrics.update({"scene_process/cpu_seconds": usage.ru_utime+usage.ru_stime,
                    "scene_process/wall_seconds": elapsed,
                    "scene_process/rss_kib": usage.ru_maxrss})
    (out / (label+".geometry.json")).write_text(json.dumps(geometry, indent=2))
    return {"adapter": adapter[0], "metrics": metrics}, geometry

def collect(phase, n, binary, current=()):
    blocks = list(current)
    for i in range(len(blocks), n):
        block = []
        for j, label in enumerate(gate.block_order(i)):
            activated = phase == "AB" and label == "candidate"
            result, geometry = run(activated, f"{phase}-{i}-{j}-{label}", binary)
            block.append({"variant": label, "result": result, "geometry": geometry})
        blocks.append(block)
        (out / f"{phase}-raw.json").write_text(json.dumps(blocks, indent=2))
        print(phase, i, flush=True)
    return blocks

# Keep all modifications outside the source checkout.
with tempfile.TemporaryDirectory(prefix="r125-bench-") as temp:
    tree = Path(temp)
    shutil.copytree(ROOT / "collections", tree / "collections")
    shutil.copytree(source, tree / "native/rust-prototype", ignore=shutil.ignore_patterns("target"))
    prepare_harness(tree)
    with (out / "build.log").open("w") as log:
        subprocess.run(["cargo", "+1.101.0", "build", "--release", "--locked", "--bin", "electric-bench"],
            cwd=tree / "native/rust-prototype", env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    binary = target / "release/electric-bench"
    aa = collect("AA", 3, binary)
    ab = collect("AB", 5, binary)
    calibration = gate.calibrate_blocks(aa)
    summary = gate.compare_calibrated(ab, calibration)
    counts = {}
    for name in cases:
        counts[name] = {variant: sorted({tuple(run["geometry"][name])
            for block in ab for run in block if run["variant"] == variant})
            for variant in ["base", "candidate"]}
    receipt = {"cases": cases, "frames": args.frames, "affinity": args.affinity,
               "measure": "same new palette, overlay disabled vs enabled; software GPU timestamps; no physical watts",
               "calibration": calibration, "summary": summary, "geometry": counts}
    (out / "targeted-receipt.json").write_text(json.dumps(receipt, indent=2))
    for k, v in summary.items():
        if "gpu_p50" in k or k.startswith("scene_process") or "regression" in v["verdict"]:
            print(k, round(v["delta_percent"], 2), v["verdict"])
    for k, v in counts.items():
        print(k, v)
