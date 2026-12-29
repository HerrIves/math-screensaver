//! Offscreen A/B of the shared and the specialized ribbon program. No window.
//! `WGPU_BACKEND` selects the API, `WGPU_POWER_PREF` the graphics card.
use super::*;
use std::time::{Duration, Instant};

struct Lab {
    device: Arc<wgpu::Device>,
    queue: wgpu::Queue,
    color: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: [u32; 2],
    timed: bool,
}
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
impl Lab {
    fn new(size: [u32; 2]) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::util::backend_bits_from_env().unwrap_or(wgpu::Backends::PRIMARY),
            ..Default::default()
        });
        let power_preference =
            wgpu::util::power_preference_from_env().unwrap_or(wgpu::PowerPreference::LowPower);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            compatible_surface: None,
            force_fallback_adapter: false,
        }));
        let Some(adapter) = adapter else {
            // CI names the API it has installed: comparing nothing is a failure there.
            assert!(
                std::env::var_os("WGPU_BACKEND").is_none(),
                "no graphics adapter for the requested WGPU_BACKEND"
            );
            eprintln!("RIBBON no graphics adapter, nothing compared");
            return None;
        };
        let features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
        let (device, queue) =
            pollster::block_on(request_device_features(&adapter, features)).unwrap();
        eprintln!("RIBBON adapter={:?}", adapter.get_info());
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = color.create_view(&Default::default());
        let depth = depth_texture(&device, size[0], size[1]);
        Some(Self {
            device: Arc::new(device),
            queue,
            color,
            view,
            depth,
            size,
            timed: !features.is_empty(),
        })
    }
    fn viewport(&self) -> Viewport {
        Viewport::for_scene(self.size[0], self.size[1], false, false, 1.)
    }
    fn draw(
        &self,
        enc: &mut wgpu::CommandEncoder,
        scene: &SceneGpu,
        q: Option<(&wgpu::QuerySet, u32)>,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: q.map(|(query_set, i)| wgpu::RenderPassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: Some(i),
                end_of_pass_write_index: Some(i + 1),
            }),
            occlusion_query_set: None,
        });
        scene.paint(&mut pass, self.viewport());
    }
    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
        let (tx, rx) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let bytes = buffer.slice(..).get_mapped_range().to_vec();
        buffer.unmap();
        bytes
    }
    fn image(&self, scene: &SceneGpu) -> Vec<u8> {
        let row = (self.size[0] * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * self.size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.draw(&mut enc, scene, None);
        enc.copy_texture_to_buffer(
            self.color.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: self.size[0],
                height: self.size[1],
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));
        self.read(&buffer)
    }
    fn prepare(
        &self,
        scene: &mut SceneGpu,
        curve: &Curve,
        revision: u64,
        follow: Follow,
        zoom: f32,
        palette: Palette,
        effect: PointEffect,
    ) {
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = 20333.7;
        self.prepare_camera(scene, curve, revision, &mut camera, palette, effect, 12.);
    }
    #[allow(clippy::too_many_arguments)]
    fn prepare_camera(
        &self,
        scene: &mut SceneGpu,
        curve: &Curve,
        revision: u64,
        camera: &mut Camera,
        palette: Palette,
        effect: PointEffect,
        elapsed: f32,
    ) {
        scene.prepare(
            &self.queue,
            curve,
            revision,
            camera,
            palette,
            effect,
            self.viewport(),
            elapsed,
        );
    }
    /// Draw the prepared frame with both programs.
    fn compare(&self, scene: &mut SceneGpu) -> Difference {
        scene.specialized_enabled = false;
        let shared = self.image(scene);
        self.specialize(scene);
        let special = self.image(scene);
        let mut difference = Difference {
            lit: shared.chunks(4).filter(|p| p[..3] != [0; 3]).count(),
            max: 0,
            count: 0,
        };
        for (a, b) in shared.iter().zip(&special) {
            let d = a.abs_diff(*b);
            difference.max = difference.max.max(d);
            difference.count += usize::from(d > 0);
        }
        difference
    }
    /// The path of the running program: poll until the worker has delivered.
    fn specialize(&self, scene: &mut SceneGpu) {
        scene.specialized_enabled = true;
        let deadline = Instant::now() + Duration::from_secs(60);
        scene.poll_specialized_ribbon(&self.device);
        while scene.specialized_ribbon().is_none() {
            assert!(Instant::now() < deadline, "no specialized ribbon program");
            std::thread::sleep(Duration::from_millis(2));
            scene.poll_specialized_ribbon(&self.device);
        }
    }
}
#[derive(Debug)]
struct Difference {
    /// Pixels that are not black.
    lit: usize,
    max: u8,
    /// Colour values that differ at all.
    count: usize,
}
impl Difference {
    /// Compilers may round differently once a branch is gone: a few values by
    /// the smallest step. More than that is a change.
    fn too_much(&self) -> bool {
        self.max > 1 || self.count * 1000 > self.lit * 3
    }
}
/// Which of the three ribbon draws of `SceneGpu::paint` runs, if any.
fn draw_path(scene: &SceneGpu) -> Option<&'static str> {
    if scene.packed_enabled {
        (scene.packed_count > 0).then_some("packed")
    } else if scene.ranges.iter().all(|r| r.is_empty()) {
        None
    } else if scene.indexed_enabled {
        Some("indexed")
    } else {
        Some("direct")
    }
}
fn curve(name: &str) -> Curve {
    let formula = crate::curve::builtin_formulas()
        .unwrap()
        .into_iter()
        .find(|f| f.name == name)
        .unwrap();
    crate::curve::compile(&formula).unwrap()
}
const VIEWS: [(Follow, f32); 3] = [
    (Follow::Orbit, 1.),
    (Follow::Center, 6.),
    (Follow::Chase, 2.),
];

