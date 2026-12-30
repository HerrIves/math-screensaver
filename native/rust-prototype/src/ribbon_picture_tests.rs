//! Offscreen comparison of the original, the shared and the specialized ribbon
//! program. No window.
//! `WGPU_BACKEND` selects the API, `WGPU_POWER_PREF` the graphics card.
use super::*;
use picture_check::{Film, Picture, Still};
use std::time::{Duration, Instant};

#[path = "picture_check.rs"]
mod picture_check;

struct Lab {
    device: Arc<wgpu::Device>,
    queue: wgpu::Queue,
    color: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: [u32; 2],
    timed: bool,
    adapter: String,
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
        let info = adapter.get_info();
        eprintln!("RIBBON adapter={info:?}");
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
            adapter: format!("{} ({:?}, {:?})", info.name, info.device_type, info.backend),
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
    /// The shared program as it was before specialization: the plain shader file.
    fn original(&self, scene: &SceneGpu) -> Original {
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Original ribbon shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),
            });
        ["vs", "compact_vs"].map(|vertex| {
            ribbon_pipeline(
                &self.device,
                &scene.pipeline_layout,
                [&shader; 2],
                FORMAT,
                "Original ribbon",
                vertex,
            )
        })
    }
    /// The prepared frame, drawn completely with the original program.
    fn original_image(&self, scene: &mut SceneGpu, original: &mut Original) -> Vec<u8> {
        scene.specialized_enabled = false;
        let mut swap = |scene: &mut SceneGpu| {
            std::mem::swap(&mut scene.core, &mut original[0]);
            std::mem::swap(&mut scene.compact_core, &mut original[1]);
        };
        swap(scene);
        let image = self.image(scene);
        swap(scene);
        image
    }
    /// Draw the prepared frame with the original, the shared and the specialized program.
    fn compare(&self, scene: &mut SceneGpu, original: &mut Original) -> [Picture; 3] {
        let original = self.original_image(scene, original);
        let shared = self.image(scene);
        self.specialize(scene);
        [original, shared, self.image(scene)].map(|bgra| Picture {
            width: self.size[0] as usize,
            bgra,
        })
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
/// The direct and the compact pipeline of the renderer before specialization.
type Original = [wgpu::RenderPipeline; 2];
const STEPS: [(&str, [usize; 2]); 3] = [
    ("original to shared", [0, 1]),
    ("shared to specialized", [1, 2]),
    ("original to specialized", [0, 2]),
];
/// Compares the pictures of one test in all three steps and reports the worst.
#[derive(Default)]
struct Check {
    pictures: usize,
    notable: usize,
    films: [Film; 3],
    worst: [(Still, String); 3],
    /// Jumping points that touch and in a chain, frames in a row and of 60 at one
    /// place, additional jumps per frame.
    motion: [([usize; 4], f64); 3],
    last: String,
    failed: Vec<String>,
}
impl Check {
    /// The next frame of a film. Returns the lit points.
    fn add(&mut self, picture: String, images: &[Picture; 3]) -> usize {
        self.pictures += 1;
        let mut notable = false;
        let mut lit = 0;
        for (i, (step, [before, after])) in STEPS.into_iter().enumerate() {
            let still = self.films[i].add(&images[before], &images[after]);
            eprintln!("PIXELS {step}: {picture} {still:?}");
            if still.too_much() {
                self.failed.push(format!("{step}: {picture} {still:?}"));
            }
            notable |= still.notable();
            lit = still.lit;
            if still.rank() > self.worst[i].0.rank() {
                self.worst[i] = (still, picture.clone());
            }
        }
        self.notable += usize::from(notable);
        self.last = picture;
        lit
    }
    /// The next picture belongs to another film.
    fn cut(&mut self) {
        for (i, film) in std::mem::take(&mut self.films).into_iter().enumerate() {
            let added = film.added_jumps();
            if film.too_much() {
                self.failed.push(format!(
                    "{}: motion until {}: {}",
                    STEPS[i].0,
                    self.last,
                    motion(film.motion(), added)
                ));
            }
            let most = &mut self.motion[i];
            for (most, value) in most.0.iter_mut().zip(film.motion()) {
                *most = value.max(*most);
            }
            most.1 = most.1.max(added);
        }
    }
    fn finish(mut self, lab: &Lab, test: &str) {
        self.cut();
        let mut report = format!(
            "{test} on {}: {} pictures, {} with more than a rounding difference.",
            lab.adapter, self.pictures, self.notable
        );
        for (i, (step, _)) in STEPS.iter().enumerate() {
            let (still, picture) = &self.worst[i];
            let (counts, added) = self.motion[i];
            report += &if picture.is_empty() {
                format!(" {step}: identical.")
            } else {
                format!(
                    " {step}: worst {picture}, largest colour difference {:.1}, {} touching points at {:?}, chain of {} at {:?}, mean light {:.1}, {} of {} points clear, RGB values changed {}, by more than 8 {}, at most {}; motion: {}.",
                    still.delta_e, still.group, still.place, still.chain, still.chain_place, still.tile, still.clear, still.lit,
                    still.rgb[0], still.rgb[1], still.rgb[2], motion(counts, added)
                )
            };
        }
        let level = if self.notable > 0 {
            "warning"
        } else {
            "notice"
        };
        // Not `eprintln`, which stays hidden while the test passes.
        // GitHub shows a line with this prefix with the check.
        let line = format!("\n::{level} title=Picture check::{report}\n");
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
        assert!(self.failed.is_empty(), "{:#?}", self.failed);
    }
}
fn motion([group, chain, row, repeat]: [usize; 4], added: f64) -> String {
    format!("{group} touching points and a chain of {chain} jump, one place differs in {row} frames in a row and {repeat} of 60, {added:.1} more jumps per frame")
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
    let mut original = lab.original(&scene);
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
    let mut check = Check::default();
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
            let images = lab.compare(&mut scene, &mut original);
            let compact = scene.specialized_key().unwrap().compact;
            if !vertex_programs.contains(&compact) {
                vertex_programs.push(compact);
            }
            let picture = format!("{palette:?} {follow:?} curve={c}");
            assert!(
                check.add(picture, &images) > 1000,
                "{palette:?} {follow:?} drew nothing"
            );
            check.cut();
        }
    }
    check.finish(&lab, "every material");
    assert_eq!(vertex_programs.len(), 2, "plain and compact draws");
}

