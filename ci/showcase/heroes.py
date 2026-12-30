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
# The chosen main picture, without the interface, in the size of the link preview.
add("social-preview", "Star knot", "Neon Arc", 0, 0, 1.2, size=WIDE, phase=700, effect="Christmas Star", focus=False, extra=REST)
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
print("SHOTS", len(list(final.glob("*.png"))), "of", len(shots))
