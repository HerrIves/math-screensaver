"""shots.py EXE OUT  Second round: large pictures in the sizes of the README."""
import os, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
exe, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(); out.mkdir(parents=True)
final = out / "final"; final.mkdir()
HD, FHD, TILE, WIDE = "1280x720", "1920x1080", "640x480", "1280x640"
shots = {}
def add(name, shape, palette, yaw=0, pitch=0, zoom=1, mode="", size=HD, phase=400, effect="Comet", frames=2, focus=True, extra=()):
    shots[name] = (shape, palette, yaw, pitch, zoom, mode, size, phase, effect, frames, focus, extra)
REST = ("--capture-idle-seconds", "30")  # the menus fade away by themselves
H = [
 ("Orbit", "Fire Ember", 0, 0.9, 1.4, 700), ("Orbit", "Electric Corona", 0.6, 0.5, 1.2, 400),
 ("Star knot", "Neon Arc", 0, 0, 1.2, 700), ("Star knot", "Electric Corona", 0.8, 0.9, 1.3, 400),
 ("Rose", "Fire Ember", 0, 0, 1.2, 700), ("Orbit", "Electric Lightning", 0.9, 0.7, 1.25, 700),
 ("Lissajous", "Electric Corona", 0.5, 0.4, 1.25, 700), ("Star knot", "Neon Arc", 0.2, 1.1, 1.5, 700),
]
for k, (shape, palette, yaw, pitch, zoom, phase) in enumerate(H, 1):
    for tag, extra in (("clean", REST), ("ui", ())):
        add(f"hero-{k}-{tag}", shape, palette, yaw, pitch, zoom, phase=phase, effect="Christmas Star", focus=False, extra=extra)
def take(item):
    name, (shape, palette, yaw, pitch, zoom, mode, size, phase, effect, frames, focus, extra) = item
    env = {**os.environ, "SHOT_YAW": str(yaw), "SHOT_PITCH": str(pitch), "SHOT_PALETTE": palette, "SHOT_EFFECT": effect, "LP_NUM_THREADS": "1"}
    work = out / f"work-{name}"; work.mkdir()
    r = subprocess.run([exe, "--profile", work / "profile", *(["--focus"] if focus else []), "--curve", shape, *([mode] if mode else []), "--capture", work / "s.ppm", "--capture-phase", str(phase),
                        "--capture-zoom", str(zoom), "--capture-size", size, "--capture-frames", str(frames), *extra], env=env, capture_output=True, text=True)
    if r.returncode:
        print("FAIL", name, r.stderr[-300:], flush=True)
    else:
        subprocess.check_call(["convert", max(work.glob("s*.ppm")), "-define", "png:compression-level=9", "-strip", final / f"{name}.png"])
    shutil.rmtree(work)
with ThreadPoolExecutor(4) as pool:
    list(pool.map(take, shots.items()))
for s in (0, 4):
    tiles = []
    for k in range(s + 1, s + 5):
        for tag, text in (("clean", "без интерфейса"), ("ui", "с интерфейсом")):
            tiles += ["-label", f"{k}. {H[k-1][0]}, {H[k-1][1]}: {text}", final / f"hero-{k}-{tag}.png"]
    subprocess.check_call(["montage", "-font", FONT, "-pointsize", "20", "-background", "#20242a", "-fill", "white", *tiles, "-tile", "2x", "-resize", "900x", "-geometry", "+5+5", "-quality", "92", out / f"sheet-pairs-{s // 4}.jpeg"])
print("SHOTS", len(list(final.glob("*.png"))), "of", len(shots))
