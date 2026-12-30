"""Laboratory, not for merging: the two confirmed blockers of gate run 52792913148.

run.py steady|parts|first|final|plain OUT     Build, environment, scene and timer come from the trusted gate of 8a0c76c.
"""
import hashlib, importlib.util, json, math, os, re, shutil, statistics as st, subprocess, sys, tempfile, time
from pathlib import Path

REF = {"main": "8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1", "d87": "d87f75927dfc8342beb7b28834851377d907c435",
       "d9": "d9ed2ec823af975179e683c6e0badd398e3a687a"}
CASE = "tree-chase3-wide"
mode, out, repo = sys.argv[1], Path(sys.argv[2]).resolve(), Path.cwd()
(out / "trees").mkdir(parents=True, exist_ok=True); (out / "raw").mkdir()
show = lambda p: subprocess.check_output(["git", "show", f"{REF['main']}:{p}"], text=True)
assert show("ci/perf_gate.py") == subprocess.check_output(["git", "show", f"{REF['d9']}:ci/perf_gate.py"], text=True), "the gate itself differs"
(out / "trusted_gate.py").write_text(show("ci/perf_gate.py"))
spec = importlib.util.spec_from_file_location("trusted_gate", out / "trusted_gate.py")
gate = importlib.util.module_from_spec(spec); spec.loader.exec_module(gate)
run = lambda *a, **k: subprocess.check_call([str(x) for x in a], **k)
icd = gate.discover_lavapipe_icd()
runtime = out / "runtime"; runtime.mkdir(mode=0o700)
env = {**os.environ, "CARGO_TARGET_DIR": str(out / "target"), "WGPU_BACKEND": "vulkan", "VK_DRIVER_FILES": str(icd),
       "VK_ICD_FILENAMES": str(icd), "LP_NUM_THREADS": str(len(os.sched_getaffinity(0))), "XDG_RUNTIME_DIR": str(runtime), "LC_ALL": "C"}
med = st.median
print("CPU", subprocess.check_output("lscpu | grep 'Model name'", shell=True, text=True).strip(), "| threads", env["LP_NUM_THREADS"],
      "| mesa", subprocess.check_output("dpkg -l mesa-vulkan-drivers | tail -1", shell=True, text=True).split()[2], flush=True)


if mode == "final" and "EPYC" not in open("/proc/cpuinfo").read():
    print("RESULT skipped: this machine has no EPYC processor"); sys.exit()


def variant(name, ref, *patches):
    if not patches:
        return ref
    tree = out / "src" / name
    if tree.exists():  # built before in this job
        return subprocess.check_output(["git", "-C", str(tree), "rev-parse", "HEAD"], text=True).strip()
    run("git", "worktree", "add", "--detach", "-f", tree, ref)
    run(sys.executable, "-B", repo / "ci/blockers-lab/patch.py", tree, *patches)
    run("git", "-C", tree, "-c", "user.name=lab", "-c", "user.email=lab@example.invalid", "commit", "-qam", "lab " + name)
    return subprocess.check_output(["git", "-C", str(tree), "rev-parse", "HEAD"], text=True).strip()


def swap(text, old, new):
    assert text.count(old) == 1, (text.count(old), old)
    return text.replace(old, new)


