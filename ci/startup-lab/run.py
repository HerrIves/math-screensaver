"""Laboratory, not for merging: where does the first image of 36db7f1 lose time and memory?

run.py marks|pairs OUT      Uses the build, environment and timer of the trusted gate of 8a0c76c.
"""
import importlib.util, json, os, re, shutil, statistics as st, subprocess, sys, tempfile, hashlib
from pathlib import Path

MAIN, CAND = "8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1", "36db7f1da9ed4ae06ec34161ff066d96dddd4e26"
mode, out, repo = sys.argv[1], Path(sys.argv[2]).resolve(), Path.cwd()
out.mkdir(parents=True, exist_ok=True)
show = lambda p: subprocess.check_output(["git", "show", f"{MAIN}:{p}"], text=True)
(out / "trusted_gate.py").write_text(show("ci/perf_gate.py"))
spec = importlib.util.spec_from_file_location("trusted_gate", out / "trusted_gate.py")
gate = importlib.util.module_from_spec(spec); spec.loader.exec_module(gate)
run = lambda *a, **k: subprocess.check_call([str(x) for x in a], **k)
icd = gate.discover_lavapipe_icd()
runtime = out / "runtime"; runtime.mkdir(mode=0o700, exist_ok=True)
env = {**os.environ, "CARGO_TARGET_DIR": str(out / "target"), "WGPU_BACKEND": "vulkan", "VK_DRIVER_FILES": str(icd),
       "VK_ICD_FILENAMES": str(icd), "LP_NUM_THREADS": str(len(os.sched_getaffinity(0))), "XDG_RUNTIME_DIR": str(runtime), "LC_ALL": "C"}


def variant(name, ref, *patches):
    tree = out / "src" / name
    run("git", "worktree", "add", "--detach", "-f", tree, ref)
    if patches:
        run(sys.executable, repo / "ci/startup-lab/patch.py", tree, *patches)
        run("git", "-C", tree, "-c", "user.name=lab", "-c", "user.email=lab@example.invalid", "commit", "-qam", "lab " + name)
    return subprocess.check_output(["git", "-C", str(tree), "rev-parse", "HEAD"], text=True).strip()


def app(name, ref, *patches):
    variant(name, ref, *patches)
    run("cargo", "+1.101.0", "build", "--release", "--locked", "--bin", "math-saver-native", cwd=out / "src" / name / gate.RUST, env=env)
    exe = out / f"{name}-app"
    shutil.copy2(out / "target/release/math-saver-native", exe)
    return exe


def first(exe, image, cwd, extra=None):
    with tempfile.TemporaryDirectory(dir=out) as folder:
        f = Path(folder); picture = f / "first.ppm"
        text, stats = gate.timed([str(exe), "--profile", str(f / "profile"), "--capture", str(picture), "--capture-frames", "1", *gate.FIRST[image]],
                                 cwd, {**env, **(extra or {})}, f / "log")
        return text, {**stats, "sha": hashlib.sha256(picture.read_bytes()).hexdigest()[:12]}


