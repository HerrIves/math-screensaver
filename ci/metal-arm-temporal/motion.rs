
#[test]
#[ignore = "one-time ARM Metal absolute-index perceptual motion qualification"]
fn metal_absolute_index_perceptual_motion() {
    let lab = Lab::new([1280, 720]).expect("ARM Metal adapter");
    let out = std::path::PathBuf::from(std::env::var_os("METAL_MOTION_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    const FRAMES: usize = 120;
    const W: usize = 1280;
    const H: usize = 720;
    let labels = [
        "direct-shared_to_natural-shared",
        "direct-specialized_to_natural-specialized",
        "natural-shared_to_natural-specialized",
        "direct-shared_to_direct-specialized-control",
    ];
    let pairs = [(0usize, 1usize), (2, 3), (1, 3), (0, 2)];
    let cases = [
        ("rose-chase64", "Rose", Follow::Chase, 64., Palette::FireMolten, PointEffect::Comet, 320., false, false),
        ("tree-center6", "Christmas tree", Follow::Center, 6., Palette::FireMolten, PointEffect::Comet, 320., false, false),
        ("tree-orbit16-clock-off", "Christmas tree", Follow::Orbit, 16., Palette::Garland, PointEffect::ChristmasStar, 20333.7, false, true),
        ("tree-orbit16-clock-on", "Christmas tree", Follow::Orbit, 16., Palette::Garland, PointEffect::ChristmasStar, 20333.7, true, true),
    ];
    let write = |path: &std::path::Path, bgra: &[u8]| {
        let mut ppm = b"P6\n1280 720\n255\n".to_vec();
        ppm.extend(bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
        std::fs::write(path, ppm).unwrap();
    };
    let mut failures = Vec::new();
    for (name, curve_name, follow, zoom, palette, effect, phase, clock, stripped) in cases {
        let dir = out.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let start = Instant::now();
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        assert!(scene.metal_absolute_indices.is_some());
        scene.set_new_year(clock, false, None);
        let curve = curve(curve_name);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        let mut films: [Film; 4] = std::array::from_fn(|_| Film::default());
        let mut static_fails = [0usize; 4];
        let mut motion_fails = [0usize; 4];
        let mut warnings = [0usize; 4];
        let mut worst: [Still; 4] = std::array::from_fn(|_| Still::default());
        let mut maximum_rgb = [0usize; 4];
        let mut max_changed_percent = [0f64; 4];
        let mut max_delta_e = [0f64; 4];
        let mut max_group = [0usize; 4];
        let mut max_chain = [0usize; 4];
        let mut max_clear = [0usize; 4];
        let mut max_tile = [0f64; 4];
        let mut max_alpha = [0usize; 4];
        let mut paths = std::collections::BTreeMap::new();
        eprintln!("MOTION_BEGIN case={name} adapter={} frames={FRAMES} hz=60 zoom={zoom} phase={phase} clock={clock} stripped={stripped}", lab.adapter);
        for frame in 0..FRAMES {
            if !stripped || frame != 0 {
                camera.advance(1. / 60., true);
            }
            let elapsed = if stripped { 12. + frame as f32 / 60. } else { (frame + 1) as f32 / 60. };
            lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, effect, elapsed);
            if stripped {
                scene.ambient_count = 0;
                scene.head_count = 0;
            }
            let path = draw_path(&scene).unwrap_or("none");
            *paths.entry(path).or_insert(0usize) += 1;
            let indexed = scene.indexed_enabled;
            let packed = scene.packed_enabled;
            scene.specialized_enabled = false;
            let natural_shared = lab.image(&scene);
            lab.specialize(&mut scene);
            let key = scene.specialized_key().expect("specialization requested");
            assert!(scene.specialized_ribbon().is_some(), "natural-path specialized program was not selected");
            if indexed {
                assert!(!key.compact, "absolute indexed must use direct-vertex specialization");
            }
            let natural_specialized = lab.image(&scene);
            // Only a laboratory reference: same CPU-culled ranges and prepared
            // data, direct path with its own eligible specialized program.
            scene.indexed_enabled = false;
            scene.packed_enabled = false;
            scene.specialized_enabled = false;
            let direct_shared = lab.image(&scene);
            lab.specialize(&mut scene);
            let direct_key = scene.specialized_key().expect("direct specialization requested");
            assert!(!direct_key.compact && scene.specialized_ribbon().is_some());
            let direct_specialized = lab.image(&scene);
            scene.indexed_enabled = indexed;
            scene.packed_enabled = packed;
            let images = [direct_shared, natural_shared, direct_specialized, natural_specialized].map(|bgra| Picture { width: W, bgra });
            if frame == 0 || frame == 59 || frame == 119 {
                for (idx, label) in ["direct-shared", "natural-shared", "direct-specialized", "natural-specialized"].into_iter().enumerate() {
                    write(&dir.join(format!("still-{frame:03}-{label}.ppm")), &images[idx].bgra);
                }
            }
            // Actual paired 1280×720 native frames, full-res each, no resizing
            // or interpolated motion. Left=direct specialized; right=natural
            // specialized. Store a lossless preview sequence.
            let mut ppm = b"P6\n2560 720\n255\n".to_vec();
            for row in 0..H {
                for idx in [2, 3] {
                    let bytes = &images[idx].bgra[row * W * 4..(row + 1) * W * 4];
                    ppm.extend(bytes.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
                }
            }
            std::fs::write(dir.join(format!("pair-{frame:03}.ppm")), ppm).unwrap();
            eprintln!("MOTION_FRAME case={name} frame={frame} phase={:.8} path={path} natural_key={key:?} direct_key={direct_key:?} ranges={} segments={}", camera.phase, scene.ranges.len(), scene.ranges.iter().map(|r| r.len()).sum::<usize>());
            for (j, (a, b)) in pairs.iter().copied().enumerate() {
                let still = films[j].add(&images[a], &images[b]);
                let static_bad = still.too_much();
                let motion_bad = films[j].too_much();
                static_fails[j] += usize::from(static_bad);
                motion_fails[j] += usize::from(motion_bad);
                warnings[j] += usize::from(still.notable());
                maximum_rgb[j] = maximum_rgb[j].max(still.rgb[2]);
                let percent = 100. * still.rgb[0] as f64 / (still.lit.max(1) * 3) as f64;
                max_changed_percent[j] = max_changed_percent[j].max(percent);
                max_delta_e[j] = max_delta_e[j].max(still.delta_e);
                max_group[j] = max_group[j].max(still.group);
                max_chain[j] = max_chain[j].max(still.chain);
                max_clear[j] = max_clear[j].max(still.clear);
                max_tile[j] = max_tile[j].max(still.tile);
                max_alpha[j] = max_alpha[j].max(still.alpha);
                if still.rank() > worst[j].rank() {
                    worst[j] = still.clone();
                }
                eprintln!("MOTION_METRIC case={name} frame={frame} pair={} static_bad={static_bad} motion_bad={motion_bad} notable={} rgb_changed_percent={percent:.8} still={still:?} motion={:?} added_jumps={:.8}", labels[j], still.notable(), films[j].motion(), films[j].added_jumps());
            }
        }
        let indexed_frames = paths.get("indexed").copied().unwrap_or(0);
        eprintln!("MOTION_PATHS case={name} paths={paths:?} indexed_frames={indexed_frames} elapsed_ms={}", start.elapsed().as_millis());
        if indexed_frames < 60 {
            failures.push(format!("{name}: only {indexed_frames} indexed frames, inadequate indexed coverage"));
        }
        for j in 0..4 {
            eprintln!("MOTION_SUMMARY case={name} pair={} frames={} static_fails={} motion_fails={} warnings={} final_motion_bad={} max_rgb={} max_changed_percent={:.8} max_delta_e={:.8} max_group={} max_chain={} max_clear={} max_tile={:.8} max_alpha={} motion={:?} added_jumps={:.8} worst={:?}",
                labels[j], films[j].frames, static_fails[j], motion_fails[j], warnings[j], films[j].too_much(), maximum_rgb[j], max_changed_percent[j], max_delta_e[j], max_group[j], max_chain[j], max_clear[j], max_tile[j], max_alpha[j], films[j].motion(), films[j].added_jumps(), worst[j]);
            if static_fails[j] != 0 || films[j].too_much() || motion_fails[j] != 0 {
                failures.push(format!("{name} {} static={} temporal={}", labels[j], static_fails[j], motion_fails[j]));
            }
        }
    }
    assert!(failures.is_empty(), "unchanged picture_check criteria: {failures:?}");
}