#[test]
fn specialized_ribbon_draws_the_same_picture_for_every_material() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curves = [curve("Trefoil"), curve("Rose")];
    let mut keys = Vec::new();
    let mut cases = Vec::new();
    for palette in Palette::ALL {
        let look = (palette.material_id() as u8, palette == Palette::Garland);
        if !keys.contains(&look) {
            keys.push(look);
            cases.extend(VIEWS.map(|view| (palette, view)));
        }
    }
    assert_eq!(keys.len(), 19, "18 materials and Garland");
    let mut changed_too_much = Vec::new();
    let mut vertex_programs = Vec::new();
    for (palette, (follow, zoom)) in cases {
        for (c, curve) in curves.iter().enumerate() {
            let effect = [PointEffect::Comet, PointEffect::Star][c];
            lab.prepare(
                &mut scene,
                curve,
                c as u64 + 1,
                follow,
                zoom,
                palette,
                effect,
            );
            let difference = lab.compare(&mut scene);
            let compact = scene.specialized_key().unwrap().compact;
            if !vertex_programs.contains(&compact) {
                vertex_programs.push(compact);
            }
            assert!(difference.lit > 1000, "{palette:?} {follow:?} drew nothing");
            let picture = format!("{palette:?} {follow:?} curve={c} {difference:?}");
            eprintln!("PIXELS {picture}");
            if difference.too_much() {
                changed_too_much.push(picture);
            }
        }
    }
    assert!(changed_too_much.is_empty(), "{changed_too_much:#?}");
    assert_eq!(vertex_programs.len(), 2, "plain and compact draws");
}

#[test]
fn specialized_ribbon_keeps_the_picture_on_every_draw_path_in_motion() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let mut changed_too_much = Vec::new();
    let mut paths = std::collections::BTreeSet::new();
    for (follow, zoom) in [
        (Follow::Orbit, 1.),
        (Follow::Center, 32.),
        (Follow::Chase, 64.),
    ] {
        for palette in [Palette::FireMolten, Palette::Garland] {
            for (c, formula) in crate::curve::builtin_formulas().unwrap().iter().enumerate() {
                let curve = crate::curve::compile(formula).unwrap();
                let mut camera = Camera::default();
                camera.set_follow(follow);
                camera.capture_zoom(zoom);
                camera.phase = 320.;
                for frame in 1..=3 {
                    camera.advance(1. / 60., true);
                    lab.prepare_camera(
                        &mut scene,
                        &curve,
                        c as u64 + 1,
                        &mut camera,
                        palette,
                        PointEffect::Comet,
                        frame as f32 / 60.,
                    );
                    let path = draw_path(&scene);
                    paths.extend(path);
                    let difference = lab.compare(&mut scene);
                    let picture = format!(
                        "{} {palette:?} {follow:?} {zoom}x frame={frame} {path:?} {difference:?}",
                        formula.name
                    );
                    eprintln!("PIXELS {picture}");
                    if difference.too_much() {
                        changed_too_much.push(picture);
                    }
                }
            }
        }
    }
    assert!(changed_too_much.is_empty(), "{changed_too_much:#?}");
    assert_eq!(
        paths.into_iter().collect::<Vec<_>>(),
        ["direct", "indexed", "packed"]
    );
}

