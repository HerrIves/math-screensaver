"""Supplemental same-sample coverage A/A + A/B, not physical energy."""
import argparse,os,json,subprocess,time,sys
from pathlib import Path
parser=argparse.ArgumentParser()
parser.add_argument("--out",type=Path,required=True)
parser.add_argument("--binary",type=Path,required=True)
parser.add_argument("--affinity",default="6-8")
parser.add_argument("--smoke",action="store_true")
parser.add_argument("--candidate-mode",choices=["bilinear","final"],default="final")
a=parser.parse_args()
out=a.out.resolve();out.mkdir(parents=True,exist_ok=True)
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
import perf_gate as gate
cases=["attractor-orbit","attractor-center","attractor-wide"]
frames=30
env=os.environ.copy();env["PERF_GATE_CASES"]=",".join(cases);env["PERF_GATE_FRAMES"]=str(frames);env["LP_NUM_THREADS"]="3"
def run(kind,label):
    variant="single" if kind=="base" else a.candidate_mode
    output=out/f"{label}.log";tim=out/f"{label}.time"
    with output.open("w") as f:
        t=time.monotonic();proc=subprocess.Popen(["taskset","-c",a.affinity,str(a.binary.resolve())],stdout=f,stderr=subprocess.STDOUT,env={**env,"PERF_POINT_COVERAGE":variant})
        _,status,usage=os.wait4(proc.pid,0);elapsed=time.monotonic()-t;proc.returncode=os.waitstatus_to_exitcode(status)
        assert not proc.returncode,(kind,output)
        tim.write_text(f"{usage.ru_utime} {usage.ru_stime} {elapsed} {usage.ru_maxrss}")
    s=output.read_text();adapter=gate.ADAPTER.findall(s);assert len(adapter)==1
    metrics={};geometry={}
    for name,cold,prepare,wall,gpu,submitted,vertices,total in gate.RAW.findall(s):
        for k,r in (("prepare",prepare),("wall",wall),("gpu",gpu)):
            values=json.loads(r);assert len(values)==frames
            for pct in (.5,.95):metrics[f"{name}/{k}_p{int(pct*100)}_ms"]=gate.percentile(values,pct)
        metrics[f"{name}/cold_prepare_ms"]=float(cold)
        assert int(submitted)==48_000*frames
        geometry[name]={"actual_samples":int(submitted)//frames,"raster_vertices":int(vertices)//frames}
    assert len(geometry)==len(cases)
    u,sy,wall,rss=map(float,tim.read_text().split())
    metrics["scene_process/cpu_seconds"]=u+sy;metrics["scene_process/wall_seconds"]=wall;metrics["scene_process/rss_kib"]=rss
    return {"adapter":adapter[0],"metrics":metrics,"geometry":geometry}
def collect(phase,n):
    blocks=[]
    for i in range(n):
        block=[]
        for j,label in enumerate(gate.block_order(i)):
            b="base" if phase=="AA" else label
            block.append({"variant":label,"result":run(b,f"{phase}-{i}-{j}-{b}")})
        blocks.append(block)
        (out/f"{phase}-raw.json").write_text(json.dumps(blocks,indent=2))
        print(phase,i,flush=True)
    return blocks
if a.smoke:
    x=run("base","smoke-base");y=run("candidate","smoke-candidate")
    (out/"smoke-report.json").write_text(json.dumps({"base":x,"candidate":y},indent=2))
    for k in x["metrics"]:
        if "gpu_p50" in k or k.startswith("scene_process"): print(k,round(100*(y["metrics"][k]/x["metrics"][k]-1),2))
else:
    aa=collect("AA",3);ab=collect("AB",5)
    cal=gate.calibrate_blocks(aa);summary=gate.compare_calibrated(ab,cal)
    (out/"targeted-receipt.json").write_text(json.dumps({"calibration":cal,"summary":summary,"geometry":{x["variant"]:x["result"]["geometry"] for x in ab[0]}},indent=2))
    for k,v in summary.items():
        if "gpu_p50" in k or k.startswith("scene_process") or "regression" in v["verdict"]: print(k,round(v["delta_percent"],2),v["verdict"])
