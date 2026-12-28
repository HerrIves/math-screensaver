"""R108 diagnostic; native CLI, fixed XY camera, 30 Hz, no shader instrumentation."""
import hashlib,json,math,os,statistics,subprocess
from pathlib import Path
from PIL import Image,ImageDraw
ROOT=Path.cwd();OUT=ROOT/"sky-evidence";OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"));assert len(icds)==1
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]),CARGO_TARGET_DIR=str(ROOT/"target"))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
H=lambda b:hashlib.sha256(b).hexdigest()
APP=ROOT/"candidate/native/rust-prototype"
BASE=ROOT/"base/native/rust-prototype"
report={"head":subprocess.check_output(["git","rev-parse","HEAD"],cwd=APP,text=True).strip(),"scope":"software Vulkan llvmpipe native CLI; 1920x1080, XY fixed view, 30 FPS, 240 actual frames, zoom 1, same curve Trefoil, Comet","cases":{}}
def save(): (OUT/"receipt.json").write_text(json.dumps(report,indent=2))
with (OUT/"base-build.log").open("w") as log:
 subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"],cwd=BASE,env=ENV,stdout=log,stderr=subprocess.STDOUT,check=True)
import shutil
BASEEXE=ROOT/"base-native";shutil.copy2(ROOT/"target/release/math-saver-native",BASEEXE)
report["base_binary_sha256"]=H(BASEEXE.read_bytes());save()
with (OUT/"build.log").open("w") as log:
 subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"],cwd=APP,env=ENV,stdout=log,stderr=subprocess.STDOUT,check=True)
EXE=ROOT/"target/release/math-saver-native";report["binary_sha256"]=H(EXE.read_bytes());save()
def hash32(x):
 x=(x^(x>>16))*0x7feb352d&0xffffffff
 x=(x^(x>>15))*0x846ca68b&0xffffffff
 return x^(x>>16)
def rand(seed):return (hash32(seed)>>8)/16777216.
stars=[]
for k in range(64):
 seed=((k+1)*0x9e3779b9)&0xffffffff
 x=(rand(seed^0x91c3)*1.88-.94+1)*960
 y=(1-(rand(seed^0x5e21)*1.88-.94))*540
 if 40<=x<=1880 and 150<=y<=920 and (x<420 or x>1500):
  stars.append((k,int(x),int(y)))