#[test]
fn automatic_camera_flights_use_the_shared_program_until_they_land() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    scene.prepare_auto_capture(&lab.device);
    let curve = curve("Christmas tree");
    let mut camera = Camera::default();
    camera.set_auto_interval(5);
    camera.enable_auto_tracking();
    let (mut flights, mut landed, mut flying) = (0, Vec::new(), false);
    for frame in 1..=170 {
        camera.advance(0.1, true);
        lab.prepare_camera(
            &mut scene,
            &curve,
            1,
            &mut camera,
            Palette::FireMolten,
            PointEffect::Comet,
            frame as f32 / 10.,
        );
        // The running program also polls during a flight.
        scene.specialized_enabled = true;
        scene.poll_specialized_ribbon(&lab.device);
        if scene.transition_active {
            flights += usize::from(!flying);
            assert!(scene.specialized_ribbon().is_none(), "frame {frame}");
            if frame % 4 == 0 {
                let special = lab.image(&scene);
                scene.specialized_enabled = false;
                assert!(special == lab.image(&scene), "frame {frame} of a flight");
            }
        } else if flying || frame == 1 {
            let difference = lab.compare(&mut scene);
            let picture = format!("{:?} frame={frame} {difference:?}", camera.follow);
            eprintln!("PIXELS landed {picture}");
            assert!(!difference.too_much(), "{picture}");
            landed.push(camera.follow);
        }
        flying = scene.transition_active;
    }
    assert_eq!(flights, 3);
    assert_eq!(
        landed,
        [Follow::Orbit, Follow::Center, Follow::Chase, Follow::Orbit]
    );
}

#[test]
#[ignore = "GPU timing: run alone on real hardware"]
fn frames_continue_while_a_ribbon_program_compiles() {
    let Some(lab) = Lab::new([1920, 1080]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Trefoil");
    let frame = |scene: &mut SceneGpu, palette| {
        let begin = Instant::now();
        lab.prepare(
            scene,
            &curve,
            1,
            Follow::Chase,
            2.,
            palette,
            PointEffect::Comet,
        );
        scene.poll_specialized_ribbon(&lab.device);
        let mut enc = lab.device.create_command_encoder(&Default::default());
        lab.draw(&mut enc, scene, None);
        lab.queue.submit(Some(enc.finish()));
        lab.device.poll(wgpu::Maintain::Wait);
        let busy = begin.elapsed();
        std::thread::sleep(Duration::from_micros(16_667).saturating_sub(busy));
        busy.as_secs_f64() * 1000.
    };
    let summary = |ms: &mut Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        let late = ms.iter().filter(|ms| **ms > 16.6).count();
        format!(
            "median {:.2} slowest {:.2} ms, {late} of {} above 16.6 ms",
            ms[ms.len() / 2],
            ms[ms.len() - 1],
            ms.len()
        )
    };
    let (mut compiling, mut ready) = (Vec::new(), Vec::new());
    for palette in [
        Palette::Gold,
        Palette::SilverChrome,
        Palette::ElectricCorona,
        Palette::WaterCaustic,
        Palette::FireMolten,
    ] {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            compiling.push(frame(&mut scene, palette));
            if scene.specialized_ribbon().is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "no specialized ribbon program");
        }
        for _ in 0..60 {
            ready.push(frame(&mut scene, palette));
        }
    }
    eprintln!("LIVE while compiling: {}", summary(&mut compiling));
    eprintln!("LIVE afterwards: {}", summary(&mut ready));
}

