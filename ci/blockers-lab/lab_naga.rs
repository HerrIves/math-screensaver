//! Laboratory: what one WGSL file costs before the driver sees it. Microseconds, median of 60.
use naga::{back::spv, front::wgsl, valid::*, ShaderStage};
fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut t: [Vec<f64>; 4] = Default::default();
        let mut words = [0usize; 2];
        for _ in 0..60 {
            let at = std::time::Instant::now();
            let module = wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{path}: {}", e.emit_to_string(&text)));
            t[0].push(at.elapsed().as_secs_f64() * 1e6);
            let at = std::time::Instant::now();
            let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
            t[1].push(at.elapsed().as_secs_f64() * 1e6);
            for (i, (stage, entry)) in [(ShaderStage::Vertex, "vs"), (ShaderStage::Fragment, "fs")].into_iter().enumerate() {
                if module.entry_points.iter().any(|e| e.name == entry) {
                    let at = std::time::Instant::now();
                    let options = spv::PipelineOptions { shader_stage: stage, entry_point: entry.into() };
                    words[i] = spv::write_vec(&module, &info, &spv::Options::default(), Some(&options)).unwrap().len();
                    t[2 + i].push(at.elapsed().as_secs_f64() * 1e6);
                }
            }
        }
        let med = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v.get(v.len() / 2).copied().unwrap_or(0.) };
        println!("NAGA {:22} bytes {:6} parse {:7.0} validate {:7.0} spirv vs {:7.0} fs {:7.0} us; words vs {} fs {}", path.rsplit('/').next().unwrap(), text.len(),
            med(&mut t[0]), med(&mut t[1]), med(&mut t[2]), med(&mut t[3]), words[0], words[1]);
    }
}
