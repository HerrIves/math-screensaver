"""Laboratory, not for merging. patch.py TREE NAME...  (marks split vsconst nokeep constcore plain)"""
import sys
from pathlib import Path

root = Path(sys.argv[1]) / "native/rust-prototype"
src, text = root / "src", {}


def load(name):
    if name not in text:
        text[name] = (src / name).read_bytes().decode("utf-8").replace("\r\n", "\n")
    return text[name]


def swap(name, old, new, count=1):
    assert load(name).count(old) == count, (name, load(name).count(old), old)
    text[name] = text[name].replace(old, new)


def before(name, anchor, label, count=1):
    swap(name, anchor, f'crate::lab("{label}");\n        ' + anchor, count)


G, M, A = "gpu.rs", "main.rs", "app.rs"
MODULE = '            label: Some("Native ribbon shader"),\n            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),\n        });\n'


def split():
    """The vertex module without the materials, the fragment module without the vertex code."""
    swap(G, "        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {\n" + MODULE,
         '''        let all = include_str!("trefoil.wgsl");
        let (vertex_part, fragment_rest) = all.split_once("fn lights(").unwrap();
        let (common, _) = all.split_once("@vertex\\nfn vs(").unwrap();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native ribbon vertex shader"),
            source: wgpu::ShaderSource::Wgsl(vertex_part.into()),
        });
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
''' + MODULE.replace('include_str!("trefoil.wgsl").into()', 'format!("{common}fn lights({fragment_rest}").into()'))
    t = load(G); a = t.index('"Continuously composited luminous core"'); b = t.rindex("[&shader; 2]", 0, a)
    text[G] = t[:b] + "[&shader, &fragment]" + t[b + len("[&shader; 2]"):]


def vsconst():
    """Diagnosis only: the vertex program gets the constants of the fragment program too."""
    swap(G, "        [shared, &shader],\n        format,\n        \"Specialized ribbon\",", "        {\n            let _ = shared;\n            [&shader, &shader]\n        },\n        format,\n        \"Specialized ribbon\",")


def nokeep():
    """Diagnosis only: without the line that keeps every fragment input on Vulkan."""
    swap("ribbon_program.rs", 'let keep = if vulkan { KEEP_INPUTS } else { "" };', 'let keep = if vulkan && KEEP_INPUTS.is_empty() { KEEP_INPUTS } else { "" };')


def constcore():
    """Diagnosis only: the first program knows its material, palette kind and camera (LAB_CONST)."""
    swap(G, MODULE, MODULE.replace('include_str!("trefoil.wgsl").into()', """{
                let mut text = include_str!("trefoil.wgsl").to_owned();
                let values = std::env::var("LAB_CONST").expect("LAB_CONST");
                for (name, value) in ["p.geometry.w", "p.tint.w", "p.camera.z"].iter().zip(values.split(' ')) {
                    text = text.replace(name, value);
                }
                text.into()
            }"""))



def plain():
    """Capture control: material 0 is a constant in the fragment part only; the vertex text stays as it is."""
    whole = load("trefoil.wgsl")
    assert whole.count("fn lights(") == 1
    vertex, fragment = whole.split("fn lights(")
    assert "@vertex" not in fragment and "@fragment" not in vertex and vertex.count("p.geometry.w") == 12 and fragment.count("p.geometry.w") > 30
    del text["trefoil.wgsl"]  # the file itself is not changed
    swap(G, MODULE, MODULE.replace('include_str!("trefoil.wgsl").into()', """{
                let (vertex, fragment) = include_str!("trefoil.wgsl").split_once("fn lights(").expect("lab anchor");
                format!("{vertex}fn lights({}", fragment.replace("p.geometry.w", "0.0")).into()
            }"""))


def marks():
    t = load(G); a = t.index('label: Some("Native ribbon shader")'); b = t.index("        });\n", a) + len("        });\n")
    t = t[:b] + '        crate::lab("wgsl modules");\n' + t[b:]
    first = min(i for i in (t.find('let all = include_str!("trefoil.wgsl")'), t.rindex("let shader = device.create_shader_module", 0, a)) if i > 0)
    text[G] = t[:first] + 'crate::lab("buffers");\n        ' + t[first:]
    before(G, "// A 192 KiB local index template;", "core pipeline")
    t = load(G); a = t.index("contents: bytemuck::cast_slice(&indices),"); b = t.index("        });\n", a) + len("        });\n")
    two = "let compact_core =" in t
    t = t[:b] + '        crate::lab("indices");\n' + t[b:]
    if two:
        c = t.index("        Self {\n", b)
        t = t[:c] + '        crate::lab("compact pipeline");\n' + t[c:]
    text[G] = t
    before(M, "let mut app = App::new(options.profile.clone(), options.mode == Mode::Configure)?;", "args")
    before(M, "let mut scene = gpu::SceneGpu::new(&device, format);", "app, device")
    before(M, "let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);", "options")
    before(M, "let depth = gpu::depth_texture(&device, w, h);", "ui renderer")
    before(M, "// Give native egui Areas their initial sizing", "targets, fonts")
    # The loop bodies: marks with the same name are added up.
    before(M, "let output = ctx.run(", "encode, submit", 2)
    before(M, "let vp = Viewport::for_scene(w, h, app.editor, app.focus, 1.);", "ui layout", 2)
    before(M, "gpu::encode_frame(", "geometry", 2)
    before(M, "for frame_index in 0..frames {", "encode, submit")
    before(M, "let mapped = buffer.slice(..).get_mapped_range();", "wait, copy")
    before(M, "let mut file = std::fs::File::create(&path)?;", "readback")
    before(M, 'eprintln!("Captured {lit} non-black pixels', "write")
    if "self.holiday.paint(ctx, self.palette);" in load(A):
        swap(A, "self.holiday.paint(ctx, self.palette);", 'if std::env::var_os("LAB_NOCLOCK").is_none() {\n                self.holiday.paint(ctx, self.palette);\n            }')
    text[M] = load(M) + '''
/// Laboratory: wall and processor time and memory of every stage of the first image.
pub fn lab(stage: &str) {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, u64)>> = std::sync::Mutex::new(None);
    let mut cpu = 0u64;
    for t in std::fs::read_dir("/proc/self/task").unwrap().flatten() {
        if let Ok(s) = std::fs::read_to_string(t.path().join("schedstat")) {
            cpu += s.split(' ').next().unwrap().parse::<u64>().unwrap_or(0);
        }
    }
    let mut last = LAST.lock().unwrap();
    let (at, before) = last.unwrap_or((std::time::Instant::now(), cpu));
    eprintln!("LAB|{stage}|{:.3}|{:.3}", at.elapsed().as_secs_f64() * 1e3, (cpu as f64 - before as f64) / 1e6);
    *last = Some((std::time::Instant::now(), cpu));
}
'''


for name in sys.argv[2:]:
    {"marks": marks, "split": split, "vsconst": vsconst, "nokeep": nokeep, "constcore": constcore, "plain": plain}[name]()
for name, t in text.items():
    (src / name).write_bytes(t.encode("utf-8"))