#[test]
fn specialized_ribbon_keeps_the_picture_on_every_draw_path_in_motion() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let mut original = lab.original(&scene);
    let mut check = Check::default();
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
                    let images = lab.compare(&mut scene, &mut original);
                    let picture = format!(
                        "{} {palette:?} {follow:?} {zoom}x frame={frame} {path:?}",
                        formula.name
                    );
                    check.add(picture, &images);
                }
                check.cut();
            }
        }
    }
    check.finish(&lab, "every draw path");
    assert_eq!(
        paths.into_iter().collect::<Vec<_>>(),
        ["direct", "indexed", "packed"]
    );
}

/// The scenes of the four films that the owner accepted, one second of each.
#[test]
fn specialized_ribbon_adds_no_flicker_to_the_accepted_films() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut check = Check::default();
    for (name, palette, follow, zoom, phase) in [
        (
            "Heighway dragon",
            Palette::FireMolten,
            Follow::Center,
            32.,
            320.,
        ),
        ("Trefoil", Palette::FireMolten, Follow::Chase, 64., 320.),
        ("Rose", Palette::FireMolten, Follow::Orbit, 1., 20333.7),
        (
            "Trefoil",
            Palette::ElectricLightning,
            Follow::Center,
            6.,
            20333.7,
        ),
    ] {
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        let mut original = lab.original(&scene);
        let curve = curve(name);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        for frame in 1..=60 {
            camera.advance(1. / 60., true);
            lab.prepare_camera(
                &mut scene,
                &curve,
                1,
                &mut camera,
                palette,
                PointEffect::Comet,
                frame as f32 / 60.,
            );
            let images = lab.compare(&mut scene, &mut original);
            let picture = format!("{name} {palette:?} {follow:?} {zoom}x film frame={frame}");
            assert!(check.add(picture, &images) > 1000, "{name} drew nothing");
        }
        check.cut();
    }
    check.finish(&lab, "accepted films");
}

