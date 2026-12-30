"""Pictures for the README, not for merging. The renderer is untouched: only camera angles, palette and effect can be chosen."""
import sys
from pathlib import Path
f = Path(sys.argv[1]) / "native/rust-prototype/src/main.rs"
t = f.read_text()
a = "        if options.capture_palette {\n            app.editor = false;"
assert t.count(a) == 1
f.write_text(t.replace(a, '''        let number = |name: &str| std::env::var(name).ok().map(|v| v.parse::<f32>().unwrap());
        if let Some(v) = number("SHOT_YAW") { app.camera.yaw = v; }
        if let Some(v) = number("SHOT_PITCH") { app.camera.pitch = v; }
        if let Ok(v) = std::env::var("SHOT_PALETTE") { app.palette = gpu::Palette::ALL.into_iter().find(|p| p.label() == v).expect("palette"); }
        if let Ok(v) = std::env::var("SHOT_EFFECT") { app.point_effect = gpu::PointEffect::ALL.into_iter().find(|p| p.label() == v).expect("effect"); }
''' + a))
