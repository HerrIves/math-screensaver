"""R93 actual window-sized native captures and foreground invariance receipts."""
import hashlib, json, os, shutil, subprocess
from pathlib import Path
from PIL import Image, ImageDraw, ImageChops

ROOT=Path.cwd()
OUT=ROOT/"star-evidence"; OUT.mkdir()
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
assert len(icds)==1,icds
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
sha=lambda x: hashlib.sha256(x).hexdigest()
base="959bda5c3987b4186d102ca212dfd872067bd87d"
head="c5d4575d542009ed5d90dcf5044ff5d5aaaf73e6"
receipt={"base":base,"head":head,"builds":{},"captures":{},"masks":{}}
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
def capture(key,palette,effect,case,size,follow,zoom,phase,frames,curve,focus,keep):
    folder=OUT/key/case;folder.mkdir(parents=True)
    profile=folder/"profile";profile.mkdir()
    cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
    before=cfg.read_bytes();(profile/"tour-seen").write_bytes(b"")
    app,exe=builds[key]
    args=[str(exe),"--profile",str(profile),"--capture",str(folder/"frame.ppm"),"--curve",curve,"--capture-size",size,"--capture-zoom",str(zoom),"--capture-phase",str(phase),"--capture-frames",str(frames),"--experiment-fps","30"]
    if focus:args.append("--focus")
    else:args.extend(["--capture-idle-seconds","5"])
    if follow:args.append(follow)
    result=subprocess.run(args,cwd=app,env=ENV,text=True,capture_output=True,timeout=300)
    log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
    assert result.returncode==0,(case,key,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
    assert cfg.read_bytes()==before
    paths=sorted(folder.glob("*.ppm"));assert len(paths)==frames,(folder,paths,frames)
    hashes=[]; files={}
    for i,p in enumerate(paths):
        im=Image.open(p);assert im.size==tuple(map(int,size.split("x")));hashes.append(sha(im.tobytes()))
        if i in keep:
            png=p.with_suffix(".png");im.save(png);files[i]=png
        p.unlink()
    receipt["captures"][key+"/"+case]={"palette":palette,"effect":effect,"curve":curve,"size":size,"follow":follow,"zoom":zoom,"phase":phase,"sha256":hashes,"focus":focus,"saved_frames":list(files)};save();return files
def h32(x):
    x &= 0xffffffff;x^=x>>16;x=(x*0x7feb352d)&0xffffffff;x^=x>>15;x=(x*0x846ca68b)&0xffffffff;x^=x>>16;return x
def rand(seed):return (h32(seed)>>8)/16777216.
def anchor(k,w,h):
    seed=((k+1)*0x9e3779b9)&0xffffffff
    x=rand(seed^0x91c3)*1.88-.94;y=rand(seed^0x5e21)*1.88-.94
    return ((x+1)*w/2,(1-y)*h/2)
def invariant(a,b):
    x=Image.open(a).convert("RGB");y=Image.open(b).convert("RGB")
    assert x.size==y.size
    w,h=x.size
    mask=Image.new("L",x.size,255);d=ImageDraw.Draw(mask)
    # Existing camera shift <=21 physical px and star radius<=5.2 px;
    # conservatively exclude a 32px box at every stable seeded anchor.
    for k in range(min(64,max(12,round(w*h/(1280*720)*42)))):
        cx,cy=anchor(k,w,h)
        d.rectangle((int(cx)-32,int(cy)-32,int(cx)+32,int(cy)+32),fill=0)
    difference=ImageChops.difference(x,y)
    outside=ImageChops.multiply(difference,mask.convert("RGB"))
    assert outside.getbbox() is None, (a,b,outside.getbbox())
    return difference.getbbox()
def full(a,b,caption,path):
    pair=[Image.open(a).convert("RGB"),Image.open(b).convert("RGB")]
    for x in pair:x.thumbnail((960,540))
    sheet=Image.new("RGB",(1920,565),(12,17,23));d=ImageDraw.Draw(sheet)
    for i,im in enumerate(pair):
        sheet.paste(im,(i*960,25));d.text((i*960+10,7),["BEFORE #99","AFTER R93"][i]+" / "+caption,fill="white")
    sheet.save(path)
def motion(files,idxs,k,case,scale=3):
    any_file=next(iter(files["base"].values()));w,h=Image.open(any_file).size
    cx,cy=anchor(k,w,h);r=28
    size=2*r*scale
    sheet=Image.new("RGB",(len(idxs)*size,2*(size+22)),(12,17,23));d=ImageDraw.Draw(sheet)
    for row,key in enumerate(["base","candidate"]):
        for col,i in enumerate(idxs):
            im=Image.open(files[key][i]).convert("RGB")
            crop=im.crop((int(cx)-r,int(cy)-r,int(cx)+r,int(cy)+r)).resize((size,size),Image.Resampling.NEAREST)
            x=col*size;y=row*(size+22)
            sheet.paste(crop,(x,y+22));d.text((x+3,y+4),f"{key} {i/30:.2f}s",fill="white")
    sheet.save(OUT/f"{case}-star{k}-motion-{scale}x.png")
cases=[
    ("gold-orbit","Gold","1920x1080",None,1,165,30,"Trefoil",[0,9,18,29]),
    ("teal-chase","Teal","1920x1080","--chase",16,320,30,"Christmas tree",[0,9,18,29]),
    ("silver-4k","Silver Mercury","3840x2160",None,1,348,1,"Christmas tree",[0]),
    ("neon-4k","Neon Tube","3840x2160","--chase",32,320,1,"Trefoil",[0]),
    ("garland-orbit","Garland","1920x1080",None,1,348,48,"Christmas tree",[0,8,18,30,44,47]),
    ("garland-chase","Garland","1920x1080","--chase",16,320,48,"Christmas tree",[0,8,18,30,44,47]),
]
for case,palette,size,follow,zoom,phase,frames,curve,keep in cases:
    files={key:capture(key,palette,"Comet",case,size,follow,zoom,phase,frames,curve,False,keep) for key in builds}
    for i in keep:
        receipt["masks"][case+"/"+str(i)]=list(invariant(files["base"][i],files["candidate"][i]) or ())
    mid=18 if 18 in keep else 0
    full(files["base"][mid],files["candidate"][mid],palette+" "+case,OUT/f"{case}-full.png")
    if case.startswith("garland-"):
        motion(files,keep,22,case,1);motion(files,keep,22,case,4)
        motion(files,keep,44,case,4)
    elif frames>1:
        # Seeded glints 30 and 45 are bright through this fixed window.
        motion(files,keep,30,case,4)
        motion(files,keep,45,case,4)
    save()
old=["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail","Yellow Arrow"]
for i,palette in enumerate(old):
    for j,(effect,follow,zoom,curve,phase) in enumerate([("Comet","--follow",16,"Christmas tree",348),("Spark","--chase",3,"Trefoil",165),("Christmas Star",None,1,"Koch snowflake",320)]):
        case=f"focus-{i:02}-{j}"
        for key in builds:capture(key,palette,effect,case,"1280x720",follow,zoom,phase,1,curve,True,[])
        x=receipt["captures"]["base/"+case]["sha256"];y=receipt["captures"]["candidate/"+case]["sha256"]
        assert x==y,(palette,effect)
receipt["focus_parity"]="54/54 exact native figure-only pixel pairs (18 palettes,3 effects)"
save()
print(receipt["focus_parity"],flush=True)