#[test]
#[ignore = "GPU timing: run alone on real hardware"]
fn specialized_ribbon_gpu_time() {
    let Some(lab) = Lab::new([1920, 1080]) else {
        return;
    };
    let started = Instant::now();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    eprintln!("RIBBON shared_compile_ms={}", started.elapsed().as_millis());
    let curve = curve("Trefoil");
    let cases = [
        (Palette::Gold, Follow::Orbit, 1.),
        (Palette::SilverChrome, Follow::Orbit, 1.),
        (Palette::ElectricCorona, Follow::Orbit, 1.),
        (Palette::Gold, Follow::Center, 6.),
        (Palette::Gold, Follow::Chase, 2.),
        (Palette::Gold, Follow::Chase, 8.),
        (Palette::WaterCaustic, Follow::Chase, 2.),
        (Palette::FireEmber, Follow::Chase, 2.),
    ];
    const PASSES: u32 = 12;
    let queries = lab.timed.then(|| {
        lab.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: PASSES * 2,
        })
    });
    let bytes = u64::from(PASSES) * 16;
    let buffer = |usage| {
        lab.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolve = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let readback = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let median = |v: &[f64]| {
        let mut v = v.to_vec();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    for (palette, follow, zoom) in cases {
        lab.prepare(
            &mut scene,
            &curve,
            1,
            follow,
            zoom,
            palette,
            PointEffect::Comet,
        );
        let started = Instant::now();
        lab.specialize(&mut scene);
        let compile = started.elapsed().as_millis();
        // [shared, specialized] x [GPU timestamps, elapsed]
        let mut ms: [[Vec<f64>; 2]; 2] = Default::default();
        for round in 0..44 {
            for step in 0..2 {
                let special = (round + step) % 2 == 1;
                scene.specialized_enabled = special;
                let mut enc = lab.device.create_command_encoder(&Default::default());
                for pass in 0..PASSES {
                    lab.draw(&mut enc, &scene, queries.as_ref().map(|q| (q, pass * 2)));
                }
                if let Some(q) = &queries {
                    enc.resolve_query_set(q, 0..PASSES * 2, &resolve, 0);
                    enc.copy_buffer_to_buffer(&resolve, 0, &readback, 0, bytes);
                }
                let begin = Instant::now();
                lab.queue.submit(Some(enc.finish()));
                lab.device.poll(wgpu::Maintain::Wait);
                let wall = begin.elapsed().as_secs_f64() * 1000. / f64::from(PASSES);
                let gpu = if lab.timed {
                    let raw = lab.read(&readback);
                    let stamps: Vec<u64> = raw
                        .chunks(8)
                        .map(|b| u64::from_ne_bytes(b.try_into().unwrap()))
                        .collect();
                    let period = f64::from(lab.queue.get_timestamp_period()) / 1e6;
                    let each: Vec<f64> = stamps
                        .chunks(2)
                        .map(|p| p[1].saturating_sub(p[0]) as f64 * period)
                        .collect();
                    median(&each)
                } else {
                    f64::NAN
                };
                if round >= 4 {
                    ms[usize::from(special)][0].push(gpu);
                    ms[usize::from(special)][1].push(wall);
                }
            }
        }
        let ratio = |k: usize| {
            let r: Vec<f64> = ms[1][k]
                .iter()
                .zip(&ms[0][k])
                .map(|(b, a)| 100. * b / a)
                .collect();
            median(&r)
        };
        eprintln!(
            "TIME {palette:?} {follow:?} {zoom}x gpu_ms {:.3} -> {:.3} ({:.1}%) wall_ms {:.3} -> {:.3} ({:.1}%) compile_ms={compile}",
            median(&ms[0][0]), median(&ms[1][0]), ratio(0),
            median(&ms[0][1]), median(&ms[1][1]), ratio(1),
        );
    }
}

// ---- Memory laboratory, diagnosis only, not for merging ----
#[derive(Clone, Copy, Default)]
struct Mem {
    /// MiB: resident now, resident peak, private or anonymous, live heap, free heap.
    now: f64,
    peak: f64,
    private: f64,
    heap: f64,
    free: f64,
    cpu: f64,
}
impl std::fmt::Display for Mem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "now={:.1} peak={:.1} private={:.1} heap={:.1} free={:.1} cpu={:.2}",
            self.now, self.peak, self.private, self.heap, self.free, self.cpu
        )
    }
}
const MIB: f64 = 1024. * 1024.;
#[cfg(windows)]
fn mem() -> Mem {
    #[repr(C)]
    struct Counters {
        size: u32,
        faults: u32,
        v: [usize; 9],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(p: *mut std::ffi::c_void, c: *mut Counters, n: u32) -> i32;
        fn GetProcessTimes(
            p: *mut std::ffi::c_void,
            a: *mut u64,
            b: *mut u64,
            k: *mut u64,
            u: *mut u64,
        ) -> i32;
    }
    let n = std::mem::size_of::<Counters>() as u32;
    let mut c = Counters {
        size: n,
        faults: 0,
        v: [0; 9],
    };
    let (mut a, mut b, mut k, mut u) = (0, 0, 0, 0);
    unsafe {
        assert!(K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, n) != 0);
        GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
    }
    Mem {
        now: c.v[1] as f64 / MIB,
        peak: c.v[0] as f64 / MIB,
        private: c.v[8] as f64 / MIB,
        cpu: (k + u) as f64 / 1e7,
        ..Mem::default()
    }
}
#[cfg(target_os = "linux")]
#[repr(C)]
struct MallInfo([usize; 10]);
#[cfg(target_os = "linux")]
extern "C" {
    fn mallinfo2() -> MallInfo;
    fn malloc_trim(pad: usize) -> i32;
}
#[cfg(target_os = "linux")]
fn mem() -> Mem {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kib = |name: &str| -> f64 {
        let line = status.lines().find(|l| l.starts_with(name)).unwrap();
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    };
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let after: Vec<&str> = stat[stat.rfind(')').unwrap()..].split_whitespace().collect();
    let ticks: f64 = after[12].parse::<f64>().unwrap() + after[13].parse::<f64>().unwrap();
    let heap = unsafe { mallinfo2() }.0;
    Mem {
        now: kib("VmRSS:") / 1024.,
        peak: kib("VmHWM:") / 1024.,
        private: kib("RssAnon:") / 1024.,
        heap: (heap[7] + heap[4]) as f64 / MIB,
        free: heap[8] as f64 / MIB,
        cpu: ticks / 100.,
    }
}
fn number(name: &str, default: u32) -> u32 {
    std::env::var(name).map_or(default, |v| v.parse().unwrap())
}
impl Lab {
    fn resize(&mut self, size: [u32; 2]) {
        self.color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.view = self.color.create_view(&Default::default());
        self.depth = depth_texture(&self.device, size[0], size[1]);
        self.size = size;
    }
    fn show(&self, scene: &SceneGpu) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.draw(&mut enc, scene, None);
        self.queue.submit(Some(enc.finish()));
        self.device.poll(wgpu::Maintain::Wait);
    }
}

