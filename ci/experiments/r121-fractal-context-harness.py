from pathlib import Path
import sys
root=Path(sys.argv[1])
candidate=sys.argv[2]=="candidate"
src=root/"native/rust-prototype/src"
h=(root/"ci/perf_gate_harness.rs").read_text()
cases=[]
for curve,name in [("Koch snowflake","koch"),("Heighway dragon","dragon"),("Recursive Nebula","nebula")]:
 for label,follow,z in [("orbit","Orbit",1.),("track","Center",1. if name=="koch" else 3.7 if name=="dragon" else 2.2),("chase","Chase",3.),("track16","Center",16.),("chase8","Chase",8.)]:
  cases.append(f'            "{name}-{label}" => ("{curve}", Follow::{follow}, {z:.1f}, 1280,720,Palette::StardustNebula,PointEffect::Comet,1370.),')
h=h.replace("            __CHRISTMAS_CASE__","\n".join(cases))
# Same fixed GPU pass counter and frame data, count full added context.
geometry='''let n=if scene.packed_enabled {u64::from(scene.packed_count)+1}else{scene.ranges.iter().map(|r|u64::from(r.end-r.start)).sum()};
let v=n*if scene.indexed_enabled {4}else{6};'''
if candidate:
 h=h.replace("let mut scene = SceneGpu::new(&device,format);","let mut scene = SceneGpu::new(&device,format);\n        scene.prepare_context_pipeline(&device,&curve);")
 geometry+='\nlet c=scene.context_ranges.iter().map(|r|u64::from(r.end-r.start)).sum::<u64>();\n(n+c,v+c*6)'
else: geometry+='\n(n,v)'
h=h.replace("__GEOMETRY__",geometry)
(src/"fractal_bench.rs").write_text(h)
p=src/"gpu.rs";p.write_text(p.read_text()+'\n#[path = "fractal_bench.rs"]\nmod fractal_bench;\npub(crate) fn fractal_bench_entry() { fractal_bench::performance_gate_render(); }\n')
entry=src/"bin"/"fractal-bench.rs";entry.parent.mkdir(exist_ok=True)
entry.write_text('#![allow(dead_code)]\n#[path="../camera.rs"]mod camera;\n#[path="../curve.rs"]mod curve;\n#[path="../gpu.rs"]mod gpu;\nfn main(){gpu::fractal_bench_entry();}\n')
