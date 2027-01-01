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
        self.read_once(buffer);
        self.read_once(buffer)
    }
    fn read_once(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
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
        self.image_with(|enc| self.draw(enc, scene, None))
    }
    fn image_with(&self, draw: impl FnOnce(&mut wgpu::CommandEncoder)) -> Vec<u8> {
        let row = (self.size[0] * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * self.size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        draw(&mut enc);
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
        let submission = self.queue.submit(Some(enc.finish()));
        self.device
            .poll(wgpu::Maintain::WaitForSubmissionIndex(submission));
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
        scene.prepare_context_pipeline(&self.device, curve);
        scene.prepare_electric_pipeline(&self.device, palette);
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
        ["vs"].map(|vertex| {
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
        if scene.specialized_key().is_none() {
            assert!(scene.specialized_ribbon().is_none());
            return;
        }
        scene.poll_specialized_ribbon(&self.device);
        while scene.specialized_ribbon().is_none() {
            assert!(Instant::now() < deadline, "no specialized ribbon program");
            std::thread::sleep(Duration::from_millis(2));
            scene.poll_specialized_ribbon(&self.device);
        }
    }
}
/// The direct and the compact pipeline of the renderer before specialization.
type Original = [wgpu::RenderPipeline; 1];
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
    if scene.attractor.is_some() {
        return None;
    }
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
    // Keep the retired renderer fallback covered without listing it in the product.
    for palette in Palette::ALL.into_iter().chain([Palette::ElectricGap]) {
        let look = (palette.material_id() as u8, palette == Palette::Garland);
        if !keys.contains(&look) {
            keys.push(look);
        }
        cases.extend(VIEWS.map(|view| (palette, view)));
    }
    assert_eq!(
        keys.len(),
        20,
        "18 original materials, Garland and retired internal Gap fallback"
    );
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
            if let Some(key) = scene.specialized_key() {
                assert_ne!(palette, Palette::ElectricGap);
                if !vertex_programs.contains(&key.compact) {
                    vertex_programs.push(key.compact);
                }
            } else {
                assert_eq!(palette, Palette::ElectricGap);
                assert!(scene.specialized_ribbon().is_none());
                assert_eq!(
                    images[0].bgra, images[1].bgra,
                    "Gap original/shared fallback"
                );
                assert_eq!(
                    images[0].bgra, images[2].bgra,
                    "Gap original/candidate fallback"
                );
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
fn new_pipelines_fall_back_without_reusing_a_stale_ribbon() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let mut original = lab.original(&scene);
    let trefoil = curve("Trefoil");
    let cloud = curve("Changing Attractor");
    lab.prepare(
        &mut scene,
        &trefoil,
        1,
        Follow::Orbit,
        1.,
        Palette::Gold,
        PointEffect::Comet,
    );
    lab.specialize(&mut scene);
    assert!(scene.specialized_ribbon().is_some());
    let mut check = Check::default();
    let images = lab.compare(&mut scene, &mut original);
    check.add("Gold before fallback".into(), &images);
    check.cut();
    lab.prepare(
        &mut scene,
        &trefoil,
        1,
        Follow::Orbit,
        1.,
        Palette::ElectricGap,
        PointEffect::ChristmasStar,
    );
    assert!(scene.electric.is_some());
    assert!(scene.specialized_key().is_none());
    let images = lab.compare(&mut scene, &mut original);
    assert_eq!(images[0].bgra, images[1].bgra);
    assert_eq!(images[0].bgra, images[2].bgra);
    check.add("Electric Gap fallback".into(), &images);
    check.cut();
    lab.prepare(
        &mut scene,
        &cloud,
        2,
        Follow::Center,
        1.65,
        Palette::Gold,
        PointEffect::Comet,
    );
    assert!(scene.attractor.is_some());
    assert!(scene.specialized_key().is_none());
    let images = lab.compare(&mut scene, &mut original);
    assert_eq!(images[0].bgra, images[1].bgra);
    assert_eq!(images[0].bgra, images[2].bgra);
    check.add("Changing Attractor fallback".into(), &images);
    check.cut();
    lab.prepare(
        &mut scene,
        &trefoil,
        3,
        Follow::Orbit,
        1.,
        Palette::Gold,
        PointEffect::Comet,
    );
    assert!(scene.attractor.is_none());
    assert!(scene.electric.is_none());
    assert!(scene.specialized_ribbon().is_some());
    let images = lab.compare(&mut scene, &mut original);
    check.add("Restored Gold specialization".into(), &images);
    check.finish(&lab, "new pipeline fallback");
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
fn tree_clock_does_not_crop_zoomed_scene() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let curve = curve("Christmas tree");
    for (follow, zoom) in [
        (Follow::Orbit, 16.),
        (Follow::Center, 16.),
        (Follow::Chase, 16.),
        (Follow::Center, 64.),
        (Follow::Chase, 64.),
    ] {
        let mut images = Vec::new();
        for clock in [false, true] {
            scene.set_new_year(clock, false, None);
            lab.prepare(
                &mut scene,
                &curve,
                1,
                follow,
                zoom,
                Palette::Garland,
                PointEffect::ChristmasStar,
            );
            // Compare the actual ribbon with no UI, ambient stars, or evolving
            // particle history. The clock itself is painted in egui.
            scene.ambient_count = 0;
            scene.head_count = 0;
            scene.specialized_enabled = false;
            let shared = lab.image(&scene);
            assert!(
                shared
                    .chunks_exact(4)
                    .any(|p| p[0..3].iter().any(|&v| v > 4)),
                "empty {follow:?} {zoom}x ribbon"
            );
            lab.specialize(&mut scene);
            images.push([shared, lab.image(&scene)]);
        }
        // Old viewport cropping changes positions and cuts the ribbon at
        // internal screen edges; the clock must not alter either draw path
        // at tracking magnifications.
        assert!(
            images[0] == images[1],
            "Tree clock changed physical ribbon coverage at {follow:?} {zoom}x"
        );
    }
}

#[test]
fn tree_clock_does_not_crop_zoomed_auto_flight() {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    scene.prepare_auto_capture(&lab.device);
    let curve = curve("Christmas tree");
    let mut images = Vec::new();
    for clock in [false, true] {
        let mut camera = Camera::default();
        camera.capture_zoom(16.);
        camera.set_auto_interval(5);
        camera.enable_auto_tracking();
        for _ in 0..55 {
            camera.advance(0.1, true);
        }
        scene.set_new_year(clock, false, None);
        lab.prepare_camera(
            &mut scene,
            &curve,
            1,
            &mut camera,
            Palette::Garland,
            PointEffect::ChristmasStar,
            5.5,
        );
        assert!(scene.transition_active && camera.zoom >= 16.);
        scene.ambient_count = 0;
        scene.head_count = 0;
        let image = lab.image(&scene);
        assert!(image
            .chunks_exact(4)
            .any(|p| p[0..3].iter().any(|&v| v > 4)));
        images.push(image);
    }
    assert!(images[0] == images[1], "Tree clock cropped an Auto flight");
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
fn moving_thin_ribbon_preserves_linear_light() {
    let Some(lab) = Lab::new([64, 64]) else {
        return;
    };
    let scene = SceneGpu::new(&lab.device, FORMAT);
    // Isolate a straight, constant-width cross-section of the actual fragment
    // shader. The quad uses the ordinary ribbon width; only its subpixel
    // displacement and freshness change. No camera, points or overlap.
    let shader = lab
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Subpixel ribbon fixture"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("trefoil.wgsl"),
                    r#"
@vertex
fn stripe(@builtin(vertex_index) i:u32)->VertexOut {
    let endpoint=select(-1.0,1.0,i==1u||i==2u||i==4u);
    let side=select(-1.0,1.0,i==2u||i==4u||i==5u);
    let fresh=p.focus.y;
    let fade=pow(fresh,1.5);
    let radius=max(12.0*fade,1.2*fade+2.4);
    var out:VertexOut;
    out.pos=vec4<f32>(endpoint,(side*radius+p.focus.x)*2.0/p.scene.z,0.5,1.0);
    out.uv=vec2<f32>(side,0.0);
    out.freshness=fresh;out.depth=-0.6;out.spot=0.0;
    out.kind=0u;out.radius=radius;out.camera_z=1.3;
    return out;
}
"#,
                )
                .into(),
            ),
        });
    let pipeline = ribbon_pipeline(
        &lab.device,
        &scene.pipeline_layout,
        [&shader; 2],
        FORMAT,
        "Subpixel ribbon fixture",
        "stripe",
    );
    let linear = |v: u8| {
        let x = f64::from(v) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    for fade in [0.5_f32, 0.7, 0.85, 1.0] {
        let mut light = Vec::new();
        for phase in 0..16 {
            let mut params: Params = bytemuck::Zeroable::zeroed();
            params.scene = [0., 64., 64., 1.];
            params.focus = [phase as f32 / 16., fade.powf(2. / 3.), 0., 0.];
            params.tint = [0.7, 0.7, 0.7, 0.];
            lab.queue
                .write_buffer(&scene.uniforms, 0, bytemuck::bytes_of(&params));
            let image = lab.image_with(|enc| {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &lab.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &lab.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &scene.bind, &[]);
                pass.draw(0..6, 0..1);
            });
            light.push(image.chunks_exact(4).map(|p| linear(p[1])).sum::<f64>() / 64.);
        }
        let mean = light.iter().sum::<f64>() / light.len() as f64;
        let span = (light.iter().copied().fold(0., f64::max)
            - light.iter().copied().fold(f64::INFINITY, f64::min))
            / mean;
        eprintln!("SUBPIXEL fade={fade} linear_mean={mean:.6} span={span:.4}");
        assert!(
            mean > 0.01 && span <= 0.08,
            "fade={fade}: linear light varies by {:.1}%",
            span * 100.
        );
    }
}

