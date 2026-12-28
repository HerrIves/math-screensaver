#!/usr/bin/env python3
"""Isolated hosted supplemental lab; never substitutes for the required gate."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path.cwd()
LAB = ROOT / "lab/ci/experiments/R72-hosted-lab"
OUT = ROOT / "r72-evidence"
OUT.mkdir(exist_ok=True)
BASE = "e9e7aa2a6dd2b52e2a0400e9f177862e37166455"
REFS = {"c1": "726d80677590b888f710de17927dc8050b181017",
        "coherent": "53008b0273eea65dfb0b8e3a49128b14d1b19699",
        "silver-a": "130b8a5f43f1c895ac6769e2a5d6f5943716b402",
        "stardust-glint": "bf5c92f5e0ca31c485485b7751c97e3ada0e6f13",
        "silver-b": "c64e0086f25feb4611af32329d121e8adc9fc0f5",
        "projection": "5b238215369f3add67a35257f3c46fa21243c129",
        "camera-trig": "4cade51a91f00299fc7be65cdb34cdf8d4b08baa"}
MODE = os.environ["R72_MODE"]
STAGE = os.environ.get("R72_STAGE","paired")
NAME = os.environ["R72_CANDIDATE"]
assert os.environ["R72_EXPECTED"] == REFS[NAME]
assert MODE in ("mac", "linux")
assert STAGE in ("paired", "wide-receipt", "index-diagnostic")
assert STAGE!="wide-receipt" or MODE=="linux"
if MODE == "mac":
    assert NAME == "c1" and platform.system() == "Darwin" and platform.machine() == "arm64"
else:
    assert platform.system() == "Linux" and platform.machine() == "x86_64"
TREES = {"base": ROOT/"baseline", "candidate": ROOT/"candidate"}
EXPECTED = {"base": BASE, "candidate": REFS[NAME]}
RUST = "native/rust-prototype"
TOOLCHAIN = "1.101.0"
RECEIPT = {"status": "running", "mode": MODE, "candidate": NAME,
           "expected": EXPECTED, "host": platform.platform(), "stage":STAGE,
           "note": "Standard hosted virtual runner; not physical-machine GPU acceptance. Supplemental only.",
           "builds": {}, "captures": {}, "measurements": {}}
def save():
    temp = OUT/"receipt.tmp"
    temp.write_text(json.dumps(RECEIPT, indent=2))
    temp.replace(OUT/"receipt.json")
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def git(tree, *args):
    return subprocess.check_output(["git", "-C", str(tree), *args], text=True).strip()
def run(cmd, cwd, label, env, timeout=1800, required=True):
    print("RUN", label, flush=True)
    result = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, timeout=timeout)
    (OUT/(label+".log")).write_text(result.stdout)
    print(result.stdout[-2000:], flush=True)
    if required and result.returncode:
        raise RuntimeError(f"{label} exited {result.returncode}")
    return result
for key, tree in TREES.items():
    assert git(tree, "rev-parse", "HEAD") == EXPECTED[key]
    assert not git(tree, "status", "--porcelain")
    RECEIPT["builds"][key] = {"commit": EXPECTED[key], "tree": git(tree,"rev-parse","HEAD^{tree}")}
save()
spec = importlib.util.spec_from_file_location("gate", TREES["base"]/"ci/perf_gate.py")
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)
fixed = (LAB/"material_harness.rs").read_text()
assert hashlib.sha256(fixed.encode()).hexdigest() == "25959166802c1a038f7c1ef36cc6dd96981a5380931448b7d5dc5e39dfd09717"
RECEIPT["linux_harness_sha256"] = hashlib.sha256(fixed.encode()).hexdigest()
target = ROOT/"r72-target"
runtime = ROOT/"r72-runtime"
runtime.mkdir(mode=0o700, exist_ok=True)
env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_BUILD_JOBS="2", LC_ALL="C",
           XDG_RUNTIME_DIR=str(runtime), LP_NUM_THREADS="2")
if MODE == "linux":
    affinity = sorted(os.sched_getaffinity(0))[:2]
    assert len(affinity) == 2
    os.sched_setaffinity(0, set(affinity))
    icd = str(gate.discover_lavapipe_icd())
    env.update(WGPU_BACKEND="vulkan", VK_DRIVER_FILES=icd, VK_ICD_FILENAMES=icd)
    RECEIPT.update(affinity=affinity, icd=icd)
else:
    env.update(WGPU_BACKEND="metal")
    # Keep actual adapter identity; this is a separate supplemental backend,
    # never passed off as the Linux software-Vulkan required gate.
    fixed = fixed.replace("wgpu::Backends::VULKAN", "wgpu::Backends::METAL")
    fixed = fixed.replace("assert_eq!(info.backend, wgpu::Backend::Vulkan);",
                          "assert_eq!(info.backend, wgpu::Backend::Metal);")
    fixed = fixed.replace("    assert_eq!(info.device_type, wgpu::DeviceType::Cpu);\n", "")
    fixed = fixed.replace('    assert!(info.name.to_lowercase().contains("llvmpipe"), "{info:?}");\n',
                          '    eprintln!("R72_METAL_ADAPTER {:?}", info);\n')
    fixed = fixed.replace('expect("required software Vulkan adapter")','expect("Metal adapter unavailable")')
    RECEIPT["metal_harness_sha256"] = hashlib.sha256(fixed.encode()).hexdigest()
save()
bins = {}
test_fail = False
def build(key, name):
    tree = TREES[key]
    label = key+"-"+name
    run(["cargo", "+"+TOOLCHAIN, "build", "--release", "--locked", "--bin", name],
        tree/RUST, label+"-build", env)
    dest = OUT/(label)
    shutil.copy2(target/"release"/name, dest)
    RECEIPT["builds"][key][name+"_sha256"] = sha(dest)
    save()
    return dest

def fixture(profile, palette, case):
    profile.mkdir()
    effect = "Star" if case == "tree-chase64-wide" else "Comet"
    data = {"curves": [], "palette": palette, "point_effect": effect, "speed": 0.6}
    config = profile/"curves.json"
    config.write_text(json.dumps(data))
    (profile/"tour-seen").write_bytes(b"")
    assert json.loads(config.read_text()) == data
    return config, sha(config), effect

def capture_args(exe, profile, out, case, focus=True):
    args = {"trefoil-orbit-fhd":["--curve","Trefoil","--capture-phase","165","--capture-zoom","1","--capture-size","1920x1080"],
            "tree-center16":["--curve","Christmas tree","--follow","--capture-phase","348","--capture-zoom","16","--capture-size","1920x1080"],
            "tree-chase16":["--curve","Christmas tree","--chase","--capture-phase","320","--capture-zoom","16","--capture-size","1920x1080"],
            "tree-chase64-wide":["--curve","Christmas tree","--chase","--capture-phase","320","--capture-zoom","64","--capture-size","3456x1440"]}[case]
    return [str(exe),"--profile",str(profile),*(["--focus"] if focus else []),
            "--capture",str(out),"--capture-frames","1",*args]

def validate_ppm(path, case):
    width,height=(3456,1440) if case=="tree-chase64-wide" else (1920,1080)
    with path.open("rb") as f:
        header=f.read(128)
    match=re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\n",header)
    if not match or (int(match[1]),int(match[2]))!=(width,height):
        raise ValueError(f"capture does not have the requested {width}x{height} PPM header")
    if path.stat().st_size != match.end()+width*height*3:
        raise ValueError("incomplete or excess image payload")

def capture(key, palette, case, focus=True):
    mode = "focus" if focus else "normal"
    tag = f"{key}-{case}-{palette.replace(' ','-')}-{mode}"
    profile = OUT/f"profile-{tag}"
    config, before, effect = fixture(profile, palette, case)
    out = OUT/f"{tag}.ppm"
    label=f"capture-{tag}"
    r = run(capture_args(bins[key]["app"],profile,out,case,focus),
            TREES[key]/RUST,label,env,timeout=180,required=False)
    adapter = next((line for line in r.stdout.splitlines() if "Offscreen adapter:" in line), "")
    supported = ("backend: Metal" in adapter) if MODE=="mac" else ("Vulkan" in adapter and "llvmpipe" in adapter.lower())
    after=sha(config)
    info={"returncode":r.returncode,"adapter":adapter,"backend_expected":supported,
          "palette":palette,"point_effect":effect,"focus":focus,"profile_sha_before":before,
          "profile_sha_after":after,"profile_unchanged":before==after}
    if r.returncode==0 and out.is_file() and supported:
        validate_ppm(out,case)
        info.update(sha256=sha(out), bytes=out.stat().st_size)
        # Keep raw actual PPM in artifacts for byte comparison.
    else:
        info["status"]="unavailable_or_capture_failed"
    RECEIPT["captures"][label]=info
    save()
    return info

def parse_metal(text, case):
    # This is the same metric extraction/positive/complete rules except actual
    # Metal adapter identity, not a forged llvmpipe string.
    adapters = re.findall(r'^GATE_ADAPTER Metal "([^"]+)"$', text, re.M)
    if len(adapters)!=1: raise ValueError("Metal adapter identity missing")
    m = list(gate.RAW.findall(text))
    if len(m)!=1 or m[0][0]!=case: raise ValueError("wrong scene workload")
    _,cold,prep,wall,gpu,submitted,vertices,total=m[0]
    metrics={f"{case}/cold_prepare_ms":gate.finite_positive(cold,case)}
    raw={}
    for name,value in (("prepare",prep),("wall",wall),("gpu",gpu)):
        values=json.loads(value)
        if len(values)!=gate.FRAMES: raise ValueError("incomplete frame samples")
        values=[gate.finite_positive(v,name) for v in values]
        raw[name]=values
        for suffix,p in (("p50",.5),("p95",.95)):
            metrics[f"{case}/{name}_{suffix}_ms"]=gate.percentile(values,p)
    for name,val in (("submitted_segments",submitted),("submitted_vertices",vertices)):
        metrics[f"{case}/{name}"]=int(gate.finite_positive(val,name))
    if int(submitted)>int(total): raise ValueError("impossible geometry")
    return {"adapter":adapters[0],"metrics":metrics,"raw":raw}

def scene_measure(key, palette, case, label):
    scene_env=dict(env,PERF_GATE_CASES=case,PERF_GATE_FRAMES=str(gate.FRAMES),PERF_MATERIAL=palette)
    exe=bins[key]["scene"]
    if MODE=="linux":
        raw,stats=gate.timed([str(exe)],TREES[key]/RUST,scene_env,OUT/(label+".log"))
        res=gate.parse_scene(raw,[case])
        for line in raw.splitlines():
            if "GATE_RAW " in line or "GATE_ADAPTER " in line: print(label,line,flush=True)
        print(label,"scene_process",json.dumps(stats),flush=True)
    else:
        start=time.monotonic()
        r=run(["/usr/bin/time","-lp",str(exe)],TREES[key]/RUST,label,scene_env,timeout=300)
        raw=r.stdout
        res=parse_metal(raw,case)
        # Darwin /usr/bin/time -lp reports max RSS bytes, not Linux KiB.
        user=re.search(r"^user\s+([0-9.]+)$",raw,re.M)
        system=re.search(r"^sys\s+([0-9.]+)$",raw,re.M)
        rss=re.search(r"^\s*(\d+)\s+maximum resident set size\s*$",raw,re.M)
        if not (user and system and rss): raise ValueError("BSD time CPU/RSS unavailable")
        stats={"cpu_seconds":float(user[1])+float(system[1]),"rss_kib":int(rss[1])/1024,
               "wall_seconds":time.monotonic()-start}
    res["metrics"].update({f"scene_process/{k}":stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
    res["process"]=stats
    # Projection changes the actual uniform size. Separately time full-app
    # first-image startup in every fixed A/A and A/B sample for that candidate.
    if MODE=="linux" and NAME=="projection":
        with tempfile.TemporaryDirectory(dir=ROOT) as folder:
            p=Path(folder)
            profile=p/"profile"
            config,before,effect=fixture(profile,palette,case)
            image=p/"first.ppm"
            txt,first=gate.timed(capture_args(bins[key]["app"],profile,image,case,False),
                TREES[key]/RUST,env,OUT/(label+"-first.log"))
            if "llvmpipe" not in txt.lower() or "Vulkan" not in txt or not image.is_file():
                raise ValueError("first-image adapter/output unavailable")
            validate_ppm(image,case)
            if sha(config)!=before:
                raise ValueError("synthetic capture profile unexpectedly changed")
            first["image_sha256"]=sha(image)
            first["profile_sha256"]=before
            first["palette"]=palette
            first["point_effect"]=effect
            print(label,"first_image",json.dumps(first),flush=True)
            res["metrics"].update({f"first/{case}/{k}":first[k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
            res["first_image"]=first
    return res

def wide_first_only(key, label, palette):
    # Shipping capture supports widths divisible by 64. 3456x1440 is the
    # smallest supported width ABOVE 3440; this is a distinct app first-image
    # workload, never a substitution for the exact 3440x1440 scene measurement.
    with tempfile.TemporaryDirectory(dir=ROOT) as folder:
        p=Path(folder)
        profile=p/"profile"
        config,before,effect=fixture(profile,palette,"tree-chase64-wide")
        image=p/"first.ppm"
        text,stats=gate.timed(capture_args(bins[key]["app"],profile,image,"tree-chase64-wide",False),
            TREES[key]/RUST,env,OUT/(label+".log"))
        adapter=next((x for x in text.splitlines() if "Offscreen adapter:" in x),"")
        if "llvmpipe" not in adapter.lower() or "Vulkan" not in adapter:
            raise ValueError("app first-image adapter unavailable")
        validate_ppm(image,"tree-chase64-wide")
        if sha(config)!=before:
            raise ValueError("synthetic capture profile unexpectedly changed")
        data={"image_sha256":sha(image),"profile_sha256":before,"palette":palette,"point_effect":effect,
              "app_capture_size":"3456x1440","process":stats}
        print(label,"wide_first_image",json.dumps(data),flush=True)
        return {"adapter":adapter,"metrics":{f"first/wide3456/{k}":stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")},
                **data}

def cpu_measure(key, label):
    r=run([str(bins[key]["cpu"])],TREES[key]/RUST,label,env,timeout=120)
    raw=[x for x in r.stdout.splitlines() if x.startswith("R72_CPU_RAW ")]
    if len(raw)!=1: raise ValueError("missing CPU probe")
    rows=json.loads(raw[0].removeprefix("R72_CPU_RAW "))
    metrics={}
    signature=[]
    if [x["segments"] for x in rows]!=[16384,65536,262144]: raise ValueError("wrong CPU fixture")
    for row in rows:
        a=row["raw_ns"]
        if len(a)!=240 or any(x<=0 for x in a): raise ValueError("incomplete CPU probe")
        for suffix,p in (("p50",.5),("p95",.95)):
            metrics[f"cpu/{row['segments']}/wall_{suffix}_ms"]=gate.percentile(a,p)/1e6
        signature.append([row["segments"],row["points"],row["fingerprint"]])
    return {"adapter":platform.machine()+"-CPU-only","metrics":metrics,
            "signature":signature,"raw":rows}

def paired(name, measure):
    rec=RECEIPT["measurements"][name]={"status":"running","aa":[],"ab":[]}
    def block(dest, i, aa):
        rows=[]
        for j,variant in enumerate(gate.block_order(i)):
            key="base" if aa else variant
            label=f"{name}-{'aa' if aa else 'ab'}-{i+1}-{j+1}-{variant}"
            data=measure(key,label)
            rows.append({"variant":variant,"result":data})
            # Atomic partial checkpoint, no sample discarded.
            rec["partial"]=rows
            save()
        dest.append(rows)
        rec.pop("partial",None)
        save()
    try:
        for i in range(3): block(rec["aa"],i,True)
        cal=gate.calibrate_blocks(rec["aa"])
        rec["calibration"]=cal
        for i in range(5):
            block(rec["ab"],i,False)
            summary=gate.compare_calibrated(rec["ab"],cal)
            rec["summary"]=summary
            save()
            if i>=1 and not any(x["verdict"]=="repeat_required" for x in summary.values()): break
        sigs=[r["result"].get("signature") for blk in rec["aa"]+rec["ab"] for r in blk]
        if sigs[0] is not None and any(x!=sigs[0] for x in sigs):
            raise ValueError("CPU cache fingerprint/point counts differ")
        rec["status"]="measured"
        print("R72_SUMMARY",name,json.dumps({k:v["verdict"] for k,v in summary.items()}),flush=True)
    except Exception as e:
        rec.update(status="incomplete",error=repr(e))
        print("R72_INCOMPLETE",name,str(e),flush=True)
    save()
    return rec["status"]=="measured"

def install_cpu(tree):
    src=tree/RUST/"src"
    shutil.copy2(LAB/"cpu_probe.rs",src/"r72_cpu_probe.rs")
    p=src/"gpu.rs"
    p.write_text(p.read_text()+'\n#[path = "r72_cpu_probe.rs"]\nmod r72_cpu_probe;\npub(crate) fn r72_cpu_entry() { r72_cpu_probe::run(); }\n')
    d=src/"bin"
    d.mkdir(exist_ok=True)
    (d/"r72-cpu-probe.rs").write_text('#![allow(dead_code)]\n#[path="../camera.rs"] mod camera;\n#[path="../curve.rs"] mod curve;\n#[path="../gpu.rs"] mod gpu;\nfn main(){gpu::r72_cpu_entry();}\n')

INDEX_TEST="gpu::tests::actual_gpu_ring_append_matches_fresh_scene_after_old_rebuild_boundary"
INDEX_DIAGNOSTIC = r'''
        // R72 lab-only diagnostic: isolate indexed addressing; original
        // exact assertion remains active, no tolerance or render edits.
        let diag_root = std::path::PathBuf::from(std::env::var("R72_DIAGNOSTIC_OUT").unwrap());
        let total = fresh.cache.segments + 1;
        let old_ranges = fresh.ranges.clone();
        let old_indexed = fresh.indexed_enabled;
        let old_head = fresh.head_count;
        fresh.head_count = 0;
        eprintln!("R72_INDEX_CONFIG total={} group_size={} packed={} original_ranges={:?}", total, INDEX_SEGMENTS, fresh.packed_enabled, old_ranges);
        let fixtures = [
            ("group0", 0, INDEX_SEGMENTS),
            ("group0_no_max_index", 0, INDEX_SEGMENTS - 1),
            ("group0_interior", 8192, 12288),
            ("group1", INDEX_SEGMENTS, INDEX_SEGMENTS * 2),
            ("group1_no_max_index", INDEX_SEGMENTS, INDEX_SEGMENTS * 2 - 1),
            ("group1_interior", INDEX_SEGMENTS + 8192, INDEX_SEGMENTS + 12288),
            ("group2", INDEX_SEGMENTS * 2, total),
        ];
        for (name, start, end) in fixtures {
            let end = end.min(total);
            if start >= end { continue; }
            fresh.ranges = vec![start..end];
            fresh.indexed_enabled = false;
            let a = render(&fresh);
            fresh.indexed_enabled = true;
            let b = render(&fresh);
            let changed = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(i,j)| i!=j).count();
            let delta = a.iter().zip(&b).map(|(i,j)| i.abs_diff(*j)).max().unwrap_or(0);
            let lit = |x: &[u8]| x.chunks_exact(4).filter(|p| p[..3].iter().any(|&v| v>4)).count();
            eprintln!("R72_INDEX_RANGE {} {}..{} changed={} max_delta={} direct_lit={} indexed_lit={}",
                      name,start,end,changed,delta,lit(&a),lit(&b));
            std::fs::write(diag_root.join(format!("{}-direct.rgba",name)), &a).unwrap();
            std::fs::write(diag_root.join(format!("{}-indexed.rgba",name)), &b).unwrap();
        }
        fresh.ranges = old_ranges;
        fresh.indexed_enabled = old_indexed;
        fresh.head_count = old_head;
'''
def targeted_index_test(key, diagnostic=False):
    tree=TREES[key]
    p=tree/RUST/"src/gpu.rs"
    original=p.read_text()
    label=f"{key}-index-"+("diagnostic" if diagnostic else "exact")
    test_env=dict(env)
    if diagnostic:
        diag_root=OUT/(label+"-raster")
        diag_root.mkdir()
        test_env["R72_DIAGNOSTIC_OUT"]=str(diag_root)
        anchor='        assert_eq!(\n            direct, indexed,\n            "indexed triangle order must preserve the exact raster output"\n        );'
        assert original.count(anchor)==1
        modified=original.replace(anchor,INDEX_DIAGNOSTIC+anchor,1)
        start=modified.index("    fn actual_gpu_ring_append_matches_fresh_scene_after_old_rebuild_boundary()")
        point=modified.index("        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();",start)
        modified=modified[:point]+'        eprintln!("R72_INDEX_ADAPTER {:?} features {:?}", adapter.get_info(), adapter.features());\n'+modified[point:]
        p.write_text(modified)
    try:
        r=run(["cargo","+"+TOOLCHAIN,"test","--release","--locked",INDEX_TEST,
               "--","--exact","--nocapture","--test-threads=1"],tree/RUST,label,test_env,required=False)
        details=[l for l in r.stdout.splitlines() if l.startswith(("R72_INDEX_","Exact ribbon GPU readback","Actual GPU ring append equality"))]
        for line in details:print(line,flush=True)
        RECEIPT.setdefault("index_tests",{})[label]={"returncode":r.returncode,"details":details,"diagnostic_only":diagnostic}
        save()
        return r.returncode==0
    finally:
        if diagnostic:
            p.write_text(original)
            assert not git(tree,"status","--porcelain"),"diagnostic checkout not restored"

try:
    if STAGE=="index-diagnostic":
        RECEIPT["scope"]="Exact targeted indexed-vs-direct baseline/C1 Metal parity diagnosis; separate Vulkan control, temporary test instrumentation only"
        keys=list(TREES) if MODE=="mac" else ["base"]
        results=[]
        for key in keys:
            if MODE=="mac":
                bins[key]={"app":build(key,"math-saver-native")}
            results.append(targeted_index_test(key,False))
        results.append(targeted_index_test("base",True))
        if MODE=="linux":
            RECEIPT.update(status="completed_with_evidence",index_tests_pass=all(results))
            save()
            sys.exit(0 if all(results) else 1)
        # Native Metal app wide capture only, at supported width; FHD parity
        # and CPU microbenchmark evidence already retained in stage1.
        a=capture("base","Garland","tree-chase64-wide",True)
        b=capture("candidate","Garland","tree-chase64-wide",True)
        equal=bool(a.get("sha256") and a.get("sha256")==b.get("sha256")
                   and a["adapter"]==b["adapter"]
                   and a["profile_unchanged"] and b["profile_unchanged"])
        RECEIPT["wide_app_capture_size"]="3456x1440"
        RECEIPT["wide_capture_parity"]=equal
        if equal:
            for key,tree in TREES.items():
                gate.install_harness(tree,fixed)
                bins[key]["scene"]=build(key,"math-saver-resource-gate")
            # Actual Metal timestamps mandatory for these supplemental scene
            # measures; virtual-device support tested before starting pairs.
            try:
                smoke=scene_measure("base","Gold","trefoil-orbit-fhd","metal-feature-probe")
                RECEIPT["metal_timestamp_probe"]={"status":"available","adapter":smoke["adapter"]}
                for palette,case in [("Gold","trefoil-orbit-fhd"),("Garland","tree-chase64-wide")]:
                    paired("metal-"+case+"-"+palette,lambda key,label:scene_measure(key,palette,case,label))
            except Exception as e:
                RECEIPT["metal_timestamp_probe"]={"status":"unavailable_or_failed","error":repr(e)}
                print("Metal timestamp probe unavailable/failed:",repr(e),flush=True)
        else:
            RECEIPT["metal_timestamp_probe"]={"status":"not_measured_due_to_missing_or_changed_wide_capture"}
        RECEIPT.update(status="completed_with_evidence",index_tests_pass=all(results))
        save()
        # Known exact parity failure remains red; never hide the failed
        # original assertion behind successful diagnostics or CPU/Metal timing.
        sys.exit(0 if all(results) and equal else 1)
    if STAGE=="wide-receipt":
        palette={"c1":"Garland","coherent":"Stardust Trail","silver-a":"Silver Chrome",
                 "silver-b":"Silver Chrome","stardust-glint":"Stardust Trail","projection":"Stardust Trail"}[NAME]
        RECEIPT["scope"]="Recover only failed wide application capture; existing exact 3440x1440 scene timing retained; no scene repeat"
        RECEIPT["app_capture_size"]="3456x1440"
        RECEIPT["previous_scene_size"]="3440x1440"
        for key in TREES:
            bins[key]={"app":build(key,"math-saver-native")}
        # A fresh synthetic profile, Star effect (same as wide scene), actual
        # focus mode, exact image digests on both sources at supported size.
        a=capture("base",palette,"tree-chase64-wide",True)
        b=capture("candidate",palette,"tree-chase64-wide",True)
        equal=bool(a.get("sha256") and a.get("sha256")==b.get("sha256")
                   and a["adapter"]==b["adapter"]
                   and a["profile_unchanged"] and b["profile_unchanged"])
        RECEIPT["capture_parity"]=equal
        ok=True
        if NAME=="projection":
            ok=paired("first-only-wide3456-"+palette.replace(" ","-"),lambda key,label:wide_first_only(key,label,palette))
            # The exact visual state and adapter must be stable in every
            # first-image measurement; only A/B resource statistics vary.
            for rec in RECEIPT["measurements"].values():
                rows=[r["result"] for block in rec["aa"]+rec["ab"] for r in block]
                if not rows or len({r.get("image_sha256") for r in rows})!=1:
                    ok=False
                    rec["image_parity_failed"]=True
                if any(v["verdict"]=="confirmed_regression" for v in rec.get("summary",{}).values()):
                    ok=False
        RECEIPT.update(status="completed_with_evidence",wide_first_image_ok=ok)
        save()
        sys.exit(0 if equal and ok else 1)
    for key,tree in TREES.items():
        bins[key]={}
        if MODE=="mac":
            r=run(["cargo","+"+TOOLCHAIN,"check","--locked"],tree/RUST,key+"-check",env,required=False)
            RECEIPT["builds"][key]["cargo_check"]=r.returncode
            test_fail |= r.returncode!=0
        bins[key]["app"]=build(key,"math-saver-native")
        r=run(["cargo","+"+TOOLCHAIN,"test","--release","--locked","--","--test-threads=1"],
              tree/RUST,key+"-test",env,required=False)
        RECEIPT["builds"][key]["cargo_test"]=r.returncode
        test_fail |= r.returncode!=0
        save()
    # Fixed independent candidate fixtures; intentionally not a whole-product resource pass.
    workloads={
        "c1":[("Gold","trefoil-orbit-fhd"),("Garland","tree-chase64-wide")],
        "coherent":[("Stardust Nebula","tree-chase16"),("Stardust Trail","tree-chase64-wide")],
        "silver-a":[("Silver Mercury","trefoil-orbit-fhd"),("Silver Chrome","trefoil-orbit-fhd"),
                    ("Silver Mercury","tree-center16"),("Silver Chrome","tree-chase64-wide"),
                    ("Gold","trefoil-orbit-fhd")],
        "silver-b":[("Silver Mercury","trefoil-orbit-fhd"),("Silver Chrome","trefoil-orbit-fhd"),
                    ("Silver Mercury","tree-center16"),("Silver Chrome","tree-chase64-wide"),
                    ("Gold","trefoil-orbit-fhd")],
        "stardust-glint":[("Stardust Nebula","trefoil-orbit-fhd"),("Stardust Trail","trefoil-orbit-fhd"),
                          ("Stardust Nebula","tree-center16"),("Stardust Trail","tree-chase64-wide"),
                          ("Gold","trefoil-orbit-fhd")],
        "projection":[("Gold","trefoil-orbit-fhd"),("Garland","tree-center16"),
                      ("Silver Mercury","tree-chase16"),("Stardust Trail","tree-chase64-wide")],
        "camera-trig":[("Gold","trefoil-orbit-fhd"),("Garland","tree-center16"),
                       ("Gold","tree-chase16"),("Neon Arc","trefoil-orbit-fhd")],
    }[NAME]
    RECEIPT["fixed_workloads"]=workloads
    capture_ok=True
    capture_available=True
    parity_failed=False
    for palette,case in workloads:
        # Focused raster parity for every selected style. One extra ordinary UI
        # capture for the first workload keeps focus-mask differences visible.
        for focus in ([True,False] if (palette,case)==workloads[0] else [True]):
            a=capture("base",palette,case,focus)
            b=capture("candidate",palette,case,focus)
            equal=bool(a.get("sha256") and a.get("sha256")==b.get("sha256")
                       and a["adapter"]==b["adapter"]
                       and a["profile_unchanged"] and b["profile_unchanged"])
            mode="focus" if focus else "normal"
            RECEIPT["captures"][f"parity-{palette}-{case}-{mode}"]=equal
            available=bool(a.get("sha256") and b.get("sha256"))
            capture_available &= available
            parity_failed |= available and not equal
            capture_ok &= equal
            save()
    if MODE=="linux" or capture_ok:
        for key,tree in TREES.items():
            gate.install_harness(tree,fixed)
            bins[key]["scene"]=build(key,"math-saver-resource-gate")
        for palette,case in workloads:
            paired(case+"-"+palette.replace(" ","-"),lambda key,label:scene_measure(key,palette,case,label))
    else:
        RECEIPT["metal_measurement"]="skipped: actual Metal capture unavailable or parity failed; no GPU timing claim"
    if MODE=="mac":
        for key,tree in TREES.items():
            install_cpu(tree)
            bins[key]["cpu"]=build(key,"r72-cpu-probe")
        paired("cpu-pathcache",cpu_measure)
    incomplete=[k for k,v in RECEIPT["measurements"].items() if v["status"]!="measured"]
    confirmed=[f"{k}:{metric}" for k,v in RECEIPT["measurements"].items() for metric,val in v.get("summary",{}).items() if val["verdict"]=="confirmed_regression"]
    warnings=[f"{k}:{metric}:{val['verdict']}" for k,v in RECEIPT["measurements"].items() for metric,val in v.get("summary",{}).items() if val["verdict"] in ("measurement_unreliable","inconclusive_regression")]
    RECEIPT.update(status="completed_with_evidence",capture_parity=capture_ok,tests_failed=test_fail,incomplete_measurements=incomplete,confirmed=confirmed,warnings=warnings)
    save()
    # A red build/test or actual changed pixels remains visible; unavailable
    # Metal is a separate explicit limitation, not physical-GPU qualification.
    if test_fail or parity_failed or confirmed or (MODE=="linux" and (not capture_ok or incomplete)) or (MODE=="mac" and RECEIPT["measurements"].get("cpu-pathcache",{}).get("status")!="measured"):
        sys.exit(1)
except Exception as exc:
    RECEIPT.update(status="incomplete",error=repr(exc))
    save()
    raise
