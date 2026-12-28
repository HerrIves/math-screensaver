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
TREES = {"base": ROOT/"baseline", "candidate": ROOT/"candidate", "constant": ROOT/"constant"}
EXPECTED = {"base": BASE, "candidate": REFS[NAME], "constant": BASE}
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
            "tree-chase32":["--curve","Christmas tree","--chase","--capture-phase","320","--capture-zoom","32","--capture-size","1920x1080"],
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

GROUP_DIAGNOSTIC = r'''
        // R72 lab-only diagnostic: isolate indexed addressing; original
        // exact assertion remains active, no tolerance or render edits.
        let diag_root = std::path::PathBuf::from(std::env::var("R72_STARDUST_OUT").unwrap());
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
            std::fs::write(diag_root.join(format!("pre-{}-direct.rgba",name)), &a).unwrap();
            std::fs::write(diag_root.join(format!("pre-{}-indexed.rgba",name)), &b).unwrap();
        }
        fresh.ranges = old_ranges;
        fresh.indexed_enabled = old_indexed;
        fresh.head_count = old_head;
'''

def replace_one(s,anchor,new):
    assert s.count(anchor)==1, "unexpected source anchor"
    return s.replace(anchor,new,1)
def patch_tree(key,patch,expected_hash,expected_sources):
    tree=TREES[key]
    assert sha(patch)==expected_hash
    run(["git","apply","--check",str(patch)],tree,key+"-"+patch.stem+"-check",env)
    run(["git","apply",str(patch)],tree,key+"-"+patch.stem+"-apply",env)
    assert set(git(tree,"diff","--name-only").splitlines())=={RUST+"/src/gpu.rs",RUST+"/src/trefoil.wgsl"}
    for n,h in expected_sources.items(): assert sha(tree/RUST/"src"/n)==h, f"{key} {n} hash mismatch"
    RECEIPT.setdefault("patches",{}).setdefault(key,[]).append({"sha256":expected_hash,"source_sha256":expected_sources})
    save()