#[test]
fn optical_materials_resist_subpixel_aliasing() {
    let Some(lab) = Lab::new([64, 64]) else {
        return;
    };
    let scene = SceneGpu::new(&lab.device, FORMAT);
    // Isolate a straight, constant-width cross-section of the actual fragment
    // shader. The quad uses the ordinary ribbon width; only its subpixel
    // displacement and freshness change. No camera, points or overlap.
    let shader = lab
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Optical subpixel ribbon fixture"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("trefoil.wgsl"),
                    r#"
@vertex
fn stripe(@builtin(vertex_index) i:u32)->VertexOut {
    let endpoint=select(-1.0,1.0,i==1u||i==2u||i==4u);
    let side=select(-1.0,1.0,i==2u||i==4u||i==5u);
    let fresh=p.focus.y;
    let fade=pow(fresh,1.5);
    let radius=max(12.0*fade,1.2*fade+2.4);
    var out:VertexOut;
    out.pos=vec4<f32>(endpoint,(side*radius+p.focus.x)*2.0/p.scene.z,0.5,1.0);
    out.uv=vec2<f32>(side,0.0);
    out.freshness=fresh;out.depth=0.0;out.spot=p.focus.z;
    out.kind=0u;out.radius=radius;out.camera_z=1.3;
    return out;
}
"#,
                )
                .into(),
            ),
        });
    let pipeline = ribbon_pipeline(
        &lab.device,
        &scene.pipeline_layout,
        [&shader; 2],
        FORMAT,
        "Optical subpixel ribbon fixture",
        "stripe",
    );
    let linear = |v: u8| {
        let x = f64::from(v) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut failures = Vec::new();
    // Two studio/phase positions per material: not just the brightest stripe.
    for (material, phase, label) in [
        (6., 0., "Chrome-key"),
        (6., 40., "Chrome-half"),
        (6., 0., "Chrome-close-key"),
        (6., 120., "Chrome-close-dark"),
        (6., 120., "Chrome-dark"),
        (12., -1.80, "Caustic-key"),
        (12., -1.62, "Caustic-mid"),
        (12., -1.92, "Caustic-holdout1"),
        (12., -1.48, "Caustic-holdout2"),
        (12., -0.7692308, "Caustic-bead"),
        (13., -1.80, "Current-key"),
        (13., -1.62, "Current-mid"),
        (13., -1.92, "Current-holdout1"),
        (13., -1.48, "Current-holdout2"),
        (13., -0.7692308, "Current-bead"),
    ] {
        for fade in [0.5_f32, 0.7, 0.75, 0.85, 1.0] {
            let mut light = Vec::new();
            let mut cvs = Vec::new();
            for shift in 0..16 {
                let mut params: Params = bytemuck::Zeroable::zeroed();
                params.scene = [0., 64., 64., 1.];
                let fresh = fade.powf(2. / 3.);
                params.focus = [shift as f32 / 16., fresh, phase, 0.];
                params.geometry[3] = material;
                if label.starts_with("Chrome-close") {
                    params.scene[3] = 32.;
                    params.camera[2] = 1.;
                }
                if material >= 12. {
                    params.right[3] = ((1. - fresh) * 110. - phase) / 0.105;
                }
                params.tint = [0.7, 0.7, 0.7, 0.];
                lab.queue
                    .write_buffer(&scene.uniforms, 0, bytemuck::bytes_of(&params));
                let image = lab.image_with(|enc| {
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: None,
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &lab.view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &lab.depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &scene.bind, &[]);
                    pass.draw(0..6, 0..1);
                });
                light.push(
                    image
                        .chunks_exact(4)
                        .map(|p| linear(p[0]) + linear(p[1]) + linear(p[2]))
                        .sum::<f64>()
                        / 64.,
                );
                // Measure encoded luminance variation across the same physical
                // ribbon interval in every revision; never select pixels by
                // their brightness. Average std/mean over all 16 offsets.
                let radius = (12. * fade).max(1.2 * fade + 2.4);
                let pixels: Vec<f64> = (0..64)
                    .filter(|&y| ((31.5 - y as f32) - shift as f32 / 16.).abs() <= radius)
                    .map(|y| {
                        let p = &image[(y * 64 + 32) * 4..];
                        0.2126 * f64::from(p[0])
                            + 0.7152 * f64::from(p[1])
                            + 0.0722 * f64::from(p[2])
                    })
                    .collect();
                let mu = pixels.iter().sum::<f64>() / pixels.len() as f64;
                cvs.push(
                    (pixels.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / pixels.len() as f64)
                        .sqrt()
                        / mu.max(1e-10),
                );
                if material == 6. && fade == 1. && shift == 8 {
                    // The center lies on a pixel center at this shift; sample the
                    // two bright bands on opposite sides in an unchanged quad.
                    let sample = |y: usize| f64::from(image[(y * 64 + 32) * 4]);
                    let center = sample(31);
                    let left = (26..31).map(sample).fold(0., f64::max);
                    let right = (32..37).map(sample).fold(0., f64::max);
                    let ratio = center / left.min(right).max(1.);
                    eprintln!("OPTICAL_CONTRAST {label}: center={center} peaks={left}/{right} ratio={ratio:.4}");
                    if ratio > 0.50 {
                        failures.push(format!("{label}: dark interval {ratio:.3}"));
                    }
                }
            }
            let mean = light.iter().sum::<f64>() / light.len() as f64;
            let span = (light.iter().copied().fold(0., f64::max)
                - light.iter().copied().fold(f64::INFINITY, f64::min))
                / mean;
            let cv = cvs.iter().sum::<f64>() / cvs.len() as f64;
            eprintln!(
                "OPTICAL {label} fade={fade} linear_mean={mean:.6} span={span:.4} cv={cv:.6}"
            );
            // Visual tradeoff approved for investigation in #80: a deliberately
            // sharper band can vary more than the previously blurred fixture.
            // These are picture-test limits, not resource policy or a claim of
            // perceptual invisibility. See the exact baseline receipt.
            let span_limit = if material == 13. { 0.35 } else { 0.40 };
            if mean < 0.01 || span > span_limit {
                failures.push(format!(
                    "{label} fade {fade}: variation {:.1}%",
                    span * 100.
                ));
            }
            // Baseline values are from #184 (773f549b), exact same shader
            // fixture, fixed interval and shifts. Do not derive them from the
            // candidate. Preserve at least 85% of water contrast and at least
            // 90% of bright Chrome linear stripe energy at fades .75-1.
            if fade >= 0.75 {
                let index = if fade == 0.75 {
                    0
                } else if fade == 0.85 {
                    1
                } else {
                    2
                };
                if material >= 12. {
                    let baseline: [f64; 3] = match label {
                        "Caustic-key" => [1.281617, 1.305915, 1.264152],
                        "Caustic-mid" => [1.746378, 1.759102, 1.611780],
                        "Caustic-holdout1" => [1.692393, 1.635346, 1.493248],
                        "Caustic-holdout2" => [2.105258, 2.035516, 1.848751],
                        "Caustic-bead" => [1.541107, 1.525109, 1.209242],
                        "Current-key" => [1.338363, 1.728524, 1.326267],
                        "Current-mid" => [1.140580, 1.392709, 1.266171],
                        "Current-holdout1" => [1.158792, 1.014281, 1.066437],
                        "Current-holdout2" => [1.276826, 1.210127, 1.125084],
                        "Current-bead" => [1.315867, 1.025330, 0.924819],
                        _ => unreachable!(),
                    };
                    if cv < 0.85 * baseline[index] {
                        failures.push(format!(
                            "{label} fade {fade}: water contrast {cv:.3} < 85% of #184 ({:.3})",
                            baseline[index]
                        ));
                    }
                } else {
                    let baseline: Option<[f64; 3]> = match label {
                        "Chrome-key" => Some([1.091217, 1.832741, 3.153289]),
                        "Chrome-half" => Some([0.486211, 0.782459, 1.492868]),
                        "Chrome-close-key" => Some([3.166185, 4.020817, 5.336672]),
                        _ => None,
                    };
                    if let Some(baseline) = baseline {
                        if mean < 0.90 * baseline[index] {
                            failures.push(format!("{label} fade {fade}: bright Chrome energy {mean:.3} < 90% of #184 ({:.3})", baseline[index]));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
