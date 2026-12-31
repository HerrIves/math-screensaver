//! Fixed paired CI workload. Copied into each temporary source tree by perf_gate.py.
//! Do not make this benchmark conditional on the implementation being measured.
use super::*;

pub(super) fn performance_gate_render() {
    // The isolated executable cannot link all unrelated product libtests.
    // Exercise its pure helper checks in the actual measured binary instead.
    if std::env::var("PERF_GATE_SELFTEST").as_deref() == Ok("1") {
        verify_helpers();
        eprintln!("GATE_SELFTEST 3/3");
        return;
    }
    let ids = std::env::var("PERF_GATE_CASES").expect("fixed cases");
    let warm_cpu = match std::env::var("PERF_GATE_WARM_CPU").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(std::env::VarError::NotPresent) => false,
        _ => panic!("invalid PERF_GATE_WARM_CPU"),
    };
    let transition = match std::env::var("PERF_GATE_TRANSITION").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(std::env::VarError::NotPresent) => false,
        _ => panic!("invalid PERF_GATE_TRANSITION"),
    };
    let leak = match std::env::var("PERF_GATE_LEAK").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(std::env::VarError::NotPresent) => false,
        _ => panic!("invalid PERF_GATE_LEAK"),
    };
    let auto = match std::env::var("PERF_GATE_AUTO").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(std::env::VarError::NotPresent) => false,
        _ => panic!("invalid PERF_GATE_AUTO"),
    };
    assert!(!auto || (warm_cpu && !transition && !leak && ids == "auto-trefoil-fhd"),
            "Auto GPU control requires warm mode, one fixed case, no other mode");
    assert!(!leak || (warm_cpu && !transition), "leak mode requires warm mode only");
    let inject_hitch = std::env::var("PERF_GATE_FAULT_HITCH").as_deref() == Ok("1");
    let inject_leak = std::env::var("PERF_GATE_FAULT_LEAK").as_deref() == Ok("1");
    assert!(!inject_hitch || transition || auto, "hitch control requires flight or material transition mode");
    assert!(!inject_leak || leak, "leak control requires leak mode");
    if inject_hitch { eprintln!("GATE_FAULT {}", if auto { "auto-500ms" } else { "transition-500ms" }); }
    if inject_leak { eprintln!("GATE_FAULT retained-1MiB-per-cycle"); }

    if warm_cpu {
        let mut supported: Vec<_> = Palette::ALL.into_iter().map(palette_slug).collect();
        supported.sort_unstable();
        assert!(supported.windows(2).all(|pair| pair[0] != pair[1]), "duplicate material");
        eprintln!("GATE_INVENTORY {}", supported.join(","));
    }
    assert!(!transition || (warm_cpu && ids.split(',').count() == 1),
            "transition mode requires warm mode and an isolated case");
    let frames: u32 = std::env::var("PERF_GATE_FRAMES").unwrap().parse().unwrap();
    assert!(frames >= 30 && frames <= 120);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: None,
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: false,
    })).expect("required software Vulkan adapter");
    let info = adapter.get_info();
    assert_eq!(info.backend, wgpu::Backend::Vulkan);
    assert_eq!(info.device_type, wgpu::DeviceType::Cpu);
    assert!(info.name.to_lowercase().contains("llvmpipe"), "{info:?}");
    assert!(adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY),
            "GPU timing unavailable; cannot pass the resource gate");
    eprintln!("GATE_ADAPTER {:?} {:?}", info.backend, info.name);
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("fixed paired resource gate"),
            required_features: wgpu::Features::TIMESTAMP_QUERY,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        }, None,
    )).unwrap();
    // The renderer hands its device to the background shader compilation.
    let device = std::sync::Arc::new(device);
    if leak {
        leak_cycles(&instance, &device, &queue, &ids, inject_leak);
        return;
    }
    if auto { auto_cycle(&device, &queue, inject_hitch); return; }
    let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None, ty: wgpu::QueryType::Timestamp, count: 2,
    });
    let resolved = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: 16,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    for id in ids.split(',') {
        // Input is fixed by the gate; never infer or lower resolution/frames from capacity.
        let (curve_name, follow, zoom, w, h, palette, effect, phase) = match id {
            "trefoil-orbit-fhd" => ("Trefoil", Follow::Orbit, 1., 1920,1080, Palette::Gold, PointEffect::Comet, 165.),
            "tree-orbit-wide" => ("Christmas tree", Follow::Orbit, 1., 3440,1440, Palette::Garland, PointEffect::Star, 320.),
            "tree-center16" => ("Christmas tree", Follow::Center, 16., 1920,1080, Palette::Garland, PointEffect::Comet, 348.),
            "tree-chase3-wide" => ("Christmas tree", Follow::Chase, 3., 3440,1440, Palette::Garland, PointEffect::Star, 320.),
            "tree-chase16" => ("Christmas tree", Follow::Chase, 16., 1920,1080, Palette::Garland, PointEffect::Comet, 320.),
            "map-chase16" => ("Sin-Cos Map", Follow::Chase, 16., 1920,1080, Palette::Gold, PointEffect::Star, 719.),
            "tree-center32-wide" => ("Christmas tree", Follow::Center, 32., 3440,1440, Palette::Garland, PointEffect::Comet, 348.),
            "tree-chase64" => ("Christmas tree", Follow::Chase, 64., 1920,1080, Palette::Garland, PointEffect::Star, 320.),
            "tree-chase64-wide" => ("Christmas tree", Follow::Chase, 64., 3440,1440, Palette::Garland, PointEffect::Star, 320.),
            __CHRISTMAS_CASE__
            _ if transition => (
                "Trefoil", Follow::Orbit, 1., 1920, 1080,
                material_palette(id.strip_prefix("transition-").expect("transition case ID")),
                PointEffect::Comet, 165.,
            ),
            _ if warm_cpu && id.starts_with("material-") => (
                "Trefoil", Follow::Orbit, 1., 1920, 1080,
                material_palette(id), PointEffect::Comet, 165.,
            ),
            _ => panic!("unknown fixed workload: {id}"),
        };
        assert!(zoom <= crate::camera::MAX_ZOOM);
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()
            .into_iter().find(|f| f.name == curve_name).unwrap()).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let vp = Viewport::for_scene(w,h,false,true,1.);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gate color"),
            size: wgpu::Extent3d { width:w,height:h,depth_or_array_layers:1 },
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
            format,usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[],
        });
        let view = texture.create_view(&Default::default());
        let depth = depth_texture(&device,w,h);
        let mut scene = SceneGpu::new(&device,format);
        let mut cam = Camera::default();
        cam.set_follow(follow);
        cam.zoom = zoom;
        let mut submitted = 0u64;
        let mut vertices = 0u64;
        let mut total_segments = 0u64;
        let mut cold_ms = 0.;
        let mut wall = Vec::new();
        let mut gpu = Vec::new();
        let mut prep = Vec::new();
        let mut specialized_frames = 0u32;
        let mut waits = Vec::new();
        let mut warm_cpu_start = None;
        let mut programs = Vec::new();
        if transition {
            assert_ne!(palette, Palette::Gold, "transition must change a material");
        }
        if warm_cpu && !transition {
            // Rehearse the fixed trajectory before the measured interval. The
            // geometry can cross direct/indexed/packed thresholds at frame 9
            // or later; the original eight warm frames do not guarantee that
            // every needed program has been compiled or first drawn.
            // Only exercise each actual path once; flush all buffer writes.
            let warm_begin=std::time::Instant::now();
            let warm_cpu=process_cpu_ns();
            let mut paths=std::collections::BTreeSet::new();
            for i in 0..frames+8 {
                let elapsed=f64::from(i)/60.;
                cam.phase=phase+elapsed*21.6/f64::from(zoom).sqrt();
                cam.yaw=if follow==Follow::Orbit {(elapsed*0.12) as f32} else {0.};
                let prepare_begin=std::time::Instant::now();
                scene.prepare(&queue,&curve,1,&mut cam,palette,effect,vp,elapsed as f32);
                if i==0 { cold_ms=prepare_begin.elapsed().as_secs_f64()*1000.; }
                let path=warm_geometry_path(&scene);
                if paths.insert(path) {
                    let waited=specialized_ribbon_wait(&mut scene,&device,false);
                    if waited>0. { waits.push(waited); }
                    let mut enc=device.create_command_encoder(&Default::default());
                    {
                        let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label:Some("gate first-use rehearsal"),
                            color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                                view:&view,resolve_target:None,
                                ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store},
                            })],
                            depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {
                                view:&depth,depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Discard}),
                                stencil_ops:None,
                            }),timestamp_writes:None,occlusion_query_set:None,
                        });
                        take_draws();scene.paint(&mut pass,vp);
                    }
                    let _=take_draws();
                    queue.submit(Some(enc.finish()));
                } else {
                    // Queue writes are still real work. Complete them now
                    // rather than retaining a whole trajectory of staging.
                    queue.submit(std::iter::empty::<wgpu::CommandBuffer>());
                }
                device.poll(wgpu::Maintain::Wait);
            }
            let total_ms=warm_begin.elapsed().as_secs_f64()*1000.;
            let total_cpu=process_cpu_ns().checked_sub(warm_cpu).unwrap();
            eprintln!("GATE_PREWARM {id} frames={} paths={} wall_ms={total_ms} cpu_ns={total_cpu}",frames+8,paths.len());
            // Reset the camera to the exact original fixed frame sequence.
            // The shader and driver caches intentionally remain warm.
            cam=Camera::default();cam.set_follow(follow);cam.zoom=zoom;
        }
        for i in 0..frames+8 {
            if warm_cpu && !transition && i == 8 {
                // Warm-up includes initialization and any required background
                // program creation. Count the whole process, including driver
                // worker threads, only after the warm-up queue is idle.
                device.poll(wgpu::Maintain::Wait);
                warm_cpu_start = Some(process_cpu_ns());
            }
            // Fixed movement/phase, not the candidate's frame pacing or zoom-dependent initial rate.
            let elapsed = f64::from(i)/60.;
            cam.phase = phase + elapsed * 21.6 / f64::from(zoom).sqrt();
            cam.yaw = if follow == Follow::Orbit { (elapsed * 0.12) as f32 } else { 0. };
            let begin = std::time::Instant::now();
            if inject_hitch && i == 8 {
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            let frame_palette = if transition && i < 8 { Palette::Gold } else { palette };
            scene.prepare(&queue,&curve,1,&mut cam,frame_palette,effect,vp,elapsed as f32);
            let prepare = begin.elapsed().as_secs_f64()*1000.;
            if i==0 && (!warm_cpu || transition) { cold_ms=prepare; }
            // Draw as the running application does once its background compilation
            // has finished. Only the wait for it is left out of the frame time; its
            // CPU work stays in the process metrics.
            let waited = specialized_ribbon_wait(&mut scene,&device,transition && i >= 8);
            if waited > 0. {
                assert!(!warm_cpu || i < 8,
                        "{id}: program compilation waited inside warm CPU interval");
                waits.push(waited);
            }
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gate scene"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view:&view, resolve_target:None,
                        ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store},
                    })],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {
                        view:&depth,
                        depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Discard}),
                        stencil_ops:None,
                    }),
                    timestamp_writes:Some(wgpu::RenderPassTimestampWrites {
                        query_set:&queries,beginning_of_pass_write_index:Some(0),end_of_pass_write_index:Some(1),
                    }), occlusion_query_set:None,
                });
                take_draws();
                scene.paint(&mut pass,vp);
            }
            let (with_specialized,with_shared) = take_draws();
            if with_specialized>0 && with_shared==0 { specialized_frames+=1; }
            enc.resolve_query_set(&queries,0..2,&resolved,0);
            enc.copy_buffer_to_buffer(&resolved,0,&read,0,16);
            queue.submit(Some(enc.finish()));
            device.poll(wgpu::Maintain::Wait);
            let wall_ms=begin.elapsed().as_secs_f64()*1000.-waited;
            let (tx,rx)=std::sync::mpsc::channel();
            read.slice(..).map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
            device.poll(wgpu::Maintain::Wait);
            rx.recv().unwrap().unwrap();
            let mapped=read.slice(..).get_mapped_range();
            let a=u64::from_ne_bytes(mapped[0..8].try_into().unwrap());
            let b=u64::from_ne_bytes(mapped[8..16].try_into().unwrap());
            drop(mapped);read.unmap();
            let gpu_ms=b.checked_sub(a).expect("invalid GPU timestamp") as f64*f64::from(queue.get_timestamp_period())/1e6;
            assert!(gpu_ms.is_finite() && gpu_ms>0.);
            if i>=8 {
                if transition {
                    let program = match (with_specialized > 0, with_shared > 0) {
                        (true, false) => "specialized",
                        (false, true) => "shared",
                        (false, false) => "general",
                        // A mixed frame is not a valid single-key result.
                        (true, true) => "mixed",
                    };
                    programs.push(program);
                }
                prep.push(prepare);wall.push(wall_ms);gpu.push(gpu_ms);
                let (s,v)=submitted_geometry(&scene);
                submitted+=s;vertices+=v;
                total_segments+=u64::from(scene.cache.segments)+1;
            }
        }
        if transition {
            eprintln!("GATE_TRANSITION {id} wall={wall:?} programs={programs:?}");
            eprintln!("GATE_MATERIAL {id} palette={}", palette_slug(palette));
        }
        if let Some(start) = warm_cpu_start {
            let duration = process_cpu_ns().checked_sub(start).expect("CPU clock reversed");
            assert!(duration > 0, "{id}: invalid warm process CPU");
            eprintln!("GATE_CPU {id} warm_cpu_ns={duration}");
            eprintln!("GATE_MATERIAL {id} palette={}", palette_slug(palette));
        }
        eprintln!("GATE_PROGRAM {id} specialized={specialized_frames}/{} waits={waits:?}",frames+8);
        // Raw timings, absolute geometry (never percentages alone), and first prepare.
        eprintln!("GATE_RAW {id} cold={cold_ms} prepare={prep:?} wall={wall:?} gpu={gpu:?} submitted={submitted} vertices={vertices} total={total_segments}");
    }
}
#[allow(unused_variables)]
fn auto_cycle(device: &std::sync::Arc<wgpu::Device>, queue: &wgpu::Queue, inject_hitch: bool) {
    // __AUTO_BODY_BEGIN__
    const DT: f32 = 1. / 30.;
    const WARM: usize = 8;
    const INTERVAL: u32 = 5;
    const MAX_FRAMES: usize = 1800; // incomplete-work guard, not a latency budget
    let (w, h) = (1920, 1080);
    let vp = Viewport::for_scene(w, h, false, true, 1.);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("gate Auto flight color"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let depth = depth_texture(device, w, h);
    let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()
        .into_iter().find(|f| f.name == "Trefoil").unwrap()).unwrap();
    let mut scene = SceneGpu::new(device, format);
    let mut cam = Camera::default();
    cam.set_follow(Follow::Orbit);
    cam.zoom = 1.;
    cam.phase = 165.;
    cam.set_auto_interval(INTERVAL);
    assert_eq!(cam.auto_interval(), INTERVAL);
    let render = |scene: &SceneGpu| {
        let mut enc = device.create_command_encoder(&Default::default());
        take_auto_draws();
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gate Auto flight"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None, occlusion_query_set: None,
            });
            scene.paint(&mut pass, vp);
        }
        let counts = take_auto_draws();
        queue.submit(Some(enc.finish()));
        device.poll(wgpu::Maintain::Wait);
        counts
    };
    let warm_start = std::time::Instant::now();
    let warm_cpu = process_cpu_ns();
    let mut warm_wait_ms = 0.;
    for i in 0..WARM {
        cam.advance(DT, true);
        assert!(scene.poll_auto_pipeline(device, false).expect("ordinary camera pipeline"));
        cam.set_auto_pipeline_ready(true);
        scene.prepare(queue, &curve, 1, &mut cam, Palette::Gold, PointEffect::Comet, vp, (i+1) as f32 * DT);
        warm_wait_ms += specialized_ribbon_wait(&mut scene, device, false);
        let (specialized, shared, transition) = render(&scene);
        assert!(specialized > 0 && shared == 0 && transition == 0, "warm Orbit did not use specialized ribbon");
    }
    let warm_ms = warm_start.elapsed().as_secs_f64()*1000.;
    let warm_cpu_ns = process_cpu_ns().checked_sub(warm_cpu).unwrap();
    eprintln!("GATE_AUTO_BEGIN rate=30 interval=5 warm_frames=8 width=1920 height=1080 palette=gold warm_ms={warm_ms} warm_cpu_ns={warm_cpu_ns} warm_wait_ms={warm_wait_ms}");
    let activation = std::time::Instant::now();
    cam.enable_auto_tracking_from_current();
    let expected = [Follow::Center, Follow::Chase, Follow::Orbit];
    let mut previous = Follow::Orbit;
    let mut flights = 0usize;
    let mut final_steady = 0usize;
    let mut first_ready_ms = None;
    let mut faulted = false;
    for i in 0..MAX_FRAMES {
        let begin = std::time::Instant::now();
        let before_cpu = process_cpu_ns();
        cam.advance(DT, true);
        let poll_begin = std::time::Instant::now();
        let ready = scene.poll_auto_pipeline(device, cam.auto_tracking()).expect("Auto pipeline worker failed");
        let poll_ms = poll_begin.elapsed().as_secs_f64()*1000.;
        cam.set_auto_pipeline_ready(ready);
        if ready && first_ready_ms.is_none() {
            first_ready_ms = Some(activation.elapsed().as_secs_f64()*1000.);
        }
        scene.prepare(queue, &curve, 1, &mut cam, Palette::Gold, PointEffect::Comet, vp, (WARM+i+1) as f32 * DT);
        let active = scene.transition_active;
        let ribbon_begin = std::time::Instant::now();
        assert_eq!(specialized_ribbon_wait(&mut scene, device, true), 0., "Auto measured frame waited for ribbon compilation");
        let ribbon_poll_ms = ribbon_begin.elapsed().as_secs_f64()*1000.;
        let inject_this_frame = inject_hitch && active && !faulted;
        if inject_this_frame {
            std::thread::sleep(std::time::Duration::from_millis(500));
            faulted = true;
        }
        let (specialized, shared, transition) = render(&scene);
        let wall_ms = begin.elapsed().as_secs_f64()*1000.;
        let cpu_ns = process_cpu_ns().checked_sub(before_cpu).unwrap();
        let program = match (specialized > 0, shared > 0, transition > 0) {
            (true, false, false) => "specialized",
            (false, true, false) => "shared",
            (false, false, true) => "transition",
            (false, false, false) => "none",
            _ => "mixed",
        };
        let follow = match cam.follow { Follow::Orbit => "orbit", Follow::Center => "center", Follow::Chase => "chase" };
        let (segments, vertices) = submitted_geometry(&scene);
        let key = scene.specialized_key().expect("missing effective Gold ribbon key in Auto");
        assert_eq!((key.material, key.garland, key.follow), (0, false, cam.follow as u8));
        let path = if scene.packed_enabled { "packed" } else if scene.indexed_enabled { "indexed" } else { "direct" };
        assert_eq!(key.compact, path != "direct", "effective software Vulkan key disagrees with geometry path");
        eprintln!("GATE_AUTO_FRAME {i} follow={follow} transition={} ready={} program={program} wall_ms={wall_ms} poll_ms={poll_ms} ribbon_poll_ms={ribbon_poll_ms} cpu_ns={cpu_ns} segments={segments} vertices={vertices} fault={} key={}/{}/{}/{} path={path}", u8::from(active), u8::from(ready), u8::from(inject_this_frame), key.material, u8::from(key.garland), key.follow, u8::from(key.compact));
        assert!(wall_ms.is_finite() && wall_ms > 0. && cpu_ns > 0);
        assert!(if active { program == "transition" && ready } else { program == "specialized" || program == "shared" }, "wrong Auto rendering pipeline path");
        if cam.follow != previous {
            assert!(flights < expected.len() && cam.follow == expected[flights] && active, "missing or unexpected Auto flight");
            flights += 1;
            previous = cam.follow;
        }
        if flights == expected.len() && !active && program == "specialized" {
            final_steady += 1;
            if final_steady == WARM {
                assert_eq!(faulted, inject_hitch, "hitch fixture was not exercised");
                eprintln!("GATE_AUTO_END frames={} flights={flights} ready_elapsed_ms={} elapsed_ms={} fault_injected={}", i+1, first_ready_ms.expect("Auto never ready"), activation.elapsed().as_secs_f64()*1000., u8::from(faulted));
                return;
            }
        } else {
            final_steady = 0;
        }
    }
    panic!("incomplete Auto GPU full cycle");
    // __AUTO_BODY_END__
}

