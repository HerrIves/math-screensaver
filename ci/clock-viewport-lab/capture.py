"""Diagnostic, exact native app --capture on the same hosted software Vulkan adapter."""
import hashlib
import json
import pathlib
import subprocess
import sys
import time
from PIL import Image, ImageChops

base, fixed, out = map(pathlib.Path, sys.argv[1:])
out.mkdir(exist_ok=True)
profiles = out.parent / "clock-profiles"
modes = {"orbit": [], "center": ["--follow"], "chase": ["--chase"]}
results = []
cases = []
for size in ("1920x1080", "3456x1440"):
    for mode in modes:
        for zoom in (1, 16, 64):
            cases.append((f"tree-{size}-{mode}-{zoom}-clock", "Christmas tree", "Garland", size, mode, zoom, True, "2026-12-30T21:12:43"))
    # Same off-state picture at ordinary and magnified views, and non-tree
    # with a stored Garland preference (Tree-only checkbox remains unchanged).
    for mode, zoom in (("orbit", 1), ("center", 16), ("chase", 64)):
        cases.append((f"tree-{size}-{mode}-{zoom}-off", "Christmas tree", "Garland", size, mode, zoom, False, "2026-12-30T21:12:43"))
    cases.append((f"trefoil-{size}-center-16", "Trefoil", "Garland", size, "center", 16, True, "2026-12-30T21:12:43"))
for curve in ("Lissajous","Orbit","Rose","Star knot","Wave","Sin-Cos Map"):
    cases.append((f"non-tree-{curve.replace(' ','-')}-center-16", curve, "Garland", "1920x1080", "center", 16, True, "2026-12-30T21:12:43"))
for palette in ("Fire Molten", "Neon Tube"):
    cases.append((f"tree-{palette.replace(' ','-')}-chase-16-clock", "Christmas tree", palette, "1920x1080", "chase", 16, True, "2026-12-30T21:12:43"))
# Greeting-without-clock and normal clock+celebration.
cases.extend([
    ("tree-newyear-greeting", "Christmas tree", "Garland", "1920x1080", "orbit", 1, False, "2027-01-01T00:02:12"),
    ("tree-newyear-fireworks", "Christmas tree", "Garland", "1920x1080", "center", 16, True, "2027-01-01T00:00:12"),
])
for name, curve, palette, size, mode, zoom, clock, civil_time in cases:
    images = {}
    detail = dict(case=name, curve=curve, palette=palette, size=size, mode=mode, zoom=zoom, clock=clock, local_time=civil_time, outputs={})
    for variant, binary in (("base",base),("fixed",fixed)):
        profile = profiles / (name+"-"+variant)
        profile.mkdir(parents=True)
        (profile/"curves.json").write_text(json.dumps({"palette":palette,"point_effect":"Christmas Star","speed":0.6}))
        (profile/"tree-clock-preferences.json").write_text(json.dumps({palette:clock}))
        (profile/"tour-seen").write_text("1")
        ppm = out / (name+"-"+variant+".ppm")
        args = [str(binary),"--backend","auto","--profile",str(profile),"--curve",curve,
            "--capture-size",size,"--capture-phase","165","--capture-zoom",str(zoom),
            "--capture-local-time",civil_time,"--capture-idle-seconds","5","--capture",str(ppm)] + modes[mode]
        if palette == "Garland": args.append("--garland")
        start=time.perf_counter()
        proc=subprocess.run(args,capture_output=True,text=True,timeout=180)
        wall=time.perf_counter()-start
        (out/(name+"-"+variant+".txt")).write_text(proc.stdout+proc.stderr)
        assert proc.returncode==0,(name,variant,proc.stdout,proc.stderr)
        assert "Offscreen adapter:" in proc.stderr and ("llvmpipe" in proc.stderr.lower() or "lavapipe" in proc.stderr.lower()),proc.stderr
        img=Image.open(ppm).convert("RGB")
        assert img.size==tuple(map(int,size.split("x"))) and img.getbbox() is not None
        raw=img.tobytes()
        img.save(out/(name+"-"+variant+".png"))
        ppm.unlink()
        detail["outputs"][variant] = dict(sha256=hashlib.sha256(raw).hexdigest(),wall_seconds=wall)
        images[variant]=img
    diff=ImageChops.difference(images["base"],images["fixed"])
    detail["changed"] = diff.getbbox() is not None
    detail["exact"] = not detail["changed"]
    if curve!="Christmas tree" or (not clock and civil_time.startswith("2026")):
        assert detail["exact"],("unaffected scene changed",name)
    results.append(detail)
    (out/"results.json").write_text(json.dumps(results,indent=2))
    print(name,detail["outputs"],"exact="+str(detail["exact"]),flush=True)
# At zoom >= 1.5 the fixed scene with/without clock must differ solely in the
# conservative paint rectangle of the clock. (Ambient and overlay same inputs.)
for size in ("1920x1080","3456x1440"):
    for mode,zoom in (("center",16),("chase",64)):
        a=Image.open(out/f"tree-{size}-{mode}-{zoom}-clock-fixed.png")
        b=Image.open(out/f"tree-{size}-{mode}-{zoom}-off-fixed.png")
        w,h=a.size
        diff=ImageChops.difference(a,b)
        bounds=diff.getbbox()
        assert bounds is not None,("clock not painted",size,mode)
        assert bounds[0]>=w/2-h*.27 and bounds[2]<=w/2+h*.27 and bounds[1]>=h*.78,("scene changed outside the clock paint rectangle",size,mode,bounds)
        print("CLOCK ONLY delta bounds",size,mode,zoom,bounds,flush=True)
