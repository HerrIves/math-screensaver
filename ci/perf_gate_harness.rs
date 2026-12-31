//! Fixed paired CI workload. Copied into each temporary source tree by perf_gate.py.
//! Do not make this benchmark conditional on the implementation being measured.
use super::*;

pub(super) fn performance_gate_render() {
    let ids = std::env::var("PERF_GATE_CASES").expect("fixed cases");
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
        for i in 0..frames+8 {
            // Fixed movement/phase, not the candidate's frame pacing or zoom-dependent initial rate.
            let elapsed = f64::from(i)/60.;
            cam.phase = phase + elapsed * 21.6 / f64::from(zoom).sqrt();
            cam.yaw = if follow == Follow::Orbit { (elapsed * 0.12) as f32 } else { 0. };
            let begin = std::time::Instant::now();
            scene.prepare(&queue,&curve,1,&mut cam,palette,effect,vp,elapsed as f32);
            let prepare = begin.elapsed().as_secs_f64()*1000.;
            if i==0 { cold_ms=prepare; }
            // Draw as the running application does once its background compilation
            // has finished. Only the wait for it is left out of the frame time; its
            // CPU work stays in the process metrics.
            let waited = specialized_ribbon_wait(&mut scene,&device);
            if waited>0. { waits.push(waited); }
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
                prep.push(prepare);wall.push(wall_ms);gpu.push(gpu_ms);
                let (s,v)=submitted_geometry(&scene);
                submitted+=s;vertices+=v;
                total_segments+=u64::from(scene.cache.segments)+1;
            }
        }
        eprintln!("GATE_PROGRAM {id} specialized={specialized_frames}/{} waits={waits:?}",frames+8);
        // Raw timings, absolute geometry (never percentages alone), and first prepare.
        eprintln!("GATE_RAW {id} cold={cold_ms} prepare={prep:?} wall={wall:?} gpu={gpu:?} submitted={submitted} vertices={vertices} total={total_segments}");
    }
}
static SPECIALIZED_DRAWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static SHARED_DRAWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Stands in for `specialized.unwrap_or(shared)` where the renderer selects the
/// program of a ribbon draw. The same choice, but counted.
pub(super) fn drawn<'a>(
    specialized: Option<&'a wgpu::RenderPipeline>, shared: &'a wgpu::RenderPipeline,
) -> &'a wgpu::RenderPipeline {
    let count = if specialized.is_some() { &SPECIALIZED_DRAWS } else { &SHARED_DRAWS };
    count.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    specialized.unwrap_or(shared)
}
fn take_draws() -> (u32,u32) {
    let take = |count: &std::sync::atomic::AtomicU32| count.swap(0,std::sync::atomic::Ordering::Relaxed);
    (take(&SPECIALIZED_DRAWS),take(&SHARED_DRAWS))
}
/// Milliseconds spent waiting for the specialized ribbon program of this frame:
/// 0 if it was ready, or if this renderer has only the shared program.
#[allow(unused_variables)]
fn specialized_ribbon_wait(scene: &mut SceneGpu, device: &std::sync::Arc<wgpu::Device>) -> f64 {
    __SPECIALIZED__
}
fn submitted_geometry(scene: &SceneGpu) -> (u64,u64) {
    __GEOMETRY__
}