// Fixed small-image eviction workload. It is not a timing or RSS-cap scene:
// only repeated cycle boundaries of the same long-lived renderer are compared.
fn leak_cycles(
    instance: &wgpu::Instance, device: &std::sync::Arc<wgpu::Device>,
    queue: &wgpu::Queue, ids: &str, inject_leak: bool,
) {
    let ids: Vec<_> = ids.split(',').collect();
    let palettes: Vec<_> = ids.iter().map(|id| material_palette(id)).collect();
    assert_eq!(palettes.len(), Palette::ALL.len(), "incomplete leak material cycle");
    assert!(Palette::ALL.into_iter().all(|p| palettes.iter().filter(|q| **q == p).count() == 1),
            "missing or duplicated leak material");
    let (w, h) = (320, 180);
    let vp = Viewport::for_scene(w, h, false, true, 1.);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("gate eviction color"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let depth = depth_texture(device, w, h);
    let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()
        .into_iter().find(|f| f.name == "Trefoil").unwrap()).unwrap();
    let mut scene = SceneGpu::new(device, format);
    let mut cam = Camera::default();
    cam.set_follow(Follow::Orbit);
    cam.zoom = 1.;
    cam.phase = 165.;
    let mut baseline_objects = None;
    let mut retained = Vec::new();
    for cycle in 1..=12 {
        let mut specialized = 0u32;
        for &palette in &palettes {
            scene.prepare(queue, &curve, 1, &mut cam, palette, PointEffect::Comet, vp, 0.);
            specialized_ribbon_wait(&mut scene, device, false);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gate eviction scene"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view, resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None, occlusion_query_set: None,
                });
                take_draws();
                scene.paint(&mut pass, vp);
            }
            let (with_specialized, with_shared) = take_draws();
            assert_eq!(with_shared, 0, "leak workload unexpectedly used shared ribbon");
            if with_specialized > 0 { specialized += 1; }
            queue.submit(Some(enc.finish()));
            device.poll(wgpu::Maintain::Wait);
        }
        device.poll(wgpu::Maintain::Wait);
        if inject_leak {
            // Touch physical pages and retain them through all samples.
            let mut slab = vec![0u8; 1024*1024];
            for index in (0..slab.len()).step_by(4096) {
                slab[index] = cycle as u8;
            }
            retained.push(std::hint::black_box(slab));
            std::hint::black_box(&retained);
        }
        let entries = ready_cache_count(&scene);
        assert!(entries <= 8, "specialized cache exceeds reviewed capacity");
        // wgpu-core public registry report, not a physical driver/VRAM count.
        // Occupied/allocated per-kind registry counts expose unreleased handles
        // and identities; vacant slot counts are historical capacity, not live.
        let report = instance.generate_report().expect("required wgpu live registry report");
        let hub = report.hub_report(wgpu::Backend::Vulkan);
        let objects = [
            ("adapters",hub.adapters), ("devices",hub.devices), ("queues",hub.queues),
            ("pipeline_layouts",hub.pipeline_layouts), ("shader_modules",hub.shader_modules),
            ("bind_group_layouts",hub.bind_group_layouts), ("bind_groups",hub.bind_groups),
            ("command_buffers",hub.command_buffers), ("render_bundles",hub.render_bundles),
            ("render_pipelines",hub.render_pipelines), ("compute_pipelines",hub.compute_pipelines),
            ("query_sets",hub.query_sets), ("buffers",hub.buffers), ("textures",hub.textures),
            ("texture_views",hub.texture_views), ("samplers",hub.samplers),
        ].map(|(name,r)| {
            // wgpu-core 0.19.4 device/queue.rs:1144 replaces each submitted
            // command buffer with an error-slot sentinel. It is not a GPU
            // validation error. Exactly one command buffer may be consumed
            // in this serial workload; any other error slot is unexpected.
            assert!(r.num_error == 0 || (name == "command_buffers" && r.num_error == 1),
                    "unexpected GPU registry error slots: {name} {r:?}");
            [r.num_kept_from_user, r.num_allocated, r.num_error]
        });
        if cycle == 5 {
            baseline_objects = Some((entries, objects));
        } else if cycle > 5 {
            assert_eq!(baseline_objects.as_ref(), Some(&(entries, objects)),
                       "cache or live GPU registry grew/changed after cycle five");
        }
        eprintln!("GATE_LEAK {cycle} rss_kib={} cache_entries={entries} specialized={specialized}/{} objects={objects:?}",
                  rss_kib(), palettes.len());
    }
}

