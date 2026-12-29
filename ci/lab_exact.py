"""Laboratory: the exact gate scenes, memory by step and by kind. Not for merging."""
import json, os, subprocess, sys, tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import perf_gate as gate

STAGE = r'''
fn lab_stage(id:&str,name:&str){
    let status=std::fs::read_to_string("/proc/self/status").unwrap();
    let kib=|k:&str|->f64{status.lines().find(|l|l.starts_with(k)).unwrap().split_whitespace().nth(1).unwrap().parse::<f64>().unwrap()/1024.};
    let mut kinds=[0f64;5];
    let mut kind=0;
    for line in std::fs::read_to_string("/proc/self/smaps").unwrap().lines(){
        let mut w=line.split_whitespace();
        let first=w.next().unwrap_or("");
        if first.contains('-') && !first.ends_with(':') {
            let perms=w.next().unwrap_or("");
            let path=w.nth(3).unwrap_or("");
            let start=u64::from_str_radix(first.split('-').next().unwrap(),16).unwrap();
            kind=if path=="[heap]"{0}else if path.starts_with('/'){4}else if perms.contains('x'){3}
                else if start%(64<<20)==0{1}else{2};
        } else if first=="Rss:" { kinds[kind]+=w.next().unwrap().parse::<f64>().unwrap()/1024.; }
    }
    eprintln!("STAGE {id}|{name}|peak {:.0}|now {:.0}|heap {:.0}|arenas {:.0}|anon {:.0}|code {:.0}|files {:.0}",
        kib("VmHWM:"),kib("VmRSS:"),kinds[0],kinds[1],kinds[2],kinds[3],kinds[4]);
    let _=std::fs::write("/proc/self/clear_refs","5");
}
'''


def insert(text, anchor, extra):
    assert text.count(anchor) == 1, anchor
    return text.replace(anchor, anchor + extra)


fixed = Path(__file__).with_name("perf_gate_harness.rs").read_text()
fixed = insert(fixed, "let mut scene = SceneGpu::new(&device,format);", '\n        lab_stage(id,"renderer");')
fixed = insert(fixed, "if waited>0. { waits.push(waited); }", '\n            if i==0 { lab_stage(id,"program"); }')
fixed = insert(fixed, "total_segments+=u64::from(scene.cache.segments)+1;\n            }",
               '\n            if i==0 { lab_stage(id,"first frame"); }\n            if i==1 { lab_stage(id,"second frame"); }')
fixed = insert(fixed, "total={total_segments}\");", '\n        lab_stage(id,"end");')
fixed += STAGE
part, repo = sys.argv[1], Path.cwd()
cpus = sorted(os.sched_getaffinity(0))[:2]
os.sched_setaffinity(0, set(cpus))
root = Path(tempfile.mkdtemp())
icd = str(gate.discover_lavapipe_icd())
runtime = root / "xdg"; runtime.mkdir(mode=0o700)
env = {**os.environ, "CARGO_TARGET_DIR": str(root/"target"), "CARGO_BUILD_JOBS": "2", "WGPU_BACKEND": "vulkan",
       "VK_DRIVER_FILES": icd, "VK_ICD_FILENAMES": icd, "LP_NUM_THREADS": "2",
       "XDG_RUNTIME_DIR": str(runtime), "LC_ALL": "C"}
if part == "trace":
    env.update(CARGO_PROFILE_RELEASE_DEBUG="1", CARGO_PROFILE_RELEASE_STRIP="none")
base = gate.git(repo, "rev-parse", "e2de5cd7424a64f85556526e0b621301ce6fba6b")
head = gate.git(repo, "rev-parse", "HEAD")
builds = {ref: gate.build(repo, ref, root, fixed, env)["scene"] for ref in (base, head)}
cases = sorted(gate.COMMON) if hasattr(gate, "COMMON") else None
ORDER = ("trefoil-orbit-fhd,tree-orbit-wide,tree-center16,tree-chase3-wide,tree-chase16,map-chase16,"
         "tree-center32-wide,tree-chase64,tree-chase64-wide,tree-christmas64")
VARIANTS = {
    **{p: [("base", {}), ("special", {}), ("release", {"RIBBON_RELEASE": "1"}),
        ("release keep", {"RIBBON_RELEASE": "1", "RIBBON_MARK": "0", "RIBBON_KEEP": "1"})] for p in ("rel1", "rel2")},
    "ways": [("base", {}), ("special", {}), ("inline", {"RIBBON_INLINE": "1"}),
             ("base one arena", {"MALLOC_ARENA_MAX": "1"}), ("special one arena", {"MALLOC_ARENA_MAX": "1"})],
    "trims": [("base", {}), ("special", {}), ("trim1", {"RIBBON_TRIM": "1"}), ("trim3", {"RIBBON_TRIM": "3"}),
              ("trim3 inline", {"RIBBON_TRIM": "3", "RIBBON_INLINE": "1"})],
}
if part == "trace":
    for ref, name in ((base, "base"), (head, "special")):
        run = {**env, "PERF_GATE_CASES": ORDER, "PERF_GATE_FRAMES": "30"}
        subprocess.run(["heaptrack", "-o", f"/tmp/{name}", str(builds[ref])], env=run, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
else:
    for r in range(3):
        for name, extra in VARIANTS[part]:
            ref = base if name.startswith("base") else head
            out = subprocess.run([str(builds[ref])], env={**env, **extra, "PERF_GATE_CASES": ORDER, "PERF_GATE_FRAMES": "30"},
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=True).stdout
            for line in out.splitlines():
                if line.startswith("RELEASE"):
                    print(f"EXACTR {name} {line}", flush=True)
                if line.startswith("STAGE"):
                    print(f"EXACT {name}|{r}|{line[6:]}", flush=True)
