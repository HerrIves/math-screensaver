
#[test]
#[ignore = "one-time final candidate Metal diagnostic"]
fn clock_orbit16_probe() {
    let lab = Lab::new([1280, 720]).expect("a Metal adapter is required");
    let out = std::path::PathBuf::from(std::env::var_os("CLOCK_PROBE_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Christmas tree");
    let save = |label: &str, bgra: &[u8]| {
        let nonzero = bgra.chunks_exact(4).filter(|p| p[..3] != [0; 3]).count();
        let bright = bgra.chunks_exact(4).filter(|p| p[..3].iter().any(|&v| v > 4)).count();
        let max = bgra.chunks_exact(4).flat_map(|p| p[..3].iter().copied()).max().unwrap_or(0);
        let alpha = bgra.chunks_exact(4).filter(|p| p[3] != 255).count();
        eprintln!("CLOCK_PROBE {label} nonzero={nonzero} gt4={bright} max={max} alpha_not_255={alpha} bytes={}", bgra.len());
        let mut ppm = b"P6\n1280 720\n255\n".to_vec();
        ppm.extend(bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
        std::fs::write(out.join(format!("{label}.ppm")), ppm).unwrap();
    };
    for clock in [false, true] {
        scene.set_new_year(clock, false, None);
        lab.prepare(&mut scene, &curve, 1, Follow::Orbit, 16., Palette::Garland, PointEffect::ChristmasStar);
        scene.ambient_count = 0;
        scene.head_count = 0;
        scene.specialized_enabled = false;
        eprintln!("CLOCK_PROBE clock={clock} adapter={} path={:?} mesh={} segments={} packed={} packed_count={} indexed={} ranges={} total_segments={} first={:?} last={:?}",
            lab.adapter, draw_path(&scene), scene.mesh, scene.cache.segments, scene.packed_enabled, scene.packed_count, scene.indexed_enabled,
            scene.ranges.len(), scene.ranges.iter().map(|r| r.len()).sum::<usize>(),
            scene.ranges.first(), scene.ranges.last());
        let stem = if clock { "clock-on" } else { "clock-off" };
        // The first image follows the unmodified official test verbatim.
        save(&format!("{stem}-official"), &lab.image(&scene));

        // A separate fresh buffer and copy of the exact same prepared scene;
        // record the first and second mappings of the same submitted bytes.
        let row = (lab.size[0] * 4).next_multiple_of(256);
        let buffer = lab.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clock-readback-diagnostic"),
            size: u64::from(row * lab.size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = lab.device.create_command_encoder(&Default::default());
        lab.draw(&mut enc, &scene, None);
        enc.copy_texture_to_buffer(
            lab.color.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width: lab.size[0], height: lab.size[1], depth_or_array_layers: 1 },
        );
        let submission = lab.queue.submit(Some(enc.finish()));
        lab.device.poll(wgpu::Maintain::WaitForSubmissionIndex(submission));
        let first = lab.read_once(&buffer);
        let second = lab.read_once(&buffer);
        save(&format!("{stem}-fresh-map1"), &first);
        save(&format!("{stem}-fresh-map2"), &second);
        eprintln!("CLOCK_PROBE {stem} first_map_equals_second={}", first == second);

        // Update ONLY lab state, no production change: retain the same CPU
        // culled ranges, draw direct triangles instead of packed/indexed.
        let packed = scene.packed_enabled;
        let indexed = scene.indexed_enabled;
        scene.packed_enabled = false;
        scene.indexed_enabled = false;
        save(&format!("{stem}-forced-direct-same-ranges"), &lab.image(&scene));
        // A separate unculled direct probe distinguishes CPU culling.
        let ranges = std::mem::replace(&mut scene.ranges, vec![0..scene.cache.segments + 1]);
        save(&format!("{stem}-forced-direct-all-ranges"), &lab.image(&scene));
        scene.ranges = ranges;
        scene.packed_enabled = packed;
        scene.indexed_enabled = indexed;
        lab.specialize(&mut scene);
        save(&format!("{stem}-specialized"), &lab.image(&scene));
    }
}
