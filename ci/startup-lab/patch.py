"""Laboratory, not for merging. Usage: patch.py TREE NAME...  (names: min all par marks read)"""
import re, sys
from pathlib import Path

src = Path(sys.argv[1]) / "native/rust-prototype/src"
text = {}


def load(name):
    if name not in text:
        text[name] = (src / name).read_bytes().decode("utf-8").replace("\r\n", "\n")
    return text[name]


def swap(name, old, new, count=1):
    assert load(name).count(old) == count, (name, load(name).count(old), old)
    text[name] = text[name].replace(old, new)


G, W, T, M = "gpu.rs", "trefoil.wgsl", "ribbon_picture_tests.rs", "main.rs"
OLD_VS = "@vertex\nfn vs(@builtin(vertex_index) i:u32)->VertexOut{\n    return vertex(i);\n}\n"
NEW_VS = """@vertex
fn vs(@builtin(vertex_index) i:u32,@builtin(instance_index) compact:u32)->VertexOut{
    // Instance 0 draws the plain triangle list, instance 1 the compact one.
    // One entry keeps one pipeline, so the fragment program compiles once.
    var corner=i;
    if compact!=0u {
        if p.geometry.y>0.5 {
            let slot=i/6u;
            let seg=mini_blocks[slot/32u]+i32(slot%32u);
            if seg<0 || seg>=i32(p.eye.w) {
                var out:VertexOut;
                out.pos=vec4<f32>(2.0,2.0,2.0,1.0);out.uv=vec2<f32>(0.0);out.freshness=-1.0;out.depth=0.0;out.spot=0.0;out.kind=0u;out.radius=0.0;out.camera_z=0.0;
                return out;
            }
            corner=u32(seg)*6u+i%6u;
        } else {
            // Same exact oriented triangle list and shared corner order.
            let edge=i%4u;
            corner=(i/4u)*6u+select(edge,5u,edge==3u);
        }
    }
    return vertex(corner);
}
"""
COMPACT = '''        let compact_core = ribbon_pipeline(
            device,
            &pl,
            [&shader; 2],
            format,
            "Exact compacted ribbon triangle lists",
            "compact_vs",
        );
'''


def instances():
    swap(G, "pass.draw(0..self.packed_count * 6, 0..1);", "pass.draw(0..self.packed_count * 6, 1..2);")
    t = load(G)
    a = t.index("        } else if self.indexed_enabled {\n            pass.set_pipeline(")
    b = t.index("(origin * 4) as i32,\n                        0..1,", a)
    text[G] = t[:b] + t[b:].replace("0..1,", "1..2,", 1)


def one(everything):
    swap(W, OLD_VS, NEW_VS)
    swap(G, COMPACT if (src / T).exists() else COMPACT.replace("[&shader; 2]", "&shader"), "")
    swap(G, "    compact_core: wgpu::RenderPipeline,\n", "")
    swap(G, "            compact_core,\n", "")
    instances()
    if not (src / T).exists():  # the renderer before specialization, #157
        return swap(G, "(&self.core, &self.compact_core)", "(&self.core, &self.core)")
    swap(T, '        ["vs", "compact_vs"].map(|vertex| {\n', '        ["vs"].map(|vertex| {\n')
    swap(T, "type Original = [wgpu::RenderPipeline; 2];", "type Original = [wgpu::RenderPipeline; 1];")
    swap(T, "            std::mem::swap(&mut scene.compact_core, &mut original[1]);\n", "")
    if not everything:
        swap(G, "(&self.core, &self.compact_core)", "(&self.core, &self.core)")
        return
    t = load(W)
    a = t.index("@vertex\nfn compact_vs("); b = t.index("fn vertex(i:u32)->VertexOut{")
    text[W] = t[:a] + t[b:]
    swap(G, '        if key.compact { "compact_vs" } else { "vs" },\n', '        "vs",\n')
    swap(G, "type RibbonPipelines = (wgpu::RenderPipeline, wgpu::RenderPipeline);", "type RibbonPipelines = wgpu::RenderPipeline;")
    t = load(G)
    a = t.index('    (\n        ribbon_pipeline(\n            device,\n            layout,\n            [&shader; 2],\n            format,\n            "Auto camera ribbon"')
    b = t.index("    )\n}\n", a) + len("    )\n}\n")
    text[G] = t[:a] + '    ribbon_pipeline(\n        device,\n        layout,\n        [&shader; 2],\n        format,\n        "Auto camera ribbon",\n        "vs",\n    )\n}\n' + t[b:]
    swap(G, "            (&pair.0, &pair.1)\n", "            (pair, pair)\n")
    swap(G, "(&self.core, &self.compact_core)", "(&self.core, &self.core)")
    swap(G, "            compact: self.packed_enabled || self.indexed_enabled,\n            ..key\n", "            ..key\n")
    # The key keeps its field in this trial; it is always false, so one program serves both lists.
    swap(T, "                if !vertex_programs.contains(&key.compact) {\n                    vertex_programs.push(key.compact);",
         "                let _ = key;\n                let compact = scene.packed_enabled || scene.indexed_enabled;\n                if !vertex_programs.contains(&compact) {\n                    vertex_programs.push(compact);")