def harness():
    """The gate's own harness plus switches that are off by default."""
    h = show("ci/perf_gate_harness.rs")
    # Control: the same executable compiles the special program, waits for it, but draws with the shared one.
    h = swap(h, "    let count = if specialized.is_some()", "    let specialized = if lab(\"SHARED\") { None } else { specialized };\n    let count = if specialized.is_some()")
    h = swap(h, "required_features: wgpu::Features::TIMESTAMP_QUERY,",
             "required_features: if lab(\"STATS\") { wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::PIPELINE_STATISTICS_QUERY } else { wgpu::Features::TIMESTAMP_QUERY },")
    h = swap(h, "    for id in ids.split(',') {\n", '''    let kinds = wgpu::PipelineStatisticsTypes::VERTEX_SHADER_INVOCATIONS | wgpu::PipelineStatisticsTypes::CLIPPER_INVOCATIONS
        | wgpu::PipelineStatisticsTypes::CLIPPER_PRIMITIVES_OUT | wgpu::PipelineStatisticsTypes::FRAGMENT_SHADER_INVOCATIONS;
    let stats = lab("STATS").then(|| {
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage, mapped_at_creation: false });
        (device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::PipelineStatistics(kinds), count: 1 }),
         buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC), buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ))
    });
    let hold: Option<u32> = std::env::var("LAB_HOLD").ok().map(|v| v.parse().unwrap());
    for id in ids.split(',') {
        let mut segments = Vec::new();
''')
    # Hold: every measured frame shows the content of frame N, so that time and content can be told apart.
    h = swap(h, "let elapsed = f64::from(i)/60.;", "let elapsed = f64::from(match hold { Some(n) if i>=8 => n, Some(n) => n-8+i, None => i })/60.;")
    h = swap(h, "            let prepare = begin.elapsed()", "            if lab(\"RIBBON\") { scene.head_count=0; scene.ambient_count=0; }\n            let prepare = begin.elapsed()")
    h = swap(h, "                scene.paint(&mut pass,vp);\n", '''                // A picture of one pixel: vertex program and clipping stay, nearly no fragments.
                if lab("VERTICES") { pass.set_scissor_rect(0,0,1,1); }
                if let Some(s) = &stats { pass.begin_pipeline_statistics_query(&s.0,0); }
                scene.paint(&mut pass,vp);
                if stats.is_some() { pass.end_pipeline_statistics_query(); }
''')
    h = swap(h, "            queue.submit(Some(enc.finish()));\n", "            if let Some(s) = &stats { enc.resolve_query_set(&s.0,0..1,&s.1,0); enc.copy_buffer_to_buffer(&s.1,0,&s.2,0,32); }\n            queue.submit(Some(enc.finish()));\n")
    h = swap(h, "                let (s,v)=submitted_geometry(&scene);\n", '''                let (s,v)=submitted_geometry(&scene);
                segments.push(s);
                if let Some(q) = &stats {
                    q.2.slice(..).map_async(wgpu::MapMode::Read,|r|r.unwrap());
                    device.poll(wgpu::Maintain::Wait);
                    let data: Vec<u64> = q.2.slice(..).get_mapped_range().chunks_exact(8).map(|b|u64::from_ne_bytes(b.try_into().unwrap())).collect();
                    q.2.unmap();
                    eprintln!("LAB_STATS {id} frame={} vertices={} clip_in={} clip_out={} fragments={}",i-8,data[0],data[1],data[2],data[3]);
                }
''')
    h = swap(h, '        eprintln!("GATE_PROGRAM ', '        eprintln!("LAB_SEGMENTS {id} {segments:?}");\n        eprintln!("GATE_PROGRAM ')
    return h + '''
fn lab(name: &str) -> bool {
    static ON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ON.get_or_init(|| std::env::var("LAB_ON").unwrap_or_default()).split(',').any(|v| v == name)
}
'''


def process(args, cwd, e):
    """Like the gate's timer, but processor time without its 10 ms steps."""
    with tempfile.TemporaryFile(dir=out) as f:
        at = time.monotonic(); p = subprocess.Popen([str(a) for a in args], cwd=cwd, env=e, stdout=f, stderr=f)
        _, status, use = os.wait4(p.pid, 0); wall = time.monotonic() - at; p.returncode = status
        f.seek(0); text = f.read().decode()
    assert status == 0, text[-3000:]
    return text, {"wall": 1e3 * wall, "cpu": 1e3 * (use.ru_utime + use.ru_stime), "user": 1e3 * use.ru_utime, "sys": 1e3 * use.ru_stime, "rss": use.ru_maxrss / 1024}


def scene(builds, config, cases, on="", hold=None, tag=""):
    name, shared = config
    e = {**env, "PERF_GATE_CASES": ",".join(cases), "PERF_GATE_FRAMES": str(gate.FRAMES), "LAB_ON": ",".join(x for x in (on, "SHARED" if shared else "") if x),
         **({"LAB_HOLD": str(hold)} if hold else {})}
    b = builds[name]
    text, _ = process([b["scene"]], b["tree"] / gate.RUST, e)
    (out / "raw" / f"{tag}.log").write_text(text)
    rows = {}
    for case, cold, prep, wall, gpu, s, v, total in gate.RAW.findall(text):
        rows[case] = {"gpu": json.loads(gpu), "wall": json.loads(wall), "prepare": json.loads(prep), "geometry": f"{s}/{v}/{total}"}
    for case, used, total, waits in gate.PROGRAM.findall(text):
        rows[case]["programs"] = f"{used}/{total}"; rows[case]["waits"] = json.loads(waits)
    for case, seg in re.findall(r"^LAB_SEGMENTS (\S+) (\[.*\])$", text, re.M):
        rows[case]["segments"] = json.loads(seg)
    rows["text"] = text
    return rows