fn rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("process RSS unavailable");
    let row = status.lines().find(|line| line.starts_with("VmRSS:")).expect("missing VmRSS");
    let fields = row.split_whitespace().collect::<Vec<_>>();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[2], "kB"); // Linux /proc uses KiB under the name kB.
    let rss = fields[1].parse().expect("invalid VmRSS");
    assert!(rss > 0, "invalid VmRSS");
    rss
}

#[allow(unused_variables)]
fn ready_cache_count(scene: &SceneGpu) -> usize {
    __CACHE_COUNT__
}

// Palette::ALL comes from the source under test, but the externally selected
// IDs come from the trusted driver/manifest. No silent fallback for a missing
// or retired material; the label is printed from the selected enum value.
fn palette_slug(palette: Palette) -> String {
    palette.label().to_ascii_lowercase().replace(' ', "-")
}

fn find_material(id: &str) -> Option<Palette> {
    let name = id.strip_prefix("material-")?;
    let mut found=Palette::ALL.into_iter().filter(|p| palette_slug(*p) == name);
    let palette=found.next()?;
    assert!(found.next().is_none(), "ambiguous material: {id}");
    Some(palette)
}

fn material_palette(id: &str) -> Palette {
    find_material(id).unwrap_or_else(|| panic!("unknown material: {id}"))
}