def par():
    t = load(G)
    a = t.index('        let core = ribbon_pipeline(\n            device,\n            &pl,'); b = t.index("        );\n", a) + len("        );\n")
    core = t[a:b]
    text[G] = t[:a] + t[b:]
    make = lambda s: s.split(" = ", 1)[1].rstrip().rstrip(";")
    swap(G, COMPACT, "        let (core, compact_core) = std::thread::scope(|s| {\n            let compact = std::thread::Builder::new().stack_size(SHADER_WORKER_STACK).spawn_scoped(s, || " + make(COMPACT) + ").expect(\"worker\");\n            let core = " + make(core) + ";\n            (core, compact.join().expect(\"compact\"))\n        });\n")


def marks():
    def before(name, anchor, label, count=1):
        swap(name, anchor, f'crate::lab("{label}");\n        ' + anchor, count)
    old = '            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),\n        });\n'
    t = load(G); a = t.index('            label: Some("Native ribbon shader"),'); b = t.index(old, a)
    text[G] = t[:b] + '            source: wgpu::ShaderSource::Wgsl(match std::env::var("LAB_WGSL") { Ok(f) => std::fs::read_to_string(f).unwrap().into(), Err(_) => include_str!("trefoil.wgsl").into() }),\n        });\n        crate::lab("naga");\n' + t[b + len(old):]
    before(G, 'let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {\n            label: Some("Native ribbon shader"),', "buffers")
    before(G, "// A 192 KiB local index template;", "core")
    t = load(G); a = t.index("contents: bytemuck::cast_slice(&indices),"); b = t.index("        });\n", a) + len("        });\n")
    text[G] = t[:b] + '        crate::lab("indices");\n' + t[b:]
    if "let compact_core =" in t:
        c = t.index("        Self {\n", b)
        t = text[G]; c = t.index("        Self {\n", b)
        text[G] = t[:c] + '        crate::lab("compact");\n' + t[c:]
    before(M, "let mut app = App::new(options.profile.clone(), options.mode == Mode::Configure)?;", "args")
    before(M, "let mut scene = gpu::SceneGpu::new(&device, format);", "app+device")
    before(M, "let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);", "options")
    before(M, "let depth = gpu::depth_texture(&device, w, h);", "ui renderer")
    before(M, "// Give native egui Areas their initial sizing", "targets+fonts")
    before(M, "for frame_index in 0..frames {", "4 frames")
    before(M, "let mapped = buffer.slice(..).get_mapped_range();", "gpu finished")
    before(M, "let mut file = std::fs::File::create(&path)?;", "pixels")
    text[M] += '''
/// Laboratory: wall and processor time and memory of every stage of the first image.
pub fn lab(stage: &str) {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, u64)>> = std::sync::Mutex::new(None);
    let mut cpu = 0u64;
    for t in std::fs::read_dir("/proc/self/task").unwrap().flatten() {
        if let Ok(s) = std::fs::read_to_string(t.path().join("schedstat")) {
            cpu += s.split(' ').next().unwrap().parse::<u64>().unwrap_or(0);
        }
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kib = |k: &str| status.lines().find(|l| l.starts_with(k)).unwrap().split_whitespace().nth(1).unwrap().to_owned();
    let mut last = LAST.lock().unwrap();
    let (at, before) = last.unwrap_or((std::time::Instant::now(), cpu));
    eprintln!("LAB|{stage}|{:.3}|{:.3}|{}|{}", at.elapsed().as_secs_f64() * 1e3, (cpu as f64 - before as f64) / 1e6, kib("VmRSS:"), kib("VmHWM:"));
    *last = Some((std::time::Instant::now(), cpu));
}
'''


def read():
    swap(T, "    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {\n",
         "    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {\n        self.read_once(buffer);\n        self.read_once(buffer)\n    }\n    fn read_once(&self, buffer: &wgpu::Buffer) -> Vec<u8> {\n")


for name in sys.argv[2:]:
    {"min": lambda: one(False), "all": lambda: one(True), "par": par, "marks": marks, "read": read}[name]()
for name, t in text.items():
    (src / name).write_bytes(t.encode("utf-8"))
