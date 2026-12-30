
#[test]
#[ignore = "one-time Metal absolute index laboratory"]
fn metal_absolute_index_parity_and_cost() {
    let lab = Lab::new([1280, 720]).expect("Metal adapter");
    let out = std::path::PathBuf::from(std::env::var_os("METAL_FIX_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let bytes = scene.metal_absolute_indices.as_ref().expect("Metal absolute indices").size();
    eprintln!("METAL_FIX adapter={} absolute_index_buffer_bytes={bytes}", lab.adapter);
    let save = |label: &str, bgra: &[u8]| {
        let nonzero = bgra.chunks_exact(4).filter(|p| p[..3] != [0; 3]).count();
        let bright = bgra.chunks_exact(4).filter(|p| p[..3].iter().any(|&v| v > 4)).count();
        eprintln!("METAL_FIX {label} nonzero={nonzero} gt4={bright}");
        let mut ppm = b"P6\n1280 720\n255\n".to_vec();
        ppm.extend(bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
        std::fs::write(out.join(format!("{label}.ppm")), ppm).unwrap();
    };
    const PASSES: u32 = 6;
    let queries = lab.timed.then(|| lab.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None, ty: wgpu::QueryType::Timestamp, count: PASSES * 2,
    }));
    let bytes = u64::from(PASSES) * 16;
    let buffer = |usage| lab.device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: bytes, usage, mapped_at_creation: false,
    });
    let resolve = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let readback = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let median = |v: &[f64]| { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); v[v.len()/2] };
    let mut failures = Vec::new();
    let cases = [
        ("Christmas tree", Follow::Orbit, 16., Palette::Garland, PointEffect::ChristmasStar, 20333.7, false),
        ("Christmas tree", Follow::Orbit, 16., Palette::Garland, PointEffect::ChristmasStar, 20333.7, true),
        ("Rose", Follow::Center, 32., Palette::FireMolten, PointEffect::Comet, 320., false),
        ("Rose", Follow::Chase, 64., Palette::FireMolten, PointEffect::Comet, 320., false),
        ("Christmas tree", Follow::Center, 6., Palette::FireMolten, PointEffect::Comet, 320., false),
        ("Lissajous", Follow::Center, 6., Palette::FireMolten, PointEffect::Comet, 320., false),
        ("Rose", Follow::Center, 6., Palette::FireMolten, PointEffect::Comet, 320., false),
        ("Star knot", Follow::Center, 6., Palette::FireMolten, PointEffect::Comet, 320., false),
    ];
    for (i,(name,follow,zoom,palette,effect,phase,clock)) in cases.into_iter().enumerate() {
        let curve = curve(name);
        scene.set_new_year(clock, false, None);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        let elapsed = if phase == 320. { camera.advance(1./60.,true); 1./60. } else { 12. };
        lab.prepare_camera(&mut scene, &curve, i as u64 + 1, &mut camera, palette, effect, elapsed);
        if phase != 320. {
            scene.head_count = 0;
            scene.ambient_count = 0;
        }
        let label = format!("{i}-{}-{follow:?}-{zoom}", name.replace(' ', "_"));
        let path = draw_path(&scene);
        let n = scene.ranges.iter().map(|r| r.len()).sum::<usize>();
        let old_draws = scene.ranges.iter().map(|r| (r.end - 1) / INDEX_SEGMENTS - r.start / INDEX_SEGMENTS + 1).sum::<u32>();
        eprintln!("METAL_FIX {label} clock={clock} path={path:?} ranges={} old_index_draws={old_draws} absolute_draws={} submitted_indices={} unique_corner_ids={}", scene.ranges.len(), scene.ranges.len(), n*6, n*4);
        if path != Some("indexed") { failures.push(format!("{label}: expected indexed old case, got {path:?}")); continue; }
        scene.specialized_enabled = false;
        let indexed = lab.image(&scene);
        lab.specialize(&mut scene);
        let key = scene.specialized_key().expect("material specialization");
        assert!(!key.compact && scene.specialized_ribbon().is_some(), "absolute indexed must keep direct-vertex specialized fragment");
        let specialized = lab.image(&scene);
        scene.specialized_enabled = false;
        scene.indexed_enabled = false;
        let direct = lab.image(&scene);
        scene.specialized_enabled = true;
        let direct_special = lab.image(&scene);
        scene.indexed_enabled = true;
        for (k,image) in [("indexed",&indexed),("specialized",&specialized),("direct",&direct),("direct-special",&direct_special)] { save(&format!("{label}-{k}"),image); }
        let changed = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x,y)| x != y).count();
        eprintln!("METAL_FIX {label} absolute-vs-direct={} abs-special-vs-direct-special={} shared-vs-specialized={}", changed(&indexed,&direct), changed(&specialized,&direct_special), changed(&indexed,&specialized));
        if indexed != direct || specialized != direct_special || !indexed.chunks_exact(4).any(|p| p[..3].iter().any(|&v| v > 4)) {
            failures.push(format!("{label}: not exact to direct or empty"));
        }
        // Diagnostic alternating paired timings against the correct culled
        // direct renderer, not against the known broken empty image.
        let mut stat: [[Vec<f64>;3];2] = Default::default();
        for round in 0..10 {
            for step in 0..2 {
                let mode = (round + step)%2;
                scene.indexed_enabled = mode == 1;
                let start=Instant::now();
                let mut enc=lab.device.create_command_encoder(&Default::default());
                for pass in 0..PASSES {
                    lab.draw(&mut enc,&scene,queries.as_ref().map(|q|(q,pass*2)));
                }
                if let Some(q)=&queries {
                    enc.resolve_query_set(q,0..PASSES*2,&resolve,0);
                    enc.copy_buffer_to_buffer(&resolve,0,&readback,0,bytes);
                }
                let cmd=enc.finish();
                let encode=start.elapsed().as_secs_f64()*1000./f64::from(PASSES);
                let begin=Instant::now();
                let submission=lab.queue.submit(Some(cmd));
                lab.device.poll(wgpu::Maintain::WaitForSubmissionIndex(submission));
                let wall=begin.elapsed().as_secs_f64()*1000./f64::from(PASSES);
                let gpu=if lab.timed {
                    let raw=lab.read(&readback);
                    let stamps: Vec<u64>=raw.chunks_exact(8).map(|b|u64::from_ne_bytes(b.try_into().unwrap())).collect();
                    let period=f64::from(lab.queue.get_timestamp_period())/1e6;
                    let each:Vec<f64>=stamps.chunks_exact(2).map(|p|p[1].saturating_sub(p[0]) as f64*period).collect();
                    median(&each)
                } else { f64::NAN };
                if round>=2 {stat[mode][0].push(encode); stat[mode][1].push(wall); stat[mode][2].push(gpu);}
            }
        }
        scene.indexed_enabled=true;
        eprintln!("METAL_FIX {label} encode_ms direct={:.4} absolute={:.4} waited_wall_ms direct={:.4} absolute={:.4} gpu_ms direct={:.4} absolute={:.4}",median(&stat[0][0]),median(&stat[1][0]),median(&stat[0][1]),median(&stat[1][1]),median(&stat[0][2]),median(&stat[1][2]));
    }
    assert!(failures.is_empty(), "Metal absolute index parity: {failures:?}");
}
