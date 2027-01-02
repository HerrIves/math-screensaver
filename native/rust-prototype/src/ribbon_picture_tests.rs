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

/// A tapered straight strip must keep its bright core on the actual centreline.
/// Use the production vertex output encoding and fragment shader, replacing
/// only the positions/width/freshness with a deterministic 12px -> 2px quad.
/// The old normalized-side interpolation peaks five pixels off the centre
/// where the diagonal joins the triangles.
#[test]
fn tapered_ribbon_core_follows_straight_centerline() {
    let Some(lab) = Lab::new([256, 128]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    lab.prepare(
        &mut scene,
        &curve("Trefoil"),
        1,
        Follow::Orbit,
        1.,
        Palette::Blue,
        PointEffect::Comet,
    );
    scene.specialized_enabled = false;
    scene.packed_enabled = false;
    scene.indexed_enabled = false;
    scene.ranges = vec![1..2];
    scene.ambient_count = 0;
    scene.head_count = 0;

    let mut source = include_str!("trefoil.wgsl").to_owned();
    for (before, after) in [
        (
            "let freshness=clamp(1.0-(p.scene.x-q)/history_span(),0.0,1.0);",
            "let freshness=0.9;",
        ),
        (
            "let radius=width;",
            "width=mix(12.0,2.0,endpoint); let radius=width;",
        ),
        (
            "out.pos=clip(v,normal*side*width*pixel());",
            "out.pos=vec4<f32>(mix(-0.75,0.75,endpoint),side*width*pixel().y,0.5,1.0);",
        ),
    ] {
        assert_eq!(source.matches(before).count(), 1);
        source = source.replace(before, after);
    }
    let shader = lab
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Tapered ribbon centreline regression fixture"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    let pipeline = ribbon_pipeline(
        &lab.device,
        &scene.pipeline_layout,
        [&shader; 2],
        FORMAT,
        "Tapered ribbon",
        "vs",
    );
    scene.core = pipeline;
    let image = lab.image(&scene);
    let stride = (lab.size[0] as usize * 4).next_multiple_of(256);
    for x in (48..208).step_by(8) {
        let light = |y: usize| {
            let at = y * stride + x * 4;
            u32::from(image[at]) + u32::from(image[at + 1]) + u32::from(image[at + 2])
        };
        let row = (48..80).max_by_key(|&y| light(y)).unwrap();
        assert!(
            light(row) > 40,
            "fixture must have a visible ribbon at x={x}"
        );
        assert!(
            (63..=64).contains(&row),
            "brightest pixel at ({x}, {row}), should be on row 63 or 64"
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
    out.uv=vec2<f32>(side*radius,0.0);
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

/// Reconstruct the previous expression from the actual shader generator,
/// checking every anchor before changing it. Specialized shaders have one
/// material constant in place of the shared uniform.
fn restore_fire_reference(source: &str, expressions: &[(&str, &str)]) -> String {
    let mut reference = source.replace("\r\n", "\n");
    let specialized = reference.contains("const RIBBON_MATERIAL:");
    for (optimized, original) in expressions {
        let translate = |text: &str| {
            if specialized {
                text.replace("p.geometry.w", "RIBBON_MATERIAL")
            } else {
                text.to_owned()
            }
        };
        let optimized = translate(optimized);
        let original = translate(original);
        assert_eq!(reference.matches(&optimized).count(), 1);
        reference = reference.replace(&optimized, &original);
    }
    reference
}

/// The exact expressions before the Molten guard elimination (8d4c4756).
fn reference_before_molten(source: &str) -> String {
    restore_fire_reference(
        source,
        &[
            (
                r#"    // an average instead of blinking when crossing the pixel grid.
    let x=d/v.radius;
    let edge=1.0-smoothstep(0.76,1.0,abs(x));
"#,
                r#"    // an average instead of blinking when crossing the pixel grid.
    let x=v.uv.x/max(v.radius,0.00001);
    let edge=1.0-smoothstep(0.76,1.0,abs(x));
"#,
            ),
            (
                r#"    var fire_footprint=0.0;
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        // Ember's filter saturates at .14/.48, Molten's at .22/8 and 1.35/8.
        // Neither old footprint clamp can affect either saturated filter.
        fire_footprint=fwidth(v.freshness)*215.0*p.scene.w;
    }
"#,
                r#"    var fire_footprint=0.0;
    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        let footprint=fwidth(v.freshness)*215.0*p.scene.w;
        // Ember's smoothstep(0.14, 0.48, ...) already saturates before
        // either clamp limit; retain the old mapping for Molten.
        fire_footprint=select(clamp(footprint,0.001,0.5),footprint,p.geometry.w==10.0);
    }
"#,
            ),
            (
                r#"    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        let material=shade_physical_fire(v,age,fade,near_visibility,fire_footprint);
        // Each nonnegative Fire RGB term has red >= green >= blue;
        // red is therefore the exact maximum for both materials.
        if material.r<0.002{discard;}
"#,
                r#"    if p.geometry.w==10.0 || p.geometry.w==11.0 {
        let material=shade_physical_fire(v,age,fade,near_visibility,fire_footprint);
        // Every Ember RGB term is nonnegative, with red >= green >= blue.
        // The red channel is therefore the exact maximum. Molten retains
        // its original three-channel test.
        if p.geometry.w==10.0 {
            if material.r<0.002{discard;}
        } else if max(max(material.r,material.g),material.b)<0.002{discard;}
"#,
            ),
        ],
    )
}

/// The preceding Ember test must still compare the actual pre-Ember
/// expressions (ce9b57fe), not a hybrid of old Ember and optimized Molten.
fn reference_before_ember(source: &str) -> String {
    restore_fire_reference(
        &reference_before_molten(source),
        &[
            (
                r#"fn shade_physical_fire(v:VertexOut, age:f32, fade:f32, near_visibility:f32, fire_footprint:f32)->vec3<f32>{
"#,
                r#"fn shade_physical_fire(v:VertexOut, age:f32, fade:f32, near_visibility:f32, fire_footprint:f32)->vec3<f32>{
    let x=v.uv.x/max(v.radius,0.00001);
"#,
            ),
            (
                r#"    let life=smoothstep(0.075,0.24,v.freshness)*sqrt(fade)*near_visibility;
"#,
                r#"    let life=smoothstep(0.075,0.24,v.freshness)*sqrt(fade)*near_visibility;
    let edge=1.0-smoothstep(0.76,1.0,abs(x));
"#,
            ),
            (
                r#"    if p.geometry.w==10.0 {
        // A visible Fire ribbon radius is >= 4.2 * 0.14 = 0.588 px:
        // both endpoint widths obey the bound, and clipped, fully hidden
        // primitives never rasterize. The old 0.00001 guard cannot bind.
        let x=d/v.radius;
        let edge=1.0-smoothstep(0.76,1.0,abs(x));
"#,
                r#"    if p.geometry.w==10.0 {
"#,
            ),
            (
                r#"        // Pulse is nonnegative, so each Ember tongue width is already
        // above flame_shape's 0.07 guard (minima .14, .08, .23).
        let fold=(1.0-smoothstep(0.1,1.0,abs(x-rise)/(0.14+0.46*pulse)))*pulse;
        let lick=(1.0-smoothstep(0.1,1.0,abs(x-rise*1.46)/(0.08+0.15*pulse)))*(0.21+0.79*pulse);
        let mantle=1.0-smoothstep(0.1,1.0,abs(x-rise*0.64)/(0.23+0.43*pulse));
"#,
                r#"        let fold=flame_shape(x,rise,0.14+0.46*pulse)*pulse;
        let lick=flame_shape(x,rise*1.46,0.08+0.15*pulse)*(0.21+0.79*pulse);
        let mantle=flame_shape(x,rise*0.64,0.23+0.43*pulse);
"#,
            ),
            (
                r#"    // an average instead of blinking when crossing the pixel grid.
    let x=v.uv.x/max(v.radius,0.00001);
    let edge=1.0-smoothstep(0.76,1.0,abs(x));
"#,
                r#"    // an average instead of blinking when crossing the pixel grid.
"#,
            ),
            (
                r#"        let footprint=fwidth(v.freshness)*215.0*p.scene.w;
        // Ember's smoothstep(0.14, 0.48, ...) already saturates before
        // either clamp limit; retain the old mapping for Molten.
        fire_footprint=select(clamp(footprint,0.001,0.5),footprint,p.geometry.w==10.0);
"#,
                r#"        fire_footprint=clamp(fwidth(v.freshness)*215.0*p.scene.w,0.001,0.5);
"#,
            ),
            (
                r#"        // Every Ember RGB term is nonnegative, with red >= green >= blue.
        // The red channel is therefore the exact maximum. Molten retains
        // its original three-channel test.
        if p.geometry.w==10.0 {
            if material.r<0.002{discard;}
        } else if max(max(material.r,material.g),material.b)<0.002{discard;}
"#,
                r#"        if max(max(material.r,material.g),material.b)<0.002{discard;}
"#,
            ),
        ],
    )
}

/// Compare actual same-backend reference images with unchanged strict byte
/// equality, using the existing shared, specialized and transition generators.
fn compare_fire_reference(
    label: &str,
    reference: fn(&str) -> String,
    cases: &[(&str, Follow, f32, Palette)],
    flight_palette: Palette,
    flights: &[(u32, Follow)],
) {
    let Some(lab) = Lab::new([1280, 720]) else {
        return;
    };
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let reference_module = |label, source: String| {
        lab.device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
    };
    let vertex_and_fragment =
        reference_module("Fire reference", reference(include_str!("trefoil.wgsl")));
    let mut reference_core = ribbon_pipeline(
        &lab.device,
        &scene.pipeline_layout,
        [&vertex_and_fragment; 2],
        FORMAT,
        "Fire reference core",
        "vs",
    );
    let mut reference_cache = RibbonCache::new();
    let mut frames = 0;
    let mut paths = std::collections::BTreeSet::new();
    for &(name, follow, zoom, palette) in cases {
        let curve = curve(name);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = 320.;
        if name == "Sin-Cos Map" {
            camera.view = crate::camera::View::Yz;
        }
        for frame in 1..=3 {
            camera.advance(1. / 60., true);
            lab.prepare_camera(
                &mut scene,
                &curve,
                frames + 1,
                &mut camera,
                palette,
                PointEffect::Comet,
                frame as f32 / 60.,
            );
            let path = draw_path(&scene).expect("nonempty steady ribbon geometry");
            paths.insert(path);
            scene.specialized_enabled = false;
            let shared = lab.image(&scene);
            assert!(
                shared
                    .chunks_exact(4)
                    .any(|p| p[0..3].iter().any(|&v| v > 4)),
                "empty {label} {name} {palette:?} {follow:?} {path}"
            );
            std::mem::swap(&mut scene.core, &mut reference_core);
            let expected = lab.image(&scene);
            std::mem::swap(&mut scene.core, &mut reference_core);
            assert!(
                shared == expected,
                "{label} reference shared image changed: {name} {palette:?} {follow:?} {path} frame {frame}"
            );

            lab.specialize(&mut scene);
            assert!(scene.specialized_ribbon().is_some());
            let key = scene.specialized_key().expect("specialized material");
            let specialized = lab.image(&scene);
            std::mem::swap(&mut scene.core, &mut reference_core);
            std::mem::swap(&mut scene.specialized, &mut reference_cache);
            scene.specialized.poll(key, Instant::now(), |key| {
                let module = reference_module(
                    "Fire reference specialization",
                    reference(&ribbon_program::source(key, is_vulkan(&lab.device))),
                );
                let pipeline = ribbon_pipeline(
                    &lab.device,
                    &scene.pipeline_layout,
                    [&vertex_and_fragment, &module],
                    FORMAT,
                    "Fire reference specialized",
                    if key.compact { "compact_vs" } else { "vs" },
                );
                let (tx, rx) = mpsc::channel();
                tx.send(pipeline).unwrap();
                Ok(rx)
            });
            scene.specialized.poll(key, Instant::now(), |_| {
                unreachable!("reference channel already filled")
            });
            assert!(scene.specialized_ribbon().is_some());
            let expected = lab.image(&scene);
            std::mem::swap(&mut scene.specialized, &mut reference_cache);
            std::mem::swap(&mut scene.core, &mut reference_core);
            assert!(
                specialized == expected,
                "{label} reference specialized image changed: {name} {palette:?} {follow:?} {path} frame {frame}"
            );
        }
        frames += 1;
    }

    scene.prepare_auto_capture(&lab.device);
    let reference_transition = reference_module(
        "Fire reference camera transition",
        reference(&transition_program::source()),
    );
    let mut reference_transition = (
        ribbon_pipeline(
            &lab.device,
            &scene.pipeline_layout,
            [&reference_transition; 2],
            FORMAT,
            "Fire reference flight",
            "vs",
        ),
        ribbon_pipeline(
            &lab.device,
            &scene.pipeline_layout,
            [&reference_transition; 2],
            FORMAT,
            "Fire reference compact flight",
            "compact_vs",
        ),
    );
    let curve = curve("Trefoil");
    for &(steps, target) in flights {
        let mut camera = Camera::default();
        camera.capture_zoom(16.);
        camera.set_auto_interval(5);
        camera.enable_auto_tracking();
        for _ in 0..steps {
            camera.advance(0.1, true);
        }
        assert_eq!(camera.follow, target);
        for i in 0..3 {
            camera.advance(1. / 60., true);
            lab.prepare_camera(
                &mut scene,
                &curve,
                frames + 1,
                &mut camera,
                flight_palette,
                PointEffect::Comet,
                steps as f32 / 10. + i as f32 / 60.,
            );
            assert!(scene.transition_active);
            scene.specialized_enabled = true;
            scene.poll_specialized_ribbon(&lab.device);
            assert!(scene.specialized_ribbon().is_none());
            let path = draw_path(&scene).expect("nonempty flight ribbon geometry");
            paths.insert(path);
            // A visible ribbon must not be hidden by particles/ambient stars.
            // Trefoil has no separate static context geometry.
            scene.ambient_count = 0;
            scene.head_count = 0;
            assert!(scene.context_ranges.is_empty());
            let actual = lab.image(&scene);
            assert!(
                actual
                    .chunks_exact(4)
                    .any(|p| p[0..3].iter().any(|&v| v > 4)),
                "empty {label} {target:?} flight ribbon"
            );
            std::mem::swap(
                scene.transition_core.as_mut().unwrap(),
                &mut reference_transition,
            );
            let expected = lab.image(&scene);
            std::mem::swap(
                scene.transition_core.as_mut().unwrap(),
                &mut reference_transition,
            );
            assert!(
                actual == expected,
                "{label} reference flight image changed {target:?} {path} frame {i}"
            );
        }
    }
    eprintln!(
        "Reference {label}: {} steady shared/specialized and {} flight images are byte-identical; paths {paths:?}",
        frames * 3 * 2,
        flights.len() * 3
    );
}

#[test]
fn fire_ember_optimization_matches_reference() {
    compare_fire_reference(
        "Fire Ember",
        reference_before_ember,
        &[
            ("Trefoil", Follow::Orbit, 1., Palette::FireEmber),
            ("Rose", Follow::Orbit, 1., Palette::FireEmber),
            ("Heighway dragon", Follow::Center, 32., Palette::FireEmber),
            ("Trefoil", Follow::Chase, 64., Palette::FireEmber),
            ("Sin-Cos Map", Follow::Orbit, 1., Palette::FireEmber),
            ("Christmas tree", Follow::Chase, 3., Palette::FireEmber),
            ("Trefoil", Follow::Orbit, 1., Palette::FireMolten),
            ("Trefoil", Follow::Orbit, 1., Palette::Gold),
            ("Trefoil", Follow::Orbit, 1., Palette::WaterCaustic),
        ],
        Palette::FireEmber,
        &[(55, Follow::Center)],
    );
}

#[test]
fn fire_molten_optimization_matches_reference() {
    compare_fire_reference(
        "Fire Molten",
        reference_before_molten,
        &[
            ("Trefoil", Follow::Orbit, 1., Palette::FireMolten),
            ("Rose", Follow::Orbit, 1., Palette::FireMolten),
            ("Heighway dragon", Follow::Center, 32., Palette::FireMolten),
            ("Trefoil", Follow::Chase, 64., Palette::FireMolten),
            ("Sin-Cos Map", Follow::Orbit, 1., Palette::FireMolten),
            ("Christmas tree", Follow::Chase, 3., Palette::FireMolten),
            ("Trefoil", Follow::Orbit, 1., Palette::FireEmber),
            ("Trefoil", Follow::Orbit, 1., Palette::Gold),
            ("Trefoil", Follow::Orbit, 1., Palette::WaterCaustic),
        ],
        Palette::FireMolten,
        &[(55, Follow::Center), (105, Follow::Chase)],
    );
}