med = lambda v: st.median(v)
if mode == "marks":
    exes = {"main": app("main", MAIN, "marks"), "cand": app("cand", CAND, "marks"), "all": app("all", CAND, "all", "marks")}
    cwd = out / "src/cand" / gate.RUST
    print("CPU", subprocess.check_output("lscpu | grep 'Model name'", shell=True, text=True).strip(), "| mesa", subprocess.check_output("dpkg -l mesa-vulkan-drivers | tail -1", shell=True, text=True).split()[2])
    for cache in ("default", "off"):
        extra = {"MESA_SHADER_CACHE_DISABLE": "true"} if cache == "off" else {}
        for image in gate.FIRST:
            rows = {k: [] for k in exes}; total = {k: [] for k in exes}
            for n in range(11):
                for k in list(exes)[:: 1 if n % 2 else -1]:
                    text, s = first(exes[k], image, cwd, extra)
                    if n:  # the first round only fills the cache
                        rows[k].append({a: tuple(map(float, b)) for a, *b in re.findall(r"^LAB\|([^|]+)\|([\d.-]+)\|([\d.-]+)\|(\d+)\|(\d+)$", text, re.M)}); total[k].append(s)
            print(f"\n### {image} cache={cache}: wall ms / cpu ms / VmRSS MiB after the stage")
            for stage in rows["cand"][0]:
                cells = []
                for k in exes:
                    r = [x[stage] for x in rows[k] if stage in x]
                    cells.append(f"{k} {med([a[0] for a in r]):7.1f} {med([a[1] for a in r]):7.1f} {med([a[2] for a in r])/1024:6.1f}" if r else f"{k} {'-':>22}")
                print(f"STAGE {stage:14} " + " | ".join(cells))
            for k in exes:
                print(f"TOTAL {k:5} wall {1e3*med([x['wall_seconds'] for x in total[k]]):.0f} ms cpu {1e3*med([x['cpu_seconds'] for x in total[k]]):.0f} ms rss {med([x['rss_kib'] for x in total[k]])/1024:.1f} MiB pictures {sorted({x['sha'] for x in total[k]})}", flush=True)
    # Which part of the fragment program costs what: the same executable reads a changed shader file.
    full = (out / "src/cand" / gate.RUST / "src/trefoil.wgsl").read_text()
    body = {}
    for m in re.finditer(r"^fn (\w+)\((?:[^)]|\n)*?\)\s*->\s*vec3<f32>\s*\{\n", full, re.M):
        end = full.index("\n}\n", m.end())
        body[m.group(1)] = (m.end(), end)
    stub = lambda names: "".join(_cut(full, names))
    def _cut(text, names):
        at = 0
        for a, b in sorted(body[n] for n in names):
            yield text[at:a] + "    return vec3<f32>(0.0);"; at = b
        yield text[at:]
    groups = {"neon": ["shade_neon_material"], "gold": ["shade_gold_material"], "silver": ["shade_silver_material"], "stardust": ["shade_stardust_material"],
              "arrow": ["shade_yellow_arrow"], "fire": ["shade_physical_fire"], "water": ["shade_water"], "wind": ["shade_wind_material"], "electric": ["shade_electric"],
              "new year+festive stars": ["new_year_spark_burst", "festive_glint_burst"]}
    files = {"full": full, **{"without " + k: stub(v) for k, v in groups.items()}, "without all of these": stub([n for v in groups.values() for n in v])}
    (out / "wgsl").mkdir()
    for k, t in files.items():
        (out / "wgsl" / (k.replace(" ", "_") + ".wgsl")).write_text(t)
    data = {k: [] for k in files}
    for n in range(9):
        for k in list(files)[:: 1 if n % 2 else -1]:
            text, s = first(exes["cand"], "fhd-orbit", cwd, {"MESA_SHADER_CACHE_DISABLE": "true", "LAB_WGSL": str(out / "wgsl" / (k.replace(" ", "_") + ".wgsl"))})
            r = {a: float(b) for a, b in re.findall(r"^LAB\|([^|]+)\|([\d.-]+)\|", text, re.M)}
            data[k].append((r["naga"], r["core"], r["compact"], r["4 frames"] + r["gpu finished"], 1e3 * s["wall_seconds"], s["rss_kib"] / 1024))
    print("\n### parts of the fragment program, cache off, fhd-orbit: naga / core / compact / frames / whole wall ms / peak MiB")
    for k, v in data.items():
        print(f"PART {k:28} " + " ".join(f"{med(c):7.1f}" for c in zip(*v)))