/// The scenes of the resource gate: a new renderer for each, so one program each.
#[test]
#[ignore = "laboratory"]
fn lab_memory_of_gate_scenes() {
    let Some(mut lab) = Lab::new([64, 64]) else {
        return;
    };
    let special = number("MATHSAVER_SPECIALIZED", 1) == 1;
    let drawn = number("RIBBON_DRAW", 1) == 1;
    let frames = number("RIBBON_FRAMES", 12);
    let (fhd, wide) = ([1920, 1080], [3440, 1440]);
    let tree = "Christmas tree";
    eprintln!("MEMSCENE start {}", mem());
    for (name, follow, zoom, size, palette, phase) in [
        ("Trefoil", Follow::Orbit, 1., fhd, Palette::Gold, 165.),
        (tree, Follow::Orbit, 1., wide, Palette::Garland, 320.),
        (tree, Follow::Center, 16., fhd, Palette::Garland, 348.),
        (tree, Follow::Chase, 3., wide, Palette::Garland, 320.),
        (tree, Follow::Chase, 16., fhd, Palette::Garland, 320.),
        ("Sin-Cos Map", Follow::Chase, 16., fhd, Palette::Gold, 719.),
        (tree, Follow::Center, 32., wide, Palette::Garland, 348.),
        (tree, Follow::Chase, 64., fhd, Palette::Garland, 320.),
        (tree, Follow::Chase, 64., wide, Palette::Garland, 320.),
    ] {
        let curve = curve(name);
        lab.resize(size);
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        let created = mem();
        let mut built = created;
        for i in 0..frames {
            camera.advance(1. / 60., true);
            let t = i as f32 / 60.;
            lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, PointEffect::Star, t);
            if special {
                lab.specialize(&mut scene);
                if i == 0 {
                    built = mem();
                }
                scene.specialized_enabled = drawn;
            }
            lab.show(&scene);
        }
        let used = mem();
        drop(scene);
        lab.device.poll(wgpu::Maintain::Wait);
        eprintln!("MEMSCENE {name} {follow:?} {zoom} | created {created} | built {built} | drawn {used} | dropped {}", mem());
    }
    #[cfg(target_os = "linux")]
    {
        let before = mem();
        unsafe { malloc_trim(0) };
        eprintln!("MEMTRIM before {before} | after {}", mem());
    }
}

