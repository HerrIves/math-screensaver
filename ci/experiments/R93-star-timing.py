"""Diagnostic paired visible-ambient render cost; required gate is kept separate."""
import hashlib, json, os, shutil, subprocess, sys
from pathlib import Path
ROOT=Path.cwd()
OUT=ROOT/"star-timing";OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds)==1,icds
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]),CARGO_TARGET_DIR=str(ROOT/"target"))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
sys.path.insert(0,str(ROOT/"base/ci"))
import perf_gate as gate
fixed=(ROOT/"base/ci/perf_gate_harness.rs").read_text()
needle="Viewport::for_scene(w,h,false,true,1.)"
assert fixed.count(needle)==1
fixed=fixed.replace(needle,"Viewport::for_scene(w,h,false,false,1.)")
cases=["trefoil-orbit-fhd","tree-chase16"]
receipt={"harness_sha256":hashlib.sha256(fixed.encode()).hexdigest(),"cases":cases,"builds":{},"comparisons":{}}
builds={}
for key in ["base","candidate"]:
    tree=ROOT/key
    gate.install_harness(tree,fixed)
    app=tree/"native/rust-prototype"
    subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-resource-gate"],cwd=app,env=ENV,check=True)
    exe=ROOT/(key+"-star-scene")
    shutil.copyfile(ROOT/"target/release/math-saver-resource-gate",exe);exe.chmod(0o755)
    builds[key]={"tree":tree,"scene":exe,"app":ROOT/(key+"-native")}
    receipt["builds"][key]={"revision":subprocess.check_output(["git","rev-parse","HEAD"],cwd=tree,text=True).strip(),"sha256":hashlib.sha256(exe.read_bytes()).hexdigest()}
def save(): (OUT/"timing.json").write_text(json.dumps(receipt,indent=2))
def compare(name,bs,count):
    blocks=[]
    receipt["comparisons"][name]={}
    for _ in range(count):
        gate.collect_block(bs,cases,ROOT,ENV,OUT,name,False,receipt,blocks)
    return blocks
aa=compare("AA",{"base":builds["base"],"candidate":builds["base"]},3)
cal=gate.calibrate_blocks(aa);receipt["calibration"]=cal;save()
ab=compare("AB",builds,5)
results=gate.compare_calibrated(ab,cal)
receipt["summary"]=results;save()
for metric,value in results.items():
    print(metric,value["baseline"],value["candidate"],value["delta_percent"],value["verdict"],value.get("aa_resolution_percent"),flush=True)
