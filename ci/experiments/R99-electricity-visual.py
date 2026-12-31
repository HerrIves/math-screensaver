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
 result=subprocess.run(["/usr/bin/time","-o",str(folder/"time.txt"),"-f","%U %S %M %e",*args],cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
 log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
 assert result.returncode==0,(case,key,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
 assert cfg.read_bytes()==before
 files=sorted(folder.glob("*.ppm"));assert len(files)==frames
 for p in files:
  im=Image.open(p);assert im.size==tuple(map(int,size.split("x")));im.save(p.with_suffix(".png"));p.unlink()
 files=sorted(folder.glob("*.png"));report["captures"][key+"/"+case]={"palette":palette,"effect":effect,"size":size,"follow":follow,"zoom":zoom,"phase":phase,"sha256":[H(Image.open(p).tobytes()) for p in files],"time":(folder/"time.txt").read_text()};save();return files
cases=[("trefoil-orbit","1920x1080",None,1,348,8,"Trefoil"),("trefoil-chase","1920x1080","--chase",16,320,8,"Trefoil"),("koch-orbit","1920x1080",None,1,348,1,"Koch snowflake"),("koch-chase","1920x1080","--chase",8,320,8,"Koch snowflake"),("tree-orbit-4k","3840x2160",None,1,348,1,"Christmas tree")]
palettes=["Neon Arc","Electric Lightning","Electric Corona"]
for case,*params in cases:
 files=[capture("base" if i==0 else "candidate",p,"Comet",case+"-"+str(i),*params) for i,p in enumerate(palettes)]
 idx=[0,3,7] if len(files[0])>1 else [0]
 sheet=Image.new("RGB",(1500,len(idx)*310),(13,19,25));d=ImageDraw.Draw(sheet)
 for row,n in enumerate(idx):
  for j,paths in enumerate(files):
   im=Image.open(paths[n]);im.thumbnail((500,280));x=j*500;y=row*310
   sheet.paste(im,(x+(500-im.width)//2,y+24));d.text((x+10,y+6),palettes[j]+f" / frame {n}",fill="white")
 sheet.save(OUT/(case+"-contact.png"))
 if len(idx)>1:
  sheet=Image.new("RGB",(1800,630),(13,19,25));d=ImageDraw.Draw(sheet)
  for j,paths in enumerate(files):
   im=Image.open(paths[0]);x,y=im.width//2,im.height//2
   sheet.paste(im.crop((x-300,y-300,x+300,y+300)),(j*600,30));d.text((j*600+10,8),palettes[j]+" / 1:1",fill="white")
  sheet.save(OUT/(case+"-1to1.png"))
# Actual consecutive native frames, 60Hz engine capture. Side-by-side
# 30fps animated comparison samples each second original frame, no
# interpolated/generated images, same scene and phase in both columns.
files=[capture("candidate",p,"Comet","motion-"+str(i),"1280x720","--chase",16,320,90,"Trefoil") for i,p in enumerate(palettes[1:])]
animated=[]
for i in range(0,90,2):
 sheet=Image.new("RGB",(1280,380),(13,19,25));d=ImageDraw.Draw(sheet)
 for j,paths in enumerate(files):
  im=Image.open(paths[i]);im.thumbnail((640,360));sheet.paste(im,(j*640,20));d.text((j*640+10,3),palettes[j+1]+" / native motion",fill="white")
 animated.append(sheet)
animated[0].save(OUT/"electricity-motion.gif",save_all=True,append_images=animated[1:],duration=33,loop=0,disposal=2)
report["motion"]="90 exact native source frames each; GIF side-by-side 45 every-other actual frames, 33ms each";save()
# Keep every nth source frame and hashes for all 90 without excessive ZIP.
for paths in files:
 for i,p in enumerate(paths):
  if i%10!=0 and i!=len(paths)-1:p.unlink()
# Native entry point: both selected palettes pass through optional Auto transition pipeline.
auto=[capture("candidate",p,"Comet","auto-"+str(i),"640x360","--auto-track",1,348,390,"Trefoil") for i,p in enumerate(palettes[1:])]
auto_sheet=Image.new("RGB",(1280,4*390),(13,19,25));d=ImageDraw.Draw(auto_sheet)
for row,n in enumerate([0,299,330,389]):
 for i,paths in enumerate(auto):
  auto_sheet.paste(Image.open(paths[n]),(i*640,row*390+24))
  d.text((i*640+10,row*390+4),palettes[i+1]+f" / Auto frame {n}",fill="white")
auto_sheet.save(OUT/"electricity-auto.png")
for paths in auto:
 for i,p in enumerate(paths):
  if i not in (0,299,330,389):p.unlink()
report["auto"]="390 native frames for each electric palette; sampled before, during and after first Auto transition";save()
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