const LOOKS: [Palette; 12] = [
    Palette::Gold,
    Palette::SilverChrome,
    Palette::ElectricCorona,
    Palette::WaterCaustic,
    Palette::FireMolten,
    Palette::FireEmber,
    Palette::Garland,
    Palette::WaterCurrent,
    Palette::NeonTube,
    Palette::GoldMirror,
    Palette::SilverMercury,
    Palette::WindZephyr,
];
/// One live renderer while materials and camera modes change, at 60 frames a second.
#[test]
#[ignore = "laboratory"]
fn lab_switching() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let special = number("MATHSAVER_SPECIALIZED", 1) == 1;
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Trefoil");
    let mut visit = |phase: &str, looks: &[(Palette, Follow)], rounds: usize, stay: u32| {
        let (mut compiles, mut waits, mut worst, mut calm, mut late, mut frames) =
            (0, Vec::new(), 0f64, Vec::new(), 0, 0);
        let begin = mem();
        for _ in 0..rounds {
            for &(palette, follow) in looks {
                let start = Instant::now();
                let (mut ready_at, mut shown) = (None, 0);
                while shown < stay || (special && ready_at.is_none()) {
                    assert!(start.elapsed() < Duration::from_secs(60));
                    let frame = Instant::now();
                    let zoom = if follow == Follow::Orbit { 1. } else { 2. };
                    lab.prepare(&mut scene, &curve, 1, follow, zoom, palette, PointEffect::Comet);
                    scene.poll_specialized_ribbon(&lab.device);
                    let ready = scene.specialized_ribbon().is_some();
                    lab.show(&scene);
                    let ms = frame.elapsed().as_secs_f64() * 1000.;
                    if ready && ready_at.is_none() {
                        ready_at = Some(shown);
                        if shown > 0 {
                            compiles += 1;
                            waits.push(start.elapsed().as_secs_f64() * 1000.);
                        }
                        worst = worst.max(ms); // the first frame of the new program
                    } else if ready || !special {
                        calm.push(ms);
                    } else {
                        worst = worst.max(ms);
                    }
                    late += u32::from(ms > 16.6);
                    frames += 1;
                    shown += 1;
                    std::thread::sleep(Duration::from_micros(16_667).saturating_sub(frame.elapsed()));
                }
            }
        }
        calm.sort_by(f64::total_cmp);
        waits.sort_by(f64::total_cmp);
        let end = mem();
        eprintln!(
            "SWITCH {phase} compiles={compiles} wait_median={:.0} wait_max={:.0} worst_frame_compiling={worst:.1} calm_median={:.2} calm_max={:.2} late={late}/{frames} cpu={:.2} | {end}",
            waits.get(waits.len() / 2).unwrap_or(&0.),
            waits.last().unwrap_or(&0.),
            calm.get(calm.len() / 2).unwrap_or(&0.),
            calm.last().unwrap_or(&0.),
            end.cpu - begin.cpu,
        );
    };
    let chase = LOOKS.map(|p| (p, Follow::Chase));
    let auto = [Follow::Orbit, Follow::Center, Follow::Chase].map(|f| (Palette::FireMolten, f));
    visit("warm", &chase[..1], 1, 60);
    visit("tour of 12 looks", &chase, 1, 20);
    visit("settled", &chase[11..], 1, 60);
    visit("auto camera, 4 rounds", &auto, 4, 20);
    visit("two looks, 4 rounds", &chase[..2], 4, 20);
    visit("five looks, 3 rounds", &chase[..5], 3, 20);
    visit("settled again", &chase[4..5], 1, 60);
    let before = mem();
    drop(scene);
    lab.device.poll(wgpu::Maintain::Wait);
    eprintln!("SWITCH dropped before {before} | after {}", mem());
}

