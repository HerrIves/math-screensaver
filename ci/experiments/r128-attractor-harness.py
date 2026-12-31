"""Install supplemental real GPU timing harness in a disposable copy ONLY.
Compare same actual map/camera and sample history with alternate pixel coverage.
Does not change or replace the mandatory resource gate.
"""
from pathlib import Path
import sys
root=Path(sys.argv[1])
v1=Path(sys.argv[2]).read_text() if len(sys.argv)>2 else (root/"ci/experiments/r128-attractor-original-single.wgsl").read_text()
src=root/"native/rust-prototype/src"
(src/"changing_attractor_v1.wgsl").write_text(v1)
(src/"changing_attractor_bilinear.wgsl").write_text((root/"ci/experiments/r128-attractor-bilinear.wgsl").read_text())
p=src/"changing_attractor_gpu.rs"
s=p.read_text()
s=s.replace("    pipeline: wgpu::RenderPipeline,", "    pipeline: wgpu::RenderPipeline,\n    samples_per_point: u32,\n    optimized_ink: bool,",1)
s=s.replace("let shader = device.create_shader_module", 'let mode=std::env::var("PERF_POINT_COVERAGE").unwrap_or_default();let v1=mode=="single";let bilinear=mode=="bilinear";\n        let shader = device.create_shader_module',1)
s=s.replace('include_str!("changing_attractor.wgsl").into()', 'if v1 {include_str!("changing_attractor_v1.wgsl").into()} else if bilinear {include_str!("changing_attractor_bilinear.wgsl").into()} else {include_str!("changing_attractor.wgsl").into()}',1)
s=s.replace("            pipeline,\n", "            pipeline,\n            samples_per_point: if bilinear {4}else{1},\n            optimized_ink: !v1 && !bilinear,\n",1)
s=s.replace("COUNT as u32 + 9","COUNT as u32 * self.samples_per_point + 9",1)
s=s.replace("tint: tint.extend(1.).to_array(),", "tint: if self.optimized_ink {tint.extend(1.).to_array()}else{palette.rgb()},",1)
p.write_text(s)
h=(root/"ci/perf_gate_harness.rs").read_text()
cases=[]
for name,follow,z,w,hg in [("orbit","Orbit",1.,1920,1080),("center","Center",1.65,1920,1080),("wide","Chase",1.65,3440,1440)]:
 cases.append(f'            "attractor-{name}" => ("Changing Attractor", Follow::{follow}, {z}, {w},{hg},Palette::StardustNebula,PointEffect::Comet,165.),')
h=h.replace("            __CHRISTMAS_CASE__","\n".join(cases))
h=h.replace("let mut scene = SceneGpu::new(&device,format);","let mut scene = SceneGpu::new(&device,format);\n        scene.prepare_context_pipeline(&device,&curve);")
h=h.replace("__GEOMETRY__",'''let x=if std::env::var("PERF_POINT_COVERAGE").as_deref()==Ok("bilinear"){4}else{1}; (48_000,48_000*x+9)''')
h=h.replace("total_segments+=u64::from(scene.cache.segments)+1;","total_segments+=48_000;")
(src/"attractor_bench.rs").write_text(h)
p=src/"gpu.rs";p.write_text(p.read_text()+'\n#[path = "attractor_bench.rs"]\nmod attractor_bench;\npub(crate) fn attractor_bench_entry() { attractor_bench::performance_gate_render(); }\n')
entry=src/"bin"/"attractor-bench.rs";entry.parent.mkdir(exist_ok=True)
entry.write_text('#![allow(dead_code)]\n#[path="../camera.rs"]mod camera;\n#[path="../curve.rs"]mod curve;\n#[path="../gpu.rs"]mod gpu;\nfn main(){gpu::attractor_bench_entry();}\n')