#[test]
fn automatic_camera_flights_use_the_shared_program_until_they_land() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let mut original = lab.original(&scene);
    scene.prepare_auto_capture(&lab.device);
    let curve = curve("Christmas tree");
    let mut camera = Camera::default();
    camera.set_auto_interval(5);
    camera.enable_auto_tracking();
    let (mut flights, mut landed, mut flying) = (0, Vec::new(), false);
    let mut check = Check::default();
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
            let images = lab.compare(&mut scene, &mut original);
            check.add(format!("landed {:?} frame={frame}", camera.follow), &images);
            check.cut();
            landed.push(camera.follow);
        }
        flying = scene.transition_active;
    }
    check.finish(&lab, "after a flight");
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

/// Laboratory only: the frames recorded on another computer, judged by three rules.
#[test]
fn lab_recorded_frames() {
    let Ok(dir) = std::env::var("LAB_FRAMES") else {
        return;
    };
    let film = std::env::var("LAB_FILM").is_ok();
    let labels = std::fs::read_to_string(format!("{dir}/labels.txt")).unwrap_or_default();
    let mut labels = labels.lines();
    let mut files =
        ["original", "special"].map(|n| std::fs::File::open(format!("{dir}/{n}.raw")).unwrap());
    let mut caught = [[0usize; 3]; 6];
    let mut check = Film::default();
    let (mut n, mut strict, mut share, mut new, mut worst) =
        (0, 0, 0, 0, (Still::default(), String::new()));
    loop {
        let mut pair = [(); 2].map(|()| Picture {
            width: 1280,
            bgra: vec![0; 1280 * 720 * 4],
        });
        let read = files
            .iter_mut()
            .zip(&mut pair)
            .map(|(f, p)| std::io::Read::read_exact(f, &mut p.bgra).is_ok())
            .all(|ok| ok);
        if !read {
            break;
        }
        n += 1;
        for (defect, caught) in caught.iter_mut().enumerate() {
            let still = Film::default().add_defect(&pair, defect);
            caught[0] += usize::from(still.notable());
            caught[1] += usize::from(share_rule(&still));
            caught[2] += usize::from(still.too_much());
        }
        if !film {
            check = Film::default();
        }
        let still = check.add(&pair[0], &pair[1]);
        strict += usize::from(still.notable());
        share +=
            usize::from(still.rgb[1] * 1000 > still.lit * 3 || still.rgb[0] * 20 > still.lit * 3);
        new += usize::from(still.too_much());
        if still.rank() > worst.0.rank() {
            worst = (
                still,
                labels.next().map_or(format!("frame {n}"), String::from),
            );
        } else {
            labels.next();
        }
    }
    for (name, [strict, share, new]) in DEFECTS.iter().zip(caught) {
        println!("LAB defect {name}: of {n} frames found by 1/255 rule {strict}, by RGB share rule {share}, by new rule {new}");
    }
    println!("LAB frames {n}: fails by 1/255 rule {strict}, by RGB share rule {share}, by new rule {new}; worst {worst:?}; film fails {}: touching jumps {} row {} added {:.2} jumps {:?} chain {} repeat {}", film && check.too_much(), check.jump_group, check.row, check.added_jumps(), check.jumps, check.jump_chain, check.repeat);
}
const DEFECTS: [&str; 6] = ["lost line 80 px", "lost marker 10x10", "area 64x64 with 5% less green", "lost grey line, every third point", "lost grey line, every fourth point", "lost dark line, every third point"];
fn share_rule(still: &Still) -> bool {
    still.rgb[1] * 1000 > still.lit * 3 || still.rgb[0] * 20 > still.lit * 3
}
impl Film {
    fn add_defect(mut self, [before, after]: &[Picture; 2], defect: usize) -> Still {
        let (mut before, mut after) = (before.clone(), after.clone());
        let lit = |p: &Picture, x: usize, y: usize| p.bgra[(y * 1280 + x) * 4..][..3] != [0; 3];
        if defect != 2 {
            // The first black place of 100x20 points.
            let (left, top) = (20..680)
                .step_by(20)
                .flat_map(|y| (20..1160).step_by(20).map(move |x| (x, y)))
                .find(|(x, y)| (0..2000).all(|i| !lit(&before, x + i % 100, y + i / 100)))
                .unwrap();
            let (points, step, colour) = [(80, 1, [37, 112, 238]), (100, 1, [37, 112, 238]), (0, 1, [0; 3]), (27, 3, [128; 3]), (20, 4, [128; 3]), (27, 3, [60; 3])][defect];
            for i in 0..points {
                let (x, y) = if defect != 1 { (i * step, 0) } else { (i % 10, i / 10) };
                let at = ((top + 5 + y) * 1280 + left + 5 + x) * 4;
                before.bgra[at..at + 3].copy_from_slice(&colour);
            }
        } else {
            let (left, top) = (0..656)
                .step_by(16)
                .flat_map(|y| (0..1216).step_by(16).map(move |x| (x, y)))
                .max_by_key(|(x, y)| (0..256).filter(|i| lit(&before, x + i % 16 * 4, y + i / 16 * 4)).count())
                .unwrap();
            for i in 0..64 * 64 {
                let at = ((top + i / 64) * 1280 + left + i % 64) * 4 + 1;
                after.bgra[at] = (f32::from(after.bgra[at]) * 0.95).round() as u8;
            }
        }
        self.add(&before, &after)
    }
}

