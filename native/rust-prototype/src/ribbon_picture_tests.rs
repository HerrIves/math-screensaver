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
    format: wgpu::TextureFormat,
}
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
impl Lab {
    fn new(size: [u32; 2]) -> Option<Self> {
        Self::with_format(size, FORMAT)
    }
    fn with_format(size: [u32; 2], format: wgpu::TextureFormat) -> Option<Self> {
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
            format,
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
            format,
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
        let row = (self.size[0] * if self.format == FORMAT { 4 } else { 8 }).next_multiple_of(256);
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
        if difference.too_much() {
            // Which of the two pictures was wrong? Draw both twice more.
            let special_again = [self.image(scene), self.image(scene)];
            scene.specialized_enabled = false;
            let shared_again = [self.image(scene), self.image(scene)];
            scene.specialized_enabled = true;
            eprintln!("WHICH shared stable={:?} special stable={:?}",
                shared_again.map(|i| i == shared), special_again.map(|i| i == special));
            for i in (0..shared.len()).filter(|i| shared[*i].abs_diff(special[*i]) > 1).take(8) {
                eprintln!("WHICH at {},{} channel {}: shared {} special {}", i / 4 % 1280, i / 4 / 1280, i % 4, shared[i], special[i]);
            }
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

#[test]
#[ignore = "diagnosis"]
fn rounding_lab() {
    let half = |b: &[u8]| {
        let v = u16::from_le_bytes([b[0], b[1]]);
        let (e, m) = (i32::from(v >> 10 & 31), f32::from(v & 1023));
        if e == 0 { m / 1024. * 2f32.powi(-14) } else { (1. + m / 1024.) * 2f32.powi(e - 15) }
    };
    for (name, palette, follow, zoom) in [
        ("Koch snowflake", Palette::Garland, Follow::Center, 32.),
        ("Lissajous", Palette::FireMolten, Follow::Chase, 64.),
    ] {
        let curve = curve(name);
        let mut images = Vec::new();
        for format in [FORMAT, wgpu::TextureFormat::Rgba16Float] {
            let lab = Lab::with_format([1280, 720], format).unwrap();
            let mut scene = SceneGpu::new(&lab.device, format);
            let mut camera = Camera::default();
            camera.set_follow(follow);
            camera.capture_zoom(zoom);
            camera.phase = 320.;
            let mut frames = Vec::new();
            for frame in 1..=3 {
                camera.advance(1. / 60., true);
                lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, PointEffect::Comet, frame as f32 / 60.);
                scene.specialized_enabled = false;
                let shared = lab.image(&scene);
                let again = lab.image(&scene);
                lab.specialize(&mut scene);
                let special = lab.image(&scene);
                eprintln!("LAB {name} {format:?} frame={frame} shared_twice_identical={}", shared == again);
                frames.push((shared, special));
            }
            images.push(frames);
        }
        for frame in 0..3 {
            let (s8, n8) = &images[0][frame];
            let (sf, nf) = &images[1][frame];
            let value = |f: &Vec<u8>, i: usize| {
                let c = [2, 1, 0, 3][i % 4]; // BGRA to RGBA
                half(&f[(i / 4 * 4 + c) * 2..]) * 255.
            };
            let (mut worst, mut all) = (0f32, 0);
            for i in 0..s8.len() {
                let d = (value(sf, i) - value(nf, i)).abs();
                if value(sf, i) < 255. { worst = worst.max(d); }
                all += usize::from(s8[i] != n8[i]);
                if s8[i].abs_diff(n8[i]) > 1 {
                    eprintln!("LAB   two steps at {},{} channel {}: 8 bit {} -> {}, unrounded {:.4} -> {:.4}",
                        i / 4 % 1280, i / 4 / 1280, i % 4, s8[i], n8[i], value(sf, i), value(nf, i));
                }
            }
            eprintln!("LAB {name} frame={} 8-bit values changed={all}, largest unrounded difference={worst:.4} of 255", frame + 1);
        }
    }
}

/// The same frame again and again: any difference is a glitch, not rounding.
#[test]
#[ignore = "diagnosis"]
fn glitch_lab() {
    let number = |name: &str, default: u32| {
        std::env::var(name).map_or(default, |v| v.parse().unwrap())
    };
    let rounds = number("LAB_ROUNDS", 300);
    let lab = Lab::new([1280, 720]).unwrap();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    for (c, name, palette, follow, zoom) in [
        (1, "Rose", Palette::WaterCurrent, Follow::Orbit, 1.),
        (0, "Trefoil", Palette::ElectricCorona, Follow::Center, 6.),
        (1, "Rose", Palette::FireEmber, Follow::Center, 6.),
    ] {
        let curve = curve(name);
        for special in [false, true] {
            for prepare_again in [false, true] {
                let prepare = |scene: &mut SceneGpu| {
                    lab.prepare(scene, &curve, c + 1, follow, zoom, palette, PointEffect::Comet)
                };
                prepare(&mut scene);
                scene.specialized_enabled = special;
                if special {
                    lab.specialize(&mut scene);
                }
                let first = lab.image(&scene);
                let mut glitches = 0;
                for round in 0..rounds {
                    if prepare_again {
                        prepare(&mut scene);
                    }
                    let next = lab.image(&scene);
                    if next != first {
                        glitches += 1;
                        let changed: Vec<_> = (0..first.len())
                            .filter(|i| first[*i] != next[*i])
                            .take(6)
                            .map(|i| (i / 4 % 1280, i / 4 / 1280, i % 4, first[i], next[i]))
                            .collect();
                        if glitches <= 4 {
                            eprintln!("GLITCH {palette:?} round={round} {changed:?}");
                        }
                    }
                }
                eprintln!("GLITCHES {palette:?} special={special} prepare_again={prepare_again} {glitches} of {rounds}");
            }
        }
    }
}
