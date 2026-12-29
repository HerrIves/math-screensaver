import argparse,os,re,sys,json,subprocess,statistics,math,time
from pathlib import Path
parser=argparse.ArgumentParser(description="Supplemental original-only fractal context paired measure; does not replace CI")
parser.add_argument("--out",type=Path,required=True)
parser.add_argument("--baseline",type=Path,required=True)
parser.add_argument("--candidate",type=Path,required=True)
parser.add_argument("--affinity",default="0-5")
parser.add_argument("--smoke",action="store_true")
args=parser.parse_args()
p=args.out.resolve();p.mkdir(parents=True,exist_ok=True)
binaries={"base":args.baseline.resolve(),"candidate":args.candidate.resolve()}
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
import perf_gate as gate
cases=[f"{c}-{v}" for c in ["koch","dragon","nebula"] for v in ["orbit","track","chase","track16","chase8"]]
frames=30
env=os.environ.copy()
env["PERF_GATE_CASES"]=",".join(cases)
env["PERF_GATE_FRAMES"]=str(frames)
env["LP_NUM_THREADS"]="4"
def run(kind, label):
    output=p/f"{label}.log";tim=p/f"{label}.time"
    with output.open("w") as f:
        t0=time.monotonic()
        proc=subprocess.Popen(["taskset","-c",args.affinity,str(binaries[kind])],stdout=f,stderr=subprocess.STDOUT,env=env)
        _,status,usage=os.wait4(proc.pid,0);elapsed=time.monotonic()-t0
        proc.returncode=os.waitstatus_to_exitcode(status)
        assert proc.returncode==0, (kind,proc.returncode,output)
        tim.write_text(f"{usage.ru_utime} {usage.ru_stime} {elapsed} {usage.ru_maxrss}")
    s=output.read_text();adapter=gate.ADAPTER.findall(s);assert len(adapter)==1
    metrics={}
    for name,cold,prepare,wall,gpu,submitted,vertices,total in gate.RAW.findall(s):
        for k,r in (("prepare",prepare),("wall",wall),("gpu",gpu)):
            values=json.loads(r);assert len(values)==frames
            for pct in (.5,.95):metrics[f"{name}/{k}_p{int(pct*100)}_ms"]=gate.percentile(values,pct)
        metrics[f"{name}/cold_prepare_ms"]=float(cold)
        metrics[f"{name}/submitted_segments"]=int(submitted)
        metrics[f"{name}/submitted_vertices"]=int(vertices)
    assert len(metrics)==len(cases)*9,(len(metrics),len(cases))
    u,sy,wall,rss=map(float,tim.read_text().split())
    metrics["scene_process/cpu_seconds"]=u+sy;metrics["scene_process/wall_seconds"]=wall;metrics["scene_process/rss_kib"]=rss
    return {"adapter":adapter[0],"metrics":metrics}
def collect(phase, n, current=[]):
    blocks=list(current)
    for i in range(len(blocks),n):
        block=[]
        for j,label in enumerate(gate.block_order(i)):
            b="base" if phase=="AA" else label
            block.append({"variant":label,"result":run(b,f"{phase}-{i}-{j}-{b}")})
        blocks.append(block)
        (p/f"{phase}-raw.json").write_text(json.dumps(blocks,indent=2))
        print(phase,i,flush=True)
    return blocks
if args.smoke:
    a=run("base","smoke-base");b=run("candidate","smoke-candidate")
    report={k:{"base":a["metrics"][k],"candidate":b["metrics"][k],"delta_percent":100*(b["metrics"][k]/a["metrics"][k]-1)} for k in a["metrics"]}
    (p/"smoke-report.json").write_text(json.dumps(report,indent=2))
    for k,v in report.items():
        if "gpu_p50" in k or "submitted_segments" in k or k.startswith("scene_process"): print(k,round(v["delta_percent"],2))
else:
    aa=collect("AA",3);ab=collect("AB",5)
    cal=gate.calibrate_blocks(aa);summary=gate.compare_calibrated(ab,cal)
    (p/"targeted-receipt.json").write_text(json.dumps({"calibration":cal,"summary":summary},indent=2))
    for k,v in summary.items():
        if "gpu_p50" in k or "submitted_segments" in k or k.startswith("scene_process") or "regression" in v["verdict"]: print(k,round(v["delta_percent"],2),v["verdict"])
