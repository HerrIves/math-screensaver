
// ---- laboratory only: do indexed draws show the ribbon? ----
#[test]
#[ignore = "laboratory"]
fn indexed_probe() {
    let lab = Lab::new([1280, 720]).expect("a graphics adapter");
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let lit = |bgra: &[u8]| bgra.chunks(4).filter(|p| p[..3] != [0; 3]).count();
    let out = std::path::PathBuf::from(std::env::var_os("PROBE_DIR").unwrap());
    let flags = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::util::backend_bits_from_env().unwrap(),
        ..Default::default()
    })
    .enumerate_adapters(wgpu::Backends::all())
    .into_iter()
    .map(|a| {
        let flags = a.get_downlevel_capabilities().flags;
        format!("{} base vertex {} all flags {}", a.get_info().name, flags.contains(wgpu::DownlevelFlags::BASE_VERTEX), flags.is_all())
    })
    .collect::<Vec<_>>();
    let mut text = format!("\nPROBE adapter {} {flags:?}\n", lab.adapter);
    for (follow, zoom) in [(Follow::Orbit, 1.), (Follow::Center, 32.), (Follow::Chase, 64.), (Follow::Center, 6.)] {
        for (c, formula) in crate::curve::builtin_formulas().unwrap().iter().enumerate() {
            let curve = crate::curve::compile(formula).unwrap();
            let mut camera = Camera::default();
            camera.set_follow(follow);
            camera.capture_zoom(zoom);
            camera.phase = 320.;
            camera.advance(1. / 60., true);
            lab.prepare_camera(&mut scene, &curve, c as u64 + 1, &mut camera, Palette::FireMolten, PointEffect::Comet, 1. / 60.);
            if draw_path(&scene) != Some("indexed") {
                continue;
            }
            scene.specialized_enabled = false;
            let shared = lab.image(&scene);
            lab.specialize(&mut scene);
            let special = lab.image(&scene);
            scene.specialized_enabled = false;
            scene.indexed_enabled = false;
            let direct = lab.image(&scene);
            scene.indexed_enabled = true;
            let differ = shared.chunks(4).zip(direct.chunks(4)).filter(|(a, b)| a != b).count();
            text += &format!(
                "PROBE {} {follow:?} {zoom}x groups {:?} lit indexed {} specialized {} direct {} points indexed/direct differ {differ}\n",
                formula.name,
                scene.ranges.first().unwrap().start / INDEX_SEGMENTS..=scene.ranges.last().unwrap().end / INDEX_SEGMENTS,
                lit(&shared), lit(&special), lit(&direct)
            );
            for (kind, image) in [("indexed", shared), ("direct", direct)] {
                let name = format!("{}-{follow:?}-{zoom}-{kind}.ppm", formula.name.replace(' ', "_"));
                let mut ppm = b"P6 1280 720 255\n".to_vec();
                ppm.extend(image.chunks(4).flat_map(|p| [p[2], p[1], p[0]]));
                std::fs::write(out.join(name), ppm).unwrap();
            }
        }
    }
    std::io::Write::write_all(&mut std::io::stderr(), text.as_bytes()).unwrap();
}
