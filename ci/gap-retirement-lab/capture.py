"""Diagnostic actual native --capture, matched exact source revisions and software Vulkan."""
import hashlib
import json
import pathlib
import subprocess
import sys
import time
from PIL import Image, ImageChops

base, fixed, out = map(pathlib.Path, sys.argv[1:])
out.mkdir(exist_ok=True)
profiles = out.parent / "gap-profiles"
all_retained = ["Gold", "Teal", "Blue", "Violet", "Pink", "Garland", "Neon", "Silver", "Stardust",
    "Neon Tube", "Neon Arc", "Gold Satin", "Gold Mirror", "Silver Mercury", "Silver Chrome",
    "Stardust Nebula", "Stardust Trail", "Yellow Arrow", "Fire Ember", "Fire Molten",
    "Water Caustic", "Water Current", "Wind Zephyr", "Wind Sirocco", "Electric Lightning", "Electric Corona"]
results = []
def capture(name, binary, palette, curve, size, mode, zoom, ui_flags):
    profile=profiles/name
    profile.mkdir(parents=True)
    (profile/"curves.json").write_text(json.dumps({"palette":palette,"point_effect":"Comet","speed":0.6}))
    (profile/"tour-seen").write_text("1")
    ppm=out/(name+".ppm")
    args=[str(binary),"--backend","auto","--profile",str(profile),"--curve",curve,
          "--capture-size",size,"--capture-phase","165","--capture-zoom",str(zoom),
          "--capture-local-time","2026-12-30T21:12:43","--capture",str(ppm)]+mode+ui_flags
    start=time.perf_counter()
    proc=subprocess.run(args,capture_output=True,text=True,timeout=180)
    wall=time.perf_counter()-start
    (out/(name+".txt")).write_text(proc.stdout+proc.stderr)
    assert proc.returncode==0,(name,proc.stdout,proc.stderr)
    assert "Offscreen adapter:" in proc.stderr and "backend: Vulkan" in proc.stderr and ("llvmpipe" in proc.stderr.lower() or "lavapipe" in proc.stderr.lower()),proc.stderr
    img=Image.open(ppm).convert("RGB")
    assert img.size==tuple(map(int,size.split("x"))) and img.getbbox() is not None
    img.save(out/(name+".png"))
    ppm.unlink()
    return img, {"sha256":hashlib.sha256(img.tobytes()).hexdigest(),"wall_seconds":wall}
def compare(case,palette,curve,size,mode,zoom,flags,expected_equal):
    a,aa=capture(case+"-base",base,palette,curve,size,mode,zoom,flags)
    b,bb=capture(case+"-fixed",fixed,palette,curve,size,mode,zoom,flags)
    exact=ImageChops.difference(a,b).getbbox() is None
    assert exact==expected_equal,(case,"pixel equality",exact)
    results.append(dict(case=case,palette=palette,curve=curve,size=size,zoom=zoom,exact=exact,base=aa,fixed=bb))
    (out/"results.json").write_text(json.dumps(results,indent=2))
    print("PAIR",case,"exact",exact,aa,bb,flush=True)
# Actual Settings with diagnostics enabled, including the owner's normal layout.
compare("settings-diag-fhd","Garland","Christmas tree","1920x1080",[],1,["--capture-settings","--capture-diagnostics"],False)
compare("settings-diag-720","Electric Corona","Trefoil","1280x720",[],1,["--capture-settings","--capture-diagnostics"],False)
compare("settings-fhd","Electric Lightning","Trefoil","1920x1080",[],1,["--capture-settings"],False)
# All retained materials, actual app frame and exact RGBA-derived RGB comparison.
for palette in all_retained:
    compare("retained-"+palette.replace(" ","-"),palette,"Trefoil","960x540",[],1,["--focus"],True)
for palette in ("Electric Lightning","Electric Corona"):
    compare("retained-close-"+palette.replace(" ","-"),palette,"Christmas tree","1280x720",["--chase"],16,["--focus"],True)
compare("retained-tree-clock","Garland","Christmas tree","1280x720",[],1,["--capture-idle-seconds","5"],True)
# Old profiles must actually render the supported Corona, including numeric IDs.
reference,_=capture("migration-reference",fixed,"Electric Corona","Trefoil","960x540",[],1,["--focus"])
for i,alias in enumerate(("Electric Fork","Electric Gap","18","19",18,19)):
    img,meta=capture("migration-"+str(i),fixed,alias,"Trefoil","960x540",[],1,["--focus"])
    assert ImageChops.difference(img,reference).getbbox() is None,(alias,"not Corona")
    print("MIGRATION CORONA",repr(alias),meta,flush=True)