def diagnostic(key):
    tree=TREES[key]
    p=tree/RUST/"src/gpu.rs"
    original=p.read_text()
    initial_diff=git(tree,"diff","--binary")
    # Same test-only instrumentation and diagnostic clone as stage7.
    modified=replace_one(original,"    mini_buffer: wgpu::Buffer,","    mini_buffer: wgpu::Buffer,\n    #[cfg(test)]\n    r72_diag_minis: Vec<i32>,")
    modified=replace_one(modified,"            mini_buffer,","            mini_buffer,\n            #[cfg(test)]\n            r72_diag_minis: Vec::new(),")
    modified=replace_one(modified,"                    self.packed_count = count as u32;","                    #[cfg(test)]\n                    { self.r72_diag_minis = blocks.clone(); }\n                    self.packed_count = count as u32;")
    start=modified.index("        // R71 materials only shade the existing submitted ribbon.")
    end_marker='        eprintln!("R71 actual Stardust ribbon readback: distinct materials, unchanged submitted geometry, old material restored and exact culling parity");'
    end=modified.index(end_marker,start)+len(end_marker)
    modified=modified[:start]+DIAG.read_text()+modified[end:]
    # Preserve pre-loop actual packed/unpacked and indexed/direct frames.
    # This is the original exact assertion in the diagnostic clone, writing
    # raw raster snapshots in addition; original exact test run unchanged.
    mod_packed='        let packed = render(&fresh);'
    modified=replace_one(modified,mod_packed,mod_packed+'\n        let r72_pre_root = std::path::PathBuf::from(std::env::var("R72_STARDUST_OUT").unwrap());\n        std::fs::write(r72_pre_root.join("pre-packed.rgba"), &packed).unwrap();')
    packed_assert='''        assert_eq!(
            packed,
            render(&fresh),
            "packed visibility must not change any rendered pixel"
        );'''
    modified=replace_one(modified,packed_assert,'''        let r72_pre_direct = render(&fresh);
        std::fs::write(r72_pre_root.join("pre-packed-direct.rgba"), &r72_pre_direct).unwrap();
        assert_eq!(
            packed,
            r72_pre_direct,
            "packed visibility must not change any rendered pixel"
        );''')
    whole='        let indexed = render(&fresh);'
    modified=replace_one(modified,whole,whole+'\n        std::fs::write(r72_pre_root.join("pre-indexed.rgba"), &indexed).unwrap();\n        std::fs::write(r72_pre_root.join("pre-indexed-direct.rgba"), &direct).unwrap();')
    index_anchor='        assert_eq!(\n            direct, indexed,\n            "indexed triangle order must preserve the exact raster output"\n        );'
    modified=replace_one(modified,index_anchor,GROUP_DIAGNOSTIC+index_anchor)
    out=OUT/(key+"-stardust-diagnostic-rasters")
    out.mkdir()
    RECEIPT.setdefault("diagnostic_source_sha256",{})[key]=hashlib.sha256(modified.encode()).hexdigest()
    RECEIPT["diagnostic_include_sha256"]=sha(DIAG)
    save()
    try:
        p.write_text(modified)
        result=targeted(tree,key+"-diagnostic-all-states",{"R72_STARDUST_OUT":str(out)})
    finally:
        p.write_text(original)
        assert git(tree,"diff","--binary")==initial_diff
    pairs=[("optimized","optimized-repeat"),("optimized","direct-prepared-ranges"),
           ("direct-prepared-ranges","direct-split-ranges"),("direct-prepared-ranges","direct-full"),
           ("direct-split-ranges","direct-full"),("optimized","direct-full")]
    cases={}
    for path in sorted(p for p in out.iterdir() if p.is_dir()):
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
    # If original assertions failed earlier, keep the genuine partial receipt
    # rather than converting it to a successful diagnostic.
    pre={p.name:sha(p) for p in out.glob("pre-*.rgba")}
    RECEIPT.setdefault("diagnostic",{})[key]={"complete":len(cases)==12,"pre":pre,"cases":cases,"exact_test_result":result}
    save()
    return out, cases, pre, result
