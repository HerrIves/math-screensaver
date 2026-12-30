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
for size, tag in ((HD, "hd"), (FHD, "fhd"), (WIDE, "wide")):
    add(f"hero-orbit-corona-{tag}", "Orbit", "Electric Corona", 0.6, 0.5, 1.25, size=size, effect="Christmas Star")
    add(f"hero-orbit-ember-{tag}", "Orbit", "Fire Ember", 0.6, 0.5, 1.25, size=size, effect="Christmas Star")
    add(f"hero-rose-corona-{tag}", "Rose", "Electric Corona", 0, 0, 1.3, size=size, effect="Christmas Star")
    add(f"hero-lissajous-arc-{tag}", "Lissajous", "Neon Arc", 1.6, -0.5, 1.2, size=size, effect="Christmas Star")
    add(f"hero-tree-{tag}", "Christmas tree", "Garland", 0, 0, 1.2, size=size, effect="Christmas Star")
add("hero-star-nebula-hd", "Star knot", "Stardust Nebula", 0, 0, 1.3, effect="Christmas Star")
add("close-ember", "Trefoil", "Fire Ember", 0.5, 0.4, 6, "--follow", phase=300, frames=20)
add("close-lightning", "Trefoil", "Electric Lightning", 0.5, 0.4, 6, "--follow", phase=300, frames=20)
add("close-gosper", "Spatial Gosper", "Teal", 0.4, 0.3, 5, "--follow", phase=700, frames=20)
add("close-gosper-ember", "Spatial Gosper", "Fire Ember", 0, 0, 4, "--chase", phase=700, frames=20)
add("chase-tree", "Christmas tree", "Garland", 0, 0, 1, "--chase", phase=700, frames=20)
add("chase-knot-corona", "Star knot", "Electric Corona", 0, 0, 1.2, "--chase", phase=700, frames=20)
for f in (90, 200, 330):
    add(f"new-year-{f}", "Christmas tree", "Garland", 0, 0, 1, effect="Christmas Star", frames=f, extra=("--capture-local-time", "2027-01-01T00:00:01", "--capture-new-year-preview"))
add("tree-clock", "Christmas tree", "Garland", 0, 0, 1, effect="Christmas Star", extra=("--capture-local-time", "2026-12-31T23:57:00"))
ui = dict(focus=False, effect="Christmas Star")
add("ui-scene", "Orbit", "Electric Corona", 0.6, 0.5, 1, **ui)
add("ui-collection", "Orbit", "Electric Corona", 0.6, 0.5, 1, extra=("--capture-menu",), **ui)
add("ui-collection-star", "Star knot", "Neon Arc", 0, 0, 1, extra=("--capture-menu",), **ui)
add("ui-settings", "Star knot", "Fire Ember", 0, 0, 1, extra=("--capture-settings",), **ui)
for n in "123":
    add(f"ui-tour-{n}", "Trefoil", "Gold", 0, 0, 1, extra=("--capture-tour", n), **ui)
for name, palette, *view in (("Trefoil", "Neon Tube", 0, 0, 1.2), ("Star knot", "Neon Arc", 0, 0, 1.2), ("Lissajous", "Electric Lightning", 1.6, -0.5, 1.15), ("Orbit", "Water Current", 0, 0, 1.15), ("Rose", "Electric Corona", 0, 0, 1.2),
                             ("Wave", "Teal", 1.6, -0.5, 1.2), ("Christmas tree", "Garland", 0, 0, 1.15), ("Heighway dragon", "Fire Ember", -0.7, 0.7, 1.7), ("Recursive Nebula", "Stardust Nebula", 0, 0, 1.9), ("Thomas attractor", "Gold", 0.7, 0.35, 1.2),
                             ("Three-body orbit", "Violet", 0, 0, 1.2), ("Spatial Gosper", "Water Current", 1.6, -0.5, 1.15), ("Changing Attractor", "Silver", 0, 0, 1.05), ("Sin-Cos Map", "Yellow Arrow", 0, 0, 1.2)):
    add(f"shape-{name}", name, palette, *view, size=TILE, phase=700)
MATERIALS = ["Neon Tube", "Neon Arc", "Gold Satin", "Gold Mirror", "Silver Mercury", "Silver Chrome", "Stardust Nebula", "Stardust Trail", "Yellow Arrow", "Garland", "Fire Ember", "Fire Molten", "Water Caustic", "Water Current", "Wind Zephyr", "Wind Sirocco",
             "Electric Lightning", "Electric Corona", "Electric Gap"]
for m in MATERIALS:
    add(f"mat-{m}", "Orbit", m, 0, 0, 3, "--follow", TILE, 460, frames=20)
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
def sheet(name, files, tile, width):
    subprocess.check_call(["montage", "-font", FONT, "-label", "%t", *files, "-tile", tile, "-resize", f"{width}x", "-geometry", "+4+4", "-background", "#333", "-fill", "white", out / f"{name}.jpeg"])
sheet("sheet-hero", sorted(final.glob("hero*")), "3x", 620)
sheet("sheet-scene", [*sorted(final.glob("c*")), *sorted(final.glob("new*")), *sorted(final.glob("tree*")), *sorted(final.glob("ui*"))], "3x", 620)
sheet("sheet-shapes", sorted(final.glob("shape*")), "5x", 370)
sheet("sheet-materials", sorted(final.glob("mat*")), "5x", 370)
print("SHOTS", len(list(final.glob("*.png"))), "of", len(shots))