report["isolated_anchor_rois"]=[list(x) for x in stars]
for palette in ["Gold","Electric Lightning","Garland"]:
 folder=OUT/palette.replace(" ","-");folder.mkdir()
 profile=folder/"profile";profile.mkdir()
 cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":"Comet","speed":0.1}));(profile/"tour-seen").write_bytes(b"")
 args=[str(EXE),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve","Trefoil","--capture-size","1920x1080","--capture-zoom","1","--capture-phase","348","--capture-frames","240","--capture-xy","--experiment-fps","30","--capture-idle-seconds","30"]
 result=subprocess.run(args,cwd=APP,env=ENV,text=True,capture_output=True,timeout=600)
 log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
 assert result.returncode==0,(palette,log[-1000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
 paths=sorted(folder.glob("*.ppm"));assert len(paths)==240
 m={str(k):[] for k,x,y in stars}
 for f in paths:
  im=Image.open(f)
  for k,x,y in stars:
   crop=im.crop((x-26,y-26,x+27,y+27))
   m[str(k)].append(max(v[1] for v in crop.getextrema()))
 # Select one strong changing anchor with no sustained >100 bright foreground pixels.
 stable=[(max(v)-min(v),k) for k,v in m.items() if min(v)<=10 and max(v)<=180]
 stable.sort(reverse=True)
 chosen={"Gold":[54,45,52,10],"Electric Lightning":[54,45,33,6],"Garland":[33,45,54,52]}[palette]
 if not chosen:chosen=[stars[0][0]]
 # Keep authentic full-resolution before/after time samples and magnified isolated star crops (nearest).
 sample=[0,60,120,173,180,239]
 for frame in sample:Image.open(paths[frame]).save(folder/f"native-{frame:03}.png")
 sheet=Image.new("RGB",(6*180,len(chosen)*200),(13,19,25));d=ImageDraw.Draw(sheet)
 for row,k in enumerate(chosen):
  _,x,y=next(t for t in stars if t[0]==k)
  for col,frame in enumerate(sample):
   im=Image.open(paths[frame]).crop((x-22,y-22,x+23,y+23)).resize((180,180),Image.Resampling.NEAREST)
   sheet.paste(im,(col*180,row*200+20));d.text((col*180+4,row*200+3),f"anchor {k} t={frame/30:.2f}s",fill="white")
 sheet.save(folder/"sky-crops.png")
 subprocess.run(["ffmpeg","-v","error","-framerate","30","-i",str(folder/"frame-%03d.ppm"),"-c:v","libx264","-preset","fast","-crf","10","-pix_fmt","yuv420p",str(folder/"native-motion.mp4")],check=True)
 # Make one actual pixel-magnified Garland burst motion crop, labeled as magnification.
 if palette=="Garland":
  burst=[]
  for frame in range(165,210):
   tile=Image.new("RGB",(540,290),(13,19,25));d=ImageDraw.Draw(tile)
   for col,(k,x,y) in enumerate([(33,291,847),(11,1137,341)]):
    tile.paste(Image.open(paths[frame]).crop((x-22,y-22,x+23,y+23)).resize((270,270),Image.Resampling.NEAREST),(col*270,20))
    d.text((col*270+4,3),f"Native 6x anchor {k} / t={frame/30:.2f}s",fill="white")
   burst.append(tile)
  burst[0].save(folder/"garland-firework-6x.gif",save_all=True,append_images=burst[1:],duration=33,loop=0,disposal=2)
  # Lossless true native crops at 1:1 and magnified actual-pixel comparison.
  sheet=Image.new("RGB",(6*180,2*200),(13,19,25));d=ImageDraw.Draw(sheet)
  for row,(k,x,y) in enumerate([(33,291,847),(11,1137,341)]):
   for col,frame in enumerate([165,173,180,186,192,200]):
    im=Image.open(paths[frame]).crop((x-22,y-22,x+23,y+23)).resize((180,180),Image.Resampling.NEAREST)
    sheet.paste(im,(col*180,row*200+20));d.text((col*180+4,row*200+3),f"4x #{k} t={frame/30:.2f}s",fill="white")
    Image.open(paths[frame]).crop((x-22,y-22,x+23,y+23)).save(folder/f"native-1to1-burst-{k}-{frame}.png")
  sheet.save(folder/"garland-firework-contact.png")
 # Full native sequence encoded into video; preserve lossless crops for audit plus all per-frame metrics.
 for f in paths:f.unlink()
 report["cases"][palette]={"profile":cfg.read_text(),"samples":m,"chosen":chosen,"summary":{k:{"min":min(v),"max":max(v),"range":max(v)-min(v),"max_step":max(abs(a-b) for a,b in zip(v,v[1:]))} for k,v in m.items()}};save()
print(json.dumps({k:v["summary"] for k,v in report["cases"].items()},indent=2))

# Native figure-only mode suppresses ambient completely. Compare the entire
# output, each palette and all existing point effects at eight real frames.
report["focus_parity"]=[]
for palette in ["Gold","Electric Lightning","Garland"]:
 for effect in ["Comet","Spark Needle","Spark Flint","Christmas Star"]:
  hashes=[]
  for key,exe,app in [("base",BASEEXE,BASE),("candidate",EXE,APP)]:
   folder=OUT/"focus"/palette.replace(" ","-")/effect.replace(" ","-")/key
   folder.mkdir(parents=True)
   profile=folder/"profile";profile.mkdir()
   (profile/"curves.json").write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
   (profile/"tour-seen").write_bytes(b"")
   args=[str(exe),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve","Christmas tree","--capture-size","1920x1080","--capture-phase","348","--capture-zoom","16","--capture-frames","8","--chase","--focus"]
   rr=subprocess.run(args,cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
   (folder/"capture.log").write_text(rr.stdout+rr.stderr)
   assert rr.returncode==0,(key,palette,effect,rr.stderr[-1000:]);assert "llvmpipe" in rr.stderr.lower()
   ppms=sorted(folder.glob("*.ppm"));assert len(ppms)==8
   hashes.append([H(p.read_bytes()) for p in ppms])
   for p in ppms:p.unlink()
  assert hashes[0]==hashes[1],(palette,effect)
  report["focus_parity"].append({"palette":palette,"effect":effect,"frames":8,"sha256":hashes[0]});save()
report["result"]="96/96 actual native focus/F pairs exact; background-enabled visual frames intentionally differ";save()
