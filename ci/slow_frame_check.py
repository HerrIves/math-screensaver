"""Diagnosis only, never merged: do slow frames in tree-orbit-wide depend on the revision?

Rule fixed before the first run: an effect counts only if, on BOTH runners, the
median paired p95 change is above 4% with a two-sided sign test below 0.01,
while the same base binary under a second label shows no such change.
"""
import math, os, shutil, statistics as st, sys, tempfile
from pathlib import Path

sys.path.insert(0, sys.argv[1])
import perf_gate as g

REVISIONS = {"base": "b5698d192b0d620f2d2312910e6d2ae4407ffd3e",
             "previous": "9c43d5223799aa15308fdb2508c71c630dbf40af",
             "current": "d080d1e6ae3559b425e0ba6cd3814b38711c31fe"}
CASES = ["trefoil-orbit-fhd", "tree-orbit-wide"]
ROUNDS = 30

os.sched_setaffinity(0, set(sorted(os.sched_getaffinity(0))[:2]))
icd = g.discover_lavapipe_icd()
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp).resolve()
    (root / "xdg").mkdir(mode=0o700)
    env = {**os.environ, "CARGO_TARGET_DIR": str(root / "target"), "CARGO_BUILD_JOBS": "2",
           "WGPU_BACKEND": "vulkan", "VK_DRIVER_FILES": str(icd), "VK_ICD_FILENAMES": str(icd),
           "LP_NUM_THREADS": "2", "XDG_RUNTIME_DIR": str(root / "xdg"), "LC_ALL": "C",
           "PERF_GATE_CASES": ",".join(CASES), "PERF_GATE_FRAMES": str(g.FRAMES)}
    fixed = (Path(sys.argv[1]) / "perf_gate_harness.rs").read_text()
    builds = {k: g.build(Path.cwd(), v, root, fixed, env) for k, v in REVISIONS.items()}
    again = root / "base-again-scene"
    shutil.copy2(builds["base"]["scene"], again)
    builds["base_again"] = {**builds["base"], "scene": again}
    names = ["base", "previous", "current", "base_again"]
    rows = []
    for r in range(ROUNDS):
        order = names[r % 4:] + names[:r % 4]
        if r // 4 % 2:
            order.reverse()
        row = {}
        for n in order:
            text, _ = g.timed([str(builds[n]["scene"])], builds[n]["tree"] / g.RUST, env, root / "log.txt")
            row[n] = g.parse_scene(text, CASES)["metrics"]
        rows.append(row)
        print("ROUND", r, " ".join(f"{n}={row[n]['tree-orbit-wide/gpu_p50_ms']:.1f}/{row[n]['tree-orbit-wide/gpu_p95_ms']:.1f}" for n in names), flush=True)
for case in CASES:
    for metric in ("gpu_p50_ms", "gpu_p95_ms"):
        key = f"{case}/{metric}"
        for n in names[1:]:
            change = [row[n][key] / row["base"][key] - 1 for row in rows]
            up = sum(c > 0 for c in change)
            tail = min(up, ROUNDS - up)
            p = min(1, 2 * sum(math.comb(ROUNDS, k) for k in range(tail + 1)) / 2 ** ROUNDS)
            print(f"RESULT {key} {n}: median change {100 * st.median(change):+.2f}%, slower in {up} of {ROUNDS}, sign test p={p:.4f}")
