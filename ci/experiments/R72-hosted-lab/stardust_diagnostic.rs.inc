
        // R72 stage7 diagnostic clone ONLY. The original exact test was
        // executed separately without this instrumentation.
        let root = std::path::PathBuf::from(std::env::var("R72_STARDUST_OUT").unwrap());
        let mut all_exact = true;
        for (camera_label, follow, zoom) in [("orbit1", Follow::Orbit, 1.), ("chase32", Follow::Chase, 32.)] {
            cam.set_follow(follow);
            cam.capture_zoom(zoom);
            cam.phase = 320.;
            for (material_label, palette) in [
                ("0-stardust-old", Palette::Stardust),
                ("1-nebula", Palette::StardustNebula),
                ("2-trail", Palette::StardustTrail),
                ("3-stardust-restored", Palette::Stardust),
                ("4-gold-control", Palette::Gold),
                ("5-garland-control", Palette::Garland),
            ] {
                fresh.prepare(
                    &queue, &curve, 1, &mut cam, palette, PointEffect::Comet, vp, 2.,
                );
                let name = format!("{}-{}", camera_label, material_label);
                let path = root.join(&name);
                std::fs::create_dir(&path).unwrap();
                let ranges = fresh.ranges.clone();
                let packed = fresh.packed_enabled;
                let indexed = fresh.indexed_enabled;
                let packed_count = fresh.packed_count;
                let segments = fresh.cache.segments;
                let minis = if packed { fresh.r72_diag_minis.clone() } else { Vec::new() };
                let meta = format!(
                    "case={} follow={} zoom={} phase={} segments={} packed={} indexed={} packed_count={} ranges={:?} minis={:?} original_head={} original_ambient={}",
                    name, camera_label, zoom, cam.phase, segments, packed, indexed, packed_count,
                    ranges, minis, fresh.head_count, fresh.ambient_count
                );
                eprintln!("R72_STARDUST_STATE {}", meta);
                std::fs::write(path.join("state.txt"), &meta).unwrap();
                fresh.head_count = 0;
                fresh.ambient_count = 0;
                let optimized = render(&fresh);
                let repeated = render(&fresh);
                std::fs::write(path.join("optimized.rgba"), &optimized).unwrap();
                std::fs::write(path.join("optimized-repeat.rgba"), &repeated).unwrap();
                fresh.packed_enabled = false;
                fresh.indexed_enabled = false;
                // Direct entry ignores p.geometry.y; retain the unmodified
                // uniforms from exactly the same prepare call.
                let direct_ranges = render(&fresh);
                std::fs::write(path.join("direct-prepared-ranges.rgba"), &direct_ranges).unwrap();
                // Isolate draw segmentation from indexed addressing.
                let mut split = Vec::new();
                for range in &ranges {
                    let mut start = range.start;
                    while start < range.end {
                        let end = range.end.min((start / INDEX_SEGMENTS + 1) * INDEX_SEGMENTS);
                        split.push(start..end);
                        start = end;
                    }
                }
                fresh.ranges = split.clone();
                let direct_split = render(&fresh);
                std::fs::write(path.join("direct-split-ranges.rgba"), &direct_split).unwrap();
                std::fs::write(path.join("split-ranges.txt"), format!("{:?}", split)).unwrap();
                if packed {
                    assert_eq!(packed_count as usize, minis.len() * MINI as usize);
                    // Exact ordered segment coverage of actual mini_blocks
                    // plus the separately drawn final segment. Invalid
                    // offsets yield offscreen vertices in compact_vs.
                    let mut mini_ranges = Vec::new();
                    for offset in &minis {
                        let start = (*offset).clamp(0, segments as i32) as u32;
                        let end = (*offset + MINI as i32).clamp(0, segments as i32) as u32;
                        if start < end { mini_ranges.push(start..end); }
                    }
                    mini_ranges.push(segments..segments + 1);
                    fresh.ranges = mini_ranges.clone();
                    let direct_mini = render(&fresh);
                    std::fs::write(path.join("direct-mini-coverage.rgba"), &direct_mini).unwrap();
                    std::fs::write(path.join("mini-ranges.txt"), format!("{:?}", mini_ranges)).unwrap();
                }
                fresh.ranges = vec![0..segments + 1];
                let full = render(&fresh);
                std::fs::write(path.join("direct-full.rgba"), &full).unwrap();
                let changed = optimized.chunks_exact(4).zip(full.chunks_exact(4)).filter(|(a,b)|a!=b).count();
                eprintln!("R72_STARDUST_DIFFERENCE {} optimized_vs_full={} repeated_exact={}", name, changed, optimized==repeated);
                all_exact &= optimized == full && optimized == repeated;
            }
        }
        // Diagnostic collects every state before failing; exact original
        // per-state assertions remain unchanged in the separate test run.
        assert!(all_exact, "R72 stage7 diagnostic found a non-exact raster; see all raw cases");
