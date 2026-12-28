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
    initial_diff=git(tree,"diff","--binary")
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
        packed_anchor='        let packed = render(&fresh);'
        assert modified.count(packed_anchor)==1
        modified=modified.replace(packed_anchor,packed_anchor+'\n        std::fs::write(std::path::PathBuf::from(std::env::var("R72_DIAGNOSTIC_OUT").unwrap()).join("packed.rgba"), &packed).unwrap();',1)
        whole_anchor='        let indexed = render(&fresh);'
        assert modified.count(whole_anchor)==1
        modified=modified.replace(whole_anchor,whole_anchor+'\n        let d = std::path::PathBuf::from(std::env::var("R72_DIAGNOSTIC_OUT").unwrap());\n        std::fs::write(d.join("whole-direct.rgba"), &direct).unwrap();\n        std::fs::write(d.join("whole-indexed.rgba"), &indexed).unwrap();',1)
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
            assert git(tree,"diff","--binary")==initial_diff,"diagnostic checkout not restored"

# Smoke-only proposed addressing change; candidate is a disposable checkout of
# the exact frozen experiment baseline. Never write into a production branch.
try:
    RECEIPT["scope"]="Stage6 test-only segment-origin instance ID probe; original indexed/packed/direct test and independent native raster oracle, no production changes or qualified performance claim"
    patch=LAB/"metal-base-instance-smoke.patch"
    assert sha(patch)=="0c57570eb6663e194f52d0ba2329804de9564787cb813f0916a129dd6985b15b"
    candidate=TREES["candidate"]
    run(["git","apply","--check",str(patch)],candidate,"patch-check",env)
    run(["git","apply",str(patch)],candidate,"patch-apply",env)
    changed=git(candidate,"diff","--name-only").splitlines()
    assert set(changed)=={RUST+"/src/gpu.rs",RUST+"/src/trefoil.wgsl"}
    expected={"gpu.rs":"da81f99a38929ae5d42703ec4f3969a4d45733f36f119129bad9f92e05b16d3c",
              "trefoil.wgsl":"81232648b5f25bd2956c7c5f8a35155a3b545f7417b52a100c295d29a1bac02e"}
    for name,value in expected.items(): assert sha(candidate/RUST/"src"/name)==value
    RECEIPT["smoke_patch"]={"sha256":sha(patch),"source_sha256":expected}
    save()
    exact={key:targeted_index_test(key,False) for key in ["base","candidate"]}
    diagnostics={key:targeted_index_test(key,True) for key in ["base","candidate"]}
    roots={key:OUT/(key+"-index-diagnostic-raster") for key in ["base","candidate"]}
    names=["group0","group0_no_max_index","group0_interior","group1","group1_no_max_index","group1_interior","group2"]
    files=["whole-direct.rgba","whole-indexed.rgba","packed.rgba"]+[f"{n}-{kind}.rgba" for n in names for kind in ["direct","indexed"]]
    raster={key:{name:sha(roots[key]/name) for name in files} for key in roots}
    unchanged_direct_packed=all(raster["base"][name]==raster["candidate"][name] for name in files if "-indexed." not in name)
    fixed_exact=(raster["candidate"]["whole-direct.rgba"]==raster["candidate"]["whole-indexed.rgba"]
                 and all(raster["candidate"][f"{n}-direct.rgba"]==raster["candidate"][f"{n}-indexed.rgba"] for n in names))
    base_group_zero_equal=all(raster["base"][f"{n}-direct.rgba"]==raster["base"][f"{n}-indexed.rgba"] for n in names[:3])
    base_group1_alias=all(raster["base"][f"{a}-indexed.rgba"]==raster["base"][f"{b}-indexed.rgba"] for a,b in zip(names[:3],names[3:6]))
    expected_anchor=(exact["base"] and diagnostics["base"]) if MODE=="linux" else (not exact["base"] and not diagnostics["base"] and base_group_zero_equal and base_group1_alias)
    RECEIPT["raster"]={"sha256":raster,"unmodified_exact_test":exact,"instrumented_test":diagnostics,
                        "unmodified_expected_control":expected_anchor,"unmodified_group1_alias":base_group1_alias,
                        "candidate_all_groups_exact":fixed_exact,"direct_and_packed_unchanged":unchanged_direct_packed}
    save()
    for key in ["base","candidate"]:
        bins[key]={"app":build(key,"math-saver-native")}
    # Direct-only oracle is a temporary validation build, NOT a shipping fallback.
    # Preserve the packed path; only force the ordinary indexed path to direct.
    p=TREES["base"]/RUST/"src/gpu.rs"
    original=p.read_text()
    anchor="        self.indexed_enabled =\n            !self.packed_enabled && self.ranges.iter().map(|r| r.len()).sum::<usize>() >= 16_000;"
    assert original.count(anchor)==1
    try:
        p.write_text(original.replace(anchor,"        self.indexed_enabled = false;",1))
        RECEIPT["builds"]["oracle"]={"commit":BASE,"role":"validation-only direct raster oracle; packed preserved","gpu_rs_sha256":sha(p)}
        TREES["oracle"]=TREES["base"]
        bins["oracle"]={"app":build("oracle","math-saver-native")}
    finally:
        p.write_text(original)
        assert not git(TREES["base"],"status","--porcelain")
    captures={}
    for palette,case,focus in [("Gold","trefoil-orbit-fhd",True),("Garland","tree-center3",True),("Garland","tree-chase64-wide",True)]:
        pair={key:capture(key,palette,case,focus) for key in ["base","candidate","oracle"]}
        valid=all(row.get("sha256") and row["backend_expected"] and row["profile_unchanged"] for row in pair.values())
        exact_backend=(len({row["adapter"] for row in pair.values()})==1)
        captures[case]={"valid":bool(valid and exact_backend),
                        "candidate_equals_direct_oracle":bool(valid and pair["candidate"]["sha256"]==pair["oracle"]["sha256"]),
                        "base_equals_direct_oracle":bool(valid and pair["base"]["sha256"]==pair["oracle"]["sha256"]),
                        "candidate_equals_unmodified":bool(valid and pair["candidate"]["sha256"]==pair["base"]["sha256"])}
    image_ok=all(row["valid"] and row["candidate_equals_direct_oracle"] for row in captures.values()) and captures["tree-chase64-wide"]["candidate_equals_unmodified"]
    if MODE=="linux": image_ok=image_ok and all(row["candidate_equals_unmodified"] for row in captures.values())
    RECEIPT["native_images"]=captures
    ok=expected_anchor and exact["candidate"] and diagnostics["candidate"] and fixed_exact and unchanged_direct_packed and image_ok
    RECEIPT.update(status="completed_with_evidence",smoke_pass=bool(ok),gpu_timestamps="not measured; diagnostic only")
    save()
    print("R72_SMOKE_RESULT",json.dumps({"passed":ok,"raster":RECEIPT["raster"],"images":captures}),flush=True)
    sys.exit(0 if ok else 1)
except Exception as exc:
    RECEIPT.update(status="incomplete",error=repr(exc))
    save()
    raise
