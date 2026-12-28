"""Supplemental FPS experiment, not the mandatory resource gate.

Normal native renders and the Windows package use exact candidate source.
Timing uses a disclosed ephemeral patch only on the hosted Linux checkout:
timestamp scene+UI pass span, skip image readback, and measure equal simulated
seconds. This is software Vulkan work, not physical monitor or energy evidence.
"""
from pathlib import Path
import os, subprocess, tempfile, shutil, json, statistics, re
from PIL import Image, ImageDraw
import numpy as np

ROOT = Path.cwd()
RUST = ROOT / "native/rust-prototype"
OUT = ROOT / "fps-evidence"
OUT.mkdir(exist_ok=True)
BIN = RUST / "target/release/math-saver-native"
RATES = (30, 60, 100)
MODES = {
    "orbit": [],
    "center16": ["--follow", "--capture-zoom", "16"],
    "chase37": ["--chase", "--capture-zoom", "3.7"],
}

def run(args, **kw):
    return subprocess.run([str(x) for x in args], check=True, text=True, **kw)

def build():
    run(["cargo", "+1.101.0", "build", "--release", "--locked"], cwd=RUST)

def rate_args(hz):
    if hz == 100:
        return ["--experiment-fps", "display", "--capture-refresh-hz", "100"]
    return ["--experiment-fps", str(hz)]

def command(folder, filename, hz, mode, frames=1, size="1280x720", settings=False):
    args = [BIN, "--profile", folder/"profile", "--curve", "Christmas tree",
            "--garland", "--capture", folder/filename, "--capture-phase", "343.2",
            "--capture-size", size, "--capture-frames", str(frames),
            *rate_args(hz), *MODES[mode]]
    if settings:
        args += ["--capture-settings"]
    return args

build()
logs=[]
for mode, flag in [("orbit",[]),("center",["--follow"]),("chase",["--chase"]),("auto",["--auto-track"])]:
    rates=(30,60,100) if mode=="chase" else (30,)
    for hz in rates:
        with tempfile.TemporaryDirectory() as td:
            cmd=["xvfb-run","-a","timeout","20s",BIN,"--window","--seconds","4",
                 "--profile",Path(td)/"profile","--focus","--curve","Christmas tree","--garland",
                 "--experiment-fps", "display" if hz==100 else str(hz), *flag]
            r=subprocess.run([str(x) for x in cmd],text=True,capture_output=True)
            logs.append(dict(mode=mode,request="display" if hz==100 else hz,
                exit=r.returncode,output=r.stdout+r.stderr))
(OUT/"virtual-window-smoke.json").write_text(json.dumps(logs,indent=2))

assert all(r['exit']==0 for r in logs), 'virtual X11 smoke failed'
