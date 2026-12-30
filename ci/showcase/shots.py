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
star = dict(effect="Christmas Star", focus=False, extra=REST)
add("hero", "Orbit", "Electric Corona", 0.6, 0.5, 1.25, size=FHD, **star)
add("hero-ember", "Orbit", "Fire Ember", 0.6, 0.5, 1.25, size=FHD, **star)
add("social-preview", "Orbit", "Electric Corona", 0.6, 0.5, 1.25, size=WIDE, **star)
for f in (120, 240, 360, 480):
    add(f"new-year-{f}", "Christmas tree", "Garland", 0, 0, 1, frames=f, effect="Christmas Star", focus=False, extra=(*REST, "--capture-local-time", "2027-01-01T00:00:01", "--capture-new-year-preview"))
add("tree-clock", "Christmas tree", "Garland", 0, 0, 1, effect="Christmas Star", focus=False, extra=(*REST, "--capture-local-time", "2026-12-31T23:57:00"))
rest = dict(focus=False, extra=REST, size=TILE)
VIEWS = {"Chase along a knot": ("Star knot", "Electric Corona", 0, 0, 1.2, "--chase", 700), "Inside a Gosper curve": ("Spatial Gosper", "Fire Ember", 0, 0, 4, "--chase", 700),
         "Close to fire": ("Star knot", "Fire Ember", 0.4, 0.3, 4, "--follow", 460), "Close to lightning": ("Trefoil", "Electric Lightning", 0.5, 0.4, 4, "--follow", 300)}
for name, (shape, palette, yaw, pitch, zoom, mode, phase) in VIEWS.items():
    add(f"view-{name}", shape, palette, yaw, pitch, zoom, mode, phase=phase, frames=20, **{**rest, "size": HD})
ui = dict(focus=False, effect="Christmas Star")
add("collection", "Star knot", "Neon Arc", 0, 0, 1, extra=("--capture-menu",), **ui)
add("settings", "Star knot", "Fire Ember", 0, 0, 1, extra=("--capture-settings",), **ui)
SHAPES = {"Trefoil": ("Neon Tube", 0, 0, 1.2), "Star knot": ("Neon Arc", 0, 0, 1.2), "Lissajous": ("Violet", 1.6, -0.5, 1.15), "Orbit": ("Water Current", 0, 0, 1.15), "Rose": ("Pink", 0, 0, 1.2), "Wave": ("Teal", 1.6, -0.5, 1.2),
          "Christmas tree": ("Garland", 0, 0, 1.15), "Three-body orbit": ("Electric Corona", 0, 0, 1.2), "Heighway dragon": ("Fire Ember", -0.7, 0.7, 1.9), "Spatial Gosper": ("Water Current", 0, 0, 1.3), "Recursive Nebula": ("Stardust Nebula", 0, 0, 1.9),
          "Changing Attractor": ("Silver", 0, 0, 1.05)}
for name, (palette, *view) in SHAPES.items():
    add(f"shape-{name}", name, palette, *view, phase=700, **({**rest, "focus": True} if name == "Christmas tree" else rest))
MATERIALS = ["Electric Corona", "Fire Ember", "Neon Arc", "Electric Lightning", "Garland", "Water Current", "Neon Tube", "Stardust Nebula", "Yellow Arrow", "Silver Mercury", "Gold Satin", "Fire Molten"]
for m in MATERIALS:
    add(f"mat-{m}", "Orbit", m, 0, 0, 3, "--follow", phase=460, frames=20, **rest)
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
def grid(name, prefix, names, columns, width, height):
    tiles = []
    for k, n in enumerate(names):
        tile = out / f"{prefix}{k:02}.png"; tiles.append(tile)
        subprocess.check_call(["convert", final / f"{prefix}{n}.png", "-resize", f"{width}x{height}^", "-gravity", "center", "-extent", f"{width}x{height}", "-font", FONT, "-pointsize", "19", "-gravity", "southwest",
                               "-stroke", "#000c", "-strokewidth", "4", "-fill", "black", "-annotate", "+14+11", n, "-stroke", "none", "-fill", "#d8dde3", "-annotate", "+14+11", n, tile])
    subprocess.check_call(["montage", *tiles, "-font", FONT, "-label", "", "-tile", f"{columns}x", "-geometry", "+3+3", "-background", "#20242a", "-strip", "-sampling-factor", "4:4:4", "-quality", "92", final / f"{name}.jpg"])
grid("materials", "mat-", MATERIALS, 4, 400, 300)
grid("shapes", "shape-", SHAPES, 4, 400, 300)
grid("views", "view-", VIEWS, 2, 800, 450)
subprocess.check_call(["montage", "-font", FONT, "-label", "%t", *sorted(final.glob("hero*")), final / "tree-clock.png", *sorted(final.glob("new*")), final / "collection.png", final / "settings.png", "-tile", "3x", "-resize", "620x", "-geometry", "+4+4", "-background", "#333", "-fill", "white", out / "sheet-scene.jpeg"])
print("SHOTS", len(list(final.glob("*.png"))), "of", len(shots))
