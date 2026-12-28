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
assert MODE == "linux"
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
targets = {key:ROOT/("r72-target-"+key) for key in ["base","candidate"]}
runtime = ROOT/"r72-runtime"
runtime.mkdir(mode=0o700, exist_ok=True)
env = dict(os.environ, CARGO_BUILD_JOBS="2", LC_ALL="C",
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
def build_env(key):
    return dict(env,CARGO_TARGET_DIR=str(targets[key]))
def build(key, name):
    tree = TREES[key]
    label = key+"-"+name
    run(["cargo", "+"+TOOLCHAIN, "build", "--release", "--locked", "--bin", name],
        tree/RUST, label+"-build", build_env(key))
    dest = OUT/(label)
    shutil.copy2(targets[key]/"release"/name, dest)
    RECEIPT["builds"][key][name+"_sha256"] = sha(dest)
    save()
    return dest


PALETTES=["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust",
          "Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail"]
EFFECTS=["Comet","Star","Christmas Star"]
SCENES=[("Gold","map-chase16"),("Garland","tree-center32-wide"),("Gold","trefoil-orbit-fhd"),
        ("Silver Mercury","tree-center16"),("Neon Arc","trefoil-orbit-fhd"),("Stardust Trail","tree-chase64-wide")]
def source_patch(key,path,expected_sha,source_hashes):
    tree=TREES[key]
    assert sha(path)==expected_sha
    run(["git","apply","--check",str(path)],tree,key+"-patch-check",env)
    run(["git","apply",str(path)],tree,key+"-patch-apply",env)
    actual=set(git(tree,"diff","--name-only").splitlines())|set(git(tree,"ls-files","--others","--exclude-standard").splitlines())
    assert actual==set(source_hashes), (actual,set(source_hashes))
    for name,value in source_hashes.items(): assert sha(tree/name)==value, f"source hash mismatch: {key}/{name}"
    RECEIPT["builds"][key]["patch_sha256"]=expected_sha
    RECEIPT["builds"][key]["source_sha256"]=source_hashes
    save()
def fixture(profile,palette,effect):
    profile.mkdir()
    data={"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}
    config=profile/"curves.json"
    config.write_text(json.dumps(data))
    (profile/"tour-seen").write_bytes(b"")
    assert json.loads(config.read_text())==data
    return config,sha(config)
def validate_ppm(path,w,h):
    with path.open("rb") as f:header=f.read(128)
    m=re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\n",header)
    if not m or (int(m[1]),int(m[2]))!=(w,h): raise ValueError(f"{path.name}: wrong PPM size")
    if path.stat().st_size!=m.end()+w*h*3: raise ValueError("incomplete/excess PPM")
    with path.open("rb") as f:
        f.seek(m.end())
        pixels=f.read()
    if sum(v>8 for v in pixels)<100: raise ValueError("blank actual capture")
def capture_command(exe,profile,image,f):
    args=[str(exe),"--profile",str(profile),"--curve",f["curve"],"--capture",str(image),
          "--capture-phase",str(f["phase"]),"--capture-zoom",str(f["zoom"]),
          "--capture-size",f'{f["width"]}x{f["height"]}',"--capture-frames",str(f["frames"])]
    if f["focus"]:args.append("--focus")
    if f["follow"]=="center":args.append("--follow")
    elif f["follow"]=="chase":args.append("--chase")
    return args
def capture_fixture(name,palette,curve,effect,follow="orbit",zoom=1,phase=165,w=1280,h=720,frames=1,focus=True):
    return {"name":name,"palette":palette,"curve":curve,"effect":effect,"follow":follow,
            "zoom":zoom,"phase":phase,"width":w,"height":h,"frames":frames,"focus":focus}
def check_adapter(text):
    line=next((x for x in text.splitlines() if "Offscreen adapter:" in x or x.startswith("R72_SWITCH_ADAPTER")),"")
    if "Vulkan" not in line or "llvmpipe" not in line.lower(): raise ValueError("actual software Vulkan adapter missing")
    return line
def native_capture(key,f):
    folder=OUT/(key+"-native-"+f["name"])
    folder.mkdir()
    profile=folder/"profile"
    cfg,before=fixture(profile,f["palette"],f["effect"])
    image=folder/"frame.ppm"
    r=run(capture_command(bins[key]["app"],profile,image,f),TREES[key]/RUST,key+"-native-"+f["name"],env,timeout=240)
    adapter=check_adapter(r.stdout)
    frames=[image] if f["frames"]==1 else sorted(folder.glob("frame-*.ppm"))
    assert len(frames)==f["frames"] and sha(cfg)==before
    for p in frames:validate_ppm(p,f["width"],f["height"])
    return {"adapter":adapter,"profile_sha256":before,"profile_unchanged":sha(cfg)==before,
            "frame_sha256":[sha(p) for p in frames],"fixture":f}
def native_first(key,label,palette):
    with tempfile.TemporaryDirectory(dir=ROOT) as folder:
        root=Path(folder);profile=root/"profile"
        cfg,before=fixture(profile,palette,"Comet")
        f=capture_fixture("first-"+palette.replace(" ","-"),palette,"Trefoil","Comet",w=1920,h=1080,focus=False)
        image=root/"first.ppm"
        raw,stats=gate.timed(capture_command(bins[key]["app"],profile,image,f),TREES[key]/RUST,env,OUT/(label+".log"))
        adapter=check_adapter(raw)
        validate_ppm(image,1920,1080)
        assert sha(cfg)==before
        return {"adapter":adapter,"profile_sha256":before,"image_sha256":sha(image),"process":stats,"fixture":f}
def percentile(xs,q):
    return gate.percentile(xs,q)
def switch_measure(key,label,capture_dir=None):
    with tempfile.TemporaryDirectory(dir=ROOT) as folder:
        profile=Path(folder)/"profile"
        cfg,_=fixture(profile,"Gold","Comet")
        e=dict(env,R72_SWITCH_PROFILE=str(profile))
        if capture_dir is not None:
            capture_dir.mkdir()
            e["R72_SWITCH_CAPTURE_DIR"]=str(capture_dir)
        raw,stats=gate.timed([str(bins[key]["switch"])],TREES[key]/RUST,e,OUT/(label+".log"))
        adapter=check_adapter(raw)
        lines=[l for l in raw.splitlines() if l.startswith("R72_SWITCH_RAW ")]
        assert len(lines)==1, "actual switch receipt missing"
        r=json.loads(lines[0].removeprefix("R72_SWITCH_RAW "))
        rows=r["transitions"]
        expected={(a,b) for a in PALETTES[:9] for b in PALETTES[9:]}|{(b,a) for a in PALETTES[:9] for b in PALETTES[9:]}
        actual={(t["from"],t["to"]) for t in rows}
        assert len(rows)==144 and actual==expected and len(actual)==144
        assert r["restart_palette"]=="Gold" and r["restart_effect"]=="Comet" and r["restart_curve"]=="Trefoil"
        assert json.loads(cfg.read_text())["palette"]=="Gold"
        sig=[{k:v for k,v in t.items() if not k.endswith("_ms")} for t in rows]
        metrics={f"switch_process/{k}":stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")}
        metrics.update({"cold_scene/new_ms":r["scene_new_ms"],"cold_settings/first_frame_ms":r["settings_first_frame_ms"],
                        "switch/first_optical_click_ms":rows[0]["click_ms"]})
        for name,group in [("all",rows),("old_to_new",[t for t in rows if t["from"] in PALETTES[:9]]),
                           ("new_to_old",[t for t in rows if t["from"] in PALETTES[9:]])]:
            xs=[t["click_ms"] for t in group]
            metrics.update({f"switch/{name}_click_p50_ms":percentile(xs,.5),f"switch/{name}_click_p95_ms":percentile(xs,.95),
                            f"switch/{name}_click_max_ms":max(xs)})
        for name in ("press_ms","release_ms","release_submit_ms"):
            xs=[t[name] for t in rows]
            metrics[f"switch/{name.removesuffix('_ms')}_p95_ms"]=percentile(xs,.95)
        capture_hashes={}
        if capture_dir is not None:
            capture_hashes={p.name:sha(p) for p in sorted(capture_dir.glob("*.rgba"))}
            assert len(capture_hashes)==6 and all(p.stat().st_size==1920*1080*4 for p in capture_dir.glob("*.rgba"))
        return {"adapter":adapter,"metrics":metrics,"signature":sig,"raw":r,"process":stats,
                "capture_hashes":capture_hashes,"final_profile_sha256":sha(cfg)}
def cold_switch_measure(key,label):
    switch=switch_measure(key,label+"-switch")
    first={p:native_first(key,label+"-first-"+p.replace(" ","-"),p) for p in ("Gold","Silver Mercury")}
    metrics=dict(switch["metrics"])
    for p,v in first.items():
        metrics.update({f"first/{p.replace(' ','-')}/{k}":v["process"][k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
    signature={"clicks":switch["signature"],"final_profile_sha256":switch["final_profile_sha256"],
               "first":{p:{"adapter":v["adapter"],"image_sha256":v["image_sha256"],"profile_sha256":v["profile_sha256"]} for p,v in first.items()}}
    return {"adapter":switch["adapter"],"metrics":metrics,"signature":signature,"switch":switch,"first_image":first}
def scene_measure(key,palette,case,label):
    scene_env=dict(env,PERF_GATE_CASES=case,PERF_GATE_FRAMES=str(gate.FRAMES),PERF_MATERIAL=palette)
    raw,stats=gate.timed([str(bins[key]["scene"])],TREES[key]/RUST,scene_env,OUT/(label+".log"))
    res=gate.parse_scene(raw,[case])
    res["metrics"].update({f"scene_process/{k}":stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
    res["process"]=stats
    assert f"MATERIAL_PALETTE {palette}" in raw
    print(label,"scene_process",json.dumps(stats),flush=True)
    return res
def paired(name,measure):
    rec=RECEIPT["measurements"][name]={"status":"running","aa":[],"ab":[]}
    def block(dest,i,aa):
        rows=[]
        for j,variant in enumerate(gate.block_order(i)):
            key="base" if aa else variant
            label=f"{name}-{'aa' if aa else 'ab'}-{i+1}-{j+1}-{variant}"
            data=measure(key,label)
            rows.append({"variant":variant,"result":data})
            rec["partial"]=rows;save()
        dest.append(rows);rec.pop("partial",None);save()
    try:
        for i in range(3):block(rec["aa"],i,True)
        cal=gate.calibrate_blocks(rec["aa"]);rec["calibration"]=cal;save()
        for i in range(5):block(rec["ab"],i,False)
        summary=gate.compare_calibrated(rec["ab"],cal);rec["summary"]=summary
        signatures=[r["result"].get("signature") for blk in rec["aa"]+rec["ab"] for r in blk]
        if signatures[0] is not None and any(x!=signatures[0] for x in signatures):raise ValueError("actual deterministic profile/selection/raster signature differs")
        rec["status"]="measured";save()
        confirmed=[k for k,v in summary.items() if v["verdict"]=="confirmed_regression"]
        warnings=[k for k,v in summary.items() if v["verdict"] in ("measurement_unreliable","inconclusive_regression")]
        print("R72_SUMMARY",name,json.dumps({"confirmed":confirmed,"warnings":warnings}),flush=True)
        return not confirmed
    except Exception as e:
        rec.update(status="incomplete",error=repr(e));save()
        print("R72_INCOMPLETE",name,str(e),flush=True)
        return False

try:
    RECEIPT["scope"]="Separate old-palette family specialization experiment. Software Vulkan only; no physical GPU or Mac claim; no gate or release qualification."
    base_hashes={RUST+"/src/gpu.rs":"da81f99a38929ae5d42703ec4f3969a4d45733f36f119129bad9f92e05b16d3c",
                 RUST+"/src/trefoil.wgsl":"81232648b5f25bd2956c7c5f8a35155a3b545f7417b52a100c295d29a1bac02e"}
    cand_hashes={RUST+"/build.rs":"6331372219b11294c404fcc6eacde5af1ed6204a4980e40ba446e5391ec16915",
                 RUST+"/src/gpu.rs":"dba3cf82deea43c3ae6716b6a55420ab0fde0bdb6dcd6d3aab228dc06b0c5300",
                 RUST+"/src/shader_template.rs":"40ac21e5974f348d6f0ad46d3f7b36479040c3a32ddb5b6c744d8d02376ffdec",
                 RUST+"/src/trefoil.wgsl":"b39587f1f802bb337a9420855dff0455018d91ae4e05064e587624052c28a86b"}
    source_patch("base",LAB/"metal-base-instance-smoke.patch","0c57570eb6663e194f52d0ba2329804de9564787cb813f0916a129dd6985b15b",base_hashes)
    source_patch("candidate",LAB/"two-slot-materials-v2-combined.patch","cef5e57e2cfd32eb412bdaa2c2bb10bdbd970dd38b33fb1f2ae405b10dbcca12",cand_hashes)
    tests={}
    for key in ["base","candidate"]:
        bins[key]={"app":build(key,"math-saver-native")}
        r=run(["cargo","+"+TOOLCHAIN,"test","--release","--locked","--","--test-threads=1"],
              TREES[key]/RUST,key+"-full-test",build_env(key),required=False)
        tests[key]={"returncode":r.returncode,"results":[l for l in r.stdout.splitlines() if l.startswith("test result:")],
                    "generator_tests":[l for l in r.stdout.splitlines() if "experiment_shader_" in l or "shader_is_valid_wgsl" in l]}
    RECEIPT["full_tests"]=tests
    expected_gen=["shader_is_valid_wgsl","experiment_shader_sources_match_pinned_bytes","experiment_shader_generator_canonicalizes_crlf","experiment_shader_generator_rejects_bare_cr","experiment_shader_generator_rejects_unknown_marker"]
    if tests["candidate"]["returncode"]==0: assert all(any(name in l and l.endswith("ok") for l in tests["candidate"]["generator_tests"]) for name in expected_gen)
    generated={}
    for name,value in {"trefoil-legacy.wgsl":"d9ee67662d76893de446c6c7cf2b89886489e072f8013739e965d43c721148a7",
                       "trefoil-optical.wgsl":"91bc7d1f2439c898f62fc20c6ec230cd3edb33d83447705e152d694e6f47ff7b"}.items():
        paths=[p for p in (targets["candidate"]/"release"/"build").rglob(name) if p.parent.name=="out"]
        assert paths and all(sha(p)==value for p in paths), f"generated hash mismatch {name}"
        generated[name]=value
    RECEIPT["generated_shaders"]=generated
    save()
    if any(v["returncode"]!=0 for v in tests.values()):
        RECEIPT.update(status="stopped",reason="full functional suite failed");save();sys.exit(1)
    # All actual preset profiles and every canonical figure.
    formulas=[]
    for path in sorted(list((TREES["base"]/"collections").glob("*.json"))+list((TREES["base"]/RUST/"collections").glob("*.json"))):
        item=json.loads(path.read_text())
        formulas.append(item["name"])
    assert len(formulas)==10 and len(set(formulas))==10, formulas
    RECEIPT["canonical_figures"]=formulas
    fixtures=[capture_fixture(f"palette-{i:02}",p,"Trefoil","Comet") for i,p in enumerate(PALETTES)]
    # One representative state per figure: all three point effects and camera modes.
    for i,name in enumerate(formulas):
        follow=["orbit","center","chase"][i%3]
        zoom=[1,3,16][i%3]
        phase=719 if name=="Sin-Cos Map" else (320 if name=="Christmas tree" else 165)
        fixtures.append(capture_fixture(f"figure-{i:02}",PALETTES[(i*5)%17],name,EFFECTS[i%3],follow,zoom,phase))
    fixtures.extend([
        capture_fixture("old-normal-ui","Gold","Trefoil","Comet",focus=False),
        capture_fixture("old-map-chase16","Gold","Sin-Cos Map","Star","chase",16,719,1920,1080),
        capture_fixture("old-tree-center32wide","Garland","Christmas tree","Comet","center",32,348,3456,1440),
        capture_fixture("new-silver-center16","Silver Mercury","Christmas tree","Comet","center",16,348,1920,1080),
        capture_fixture("new-neon-chase64","Neon Arc","Christmas tree","Comet","chase",64,320,1920,1080),
        capture_fixture("new-stardust-chase32","Stardust Trail","Christmas tree","Comet","chase",32,320,1920,1080),
        capture_fixture("old-motion","Gold","Christmas tree","Star","chase",16,320,1920,1080,8),
        capture_fixture("new-motion","Stardust Nebula","Christmas tree","Comet","chase",32,320,1920,1080,8),
    ])
    parity={}
    for f in fixtures:
        rows={key:native_capture(key,f) for key in ["base","candidate"]}
        equal=rows["base"]["frame_sha256"]==rows["candidate"]["frame_sha256"] and rows["base"]["adapter"]==rows["candidate"]["adapter"]
        parity[f["name"]]={"equal":equal,**rows}
        RECEIPT["captures"]=parity;save()
        if not equal:
            RECEIPT.update(status="stopped",reason=f"actual native raster mismatch: {f['name']}")
            save();sys.exit(1)
    # Every palette has a distinct selected color/raster; full test suite also
    # covers actual settings clicks and persistence. No silent fallback.
    assert len({parity[f"palette-{i:02}"]["base"]["frame_sha256"][0] for i in range(17)})==17
    RECEIPT["functional_and_native_exact"]=True;save()
    for key,tree in TREES.items():
        probe=tree/RUST/"src/bin/r72-switch-probe.rs"
        probe.parent.mkdir(exist_ok=True)
        shutil.copy2(LAB/"switch_probe.rs",probe)
        bins[key]["switch"]=build(key,"r72-switch-probe")
    # Actual validation render checkpoints separate from timed samples.
    validation={key:switch_measure(key,key+"-switch-validation",OUT/(key+"-switch-rasters")) for key in ["base","candidate"]}
    equal=(validation["base"]["signature"]==validation["candidate"]["signature"] and
           validation["base"]["capture_hashes"]==validation["candidate"]["capture_hashes"] and
           validation["base"]["final_profile_sha256"]==validation["candidate"]["final_profile_sha256"])
    RECEIPT["switch_validation"]=validation;RECEIPT["switch_validation_exact"]=equal;save()
    if not equal:
        RECEIPT.update(status="stopped",reason="actual switch UI/profile raster mismatch");save();sys.exit(1)
    # All metric sets and all 3AA + 5AB blocks fixed before execution.
    # No confirmed growth required to continue to supplemental scenes;
    # uncertainty remains a warning, not a resource qualification.
    ok=paired("cold-switch-and-first-image",cold_switch_measure)
    if not ok:
        RECEIPT.update(status="stopped",reason="confirmed cold/startup/switch increase or incomplete actual measurement")
        save();sys.exit(1)
    for key,tree in TREES.items():
        gate.install_harness(tree,fixed)
        bins[key]["scene"]=build(key,"math-saver-resource-gate")
    RECEIPT["fixed_scene_workloads"]=SCENES;save()
    for palette,case in SCENES:
        if not paired(case+"-"+palette.replace(" ","-"),lambda key,label:scene_measure(key,palette,case,label)):
            RECEIPT.update(status="stopped",reason=f"confirmed or incomplete scene: {case}/{palette}")
            save();sys.exit(1)
    RECEIPT.update(status="completed_with_evidence",qualification="supplemental only; no physical GPU or release pass")
    save()
except Exception as exc:
    RECEIPT.update(status="incomplete",error=repr(exc))
    save()
    raise