try:
    RECEIPT["scope"]="Stage9 test-only derivative diagnostic; exact #61 + stage6 origin on all three independent sources; A constant footprint is visual-changing diagnostic-only, B normative derivative sum is exact-parity candidate"
    stage6=LAB/"metal-base-instance-smoke.patch"
    stage6_expected={"gpu.rs":"da81f99a38929ae5d42703ec4f3969a4d45733f36f119129bad9f92e05b16d3c",
                     "trefoil.wgsl":"81232648b5f25bd2956c7c5f8a35155a3b545f7417b52a100c295d29a1bac02e"}
    for key in ["base","candidate","constant"]:
        patch_tree(key,stage6,"0c57570eb6663e194f52d0ba2329804de9564787cb813f0916a129dd6985b15b",stage6_expected)
    # Independent one-line changes against the same stage6 reference.
    patch_tree("constant",LAB/"metal-derivative-stage9-a.patch","a9b1ee2aeedaab877c29c25c7943bf6b697e57ad01dd3628eb5033cc0d6b0140",{"gpu.rs":stage6_expected["gpu.rs"],"trefoil.wgsl":"c5216e6e6a7554a4efe9d24137d9638c3074547307000bced4f79d47e812df02"})
    patch_tree("candidate",LAB/"metal-derivative-stage9-b.patch","829660ad9d4db85334ce9be9d36f5c49080a237ec3644680084ad86f7322979e",{"gpu.rs":stage6_expected["gpu.rs"],"trefoil.wgsl":"70c753e6876502f52db9cdd95543ebc158cd428a16d1d34b44cb824d4cbc3df3"})
    originals={key:targeted(TREES[key],key+"-original-exact") for key in ["base","candidate"]}
    RECEIPT["original_tests"]=originals
    save()
    result={key:diagnostic(key) for key in ["base","candidate","constant"]}
    base_path,base_cases,base_pre,base_diag=result["base"]
    cand_path,cand_cases,cand_pre,cand_diag=result["candidate"]
    complete=len(base_cases)==len(cand_cases)==12 and set(base_cases)==set(cand_cases)
    raster_names=["pre-packed.rgba","pre-packed-direct.rgba","pre-indexed.rgba","pre-indexed-direct.rgba"]
    groups=["group0","group0_no_max_index","group0_interior","group1","group1_no_max_index","group1_interior","group2"]
    raster_names.extend(f"pre-{g}-{kind}.rgba" for g in groups for kind in ["direct","indexed"])
    pre_equal=all(n in base_pre and n in cand_pre and base_pre[n]==cand_pre[n] for n in raster_names)
    group_equal=all(cand_pre.get(f"pre-{g}-direct.rgba") and cand_pre.get(f"pre-{g}-direct.rgba")==cand_pre.get(f"pre-{g}-indexed.rgba") for g in groups)
    comparison={}
    direct_unchanged=complete
    candidate_internal_exact=complete
    geometry_unchanged=complete
    for name in sorted(set(base_cases)&set(cand_cases)):
        a,b=base_cases[name],cand_cases[name]
        same_geometry=a["state"]==b["state"]
        geometry_unchanged &= same_geometry
        direct_equal=a["sha256"]["direct-full"]==b["sha256"]["direct-full"]
        direct_unchanged &= direct_equal
        exact=all(b["comparisons"][k]["pixels"]==0 for k in ["optimized-vs-optimized-repeat","optimized-vs-direct-full"])
        candidate_internal_exact &= exact
        diff=differences((base_path/name/"direct-full.rgba").read_bytes(),(cand_path/name/"direct-full.rgba").read_bytes())
        d=OUT/(name+"-cross-source-direct.json")
        d.write_text(json.dumps(diff))
        comparison[name]={"same_geometry":same_geometry,"direct_equal":direct_equal,
                          "candidate_internal_exact":exact,"reference_optimized_delta_pixels":a["comparisons"]["optimized-vs-direct-full"]["pixels"],
                          "candidate_optimized_delta_pixels":b["comparisons"]["optimized-vs-direct-full"]["pixels"],
                          "cross_source_direct_delta":{k:v for k,v in diff.items() if k!="coordinates"},
                          "cross_source_detail_sha256":sha(d)}
    RECEIPT["cross_source"]={"complete":complete,"pre_packed_indexed_unchanged":pre_equal,"candidate_all_seven_groups_exact":group_equal,
                              "geometry_unchanged":geometry_unchanged,"direct_raster_unchanged":direct_unchanged,
                              "candidate_internal_exact":candidate_internal_exact,"cases":comparison}
    save()

    # Constant A is a causal-sensitivity diagnostic only; not an acceptance candidate.
    constant_path,constant_cases,constant_pre,constant_diag=result["constant"]
    a_comparison={}
    for name in sorted(set(base_cases)&set(constant_cases)):
        a,b=base_cases[name],constant_cases[name]
        d=differences((base_path/name/"direct-full.rgba").read_bytes(),(constant_path/name/"direct-full.rgba").read_bytes())
        target=OUT/(name+"-constant-A-cross-source-visual.json")
        target.write_text(json.dumps(d))
        a_comparison[name]={"same_geometry":a["state"]==b["state"],"reference_optimized_delta_pixels":a["comparisons"]["optimized-vs-direct-full"]["pixels"],"constant_A_optimized_delta_pixels":b["comparisons"]["optimized-vs-direct-full"]["pixels"],"constant_A_repeat_exact":b["comparisons"]["optimized-vs-optimized-repeat"]["pixels"]==0,"constant_A_visual_changes":{k:v for k,v in d.items() if k!="coordinates"},"detail_sha256":sha(target)}
    RECEIPT["constant_A_diagnostic_only"]={"complete":len(constant_cases)==12,"diagnostic_exact":constant_diag,"never_accept":True,"cases":a_comparison}
    save()
    # Actual native app images: reference and candidate both have stage6
    # zero-base addressing correction. Optical Chase32 candidate must match
    # an independent temporary direct-only reference raster oracle; the
    # baseline's known indexed material error may intentionally differ.
    captures={}
    for key in ["base","candidate"]:
        bins[key]={"app":build(key,"math-saver-native")}
    p=TREES["base"]/RUST/"src/gpu.rs"
    original=p.read_text()
    initial_diff=git(TREES["base"],"diff","--binary")
    anchor="        self.indexed_enabled =\n            !self.packed_enabled && self.ranges.iter().map(|r| r.len()).sum::<usize>() >= 16_000;"
    assert original.count(anchor)==1
    try:
        p.write_text(original.replace(anchor,"        self.indexed_enabled = false;",1))
        RECEIPT["builds"]["oracle"]={"commit":BASE,"role":"validation-only direct raster oracle; packed preserved","gpu_rs_sha256":sha(p)}
        TREES["oracle"]=TREES["base"]
        bins["oracle"]={"app":build("oracle","math-saver-native")}
    finally:
        p.write_text(original)
        assert git(TREES["base"],"diff","--binary")==initial_diff
    fixtures=[("Gold","trefoil-orbit-fhd"),("Garland","tree-center3"),("Garland","tree-chase64-wide"),
              ("Stardust Nebula","tree-chase32"),("Stardust Trail","tree-chase32")]
    for palette,case in fixtures:
        rows={key:capture(key,palette,case,True) for key in ["base","candidate","oracle"]}
        valid=all(r.get("sha256") and r["profile_unchanged"] and r["backend_expected"] for r in rows.values()) and len({r["adapter"] for r in rows.values()})==1
        captures[case+"-"+palette.replace(" ","-")]={"valid":bool(valid),
            "candidate_equals_oracle":bool(valid and rows["candidate"]["sha256"]==rows["oracle"]["sha256"]),
            "base_equals_oracle":bool(valid and rows["base"]["sha256"]==rows["oracle"]["sha256"]),
            "candidate_equals_base":bool(valid and rows["candidate"]["sha256"]==rows["base"]["sha256"])}
    image_ok=all(v["valid"] and v["candidate_equals_oracle"] and
                 (v["candidate_equals_base"] or (MODE=="mac" and k.startswith("tree-chase32-"))) for k,v in captures.items())
    RECEIPT["native_images"]=captures
    if MODE=="mac":
        # Reference must reproduce the known stage7 backend failure; it is
        # deliberately red while the new candidate must retain exact parity.
        expected_reference=(not originals["base"] and not base_diag and complete
                            and set(n for n,v in comparison.items() if v["reference_optimized_delta_pixels"])=={"chase32-1-nebula","chase32-2-trail"})
    else:
        expected_reference=originals["base"] and base_diag and complete and all(v["reference_optimized_delta_pixels"]==0 for v in comparison.values())
    ok=(expected_reference and originals["candidate"] and cand_diag and complete and pre_equal
        and direct_unchanged and candidate_internal_exact and geometry_unchanged and group_equal and image_ok and len(constant_cases)==12)
    RECEIPT.update(status="completed_with_evidence",expected_reference=bool(expected_reference),smoke_pass=bool(ok),
                   gpu_timestamps="not measured; diagnostic only")
    save()
    print("R72_DERIVATIVE_DIAGNOSTIC",json.dumps({"passed":ok,"cross_source":RECEIPT["cross_source"],"images":captures}),flush=True)
    sys.exit(0 if ok else 1)
except Exception as exc:
    RECEIPT.update(status="incomplete",error=repr(exc))
    save()
    raise
