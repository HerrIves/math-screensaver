"""Paired diagnostic material cost within one exact candidate binary.
This is not the required baseline gate or a physical power measurement."""
import hashlib, json, os, subprocess, sys
from pathlib import Path
ROOT=Path.cwd()
OUT=ROOT/"wind-timing";OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds)==1,icds
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]),CARGO_TARGET_DIR=str(ROOT/"target"))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
sys.path.insert(0,str(ROOT/"base/ci"))
import perf_gate as gate
tree=ROOT/"candidate"
fixed=(ROOT/"base/ci/perf_gate_harness.rs").read_text()
needle="        assert!(zoom <= crate::camera::MAX_ZOOM);"
assert fixed.count(needle)==1
fixed=fixed.replace(needle,'''        let palette=match std::env::var("WIND_PALETTE").unwrap().as_str(){
            "Gold"=>Palette::Gold,
            "Zephyr"=>Palette::WindZephyr,
            "Sirocco"=>Palette::WindSirocco,
            _=>panic!("invalid fixed wind material"),
        };
'''+needle)
gate.install_harness(tree,fixed)
app=tree/"native/rust-prototype"
subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-resource-gate"],cwd=app,env=ENV,check=True)
exe=ROOT/"target/release/math-saver-resource-gate"
cases=["tree-center32-wide","tree-chase16"]
receipt={"candidate":subprocess.check_output(["git","rev-parse","HEAD"],cwd=tree,text=True).strip(),"harness_sha256":hashlib.sha256(fixed.encode()).hexdigest(),"binary_sha256":hashlib.sha256(exe.read_bytes()).hexdigest(),"cases":cases,"runs":{}}
def save(): (OUT/"timing.json").write_text(json.dumps(receipt,indent=2))
def measure(palette,label):
    env={**ENV,"WIND_PALETTE":palette,"PERF_GATE_CASES":",".join(cases),"PERF_GATE_FRAMES":str(gate.FRAMES)}
    text,stats=gate.timed([str(exe)],app,env,OUT/(label+".log"))
    rec=gate.parse_scene(text,cases)
    rec["metrics"].update({f"scene_process/{k}": stats[k] for k in ("cpu_seconds","rss_kib","wall_seconds")})
    return rec
def run(name,other,n):
    blocks=[]
    for i in range(n):
        block=[]
        for j,variant in enumerate(gate.block_order(i)):
            palette="Gold" if variant=="base" else other
            label=f"{name}-{i+1}-{j+1}-{variant}"
            block.append({"variant":variant,"label":label,"result":measure(palette,label)})
            receipt["runs"][name]=blocks+[block];save()
        blocks.append(block)
    return blocks
aa=run("AA","Gold",3)
cal=gate.calibrate_blocks(aa)
receipt["calibration"]=cal;save()
receipt["summaries"]={}
for name in ("Zephyr","Sirocco"):
    ab=run(name,name,5)
    results=gate.compare_calibrated(ab,cal)
    receipt["summaries"][name]=results;save()
    for metric,value in results.items():
        print(name,metric,value["baseline"],value["candidate"],value["delta_percent"],value["verdict"],value.get("aa_resolution_percent"),flush=True)