pct = lambda a, b: f"{100 * (a / b - 1):+.2f}%"


def report(title, data, configs, case, raw=False):
    """data[config] = runs of one case. Pairs are runs of the same round."""
    print(f"\n### {title}: {case}, {len(data[configs[0]])} rounds, GPU ms")
    base = data[configs[0]]
    for c in configs:
        r = data[c]; row = []
        for metric in ("gpu", "wall"):
            for q in (0.5, 0.95):
                v = [gate.percentile(x[metric], q) for x in r]; b = [gate.percentile(x[metric], q) for x in base]
                d = [100 * (x / y - 1) for x, y in zip(v, b)]
                row.append(f"{metric} p{int(100 * q)} {med(v):6.2f} {med(d):+5.2f}% [{min(d):+.1f}..{max(d):+.1f}]")
        print(f"RESULT {c:12} " + " | ".join(row) + f" | programs {sorted({x['programs'] for x in r})} geometry {sorted({x['geometry'] for x in r})}")
    frames = {c: [med([x["gpu"][i] for x in data[c]]) for i in range(gate.FRAMES)] for c in configs}
    for c in configs:
        d = [a - b for a, b in zip(frames[c], frames[configs[0]])]
        print(f"FRAMES {c:12} difference in ms, frames in groups of 8: " + " ".join(f"{med(d[k:k + 8]):+6.2f}" for k in range(0, gate.FRAMES, 8)))
    if raw:
        for c in configs:
            print(f"RAWFRAMES {c} median GPU ms per frame " + " ".join(f"{v:.2f}" for v in frames[c]))
    sys.stdout.flush()


if mode == "final":
    # Material 0 is what all three first images and the steady scene draw. The other two values stay run-time ones.
    env["LAB_CONST"] = "0.0 p.tint.w p.camera.z"
    want = {"main": (REF["main"],), "d9": (REF["d9"],), "vsconst": (REF["d9"], "vsconst"), "nokeep": (REF["d9"], "nokeep"), "both": (REF["d9"], "vsconst", "nokeep"), "constcore": (REF["d9"], "constcore")}
    builds = {k: gate.build(repo, variant(k, *a), out / "trees", harness(), env) for k, a in want.items()}
    configs = {"main": ("main", 0), "main again": ("main", 0), "d9": ("d9", 0), "vsconst": ("vsconst", 0), "nokeep": ("nokeep", 0), "both": ("both", 0), "d9 shared": ("d9", 1), "sh.constcore": ("constcore", 1)}
    names = list(configs)
    for title, case, on in (("whole scene", CASE, ""), ("one pixel visible (vertex work)", CASE, "VERTICES"), ("whole scene", "trefoil-orbit-fhd", "")):
        data = {}
        for n in range(8):
            order = names[n % len(names):] + names[:n % len(names)]
            for k in order if n % 2 else order[::-1]:
                data.setdefault(k, []).append(scene(builds, configs[k], [case], on, None, f"final-{case}-{on}-{n}-{k.replace(' ', '_')}")[case])
        report(title, data, names, case, raw=not on)
if mode in ("steady", "parts"):
    want = {"main": (REF["main"],), "d87": (REF["d87"],), "d9": (REF["d9"],)}
    if mode == "parts":
        want = {"main": (REF["main"],), "d9": (REF["d9"],), "d9vsconst": (REF["d9"], "vsconst")}
    builds = {k: gate.build(repo, variant(k, *a), out / "trees", harness(), env) for k, a in want.items()}
    configs = {"main": ("main", 0), "main again": ("main", 0), **{k: (k, 0) for k in builds if k != "main"}, "d9 shared": ("d9", 1)}
    names = list(configs)
    if mode == "steady":  # exactly the process of the gate: all scenes, its order, its frames
        cases = [c for c in gate.capabilities(repo, REF["d9"]) if c in gate.capabilities(repo, REF["main"])]
        data = {}
        for n in range(8):
            for k in names[n % len(names):] + names[:n % len(names)] if n % 2 else (names[n % len(names):] + names[:n % len(names)])[::-1]:
                for case, r in scene(builds, configs[k], cases, tag=f"steady-{n}-{k.replace(' ', '_')}").items():
                    if case != "text":
                        data.setdefault(case, {}).setdefault(k, []).append(r)
        report("process of the gate", data[CASE], names, CASE, raw=True)
        for case in cases:
            if case != CASE:
                report("other scenes", data[case], names, case)
        (out / "raw/steady.json").write_text(json.dumps(data))
    else:
        for k in names:
            if k != "main again":
                r = scene(builds, configs[k], [CASE], on="STATS", tag=f"stats-{k.replace(' ', '_')}")
                rows = re.findall(r"^LAB_STATS \S+ frame=(\d+) vertices=(\d+) clip_in=(\d+) clip_out=(\d+) fragments=(\d+)$", r["text"], re.M)
                assert len(rows) == gate.FRAMES
                print(f"COUNT {k:12} programs {r[CASE]['programs']} " + " ".join(f"f{f}: seg {r[CASE]['segments'][int(f)]} vs {v} clip {a}->{b} frag {x};" for f, v, a, b, x in rows[::8] + rows[-1:]), flush=True)
        for title, on, hold in (("whole scene", "", None), ("one pixel visible (vertex work)", "VERTICES", None), ("ribbon without stars", "RIBBON", None),
                                ("content of frame 10 in every frame", "", 10), ("content of frame 50 in every frame", "", 50)):
            data = {}
            for n in range(8):
                order = names[n % len(names):] + names[:n % len(names)]
                for k in order if n % 2 else order[::-1]:
                    data.setdefault(k, []).append(scene(builds, configs[k], [CASE], on, hold, f"{(on or 'full').lower()}{hold or ''}-{n}-{k.replace(' ', '_')}")[CASE])
            report(title, data, names, CASE)
