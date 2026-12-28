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
REFS = {"metal-smoke": BASE}
MODE = os.environ["R72_MODE"]
STAGE = os.environ.get("R72_STAGE","paired")
NAME = os.environ["R72_CANDIDATE"]
assert os.environ["R72_EXPECTED"] == REFS[NAME]
assert MODE in ("mac", "linux")
assert STAGE in ("paired", "wide-receipt", "index-diagnostic")
assert STAGE!="wide-receipt" or MODE=="linux"
if MODE == "mac":
    assert NAME == "metal-smoke" and platform.system() == "Darwin" and platform.machine() == "arm64"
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
            "tree-center3":["--curve","Christmas tree","--follow","--capture-phase","320","--capture-zoom","3","--capture-size","1920x1080"],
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


INDEX_TEST="gpu::tests::actual_gpu_ring_append_matches_fresh_scene_after_old_rebuild_boundary"
DIAG=LAB/"stardust_diagnostic.rs.inc"
def targeted(tree,label,extra=None):
    e=dict(env)
    if extra: e.update(extra)
    r=run(["cargo","+"+TOOLCHAIN,"test","--release","--locked",INDEX_TEST,
           "--","--exact","--nocapture","--test-threads=1"],tree/RUST,label,e,required=False)
    details=[line for line in r.stdout.splitlines() if line.startswith(("R72_STARDUST_","Exact ribbon GPU readback","Actual GPU ring append equality","thread '","assertion "))]
    RECEIPT.setdefault("tests",{})[label]={"returncode":r.returncode,"details":details}
    save()
    return r.returncode==0
def differences(a,b):
    if len(a)!=len(b) or len(a)!=320*240*4: raise ValueError("unexpected raster size")
    pixels=[]
    counts=[0,0,0,0]
    positive=negative=0
    peak=0
    for i in range(0,len(a),4):
        x,y=a[i:i+4],b[i:i+4]
        if x!=y:
            delta=[int(y[j])-int(x[j]) for j in range(4)]
            for j,d in enumerate(delta):
                if d:counts[j]+=1
                if d>0:positive+=1
                elif d<0:negative+=1
                peak=max(peak,abs(d))
            pos=i//4
            pixels.append({"x":pos%320,"y":pos//320,"a":list(x),"b":list(y),"delta":delta})
    return {"pixels":len(pixels),"channels_rgba":counts,"positive":positive,"negative":negative,"max_delta":peak,"coordinates":pixels}

try:
    RECEIPT["scope"]="Stage7 Stardust optimized versus full direct diagnosis; exact stage6 smoke addressing patch, original test separately unchanged, no shader or production behavior changes"
    candidate=TREES["candidate"]
    patch=LAB/"metal-base-instance-smoke.patch"
    assert sha(patch)=="0c57570eb6663e194f52d0ba2329804de9564787cb813f0916a129dd6985b15b"
    run(["git","apply","--check",str(patch)],candidate,"patch-check",env)
    run(["git","apply",str(patch)],candidate,"patch-apply",env)
    assert set(git(candidate,"diff","--name-only").splitlines())=={RUST+"/src/gpu.rs",RUST+"/src/trefoil.wgsl"}
    expected={"gpu.rs":"da81f99a38929ae5d42703ec4f3969a4d45733f36f119129bad9f92e05b16d3c",
              "trefoil.wgsl":"81232648b5f25bd2956c7c5f8a35155a3b545f7417b52a100c295d29a1bac02e"}
    for n,h in expected.items(): assert sha(candidate/RUST/"src"/n)==h
    RECEIPT["smoke_patch"]={"sha256":sha(patch),"source_sha256":expected}
    save()
    original_result=targeted(candidate,"candidate-original-exact")
    p=candidate/RUST/"src/gpu.rs"
    original=p.read_text()
    initial_diff=git(candidate,"diff","--binary")
    def replace_one(s,anchor,new):
        assert s.count(anchor)==1, "unexpected source anchor"
        return s.replace(anchor,new,1)
    # Test-only capture of actual mini_blocks; no rendering input changes.
    modified=replace_one(original,"    mini_buffer: wgpu::Buffer,","    mini_buffer: wgpu::Buffer,\n    #[cfg(test)]\n    r72_diag_minis: Vec<i32>,")
    modified=replace_one(modified,"            mini_buffer,","            mini_buffer,\n            #[cfg(test)]\n            r72_diag_minis: Vec::new(),")
    modified=replace_one(modified,"                    self.packed_count = count as u32;","                    #[cfg(test)]\n                    { self.r72_diag_minis = blocks.clone(); }\n                    self.packed_count = count as u32;")
    start=modified.index("        // R71 materials only shade the existing submitted ribbon.")
    end_marker='        eprintln!("R71 actual Stardust ribbon readback: distinct materials, unchanged submitted geometry, old material restored and exact culling parity");'
    end=modified.index(end_marker,start)+len(end_marker)
    modified=modified[:start]+DIAG.read_text()+modified[end:]
    out=OUT/"stardust-diagnostic-rasters"
    out.mkdir()
    RECEIPT["diagnostic_source_sha256"]=hashlib.sha256(modified.encode()).hexdigest()
    RECEIPT["diagnostic_include_sha256"]=sha(DIAG)
    save()
    try:
        p.write_text(modified)
        diagnostic_result=targeted(candidate,"candidate-diagnostic-all-states",{"R72_STARDUST_OUT":str(out)})
    finally:
        p.write_text(original)
        assert git(candidate,"diff","--binary")==initial_diff
    pairs=[("optimized","optimized-repeat"),("optimized","direct-prepared-ranges"),
           ("direct-prepared-ranges","direct-split-ranges"),("direct-prepared-ranges","direct-full"),
           ("direct-split-ranges","direct-full"),("optimized","direct-full")]
    cases={}
    for path in sorted(out.iterdir()):
        raw={p.stem:p.read_bytes() for p in path.glob("*.rgba")}
        checks=list(pairs)
        if "direct-mini-coverage" in raw:
            checks.extend([("optimized","direct-mini-coverage"),("direct-mini-coverage","direct-full"),
                           ("direct-mini-coverage","direct-prepared-ranges")])
        summary={}
        for a,b in checks:
            if a not in raw or b not in raw: raise ValueError("missing required raster")
            report=differences(raw[a],raw[b])
            name=f"{a}-vs-{b}"
            detail=path/(name+".json")
            detail.write_text(json.dumps(report))
            summary[name]={k:v for k,v in report.items() if k!="coordinates"}
            summary[name]["detail_sha256"]=sha(detail)
        cases[path.name]={"state":(path/"state.txt").read_text(),
                          "sha256":{k:hashlib.sha256(v).hexdigest() for k,v in raw.items()},
                          "comparisons":summary}
    assert len(cases)==12, f"expected all 12 diagnostic states, got {len(cases)}"
    RECEIPT.update(status="completed_with_evidence",original_exact_test=original_result,
                   diagnostic_exact_test=diagnostic_result,cases=cases)
    save()
    for name,r in cases.items():
        print("R72_DIAG_SUMMARY",name,json.dumps({k:v["pixels"] for k,v in r["comparisons"].items()}),flush=True)
    sys.exit(0 if original_result and diagnostic_result and all(
        r["comparisons"]["optimized-vs-direct-full"]["pixels"]==0 and
        r["comparisons"]["optimized-vs-optimized-repeat"]["pixels"]==0 for r in cases.values()) else 1)
except Exception as exc:
    RECEIPT.update(status="incomplete",error=repr(exc))
    save()
    raise
