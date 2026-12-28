"""Supplementary AMBIENT-ON calibrated workload, not replacement mandatory gate."""
import hashlib,json,os,sys,tempfile
from pathlib import Path
ROOT=Path.cwd()
REPO=ROOT/"candidate"
sys.path.insert(0,str(REPO/"ci"))
import perf_gate as gate
OUT=ROOT/"sky-timing-evidence";OUT.mkdir()
base="087413883a4a3ab0f13009dd1208081a2f45606e"
product="6e723cb2c1424a9f3ce9b3381bb8987a91d5b4cb"
head=gate.git(REPO,"rev-parse","HEAD")
# This lab commit differs from measured product only in the lab script/workflow.
assert gate.git(REPO,"rev-parse",head+"~2")==product
fixed=(REPO/"ci/perf_gate_harness.rs").read_text()
a=fixed.index('            "trefoil-orbit-fhd"')
b=fixed.index('            _ => panic!',a)
fixed=fixed[:a]+'''            "sky-gold-fhd" => ("Trefoil", Follow::Orbit, 1., 1920,1080, Palette::Gold, PointEffect::Comet, 348.),
            "sky-garland-fhd" => ("Trefoil", Follow::Orbit, 1., 1920,1080, Palette::Garland, PointEffect::Comet, 348.),
            "sky-garland-wide" => ("Trefoil", Follow::Orbit, 1., 3440,1440, Palette::Garland, PointEffect::Comet, 348.),
'''+fixed[b:]
fixed=fixed.replace("Viewport::for_scene(w,h,false,true,1.)","Viewport::for_scene(w,h,false,false,1.)")
fixed=fixed.replace("let elapsed = f64::from(i)/60.;","let elapsed = 5.2 + f64::from(i)/60.;")
fixed=fixed.replace("cam.yaw = if follow == Follow::Orbit { (elapsed * 0.12) as f32 } else { 0. };","cam.yaw = 0.;")
fixed=fixed.replace("let mut cold_ms = 0.;","let mut cold_ms = 0.;\n        let mut sky_burst_frames = 0;")
fixed=fixed.replace("let (s,v)=submitted_geometry(&scene);","assert_eq!(scene.ambient_count,64);\n                let (s,v)=submitted_geometry(&scene);\n                let (glints,n)=ambient_field(elapsed as f32,vp,Vec2::ZERO,palette == Palette::Garland);\n                assert_eq!(n,64);\n                if glints.iter().any(|g| g[2]<0.) { sky_burst_frames+=1; }")
fixed=fixed.replace("// Raw timings, absolute geometry","assert!(palette != Palette::Garland || sky_burst_frames > 0);\n        eprintln!(\"SKY_ACTIVE {id} burst_frames={sky_burst_frames}\");\n        // Raw timings, absolute geometry")
(OUT/"ambient-harness.rs").write_text(fixed)
cases=["sky-gold-fhd","sky-garland-fhd","sky-garland-wide"]
affinity=sorted(os.sched_getaffinity(0))[:2];os.sched_setaffinity(0,set(affinity))
icd=gate.discover_lavapipe_icd()
receipt={"scope":"supplementary ambient-on software Vulkan llvmpipe scene pass, 48 frames plus 8 warmups, elapsed 5.2s start; both Garland scenes include real active burst frames; no UI/readback or physical energy claim","base":base,"product":product,"head":head,"affinity":affinity,"frames":gate.FRAMES,"harness_sha256":hashlib.sha256(fixed.encode()).hexdigest(),"comparisons":{},"status":"running"}
def save(): (OUT/"evidence.json").write_text(json.dumps(receipt,indent=2))
save()
with tempfile.TemporaryDirectory(prefix="r108-ambient-lab-") as tmp:
 root=Path(tmp).resolve(); runtime=root/"xdg";runtime.mkdir(mode=0o700)
 env={**os.environ,"CARGO_TARGET_DIR":str(root/"target"),"CARGO_BUILD_JOBS":"2","WGPU_BACKEND":"vulkan","VK_DRIVER_FILES":str(icd),"VK_ICD_FILENAMES":str(icd),"LP_NUM_THREADS":str(len(affinity)),"XDG_RUNTIME_DIR":str(runtime),"LC_ALL":"C"}
 builds={}
 try:
  for ref in [base,head]:builds[ref]=gate.build(REPO,ref,root,fixed,env)
  receipt["comparisons"]["AA"]={"base":base,"candidate":base,"cases":cases,"same_scene_sha256":builds[base]["scene_sha256"]}
  calibration=gate.run_calibration(builds[base],cases,root,env,OUT,"AA",False,receipt)
  receipt["comparisons"]["AB"]={"base":base,"candidate":head,"cases":cases,"baseline_scene_sha256":builds[base]["scene_sha256"],"candidate_scene_sha256":builds[head]["scene_sha256"]}
  result=gate.run_comparison({"base":builds[base],"candidate":builds[head]},cases,root,env,OUT,"AB",False,receipt,calibration)
  receipt["status"]="confirmed_regression" if result["confirmed"] else "inconclusive_regression" if result["inconclusive"] else "no_confirmed_regression"
  receipt.update(result);save()
 except Exception as e:
  receipt.update(status="incomplete",error=str(e));save();raise
 finally:
  for ref in [base,head]:
   tree=root/ref[:12]
   if (tree/".git").exists():gate.git(REPO,"worktree","remove","--force",str(tree))