// The timed scene runner is Linux software Vulkan. Use the process CPU clock
// (all threads), rather than wall time or the CPU time of the harness thread.
// Avoid a new crate dependency in historic temporary worktrees.
fn process_cpu_ns() -> u64 {
    #[repr(C)]
    struct Timespec {
        tv_sec: std::ffi::c_long,
        tv_nsec: std::ffi::c_long,
    }
    unsafe extern "C" {
        fn clock_gettime(clock_id: std::ffi::c_int, tp: *mut Timespec) -> std::ffi::c_int;
    }
    const CLOCK_PROCESS_CPUTIME_ID: std::ffi::c_int = 2; // Linux
    let mut tp = Timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(
        unsafe { clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &mut tp) },
        0,
        "process CPU clock unavailable"
    );
    assert!(tp.tv_sec >= 0 && (0..1_000_000_000).contains(&tp.tv_nsec));
    u64::try_from(tp.tv_sec).unwrap().checked_mul(1_000_000_000)
        .and_then(|s| s.checked_add(u64::try_from(tp.tv_nsec).unwrap()))
        .expect("process CPU clock overflow")
}

fn verify_helpers() {
    let mut unique = std::collections::BTreeSet::new();
    for palette in Palette::ALL {
        let id = format!("material-{}", palette_slug(palette));
        assert!(unique.insert(id.clone()), "ambiguous ID: {id}");
        assert_eq!(material_palette(&id), palette);
    }
    assert!(find_material("material-not-in-the-renderer").is_none());
    assert!(find_material("not-a-material-id").is_none());
    let before = process_cpu_ns();
    let worker = std::thread::spawn(|| {
        let mut value = 0u64;
        for x in 0..100_000 {
            value = std::hint::black_box(value.wrapping_add(x));
        }
        value
    });
    let _ = worker.join().unwrap();
    assert!(process_cpu_ns() > before);
}

