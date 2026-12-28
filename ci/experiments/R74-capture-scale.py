"""Capture-only fixed R74 experiment. No production settings or gate changes."""
import hashlib
import json
import math
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import numpy as np

ROOT = Path.cwd()
OUT = ROOT / "r74-evidence"
OUT.mkdir()
ENV = os.environ.copy()
icds = list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds) == 1, icds
ENV.update(WGPU_BACKEND="vulkan", VK_DRIVER_FILES=str(icds[0]), VK_ICD_FILENAMES=str(icds[0]))
# Fixed CPU affinity, same for all variants.
affinity = sorted(os.sched_getaffinity(0))[:2]
assert len(affinity) == 2
os.sched_setaffinity(0, set(affinity))
sha = lambda data: hashlib.sha256(data).hexdigest()
BASE = "e9e7aa2a6dd2b52e2a0400e9f177862e37166455"
expected = {"base": BASE, "candidate": os.environ["CANDIDATE_SHA"]}
builds = {}
receipt = {"scope": "Capture-only lab, software Vulkan llvmpipe. No direct physical energy or interactive acceptance.",
           "affinity": affinity, "builds": {}, "visual": {}, "timing": {}}
def save():
    (OUT/"receipt.json").write_text(json.dumps(receipt, indent=2))
for key, revision in expected.items():
    tree = ROOT/key
    assert subprocess.check_output(["git","rev-parse","HEAD"], cwd=tree, text=True).strip() == revision
    app = tree/"native/rust-prototype"
    target = ROOT/f"target-{key}"
    env = dict(ENV, CARGO_TARGET_DIR=str(target))
    with (OUT/f"{key}-build.log").open("w") as log:
        subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"], cwd=app, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    exe = target/"release/math-saver-native"
    builds[key] = (app, exe)
    receipt["builds"][key] = {"revision": revision, "binary_sha256": sha(exe.read_bytes())}
save()

# All screens rendered at native output dimensions. UI is visible in all normal captures.
# Gold Center32 representative 4K, Neon Tube high zoom, Silver Mercury Retina-like.
CASES = {
    "4k-gold-center32": ("3840x2160", "Gold", "Comet", "--follow", "348", "32", 1),
    "4k-neon-tube-chase64": ("3840x2160", "Neon Tube", "Comet", "--chase", "320", "64", 1),
    "retina-silver-center16": ("2880x1800", "Silver Mercury", "Comet", "--follow", "348", "16", 1),
    "4k-gold-center32-motion": ("3840x2160", "Gold", "Comet", "--follow", "348", "32", 8),
}

def ppm(path, size):
    data = path.read_bytes()
    header = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\n", data)
    assert header, path
    dimensions = tuple(map(int, header.groups()))
    assert dimensions == tuple(map(int, size.split("x"))), (path, dimensions)
    rgb = np.frombuffer(data[header.end():], dtype=np.uint8)
    assert rgb.size == dimensions[0]*dimensions[1]*3, path
    assert np.any(rgb), path
    return data, rgb.reshape((dimensions[1],dimensions[0],3))