if mode in ("first", "final", "plain"):
    def app(name, ref, *patches):
        commit = variant(name, ref, *patches)
        tree = out / "src" / name
        if not patches and not tree.exists():
            run("git", "worktree", "add", "--detach", "-f", tree, ref)
        run("cargo", "+1.101.0", "build", "--release", "--locked", "--bin", "math-saver-native", cwd=tree / gate.RUST, env=env)
        exe = out / f"{name}-app"; shutil.copy2(out / "target/release/math-saver-native", exe)
        print("BUILD", name, commit, flush=True)
        return exe
    want = {"main": (REF["main"],), "d87": (REF["d87"],), "d9": (REF["d9"],), "d9split": (REF["d9"], "split")}
    if mode == "final":
        want = {"main": (REF["main"],), "d9": (REF["d9"],), "constcore": (REF["d9"], "constcore")}
    if mode == "plain":
        want = {"main": (REF["main"],), "d9": (REF["d9"],), "plain": (REF["d9"], "plain")}
    plain = {k: app(k, *a) for k, a in want.items()}
    marked = {k: app(k + "-marks", *a, "marks") for k, a in want.items()}
    cwd = out / "src/d9" / gate.RUST
    names = ["main", "main again", *list(want)[1:]]
    if mode == "plain":
        names = ["main", "main again", "d9", "d9 again", "plain"]

    def first(exe, image, extra):
        with tempfile.TemporaryDirectory(dir=out) as folder:
            f = Path(folder)
            text, s = process([exe, "--profile", f / "profile", "--capture", f / "first.ppm", "--capture-frames", "1", *gate.FIRST[image]], cwd, {**env, **extra})
            return text, {**s, "sha": hashlib.sha256((f / "first.ppm").read_bytes()).hexdigest()[:12]}

    def rounds(count, exes, image, extra={}):
        data = {k: [] for k in names}
        for n in range(-1, count):
            order = names[n % len(names):] + names[:n % len(names)]
            for k in order if n % 2 else order[::-1]:
                text, s = first(exes[k.split()[0]], image, extra)
                if n >= 0:  # the round before fills the shader cache
                    data[k].append((text, s))
        return data

    def pictures(image):
        """Byte and pixel comparison; the PNG files are for the eye."""
        import struct, zlib
        shots = {}
        for k in want:
            f = out / f"{k}.ppm"
            process([plain[k], "--profile", out / f"profile-{image}-{k}", "--capture", f, "--capture-frames", "1", *gate.FIRST[image]], cwd, env)
            head, body = f.read_bytes().split(b"\n255\n", 1); w, h = map(int, head.split()[1:3])
            assert len(body) == w * h * 3
            chunk = lambda n, d: struct.pack(">I", len(d)) + n + d + struct.pack(">I", zlib.crc32(n + d))
            rows = b"".join(b"\0" + body[y * w * 3:(y + 1) * w * 3] for y in range(h))
            (out / "raw" / f"{image}-{k}.png").write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))
            shots[k] = body
        for a, b in (("d9", "plain"), ("main", "d9"), ("main", "plain")):
            d = [abs(x - y) for x, y in zip(shots[a], shots[b])]
            print(f"PICTURE {image} {a} against {b}: bytes equal {shots[a] == shots[b]}, different values {sum(v > 0 for v in d)} of {len(d)}, largest {max(d)} of 255, lit values {sum(v > 0 for v in shots[b])}", flush=True)

    for image in gate.FIRST:
        if mode == "plain":
            pictures(image)
        data = rounds(40 if mode == "plain" else 30, plain, image)
        if mode == "plain":
            for metric in ("wall", "cpu", "rss"):
                for a, b in (("main again", "main"), ("d9 again", "d9"), ("d9", "main"), ("plain", "main"), ("plain", "main again"), ("plain", "d9"), ("plain", "d9 again")):
                    d = sorted(100 * (x[metric] / y[metric] - 1) for (_, x), (_, y) in zip(data[a], data[b]))
                    print(f"RESULT {image} {metric} {a} / {b}: median {med(d):+.2f}% quarter {d[len(d) // 4]:+.2f}..{d[-len(d) // 4]:+.2f} lower in {sum(v < 0 for v in d)} of {len(d)}")
        for metric in ("wall", "cpu", "user", "sys", "rss"):
            base = [s[metric] for _, s in data["main"]]
            print(f"TOTAL {image:13} {metric:5} " + " | ".join(f"{k} {med([s[metric] for _, s in data[k]]):6.1f} ({100 * (med([s[metric] / b for (_, s), b in zip(data[k], base)]) - 1):+5.1f}%)" for k in names))
        print("PICTURE", image, {k: sorted({s["sha"] for _, s in data[k]}) for k in names}, flush=True)
        (out / "raw" / f"first-{image}.json").write_text(json.dumps({k: [s for _, s in v] for k, v in data.items()}))
    for image, extra in (("fhd-orbit", {}),) if mode == "plain" else (("fhd-orbit", {}), ("fhd-center16", {}), ("fhd-center16", {"LAB_NOCLOCK": "1"}), ("fhd-chase16", {}), ("fhd-chase16", {"LAB_NOCLOCK": "1"})):
        data = rounds(30, marked, image, extra); stages = {}
        for k in names:
            for text, s in data[k]:
                total = {}
                for a, w, c in re.findall(r"^LAB\|([^|]+)\|([\d.-]+)\|([\d.-]+)$", text, re.M):
                    x = total.setdefault(a, [0., 0.]); x[0] += float(w); x[1] += float(c)
                total["start, exit"] = [s["wall"] - sum(v[0] for v in total.values()), s["cpu"] - sum(v[1] for v in total.values())]
                total["= whole"] = [s["wall"], s["cpu"]]
                for a, v in total.items():
                    stages.setdefault(a, {}).setdefault(k, []).append(v)
        print(f"\n### {image} {'clock not painted' if extra else ''}: wall ms / cpu ms; difference to main")
        for a, by in stages.items():
            base = [med([v[i] for v in by.get("main", [[0, 0]])]) for i in (0, 1)]
            print(f"STAGE {a:16} " + " | ".join(f"{k} " + " / ".join(f"{med([v[i] for v in by[k]]):6.1f} {med([v[i] for v in by[k]]) - base[i]:+5.1f}" for i in (0, 1)) if k in by else f"{k} {'-':>27}" for k in names))
        print("PICTURE", image, {k: sorted({s['sha'] for _, s in data[k]}) for k in names}, flush=True)
        (out / "raw" / f"stages-{image}{'-noclock' if extra else ''}.json").write_text(json.dumps(stages))
    if mode in ("final", "plain"):
        sys.exit()
    # What the shader text costs before the driver sees it.
    wgsl = {k: subprocess.check_output(["git", "show", f"{REF[k]}:{gate.RUST}/src/trefoil.wgsl"], text=True) for k in REF}
    common, _ = wgsl["d9"].split("@vertex\nfn vs(", 1); vertex, rest = wgsl["d9"].split("fn lights(", 1)
    wgsl |= {"d9-vertex-part": vertex, "d9-fragment-part": common + "fn lights(" + rest}
    tree = out / "src/d9" / gate.RUST
    (tree / "examples").mkdir(exist_ok=True); shutil.copy2(repo / "ci/blockers-lab/lab_naga.rs", tree / "examples/lab_naga.rs")
    for k, t in wgsl.items():
        (out / f"{k}.wgsl").write_text(t)
    run("cargo", "+1.101.0", "run", "--release", "--locked", "--example", "lab_naga", "--", *[out / f"{k}.wgsl" for k in wgsl], cwd=tree, env=env)
