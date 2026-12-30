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
o, c = "", "--chase"
H = [
 ("Orbit", "Neon Arc", 0.6, 0.5, 1.25, o, 400), ("Orbit", "Neon Arc", 0, 0, 1.2, o, 700), ("Orbit", "Electric Lightning", 0.9, 0.7, 1.35, o, 700), ("Orbit", "Fire Ember", 0, 0.9, 1.5, o, 700), ("Orbit", "Water Current", 1.1, 0.3, 1.4, o, 400),
 ("Star knot", "Neon Arc", 0, 0, 1.25, o, 700), ("Star knot", "Fire Ember", 0.5, 0.6, 1.4, o, 700), ("Star knot", "Electric Corona", 0.8, 0.9, 1.6, o, 400), ("Star knot", "Neon Arc", 0.2, 1.1, 1.7, o, 700),
 ("Trefoil", "Fire Ember", 0, 0, 1.25, o, 700), ("Trefoil", "Electric Corona", 0.6, 0.6, 1.4, o, 400), ("Trefoil", "Neon Arc", 0.4, 1.0, 1.7, o, 700),
 ("Rose", "Neon Arc", 0.5, 0.7, 1.45, o, 400), ("Rose", "Fire Ember", 0, 0, 1.2, o, 700), ("Rose", "Electric Corona", 0.7, 0.9, 1.6, o, 700),
 ("Lissajous", "Neon Arc", 1.6, -0.5, 1.2, o, 400), ("Lissajous", "Electric Corona", 0.5, 0.4, 1.3, o, 700), ("Lissajous", "Fire Ember", 0.8, 0.8, 1.5, o, 700),
 ("Wave", "Neon Arc", 0.6, 0.5, 1.4, o, 700), ("Wave", "Electric Corona", 1.2, 0.8, 1.5, o, 700),
 ("Three-body orbit", "Electric Corona", 0, 0.5, 1.4, o, 700), ("Three-body orbit", "Fire Ember", 0, 0, 1.25, o, 700),
 ("Recursive Nebula", "Electric Corona", 0, 0, 2, o, 700), ("Recursive Nebula", "Neon Arc", 0.4, 0.5, 2.1, o, 700), ("Recursive Nebula", "Fire Ember", 0, 0, 2, o, 700),
 ("Changing Attractor", "Neon Arc", 0, 0, 1.15, o, 700), ("Heighway dragon", "Electric Corona", -0.7, 0.7, 2.1, o, 700), ("Spatial Gosper", "Fire Ember", 0, 0, 1.6, o, 700), ("Spatial Gosper", "Neon Arc", 0.5, 0.4, 1.7, o, 400),
 ("Star knot", "Neon Arc", 0, 0, 1.2, c, 700), ("Star knot", "Fire Ember", 0, 0, 1, c, 400), ("Orbit", "Electric Corona", 0, 0, 1, c, 700), ("Orbit", "Fire Ember", 0, 0, 1, c, 400), ("Orbit", "Neon Arc", 0, 0, 1, c, 520),
 ("Trefoil", "Electric Corona", 0, 0, 1, c, 700), ("Trefoil", "Fire Ember", 0, 0, 1, c, 520), ("Rose", "Neon Arc", 0, 0, 1, c, 700), ("Lissajous", "Electric Corona", 0, 0, 1, c, 520), ("Wave", "Neon Arc", 0, 0, 1, c, 700), ("Recursive Nebula", "Electric Corona", 0, 0, 1.5, c, 700),
]
for k, (shape, palette, yaw, pitch, zoom, mode, phase) in enumerate(H, 1):
    add(f"{k:02} {shape} - {palette}{' - chase' if mode else ''}", shape, palette, yaw, pitch, zoom, mode, size=FHD, phase=phase, frames=20 if mode else 2, effect="Christmas Star", focus=False, extra=REST)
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
files = sorted(final.glob("*.png"))
for s in range(0, len(files), 12):
    subprocess.check_call(["montage", "-font", FONT, "-label", "%t", *files[s:s + 12], "-tile", "3x", "-resize", "620x", "-geometry", "+4+4", "-background", "#333", "-fill", "white", out / f"sheet-hero-{s // 12}.jpeg"])
print("SHOTS", len(files), "of", len(shots))