/// Which programs a real automatic flight asks for. Needs no drawing.
#[test]
#[ignore = "laboratory"]
fn lab_keys_of_the_automatic_camera() {
    let Some(lab) = Lab::new([1920, 1080]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    for (c, formula) in crate::curve::builtin_formulas().unwrap().iter().enumerate() {
        let curve = crate::curve::compile(formula).unwrap();
        let mut camera = Camera::default();
        camera.set_auto_interval(5);
        camera.enable_auto_tracking();
        let (mut keys, mut changes, mut last) = (Vec::new(), 0, None);
        let mut lru: Vec<(usize, Vec<RibbonKey>, u32)> =
            [1, 2, 4, 8].map(|n| (n, Vec::new(), 0)).into();
        scene.specialized_enabled = true;
        for frame in 0..60 * 80 {
            camera.advance(1. / 60., true);
            let t = frame as f32 / 60.;
            lab.prepare_camera(&mut scene, &curve, c as u64 + 1, &mut camera, Palette::Gold, PointEffect::Comet, t);
            let key = scene.specialized_key().unwrap();
            if last == Some(key) {
                continue;
            }
            last = Some(key);
            changes += 1;
            if !keys.contains(&key) {
                keys.push(key);
            }
            for (n, held, misses) in &mut lru {
                if let Some(at) = held.iter().position(|k| *k == key) {
                    held.remove(at);
                } else {
                    *misses += 1;
                    if held.len() == *n {
                        held.remove(0);
                    }
                }
                held.push(key);
            }
        }
        let misses: Vec<_> = lru.iter().map(|(n, _, m)| format!("{n}:{m}")).collect();
        eprintln!("AUTOKEYS {} distinct={} changes={changes} compiles by capacity {}", formula.name, keys.len(), misses.join(" "));
    }
}

/// Power of the chip at a fixed 60 frames a second, shared and specialized in turn.
#[cfg(windows)]
#[test]
#[ignore = "laboratory"]
fn lab_power() {
    let Some(lab) = Lab::new([1920, 1080]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Trefoil");
    let seconds = number("RIBBON_SECONDS", 8);
    let mut probe = crate::load::system::Probe::new(crate::load::AdapterKey::default());
    for (palette, follow, zoom) in [
        (Palette::Gold, Follow::Chase, 2.),
        (Palette::FireEmber, Follow::Chase, 2.),
        (Palette::Gold, Follow::Orbit, 1.),
    ] {
        lab.prepare(&mut scene, &curve, 1, follow, zoom, palette, PointEffect::Comet);
        lab.specialize(&mut scene);
        for step in [0, 1, 1, 0, 0, 1, 1, 0] {
            scene.specialized_enabled = step == 1;
            let mut busy = Vec::new();
            let mut start = Instant::now();
            let (mut warm, mut begin) = (true, mem());
            loop {
                let frame = Instant::now();
                lab.prepare(&mut scene, &curve, 1, follow, zoom, palette, PointEffect::Comet);
                scene.poll_specialized_ribbon(&lab.device);
                lab.show(&scene);
                busy.push(frame.elapsed().as_secs_f64() * 1000.);
                std::thread::sleep(Duration::from_micros(16_667).saturating_sub(frame.elapsed()));
                if warm && start.elapsed() > Duration::from_secs(1) {
                    probe.read();
                    (warm, begin, start) = (false, mem(), Instant::now());
                    busy.clear();
                } else if !warm && start.elapsed() > Duration::from_secs(u64::from(seconds)) {
                    break;
                }
            }
            let load = probe.read();
            let wall = start.elapsed().as_secs_f64();
            busy.sort_by(f64::total_cmp);
            eprintln!(
                "POWER {palette:?} {follow:?} specialized={step} chip_w={:?} graphics_w={:?} fps={:.1} frame_p50={:.2} frame_p95={:.2} cpu_core_percent={:.1}",
                load.chip_watts, load.gpu_watts, busy.len() as f64 / wall,
                busy[busy.len() / 2], busy[busy.len() * 95 / 100],
                100. * (mem().cpu - begin.cpu) / wall,
            );
        }
    }
}

/// What one specialized program is made of: eight of each part, held together.
#[test]
#[ignore = "laboratory"]
fn lab_parts() {
    let Some(lab) = Lab::new([640, 360]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Trefoil");
    let look = |scene: &mut SceneGpu, palette| {
        lab.prepare(scene, &curve, 1, Follow::Chase, 2., palette, PointEffect::Comet)
    };
    for palette in LOOKS {
        look(&mut scene, palette);
        lab.show(&scene);
    }
    let keys = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
        look(&mut scene, LOOKS[i]);
        scene.specialized_enabled = true;
        scene.specialized_key().unwrap()
    });
    let mut last = mem();
    let mut step = |name: &str| {
        let m = mem();
        eprintln!(
            "PART {name}: per program heap {:+.2} private {:+.2} resident {:+.2} | {m}",
            (m.heap - last.heap) / 8.,
            (m.private - last.private) / 8.,
            (m.now - last.now) / 8.
        );
        last = m;
    };
    let sources = keys.map(ribbon_program::source);
    step("source text");
    let parsed: Vec<_> = sources.iter().map(|s| naga::front::wgsl::parse_str(s).unwrap()).collect();
    step("parsed by naga, for comparison");
    drop(parsed);
    step("parsed dropped");
    let modules = sources.each_ref().map(|s| {
        lab.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(s.as_str().into()),
        })
    });
    step("shader modules");
    let vertex = if keys[0].compact { "compact_vs" } else { "vs" };
    let programs: Vec<_> = modules
        .iter()
        .map(|m| ribbon_pipeline(&lab.device, &scene.pipeline_layout, [&scene.shared_shader, m], FORMAT, "lab", vertex))
        .collect();
    step("pipelines");
    drop(modules);
    lab.device.poll(wgpu::Maintain::Wait);
    step("module handles dropped");
    for (i, program) in programs.into_iter().enumerate() {
        look(&mut scene, LOOKS[i]);
        let (tx, rx) = mpsc::channel();
        tx.send(program).unwrap();
        let mut rx = Some(rx);
        for _ in 0..2 {
            scene.specialized.poll(keys[i], Instant::now(), |_| Ok(rx.take().unwrap()));
        }
        assert!(scene.specialized_ribbon().is_some());
        for _ in 0..3 {
            lab.show(&scene);
        }
    }
    step("each drawn three times");
    scene.specialized = RibbonCache::new();
    lab.device.poll(wgpu::Maintain::Wait);
    step("pipelines dropped");
    look(&mut scene, LOOKS[0]);
    scene.specialized_enabled = false;
    for _ in 0..10 {
        lab.show(&scene);
    }
    step("ten more frames");
}

