"""Laboratory: build the scene program of the trusted resource gate for a physical card.

Usage: build.py OUT REF [REF...]   The template and the installer come from 8a0c76c for every REF.
"""
import importlib.util, json, os, shutil, subprocess, sys
from pathlib import Path

TRUSTED = "8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1"
repo, out = Path.cwd(), Path(sys.argv[1]).resolve()
out.mkdir(parents=True, exist_ok=True)
show = lambda p: subprocess.check_output(["git", "show", f"{TRUSTED}:{p}"]).decode("utf-8")
(out / "trusted_gate.py").write_text(show("ci/perf_gate.py"), encoding="utf-8")
spec = importlib.util.spec_from_file_location("trusted_gate", out / "trusted_gate.py")
gate = importlib.util.module_from_spec(spec); spec.loader.exec_module(gate)
rust = show("ci/perf_gate_harness.rs")


def swap(old, new):
    global rust
    assert rust.count(old) == 1, (rust.count(old), old)
    rust = rust.replace(old, new)


swap("backends: wgpu::Backends::VULKAN,",
     'backends: match std::env::var("LAB_API").unwrap().as_str() { "vulkan" => wgpu::Backends::VULKAN, "dx12" => wgpu::Backends::DX12, x => panic!("{x}") },')
swap("    assert_eq!(info.backend, wgpu::Backend::Vulkan);\n", "")
swap("    assert_eq!(info.device_type, wgpu::DeviceType::Cpu);\n", "")
swap('    assert!(info.name.to_lowercase().contains("llvmpipe"), "{info:?}");\n',
     '    assert_ne!(info.device_type, wgpu::DeviceType::Cpu, "{info:?}");\n    eprintln!("LAB_ADAPTER {info:?}");\n')
swap("    assert!(frames >= 30 && frames <= 120);\n",
     '    let fps: f64 = std::env::var("LAB_FPS").unwrap().parse().unwrap(); // 0: without pauses\n')
new = "".join(f'            "{name}-{mode}" => ("{curve}", Follow::{follow}, {zoom}., 1920,1080, Palette::{pal}, PointEffect::Comet, {phase}.),\n'
              for name, curve, pal, phase in (("trefoil", "Trefoil", "Gold", 165), ("tree", "Christmas tree", "Garland", 320), ("map", "Sin-Cos Map", "Gold", 320))
              for mode, follow, zoom in (("orbit", "Orbit", 1), ("chase", "Chase", 16)))
swap("            __CHRISTMAS_CASE__\n", new + "            __CHRISTMAS_CASE__\n")
swap("        for i in 0..frames+8 {\n", '''        let unix = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        let mut clock = (std::time::Instant::now(), unix());
        let mut late = 0u32;
        for i in 0..frames+8 {
            if i==8 { clock=(std::time::Instant::now(),unix()); }
            if i>8 && fps>0. {
                let due=std::time::Duration::from_secs_f64(f64::from(i-8)/fps);
                match due.checked_sub(clock.0.elapsed()) { Some(rest)=>std::thread::sleep(rest), None=>late+=1 }
            }
''')
swap("let elapsed = f64::from(i)/60.;", "let elapsed = f64::from(i)/(if fps>0. { fps } else { 30. });")
swap('        eprintln!("GATE_PROGRAM ', '        eprintln!("LAB_TIME {id} start={} end={} late={late}",clock.1,unix());\n        eprintln!("GATE_PROGRAM ')
# "off" draws with the shared program of the same executable; GATE_PROGRAM counts the real choice.
swap("let waited = specialized_ribbon_wait(&mut scene,&device);",
     'let waited = if std::env::var_os("LAB_SHARED").is_some() { 0. } else { specialized_ribbon_wait(&mut scene,&device) };')
env = dict(os.environ)
info = {}
for ref in sys.argv[2:]:
    full = subprocess.check_output(["git", "rev-parse", ref + "^{commit}"], text=True).strip()
    built = gate.build(repo, full, out / "trees", rust, env)
    short = full[:8]
    tests = out / "tests" / short
    subprocess.check_call(["git", "worktree", "add", "--detach", "-f", str(tests), full])
    if (tests / gate.RUST / "src/ribbon_picture_tests.rs").exists():
        log = subprocess.check_output(["cargo", "test", "--release", "--locked", "--no-run", "--message-format=json", "--bin", "math-saver-native"], cwd=tests / gate.RUST, env=env, text=True, encoding="utf-8")
        exe = [m["executable"] for m in map(json.loads, log.splitlines()) if m.get("executable") and m.get("profile", {}).get("test")]
        shutil.copy2(exe[-1], out / f"{short}-tests.exe")
    for kind in ("scene", "app"):
        shutil.copy2(built[kind], out / f"{short}-{kind}.exe")
    info[short] = {k: built[k] for k in ("ref", "specialized_ribbon", "scene_sha256", "app_sha256")}
(out / "builds.json").write_text(json.dumps(info, indent=1))
print("LAB", json.dumps(info))
