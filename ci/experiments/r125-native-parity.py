#!/usr/bin/env python3
"""Compare exact native captures for every pre-existing palette/effect and curve."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--base", type=Path, required=True)
parser.add_argument("--candidate", type=Path, required=True)
parser.add_argument("--out", type=Path, required=True)
args = parser.parse_args()
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)
binary = {"base": args.base.resolve(), "candidate": args.candidate.resolve()}
palettes = ["Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver",
            "Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror",
            "Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail",
            "Yellow Arrow","Fire Ember","Fire Molten","Water Caustic","Water Current",
            "Wind Zephyr","Wind Sirocco","Electric Lightning","Electric Corona"]
effects = ["Comet","Spark Needle","Spark Flint","Christmas Star"]
curves = sorted({json.loads(p.read_text())["name"]
    for folder in [ROOT/"collections", ROOT/"native/rust-prototype/collections"]
    for p in folder.glob("*.json")})
report = {"binaries":{k:hashlib.sha256(v.read_bytes()).hexdigest() for k,v in binary.items()},
          "cases":[], "adapter":"llvmpipe Vulkan", "test":"native offscreen capture; synthetic profiles only"}

def capture(variant, palette, effect, curve, mode, zoom, phase, size, key):
    folder = out / (variant+"-profile")
    folder.mkdir(exist_ok=True)
    profile = folder/"curves.json"
    profile.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":effect,"speed":0.6}))
    before = profile.read_bytes()
    (folder/"tour-seen").touch()
    target = out / f"{key}-{variant}.ppm"
    command = [str(binary[variant]),"--profile",str(folder),"--capture",str(target),
               "--curve",curve,"--capture-size",size,"--capture-zoom",str(zoom),
               "--capture-phase",str(phase),"--focus"]
    if mode:
        command.append(mode)
    result = subprocess.run(command, env=os.environ.copy(), capture_output=True, text=True, timeout=120)
    assert result.returncode == 0, (key, variant, result.stderr)
    assert "llvmpipe" in result.stderr.lower() and "Vulkan" in result.stderr, result.stderr
    assert profile.read_bytes() == before
    image = Image.open(target).convert("RGB")
    assert image.size == tuple(map(int,size.split("x")))
    digest = hashlib.sha256(image.tobytes()).hexdigest()
    if palette in ["Electric Lightning","Electric Corona"] and effect == "Comet":
        image.save(target.with_suffix(".png"))
    target.unlink()
    return digest

def pair(palette,effect,curve,mode,zoom,phase,size):
    key = f"case-{len(report['cases']):03d}"
    a = capture("base",palette,effect,curve,mode,zoom,phase,size,key)
    b = capture("candidate",palette,effect,curve,mode,zoom,phase,size,key)
    report["cases"].append({"palette":palette,"effect":effect,"curve":curve,"mode":mode,
        "zoom":zoom,"phase":phase,"size":size,"base":a,"candidate":b,"identical":a==b})
    (out/"parity-receipt.json").write_text(json.dumps(report,indent=2))
    assert a==b,report["cases"][-1]
    if len(report["cases"])%20==0: print(len(report["cases"]), "exact", flush=True)

for palette in palettes:
    for effect in effects:
        pair(palette,effect,"Trefoil",None,1,165,"1280x720")
for curve in curves:
    for mode,zoom in [(None,1),("--follow",64)]:
        pair("Gold","Comet",curve,mode,zoom,348,"1280x720")
for palette in ["Electric Lightning","Electric Corona"]:
    for mode,zoom in [("--follow",16),("--chase",16),("--chase",64)]:
        pair(palette,"Comet","Trefoil",mode,zoom,165,"1280x720")
print(f"{len(report['cases'])}/{len(report['cases'])} exact native pixel pairs")