static SPECIALIZED_DRAWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static SHARED_DRAWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TRANSITION_DRAWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Stands in for `specialized.unwrap_or(shared)` where the renderer selects the
/// program of a ribbon draw. The same choice, but counted.
pub(super) fn drawn<'a>(
    specialized: Option<&'a wgpu::RenderPipeline>, shared: &'a wgpu::RenderPipeline,
) -> &'a wgpu::RenderPipeline {
    let count = if specialized.is_some() { &SPECIALIZED_DRAWS } else { &SHARED_DRAWS };
    count.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    specialized.unwrap_or(shared)
}
pub(super) fn drawn_auto<'a>(
    specialized: Option<&'a wgpu::RenderPipeline>, fallback: &'a wgpu::RenderPipeline,
    transition: Option<&(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
) -> &'a wgpu::RenderPipeline {
    let selected = specialized.unwrap_or(fallback);
    let count = if specialized.is_some() {
        &SPECIALIZED_DRAWS
    } else if transition.is_some_and(|pair| std::ptr::eq(selected, &pair.0) || std::ptr::eq(selected, &pair.1)) {
        &TRANSITION_DRAWS
    } else {
        &SHARED_DRAWS
    };
    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    selected
}

fn take_auto_draws() -> (u32,u32,u32) {
    let take = |count: &std::sync::atomic::AtomicU32| count.swap(0,std::sync::atomic::Ordering::Relaxed);
    (take(&SPECIALIZED_DRAWS),take(&SHARED_DRAWS),take(&TRANSITION_DRAWS))
}

fn take_draws() -> (u32,u32) {
    let (s,g,t) = take_auto_draws();
    assert_eq!(t, 0, "unexpected transition pipeline in steady gate");
    (s,g)
}
/// Milliseconds spent waiting for the specialized ribbon program of this frame:
/// 0 if it was ready, or if this renderer has only the shared program.
#[allow(unused_variables)]
fn specialized_ribbon_wait(
    scene: &mut SceneGpu, device: &std::sync::Arc<wgpu::Device>, request_only: bool,
) -> f64 {
    __SPECIALIZED__
}
fn warm_geometry_path(scene: &SceneGpu) -> u8 {
    __WARM_PATH__
}
fn submitted_geometry(scene: &SceneGpu) -> (u64,u64) {
    __GEOMETRY__
}
