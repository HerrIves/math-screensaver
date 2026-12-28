"""Native material studies, one owner-only lab. No production instrumentation."""
import hashlib,json,os,shutil,subprocess
from pathlib import Path
from PIL import Image,ImageDraw
ROOT=Path.cwd();OUT=ROOT/"electricity-evidence";OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"));assert len(icds)==1
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
H=lambda b:hashlib.sha256(b).hexdigest()
report={"base":"987dbb600deeab0678742b7a4384c248094b0c1e","head":os.environ["CANDIDATE_SHA"],"builds":{},"captures":{},"parity":[]}
def save(): (OUT/"receipt.json").write_text(json.dumps(report,indent=2))
def build(key):
 tree=ROOT/key
 assert subprocess.check_output(["git","rev-parse","HEAD"],cwd=tree,text=True).strip()==report["base" if key=="base" else "head"]
 app=tree/"native/rust-prototype";target=ROOT/"target"
 with (OUT/(key+"-build.log")).open("w") as log:
  subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"],cwd=app,env=dict(ENV,CARGO_TARGET_DIR=str(target)),stdout=log,stderr=subprocess.STDOUT,check=True)
 exe=OUT/(key+"-native");shutil.copyfile(target/"release/math-saver-native",exe);exe.chmod(0o755)
 report["builds"][key]=H(exe.read_bytes());save();return app,exe
builds={k:build(k) for k in ["base","candidate"]}
def capture(key,palette,effect,case,size,follow,zoom,phase,frames,curve):
 folder=OUT/key/case;folder.mkdir(parents=True)
 profile=folder/"profile";profile.mkdir()
 cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
 before=cfg.read_bytes();(profile/"tour-seen").write_bytes(b"")
 app,exe=builds[key]
 args=[str(exe),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve",curve,"--capture-size",size,"--capture-zoom",str(zoom),"--capture-phase",str(phase),"--capture-frames",str(frames),"--focus"]
 if follow:args.append(follow)
 if follow=='--auto-track': args.extend(['--experiment-fps','30'])
 result=subprocess.run(["/usr/bin/time","-o",str(folder/"time.txt"),"-f","%U %S %M %e",*args],cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
 log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
 assert result.returncode==0,(case,key,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
 assert cfg.read_bytes()==before
 files=sorted(folder.glob("*.ppm"));assert len(files)==frames
 for p in files:
  im=Image.open(p);assert im.size==tuple(map(int,size.split("x")));im.save(p.with_suffix(".png"));p.unlink()
 files=sorted(folder.glob("*.png"));report["captures"][key+"/"+case]={"palette":palette,"effect":effect,"size":size,"follow":follow,"zoom":zoom,"phase":phase,"sha256":[H(Image.open(p).tobytes()) for p in files],"time":(folder/"time.txt").read_text()};save();return files
palettes=["Electric Lightning","Electric Corona"]
auto=[capture("candidate",p,"Comet","auto-"+str(i),"640x360","--auto-track",1,348,240,"Trefoil") for i,p in enumerate(palettes)]
auto_sheet=Image.new("RGB",(1280,4*390),(13,19,25));d=ImageDraw.Draw(auto_sheet)
for row,n in enumerate([0,149,165,239]):
 for i,paths in enumerate(auto):
  auto_sheet.paste(Image.open(paths[n]),(i*640,row*390+24))
  d.text((i*640+10,row*390+4),palettes[i]+f" / Auto frame {n}",fill="white")
auto_sheet.save(OUT/"electricity-auto.png")
for paths in auto:
 for i,p in enumerate(paths):
  if i not in (0,149,165,239):p.unlink()
report["auto"]="240 native frames each at supported 30 FPS; 8 seconds of Auto, sampled before/during/after first dwell and transition";save()
old=["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail","Yellow Arrow","Fire Ember","Fire Molten","Water Caustic","Water Current","Wind Zephyr","Wind Sirocco"]
for i,palette in enumerate(old):
 for effect in ["Comet","Spark","Christmas Star"]:
  case=f"legacy-{i:02}-{effect.replace(' ','-')}"
  x=capture("base",palette,effect,case,"1920x1080","--follow",16,348,1,"Christmas tree")[0]
  y=capture("candidate",palette,effect,case,"1920x1080","--follow",16,348,1,"Christmas tree")[0]
  assert Image.open(x).tobytes()==Image.open(y).tobytes(),(palette,effect)
  report["parity"].append([palette,effect]);save();x.unlink();y.unlink()
for _,exe in builds.values():exe.unlink()
report["result"]="72/72 exact old palette/effect native pairs";save()