/// Laboratory only: raw frames of the original and of the shared program.
#[test]
fn lab_clip_frames() {
    let (Ok(clip), Ok(dir)) = (std::env::var("LAB_CLIP"), std::env::var("LAB_DUMP")) else {
        return;
    };
    let (name, palette, follow, zoom, phase) = match clip.as_str() {
        "1" => ("Heighway dragon", Palette::FireMolten, Follow::Center, 32., 320.),
        "2" => ("Trefoil", Palette::FireMolten, Follow::Chase, 64., 320.),
        "3" => ("Rose", Palette::FireMolten, Follow::Orbit, 1., 20333.7),
        "4" => ("Trefoil", Palette::ElectricLightning, Follow::Center, 6., 20333.7),
        "5" => ("Sin-Cos Map", Palette::FireMolten, Follow::Chase, 64., 320.),
        _ => panic!("unknown clip"),
    };
    let lab = Lab::new([1280, 720]).unwrap();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let mut original = lab.original(&scene);
    let curve = curve(name);
    let mut camera = Camera::default();
    camera.set_follow(follow);
    camera.capture_zoom(zoom);
    camera.phase = phase;
    let mut files =
        ["original", "special"].map(|s| std::fs::File::create(format!("{dir}/{s}.raw")).unwrap());
    for frame in 1..=300 {
        camera.advance(1. / 60., true);
        lab.prepare_camera(
            &mut scene,
            &curve,
            1,
            &mut camera,
            palette,
            PointEffect::Comet,
            frame as f32 / 60.,
        );
        let before = lab.original_image(&mut scene, &mut original);
        // The shared program: with LAB_INVARIANT it has the error of 885b584.
        scene.specialized_enabled = false;
        let after = lab.image(&scene);
        for (file, image) in files.iter_mut().zip([before, after]) {
            std::io::Write::write_all(file, &image).unwrap();
        }
    }
}
