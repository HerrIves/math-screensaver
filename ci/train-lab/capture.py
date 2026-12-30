"""Native deterministic capture, exact before/after source and real egui artwork."""
import hashlib
import json
import pathlib
import subprocess
import sys
import time
from PIL import Image, ImageChops

base, fixed, out = map(pathlib.Path, sys.argv[1:])
profiles = out.parent / "train-profiles"
results = []
def capture(name, binary, palette, curve, size, flags, armed=False):
    profile=profiles/name
    profile.mkdir(parents=True)
    (profile/"curves.json").write_text(json.dumps({"palette":palette,"point_effect":"Comet","speed":0.2}))
    (profile/"tour-seen").write_text("1")
    if armed:
        (profile/"tree-clock-preferences.json").write_text(json.dumps({"Sin-Cos Map / station clock":True}))
    ppm=out/(name+".ppm")
    args=[str(binary),"--backend","auto","--profile",str(profile),"--curve",curve,
          "--capture-size",size,"--capture-phase","165","--capture-zoom","1",
          "--capture-local-time","2026-12-30T14:59:37","--capture",str(ppm)]+flags
    start=time.perf_counter()
    proc=subprocess.run(args,capture_output=True,text=True,timeout=240)
    wall=time.perf_counter()-start
    (out/(name+".txt")).write_text(proc.stdout+proc.stderr)
    assert proc.returncode==0,(name,proc.stdout,proc.stderr)
    assert "Offscreen adapter:" in proc.stderr and "backend: Vulkan" in proc.stderr and "llvmpipe" in proc.stderr.lower(),proc.stderr
    img=Image.open(ppm).convert("RGB")
    assert img.size==tuple(map(int,size.split("x"))) and img.getbbox() is not None
    img.save(out/(name+".png"))
    ppm.unlink()
    return img, {"sha256":hashlib.sha256(img.tobytes()).hexdigest(),"wall_seconds":wall}
def compare(case,palette,curve,size,flags,armed=False):
    a,aa=capture(case+"-base",base,palette,curve,size,flags,armed)
    b,bb=capture(case+"-fixed",fixed,palette,curve,size,flags,armed)
    exact=ImageChops.difference(a,b).getbbox() is None
    assert exact,(case,"pixel equality",exact)
    results.append(dict(case=case,palette=palette,curve=curve,size=size,exact=exact,base=aa,fixed=bb))
    (out/"results.json").write_text(json.dumps(results,indent=2))
    print("PAIR",case,"exact",exact,aa,bb,flush=True)
for p,c,f in [
    ("Yellow Arrow","Sin-Cos Map",["--capture-yz"]),
    ("Gold","Sin-Cos Map",["--capture-yz"]),
    ("Garland","Christmas tree",[]),
    ("Gold","Trefoil",[]),
    ("Yellow Arrow","Sin-Cos Map",["--capture-xy"]),
    ("Yellow Arrow","Sin-Cos Map",["--capture-xz"]),
    ("Yellow Arrow","Sin-Cos Map",[]),
]:
    compare(c.replace(" ","-")+"-"+p.replace(" ","-")+"-"+str(len(results)),p,c,"1280x720",f)
compare("armed-wrong-curve","Yellow Arrow","Trefoil","1280x720",["--capture-yz"],True)
compare("armed-wrong-projection","Yellow Arrow","Sin-Cos Map","1280x720",["--capture-xy"],True)
compare("focus-map","Yellow Arrow","Sin-Cos Map","1280x720",["--capture-yz","--focus"],True)
# Stale persisted key cannot arm a trip, even in otherwise eligible YZ.
compare("old-persisted-key","Yellow Arrow","Sin-Cos Map","1280x720",["--capture-yz"],True)
# A forced QA age is still gated by the canonical scene and flat YZ.
for name,curve,view in [("wrong-figure","Trefoil","--capture-yz"),("wrong-view","Sin-Cos Map","--capture-xy")]:
    a,_=capture(name+"-normal",fixed,"Yellow Arrow",curve,"1280x720",[view])
    b,_=capture(name+"-preview",fixed,"Yellow Arrow",curve,"1280x720",[view,"--capture-train-age","4.4"])
    assert ImageChops.difference(a,b).getbbox() is None,(name,"preview escaped gate")