/// Which step of a gate scene sets the peak. The kernel's peak is reset before each step.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "laboratory"]
fn lab_stages() {
    let Some(mut lab) = Lab::new([64, 64]) else {
        return;
    };
    let special = number("MATHSAVER_SPECIALIZED", 1) == 1;
    let (fhd, wide) = ([1920, 1080], [3440, 1440]);
    let tree = "Christmas tree";
    let mut before = mem();
    let mut stage = |scene: &str, name: &str| {
        let m = mem();
        eprintln!(
            "STAGE {scene} | {name}: peak {:.1} (+{:.1} over its start) now {:.1} heap {:.1} free {:.1}",
            m.peak, m.peak - before.now, m.now, m.heap, m.free
        );
        std::fs::write("/proc/self/clear_refs", "5").unwrap();
        before = mem();
    };
    stage("-", "device");
    for (name, follow, zoom, size, palette, phase) in [
        ("Trefoil", Follow::Orbit, 1., fhd, Palette::Gold, 165.),
        (tree, Follow::Orbit, 1., wide, Palette::Garland, 320.),
        (tree, Follow::Center, 16., fhd, Palette::Garland, 348.),
        (tree, Follow::Chase, 3., wide, Palette::Garland, 320.),
        (tree, Follow::Chase, 16., fhd, Palette::Garland, 320.),
        ("Sin-Cos Map", Follow::Chase, 16., fhd, Palette::Gold, 719.),
        (tree, Follow::Center, 32., wide, Palette::Garland, 348.),
    ] {
        let curve = curve(name);
        lab.resize(size);
        let label = format!("{name} {follow:?} {zoom}");
        stage(&label, "targets");
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        stage(&label, "renderer");
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        for i in 0..4 {
            camera.advance(1. / 60., true);
            lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, PointEffect::Star, i as f32 / 60.);
            if special {
                lab.specialize(&mut scene);
                if i == 0 {
                    stage(&label, "specialized program built");
                }
            }
            lab.show(&scene);
            if i < 2 {
                stage(&label, ["first frame", "second frame"][i]);
            }
        }
        drop(scene);
        lab.device.poll(wgpu::Maintain::Wait);
        stage(&label, "dropped");
    }
}

/// Does a pipeline cost the same without any of our code?
#[test]
#[ignore = "laboratory"]
fn lab_trivial_pipelines() {
    let Some(lab) = Lab::new([64, 64]) else {
        return;
    };
    let scene = SceneGpu::new(&lab.device, FORMAT);
    let mut held = Vec::new();
    let mut last = mem();
    for round in 0..3 {
        for i in 0..8 {
            let module = lab.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    format!("@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{{return vec4<f32>(f32(i),{}.0,0.0,1.0);}}\n@fragment fn fs()->@location(0) vec4<f32>{{return vec4<f32>({}.0);}}", i + 1, round + 2).into(),
                ),
            });
            held.push(ribbon_pipeline(&lab.device, &scene.pipeline_layout, [&module; 2], FORMAT, "lab", "vs"));
        }
        let m = mem();
        eprintln!("PART trivial pipelines, round {round}: per pipeline heap {:+.2} private {:+.2} | {m}", (m.heap - last.heap) / 8., (m.private - last.private) / 8.);
        last = m;
    }
    drop(held);
}
