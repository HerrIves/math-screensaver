"""Laboratory: every pixel that #161 changes. ui161.py BASE HEAD"""
import itertools, subprocess, sys, tempfile
from pathlib import Path
sizes = ["640x480", "1280x720", "1920x1080", "3440x1440"]
views = {"awake": [], "awake auto-track": ["--auto-track"], "settings": ["--capture-settings"], "menu": ["--capture-menu"], "hidden": ["--focus"],
         "partly faded": ["--capture-idle-seconds", "4.5"], "idle": ["--capture-idle-seconds", "30"], "electric": ["PAL"], "diagnostics": ["--capture-diagnostics"]}
bad = 0
for (name, extra), size in itertools.product(views.items(), sizes):
    pix = []
    for exe in sys.argv[1:3]:
        with tempfile.TemporaryDirectory() as t:
            prof = Path(t, "p"); prof.mkdir()
            (prof / "tour-seen").write_text("1")
            if extra == ["PAL"]: (prof / "curves.json").write_text('{"palette":"Electric Corona"}')
            r = subprocess.run([exe, "--profile", str(prof), "--curve", "Trefoil", "--capture-phase", "10", "--capture-zoom", "1", "--capture-size", size, "--capture-local-time", "2026-12-30T12:00:00", *[x for x in extra if x != "PAL"], "--capture", t + "/a.ppm"], capture_output=True, text=True)
            if r.returncode: print("R161", name, size, "NOT RUN", r.stderr[-200:]); pix = None; break
            raw = Path(t, "a.ppm").read_bytes(); head, w, h = raw.split(b"\n", 3), *map(int, size.split("x"))
            pix.append(raw[-w * h * 3:])
    if not pix: bad = 1; continue
    a, b = pix
    d = [i // 3 for i in range(0, len(a), 3) if a[i:i + 3] != b[i:i + 3]] if a != b else []
    box = f"x{min(i % w for i in d)}-{max(i % w for i in d)} y{min(d) // w}-{max(d) // w}" if d else "-"
    print(f"R161 {name:16} {size:9} changed={len(d):4} {box}", flush=True)
sys.exit(bad)