elif mode == "pairs":
    builds = {k: gate.build(repo, variant(k, *a), out / "trees", show("ci/perf_gate_harness.rs"), env) for k, a in
              {"main": (MAIN,), "cand": (CAND,), "min": (CAND, "min"), "all": (CAND, "all"), "par": (CAND, "par")}.items() if (out / "trees").mkdir(exist_ok=True) is None}
    data = {}
    for n in range(12):
        for k in list(builds)[:: 1 if n % 2 else -1]:
            for image in gate.FIRST:
                _, s = first(builds[k]["app"], image, builds[k]["tree"] / gate.RUST)
                if n:
                    data.setdefault((image, k), []).append(s)
    for image in gate.FIRST:
        for m, f in (("wall_seconds", 1e3), ("cpu_seconds", 1e3), ("rss_kib", 1 / 1024)):
            base = [x[m] for x in data[image, "main"]]
            print(f"FIRST {image:12} {m:13} " + " | ".join(f"{k} {f*med([x[m] for x in data[image, k]]):6.1f} ({100*(med([x[m]/b for x, b in zip(data[image, k], base)])-1):+5.1f}%)" for k in builds))
        print("PICTURES", image, {k: sorted({x["sha"] for x in data[image, k]}) for k in builds}, flush=True)
    cases = [c for c in gate.capabilities(repo, CAND) if c in gate.capabilities(repo, MAIN)]
    env2 = {**env, "PERF_GATE_CASES": ",".join(cases), "PERF_GATE_FRAMES": str(gate.FRAMES)}
    scene = {}
    for n in range(4):
        for k in list(builds)[:: 1 if n % 2 else -1]:
            text, s = gate.timed([str(builds[k]["scene"])], builds[k]["tree"] / gate.RUST, env2, out / f"{k}{n}.log")
            r = gate.parse_scene(text, cases, specialized=builds[k]["specialized_ribbon"])
            scene.setdefault(k, []).append({**{"process/" + a: b for a, b in s.items()}, **r["metrics"], "waits": sum(sum(p["compilation_waits_ms"]) for p in r["programs"].values())})
    keys = [m for m in scene["cand"][0] if m.startswith("process/") or m.endswith(("wall_p50_ms", "gpu_p50_ms", "submitted_vertices")) or m == "waits"]
    for m in keys:
        base = [x[m] for x in scene["main"]]
        print(f"SCENE {m:38} " + " | ".join(f"{k} {med([x[m] for x in scene[k]]):.2f} ({100*(med([x[m]/b for x, b in zip(scene[k], base)])-1):+.1f}%)" if all(base) else f"{k} {med([x[m] for x in scene[k]]):.0f}" for k in builds))
else:  # base157: how much of the growth is already in #157, without specialization
    P157 = "921d03ca86e2522958efc05bf20fb42b232ce95a"
    (out / "trees").mkdir(exist_ok=True)
    builds = {k: gate.build(repo, variant(k, *a), out / "trees", show("ci/perf_gate_harness.rs"), env) for k, a in
              {"main": (MAIN,), "157": (P157,), "157min": (P157, "min"), "cand": (CAND,), "min": (CAND, "min")}.items()}
    data = {}
    for n in range(12):
        for k in list(builds)[:: 1 if n % 2 else -1]:
            _, s = first(builds[k]["app"], "fhd-chase16", builds[k]["tree"] / gate.RUST)
            if n:
                data.setdefault(k, []).append(s)
    for m, f in (("wall_seconds", 1e3), ("cpu_seconds", 1e3), ("rss_kib", 1 / 1024)):
        print(f"FIRST fhd-chase16 {m:13} " + " | ".join(f"{k} {f*med([x[m] for x in data[k]]):.1f} ({100*(med([x[m]/b[m] for x, b in zip(data[k], data['main'])])-1):+.1f}%)" for k in builds))
    print("PICTURES", {k: sorted({x["sha"] for x in data[k]}) for k in builds}, flush=True)
    for cases, arenas in ((gate.COMMON[:1], None), (gate.COMMON + gate.EXTREME, None), (gate.COMMON + gate.EXTREME, "1")):
        e = {**env, "PERF_GATE_CASES": ",".join(cases), "PERF_GATE_FRAMES": str(gate.FRAMES), **({"MALLOC_ARENA_MAX": arenas} if arenas else {})}
        rows = {}
        for n in range(4):
            for k in list(builds)[:: 1 if n % 2 else -1]:
                rows.setdefault(k, []).append(gate.timed([str(builds[k]["scene"])], builds[k]["tree"] / gate.RUST, e, out / f"{k}.log")[1])
        for m, f in (("cpu_seconds", 1), ("rss_kib", 1 / 1024)):
            print(f"SCENE scenes={len(cases)} arenas={arenas} {m:12} " + " | ".join(f"{k} {f*med([x[m] for x in rows[k]]):.1f} ({100*(med([x[m]/b[m] for x, b in zip(rows[k], rows['main'])])-1):+.1f}%)" for k in builds), flush=True)
