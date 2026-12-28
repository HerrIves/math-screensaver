"""R75 native visual comparison, one-off branch; no production renderer instrumentation."""
import hashlib, json, os, re, shutil, subprocess
from pathlib import Path
from PIL import Image, ImageDraw
ROOT=Path.cwd()
OUT=ROOT/"yellow-evidence"; OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds)==1,icds
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
sha=lambda x: hashlib.sha256(x).hexdigest()
base="e9e7aa2a6dd2b52e2a0400e9f177862e37166455"
receipt={"base":base,"head":os.environ["CANDIDATE_SHA"],"builds":{},"captures":{}}
def save(): (OUT/"receipt.json").write_text(json.dumps(receipt,indent=2))
def build(key,tree):
    app=ROOT/tree/"native/rust-prototype"
    target=ROOT/"target"
    log=OUT/(key+"-build.log")
    with log.open("w") as f:
        subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"], cwd=app,env=dict(ENV,CARGO_TARGET_DIR=str(target)),stdout=f,stderr=subprocess.STDOUT,check=True)
    exe=OUT/(key+"-native"); shutil.copyfile(target/"release/math-saver-native",exe); exe.chmod(0o755)
    receipt["builds"][key]={"sha256":sha(exe.read_bytes())}; save(); return app,exe
for name,rev in [("base",base),("candidate",receipt["head"])]:
    assert subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT/name,text=True).strip()==rev
builds={"base":build("base","base"),"A":build("A","candidate")}
shader=ROOT/"candidate/native/rust-prototype/src/trefoil.wgsl"
a=shader.read_text()
needle="return (rail+(enamel+cabin)*train+head)*value;"
assert a.count(needle)==1
# B: continuous high-speed express, twin glowing flank strips and a
# softer, asymmetric rhythmic reflection. Same geometry and derivative mask.
b=a.replace(needle,"return (rail + (enamel*0.68 + cabin*0.35)*train + vec3<f32>(1.0,0.93,0.12)*middle*(0.6+0.9*windows)*train + head*0.70)*value;")
try:
    shader.write_text(b); receipt["variant_b_source"]=sha(b.encode()); builds["B"]=build("B","candidate")
finally: shader.write_text(a)
def capture(key,palette,case,size,follow,zoom,phase,frames,curve):
    folder=OUT/key/case;folder.mkdir(parents=True)
    profile=folder/"profile";profile.mkdir()
    cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":"Comet","speed":0.6}))
    before=cfg.read_bytes();(profile/"tour-seen").write_bytes(b"")
    app,exe=builds[key]
    args=[str(exe),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve",curve,"--capture-size",size,"--capture-zoom",str(zoom),"--capture-phase",str(phase),"--capture-frames",str(frames),"--focus"]
    if follow:args.append(follow)
    result=subprocess.run(["/usr/bin/time","-o",str(folder/"time.txt"),"-f","%U %S %M %e",*args],cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
    log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
    assert result.returncode==0,(case,key,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
    assert cfg.read_bytes()==before
    paths=sorted(folder.glob("*.ppm"));assert len(paths)==frames
    for p in paths:
        im=Image.open(p);assert im.size==tuple(map(int,size.split("x")));im.save(p.with_suffix(".png"));p.unlink()
    files=sorted(folder.glob("*.png")); receipt["captures"][key+"/"+case]={"palette":palette,"size":size,"follow":follow,"zoom":zoom,"phase":phase,"sha256":[sha(Image.open(p).tobytes()) for p in files],"time":(folder/"time.txt").read_text()};save();return files
cases=[("orbit4k","3840x2160",None,1,348,1,"Christmas tree"),("center4k","3840x2160","--follow",32,348,1,"Christmas tree"),("chase","1920x1080","--chase",64,320,8,"Christmas tree")]
for case,*params in cases:
    files={key:capture(key,"Gold" if key=="base" else "Yellow Arrow",case,*params) for key in ["base","A","B"]}
    frame_ids=[0,3,7] if case=="chase" else [0]
    sheet=Image.new("RGB",(1200, len(frame_ids)*270),(12,17,25));d=ImageDraw.Draw(sheet)
    for row,i in enumerate(frame_ids):
        for col,key in enumerate(files):
            picture=Image.open(files[key][i]);picture.thumbnail((400,238));x=col*400;y=row*270
            sheet.paste(picture,(x+(400-picture.width)//2,y+22))
            d.text((x+10,y+5),{"base":"Gold baseline","A":"Yellow Arrow A / car windows","B":"Yellow Arrow B / express"}[key]+f" / frame {i}",fill=(235,235,235))
    sheet.save(OUT/(case+"-contact.png"))
old=["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail"]
for i,palette in enumerate(old):
    case=f"legacy-{i:02}"
    x=capture("base",palette,case,"1920x1080","--follow",16,348,1,"Christmas tree")[0]
    y=capture("A",palette,case,"1920x1080","--follow",16,348,1,"Christmas tree")[0]
    assert Image.open(x).tobytes()==Image.open(y).tobytes(),palette
    # preserve hashes/metadata and discard duplicated images
    x.unlink();y.unlink()
receipt["legacy_parity"]="17/17 exact native pixel pairs"
save()
for _,exe in builds.values():exe.unlink()