# Settings pre-upgrade and new checkbox, real menu.
capture("settings-base",base,"Yellow Arrow","Sin-Cos Map","1920x1080",["--capture-yz","--capture-settings","--capture-diagnostics"])
capture("settings-fixed",fixed,"Yellow Arrow","Sin-Cos Map","1920x1080",["--capture-yz","--capture-settings","--capture-diagnostics"])
# Native event time samples at two exact screen sizes.
for size in ("1920x1080","3456x1440"):
    for name,age in [("clock",0),("clock-wait",2.5),("appearance",4),("late",8.5),("bench",16),("malaysia",23),("arriving",31.4),("boarding",34.5),("departure",39),("done",42)]:
        capture(size+"-"+name,fixed,"Yellow Arrow","Sin-Cos Map",size,["--capture-yz","--capture-idle-seconds","5","--capture-train-age",str(age)])
    capture(size+"-baseline",base,"Yellow Arrow","Sin-Cos Map",size,["--capture-yz","--capture-idle-seconds","5"])
    a=Image.open(out/(size+"-baseline.png")).convert("RGB")
    b=Image.open(out/(size+"-done.png")).convert("RGB")
    assert ImageChops.difference(a,b).getbbox() is None, ("completed scene not restored",size)
    clock=Image.open(out/(size+"-clock.png")).convert("RGB")
    waiting=Image.open(out/(size+"-clock-wait.png")).convert("RGB")
    appeared=Image.open(out/(size+"-appearance.png")).convert("RGB")
    assert ImageChops.difference(clock,waiting).getbbox() is None, ("man before 3 seconds",size)
    assert ImageChops.difference(clock,appeared).getbbox() is not None,("man did not appear",size)
# The station overlays use the existing full scene viewport in close tracking.
capture("center16-stop",fixed,"Yellow Arrow","Sin-Cos Map","1920x1080",["--capture-yz","--follow","--capture-zoom","16","--capture-idle-seconds","5","--capture-train-age","34.5"])
capture("orbit64-stop",fixed,"Yellow Arrow","Sin-Cos Map","3456x1440",["--capture-yz","--capture-zoom","64","--capture-idle-seconds","5","--capture-train-age","34.5"])
# 840 real application frames at 20fps, 42s. Explicit capture timeline, no user prefs changed.
profile=profiles/"video"
profile.mkdir(parents=True)
(profile/"curves.json").write_text(json.dumps({"palette":"Yellow Arrow","point_effect":"Comet","speed":0.2}))
(profile/"tour-seen").write_text("1")
frames=out.parent/"train-frames"
frames.mkdir()
args=[str(fixed),"--backend","auto","--profile",str(profile),"--curve","Sin-Cos Map",
      "--capture-size","1920x1080","--capture-phase","165","--capture-zoom","1",
      "--capture-local-time","2026-12-30T15:00:00","--capture-yz","--capture-idle-seconds","5",
      "--capture-train-age","0.1","--experiment-fps","display","--capture-refresh-hz","20","--capture-frames","840",
      "--capture",str(frames/"frame.ppm")]
with open(out/"video-log.txt","w") as log:
    subprocess.run(args,stdout=log,stderr=log,check=True,timeout=1800)
assert len(list(frames.glob("*.ppm")))==840
subprocess.run(["ffmpeg","-v","error","-y","-framerate","20","-i",str(frames/"frame-%03d.ppm"),
                "-c:v","libx264","-crf","17","-pix_fmt","yuv420p","-movflags","+faststart","-an",str(out/"station-preview.mp4")],check=True)
subprocess.run(["ffmpeg","-v","error","-i",str(out/"station-preview.mp4"),"-f","null","-"],check=True)
print("VIDEO",subprocess.check_output(["ffprobe","-v","error","-show_entries","format=duration:stream=width,height,r_frame_rate,nb_frames","-of","json",str(out/"station-preview.mp4")],text=True))
