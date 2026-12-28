"""R83 WIND visual and targeted calibrated material proxy; no changes to product defaults."""
import hashlib, json, os, shutil, subprocess, sys
from pathlib import Path
from PIL import Image, ImageDraw

ROOT=Path.cwd()
OUT=ROOT/"wind-evidence"; OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds)==1,icds
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
sha=lambda x: hashlib.sha256(x).hexdigest()
base="0c9b293c474611d0c93606775efe5d491bcaeb92"
head="5e93da9153cf1b50d7ceb28e1ec219027c2b1509"
receipt={"base":base,"head":head,"builds":{},"captures":{}}
def save(): (OUT/"receipt.json").write_text(json.dumps(receipt,indent=2))
def build(key):
    app=ROOT/key/"native/rust-prototype"
    target=ROOT/"target"
    log=OUT/(key+"-build.log")
    with log.open("w") as f:
        subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"], cwd=app,env=dict(ENV,CARGO_TARGET_DIR=str(target)),stdout=f,stderr=subprocess.STDOUT,check=True)
    exe=ROOT/(key+"-native"); shutil.copyfile(target/"release/math-saver-native",exe); exe.chmod(0o755)
    receipt["builds"][key]={"sha256":sha(exe.read_bytes())}; save(); return app,exe
for name,rev in [("base",base),("candidate",head)]:
    assert subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT/name,text=True).strip()==rev
builds={key:build(key) for key in ["base","candidate"]}
def capture(key,palette,effect,case,size,follow,zoom,phase,frames,curve,settings=False):
    folder=OUT/key/case;folder.mkdir(parents=True)
    profile=folder/"profile";profile.mkdir()
    cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
    before=cfg.read_bytes();(profile/"tour-seen").write_bytes(b"")
    app,exe=builds[key]
    args=[str(exe),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve",curve,"--capture-size",size,"--capture-zoom",str(zoom),"--capture-phase",str(phase),"--capture-frames",str(frames),"--capture-settings" if settings else "--focus"]
    if follow:args.append(follow)
    result=subprocess.run(args,cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
    log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
    assert result.returncode==0,(case,key,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
    assert cfg.read_bytes()==before
    paths=sorted(folder.glob("*.ppm"));assert len(paths)==frames,(folder,paths,frames)
    for p in paths:
        im=Image.open(p);assert im.size==tuple(map(int,size.split("x")));im.save(p.with_suffix(".png"));p.unlink()
    files=sorted(folder.glob("*.png")); receipt["captures"][key+"/"+case]={"palette":palette,"effect":effect,"curve":curve,"size":size,"follow":follow,"zoom":zoom,"phase":phase,"sha256":[sha(Image.open(p).tobytes()) for p in files]};save();return files
cases=[
    ("tree-orbit4k","3840x2160",None,1,348,1,"Christmas tree"),
    ("koch-orbit4k","3840x2160",None,1,348,1,"Koch snowflake"),
    ("dragon-chase","1920x1080","--chase",3.7,320,8,"Heighway dragon"),
    ("tree-center","1920x1080","--follow",16,348,1,"Christmas tree"),
    ("trefoil-orbit","1920x1080",None,1,165,1,"Trefoil"),
    ("trefoil-chase","1920x1080","--chase",64,165,8,"Trefoil"),
]
palettes=[("base","Gold","base"),("candidate","Wind Zephyr","zephyr"),("candidate","Wind Sirocco","sirocco")]
for case,*params in cases:
    files={label:capture(key,palette,"Comet",case+"-"+label,*params) for key,palette,label in palettes}
    frame_ids=[0,3,7] if len(files["base"])==8 else [0]
    sheet=Image.new("RGB",(1500,len(frame_ids)*310),(13,17,23));d=ImageDraw.Draw(sheet)
    for row,i in enumerate(frame_ids):
        for col,label in enumerate(files):
            picture=Image.open(files[label][i]);picture.thumbnail((500,282));x=col*500;y=row*310
            sheet.paste(picture,(x+(500-picture.width)//2,y+22))
            d.text((x+10,y+5),{"base":"Gold baseline","zephyr":"Wind Zephyr / laminar air","sirocco":"Wind Sirocco / dry gust"}[label]+f" / frame {i}",fill=(235,235,235))
    sheet.save(OUT/(case+"-contact.png"))
    if case in ("tree-center","trefoil-chase","dragon-chase"):
        crops=Image.new("RGB",(1920,670),(13,17,23));d=ImageDraw.Draw(crops)
        for col,label in enumerate(files):
            image=Image.open(files[label][0]);w,h=image.size
            picture=image.crop((w//2-320,h//2-320,w//2+320,h//2+320))
            crops.paste(picture,(col*640,30));d.text((col*640+10,5),label+" / 1:1 crop",fill="white")
        crops.save(OUT/(case+"-1to1.png"))
for label in ("Wind Zephyr","Wind Sirocco"):
    capture("candidate",label,"Comet","settings-"+label.replace(" ","-"),"1280x720",None,1,320,1,"Christmas tree",True)
old=["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail","Yellow Arrow"]
for i,palette in enumerate(old):
    for j,(effect,follow,zoom,curve,phase) in enumerate([("Comet","--follow",16,"Christmas tree",348),("Spark","--chase",3,"Trefoil",165),("Christmas Star",None,1,"Koch snowflake",320)]):
        case=f"legacy-{i:02}-{j}"
        x=capture("base",palette,effect,case,"1280x720",follow,zoom,phase,1,curve)[0]
        y=capture("candidate",palette,effect,case,"1280x720",follow,zoom,phase,1,curve)[0]
        assert Image.open(x).tobytes()==Image.open(y).tobytes(),(palette,effect)
        x.unlink();y.unlink()
receipt["legacy_parity"]="54/54 exact native pixel pairs (18 palettes, 3 effects)"
save()
print(receipt["legacy_parity"],flush=True)
