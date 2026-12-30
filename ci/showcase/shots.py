"""shots.py EXE OUT  Trial pictures and contact sheets."""
import os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
exe, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(); out.mkdir(parents=True)
SHAPES = {"Trefoil": "Gold Mirror", "Lissajous": "Neon Arc", "Orbit": "Water Current", "Rose": "Pink", "Star knot": "Stardust Trail", "Wave": "Water Caustic",
          "Christmas tree": "Garland", "Heighway dragon": "Fire Molten", "Recursive Nebula": "Stardust Nebula", "Thomas attractor": "Fire Ember",
          "Three-body orbit": "Electric Corona", "Changing Attractor": "Violet", "Spatial Gosper": "Teal", "Sin-Cos Map": "Neon Tube"}
VIEWS = [("orbit", 0, 0, 1), ("orbit", 0.7, 0.35, 1), ("orbit", -0.7, 0.7, 1), ("orbit", 1.6, -0.5, 1.4), ("orbit", 2.5, 1.0, 2), ("follow", 0.4, 0.3, 5), ("chase", 0, 0, 1), ("chase", 0, 0, 4)]
MATERIALS = ["Garland", "Neon Tube", "Neon Arc", "Gold Satin", "Gold Mirror", "Silver Mercury", "Silver Chrome", "Stardust Nebula", "Stardust Trail", "Yellow Arrow", "Fire Ember", "Fire Molten",
             "Water Caustic", "Water Current", "Wind Zephyr", "Wind Sirocco", "Electric Lightning", "Electric Corona", "Electric Gap"]
shots = [(f"{s}|{p}|{m} y{y} p{q} z{z}", s, p, m, y, q, z, 700, "Comet") for s, p in SHAPES.items() for m, y, q, z in VIEWS]
shots += [(f"{p}|{s} {m} z{z}", s, p, m, y, q, z, ph, e) for p in MATERIALS
          for s, m, y, q, z, ph, e in (("Trefoil", "follow", 0.5, 0.4, 6, 300, "Comet"), ("Star knot", "chase", 0, 0, 2, 500, "Spark Flint"), ("Orbit", "orbit", 0.6, 0.5, 1.5, 400, "Christmas Star"))]
def take(item):
    n, (label, shape, palette, mode, yaw, pitch, zoom, phase, effect) = item
    ppm, jpg = out / f"{n:03}.ppm", out / f"{n:03}.jpg"
    env = {**os.environ, "SHOT_YAW": str(yaw), "SHOT_PITCH": str(pitch), "SHOT_PALETTE": palette, "SHOT_EFFECT": effect, "LP_NUM_THREADS": "1"}
    r = subprocess.run([exe, "--profile", out / f"p{n}", "--focus", "--curve", shape, *{"orbit": [], "follow": ["--follow"], "chase": ["--chase"]}[mode], "--capture", ppm, "--capture-phase", str(phase),
                        "--capture-zoom", str(zoom), "--capture-size", "1920x1080", "--capture-frames", "2" if mode == "orbit" else "20"], env=env, capture_output=True, text=True)
    if r.returncode:
        return print("FAIL", n, label, r.stderr[-300:], flush=True)
    for old in sorted(out.glob(f"{n:03}-*.ppm"))[:-1]: old.unlink()
    ppm = next(out.glob(f"{n:03}-*.ppm"))
    subprocess.check_call(["convert", ppm, "-resize", "620x", "-font", FONT, "-gravity", "south", "-fill", "white", "-undercolor", "#000a", "-pointsize", "17", "-annotate", "+0+4", f"{n} {label}", "-quality", "90", jpg])
    ppm.unlink()
with ThreadPoolExecutor(4) as pool:
    list(pool.map(take, enumerate(shots)))
files = sorted(out.glob("*.jpg"))
for k in range(0, len(files), 12):
    subprocess.check_call(["montage", "-font", FONT, *files[k:k + 12], "-tile", "3x4", "-geometry", "+3+3", "-background", "#444", out / f"sheet-{k // 12:02}.jpeg"])
print("SHOTS", len(files), "of", len(shots))
