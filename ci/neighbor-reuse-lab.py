"""Isolated diagnostic only. Uses the exact trusted gate API and unmodified workload inputs."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

repo = Path.cwd()
OUT = Path(sys.argv[1]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
MAIN = "8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1"
D9 = "d9ed2ec823af975179e683c6e0badd398e3a687a"
HEAD = "4e2273c8952c1d7b3d70d3af8fcf5983ba9826d1"
assert HEAD == subprocess.check_output(["git", "rev-parse", "HEAD^"], text=True).strip()
def show(ref, path):
    return subprocess.check_output(["git", "show", f"{ref}:{path}"])
for path in ("ci/perf_gate.py", "ci/perf_gate_harness.rs", "ci/test_perf_gate.py"):
    assert show(MAIN, path) == show(D9, path) == show(HEAD, path), path
(OUT / "trusted_gate.py").write_bytes(show(MAIN,"ci/perf_gate.py"))
spec=importlib.util.spec_from_file_location("trusted_gate", OUT/"trusted_gate.py")
gate=importlib.util.module_from_spec(spec); spec.loader.exec_module(gate)
fixed=show(MAIN,"ci/perf_gate_harness.rs").decode()
affinity=sorted(os.sched_getaffinity(0))[:2]
os.sched_setaffinity(0,set(affinity))
print("CPU",subprocess.check_output(["lscpu"],text=True),"affinity",affinity,flush=True)
cases=["tree-chase3-wide","trefoil-orbit-fhd"]
assert all(set(cases).issubset(gate.capabilities(repo, r)) for r in (MAIN,D9,HEAD))
receipt={"scope":"targeted diagnosis, NOT complete release gate", "main":MAIN,"d9":D9,"candidate":HEAD,"affinity":affinity,"comparisons":{}}
with tempfile.TemporaryDirectory(prefix="neighbor-reuse-lab-") as tmp:
    root=Path(tmp); runtime=root/"xdg"; runtime.mkdir(mode=0o700)
    icd=gate.discover_lavapipe_icd()
    env={**os.environ,"CARGO_TARGET_DIR":str(root/"target"),"CARGO_BUILD_JOBS":"2","WGPU_BACKEND":"vulkan","VK_DRIVER_FILES":str(icd),"VK_ICD_FILENAMES":str(icd),"LP_NUM_THREADS":str(len(affinity)),"XDG_RUNTIME_DIR":str(runtime),"LC_ALL":"C"}
    builds={label:gate.build(repo,ref,root,fixed,env) for label,ref in (("main",MAIN),("d9",D9),("candidate",HEAD))}
    assert builds["d9"]["specialized_ribbon"] and builds["candidate"]["specialized_ribbon"]
    for name,args in gate.FIRST.items():
        images={}
        for label in ("d9","candidate"):
            build=builds[label]
            profile=root/f"screen-{name}-{label}-profile"
            img=OUT/f"{name}-{label}.ppm"
            text,stats=gate.timed([str(build["app"]),"--profile",str(profile),"--capture",str(img),"--capture-frames","1",*args],build["tree"]/gate.RUST,env,OUT/f"{name}-{label}-capture.log")
            assert "llvmpipe" in text.lower() and "Vulkan" in text
            images[label]=hashlib.sha256(img.read_bytes()).hexdigest()
        print("SCREEN",name,images,flush=True)
        assert images["d9"]==images["candidate"],f"before/after first image changed: {name}"
    for label in ("d9","main"):
        name=f"{label}-aa"
        receipt["comparisons"][name]={}
        calibration=gate.run_calibration(builds[label],cases,root,env,OUT,name,True,receipt)
        name=f"{label}-ab"
        receipt["comparisons"][name]={}
        result=gate.run_comparison({"base":builds[label],"candidate":builds["candidate"]},cases,root,env,OUT,name,True,receipt,calibration)
        receipt["comparisons"][name]["result"]=result
        print("TARGETED RESULT",label,json.dumps(result),flush=True)
        (OUT/"evidence.json").write_text(json.dumps(receipt,indent=2))
    print("TARGETED DIAGNOSTIC COMPLETE; do not treat as full release gate",flush=True)