def run(folder, key, case, scale=100, ui_only=False, timing=False, keep=True):
    size,palette,effect,follow,phase,zoom,frames = CASES[case]
    path = folder/"frame.ppm"
    folder.mkdir(parents=True)
    profile = folder/"profile"
    profile.mkdir()
    config = profile/"curves.json"
    config.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
    (profile/"tour-seen").write_bytes(b"")
    before = config.read_bytes()
    app, exe = builds[key]
    env = ENV.copy()
    if key == "candidate":
        env.update(MATHSAVER_EXPERIMENT_SCENE_SCALE=str(scale),
                   MATHSAVER_EXPERIMENT_UI_ONLY="1" if ui_only else "0",
                   MATHSAVER_EXPERIMENT_TIMING="1" if timing else "0")
    args = [str(exe),"--profile",str(profile),"--capture",str(path),"--capture-frames",str(frames),
            "--curve","Christmas tree","--capture-phase",phase,"--capture-zoom",zoom,
            "--capture-size",size,follow]
    time_path=folder/"process-time.txt"
    result = subprocess.run(["/usr/bin/time","-o",str(time_path),"-f","%U %S %M %e",*args],
        cwd=app, env=env, text=True, capture_output=True, timeout=300)
    log = result.stdout+result.stderr
    (folder/"capture.log").write_text(log)
    assert result.returncode==0,(case,key,scale,result.returncode)
    assert "llvmpipe" in log.lower() and "Vulkan" in log
    assert config.read_bytes()==before
    dimensions=tuple(map(int,size.split("x")))
    scene=tuple(max(1,(v*scale+50)//100) for v in dimensions)
    if key=="candidate":
        assert f"scale={scale} native={dimensions[0]}x{dimensions[1]} scene={scene[0]}x{scene[1]}" in log, log[:300]
    ppms= sorted(folder.glob("frame-*.ppm")) if frames>1 else [path]
    assert len(ppms)==frames,(folder,len(ppms))
    hashes={p.name:sha(ppm(p,size)[0]) for p in ppms}
    if frames>1: assert len(set(hashes.values()))==frames
    u,s,rss,wall=map(float,time_path.read_text().split())
    info={"key":key,"case":case,"scale":scale,"ui_only":ui_only,"timing":timing,
          "native":dimensions,"scene":scene,"profile_sha256":sha(before),"hashes":hashes,
          "cpu_seconds":u+s,"rss_kib":rss,"wall_seconds":wall,"gpu_timestamps":False}
    lines=[line for line in log.splitlines() if "EXPERIMENT_GPU " in line]
    if timing and lines:
        assert len(lines)==4, (case,len(lines),log)
        records=[{k:float(v) for k,v in re.findall(r"(\w+)=([0-9.]+)ms",l)} for l in lines]
        assert all("scene" in d and "ui" in d and "total" in d for d in records)
        assert all((("upscale" in d)==(scale<100)) for d in records)
        assert all(d["total"]>0 for d in records)
        info["pass_ms_last3_median"]={name:statistics.median(d[name] for d in records[-3:]) for name in records[-1]}
        info["gpu_timestamps"]=True
        info["pass_ms_raw"]=records
    if not keep:
        for p in ppms:p.unlink()
    return info

def image_diff(p,q,size):
    raw_a,a=ppm(p,size);raw_b,b=ppm(q,size)
    if raw_a==raw_b:return {"exact":True,"changed_pixels":0,"max_channel_delta":0,"mean_abs_channel_delta":0.0}
    diff=np.abs(a.astype(np.int16)-b.astype(np.int16))
    return {"exact":False,"changed_pixels":int(np.count_nonzero(np.any(diff!=0,axis=2))),
            "max_channel_delta":int(diff.max()),"mean_abs_channel_delta":float(diff.mean())}

# First qualify unchanged 100% reference, then retain reduced scale screenshots.
for case in CASES:
    size=CASES[case][0]
    folders={}
    current={}
    for key,scale in [("base",100),("candidate",100),("candidate",85),("candidate",75)]:
        label=f"{key}-{scale}"
        folder=OUT/"visual"/case/label
        folders[label]=folder
        current[label]=run(folder,key,case,scale)
        if label=="candidate-100":
            assert current[label]["hashes"]==current["base-100"]["hashes"], f"100% native mismatch {case}"
    for label in ("candidate-100","candidate-85","candidate-75"):
        current[label]["diffs"]={n:image_diff(folders["base-100"]/n,folders[label]/n,size)
             for n in current["base-100"]["hashes"]}
    receipt["visual"][case]=current
    save()

# Actual UI-only output of identical visible App UI on native canvas, independent of changed
# transparent scene underneath. It must remain exact at both sizes.
receipt["ui_only"]={}
for case in ("4k-gold-center32","retina-silver-center16"):
    refs={}
    for scale in (100,85,75):
        folder=OUT/"ui-only"/case/str(scale)
        refs[str(scale)]=run(folder,"candidate",case,scale,ui_only=True)
    assert all(v["hashes"]==refs["100"]["hashes"] for v in refs.values()),f"native UI mismatch {case}"
    receipt["ui_only"][case]=refs
    save()

# Pre-register exact paired resource experiment, one normal 4K Center32 case.
# Timed capture includes fixed four App frames, synchronous timestamp readback when
# supported, output readback and PPM write, not production interactive pacing or watts.
CASE="4k-gold-center32"
receipt["timing"]={"case":CASE,"protocol":"3 fixed AA blocks, 5 AB per reduced scale, counterbalanced ABBA/BAAB; each capture 4 warmup/App frames; GPU medians of last 3 passes; whole process first image includes timing, readback and PPM write.","AA":[],"AB":{"85":[],"75":[]}}
def block(label, scales):
    samples=[]
    for i,sc in enumerate(scales):
        folder=OUT/"timing"/label/str(i)
        info=run(folder,"candidate",CASE,sc,timing=True,keep=False)
        # Instrumented direct and reduced paths must reproduce untimed captured output.
        assert info["hashes"]==receipt["visual"][CASE][f"candidate-{sc}"]["hashes"],("instrumentation changes image",label,i)
        samples.append(info)
    return samples
for i in range(3):
    receipt["timing"]["AA"].append(block(f"AA-{i}",[100,100,100,100]))
    save()
# Interleave scales by block, never select by first results.
for i in range(5):
    for sc in ([85,75] if i%2==0 else [75,85]):
        scales=[100,sc,sc,100] if i%2==0 else [sc,100,100,sc]
        receipt["timing"]["AB"][str(sc)].append(block(f"AB-{sc}-{i}",scales))
        save()

# Fixed AA labels by ABBA/BAAB positions; lower/higher diagnostic mirrored,
# no policy or confidence claim. Missing GPU queries yield no GPU result.
def metrics(sample):
    out={k:sample[k] for k in ("cpu_seconds","rss_kib","wall_seconds")}
    out.update({"frame_"+k+"_ms":v for k,v in sample.get("pass_ms_last3_median",{}).items()})
    return out
AA=receipt["timing"]["AA"]
aab=[]
for i,b in enumerate(AA):
    ai=[0,3] if i%2==0 else [1,2]
    bi=[1,2] if i%2==0 else [0,3]
    aab.append(([metrics(b[j]) for j in ai],[metrics(b[j]) for j in bi]))
def paired(a,b,k):
    return math.log(statistics.median(x[k] for x in b)/statistics.median(x[k] for x in a))
def pooled(pairs,k):
    return math.log(statistics.median(x[k] for _,b in pairs for x in b)/statistics.median(x[k] for a,_ in pairs for x in a))
summary={}
for sc in (85,75):
    pairs=[]
    for block_samples in receipt["timing"]["AB"][str(sc)]:
        pairs.append(([metrics(x) for x in block_samples if x["scale"]==100],
                      [metrics(x) for x in block_samples if x["scale"]==sc]))
    keys=set.intersection(*(set(x) for a,b in aab+pairs for x in a+b))
    result={}
    for k in sorted(keys):
        if any(x[k]<=0 for a,b in aab+pairs for x in a+b):continue
        aa=max(abs(pooled(aab,k)),*(abs(paired(a,b,k)) for a,b in aab))
        p=pooled(pairs,k)
        ratios=[paired(a,b,k) for a,b in pairs]
        lower=sum(r<0 for r in ratios);higher=sum(r>0 for r in ratios)
        down_disjoint=sum(max(x[k] for x in b)<min(x[k] for x in a) for a,b in pairs)
        up_disjoint=sum(min(x[k] for x in b)>max(x[k] for x in a) for a,b in pairs)
        lower_beyond=sum(r < -aa for r in ratios); higher_beyond=sum(r>aa for r in ratios)
        unreliable=100*math.expm1(aa)>(2 if k=="rss_kib" else 10)
        down=(not unreliable and p < -aa and lower>=4 and down_disjoint>=3 and lower_beyond>=3)
        up=(not unreliable and p > aa and higher>=4 and up_disjoint>=3 and higher_beyond>=3)
        result[k]={"base":statistics.median(x[k] for a,_ in pairs for x in a),
                   "candidate":statistics.median(x[k] for _,b in pairs for x in b),
                   "delta_percent":100*math.expm1(p),"AA_percent":100*math.expm1(aa),
                   "lower":[lower,down_disjoint,lower_beyond],"higher":[higher,up_disjoint,higher_beyond],
                   "diagnostic":"unreliable" if unreliable else "lower" if down else "higher" if up else "uncertain"}
    ups=[x["pass_ms_last3_median"]["upscale"] for b in receipt["timing"]["AB"][str(sc)] for x in b if "upscale" in x.get("pass_ms_last3_median",{})]
    if ups:result["unpaired_upscale_median_ms"]=statistics.median(ups)
    summary[str(sc)]=result
receipt["timing"]["summary"]=summary
save()
print(json.dumps(summary,indent=2))
