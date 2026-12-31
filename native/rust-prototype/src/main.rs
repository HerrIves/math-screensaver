#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]
mod app;
mod blackout;
mod build_info;
mod camera;
mod curve;
mod fonts;
mod gpu;
mod holiday;
mod host;
mod load;
mod load_panel;
mod math_layout;
mod storage;
mod tour;
mod train_art;
mod train_clock;

use app::App;
use camera::{Camera, Follow};
use gpu::{Renderer, Viewport};
use host::{ExperimentFps, Mode};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

fn capture(
    app: &mut App,
    path: &Path,
    frames: u32,
    [w, h]: [u32; 2],
    idle: Option<f64>,
    local_time: holiday::LocalTime,
    holiday_preview: bool,
    train_age: Option<f32>,
    capture_hz: u32,
    backend: gpu::BackendChoice,
    nvidia: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let instance = backend.instance()?;
    let adapter = pollster::block_on(backend.request_adapter(&instance, None, nvidia))?;
    eprintln!("Offscreen adapter: {:?}", adapter.get_info());
    let info = adapter.get_info();
    app.set_adapter(
        &backend.display_name(&info),
        load::AdapterKey::from_info(&info),
    );
    let (device, queue) = pollster::block_on(gpu::request_device(&adapter))?;
    let mut scene = gpu::SceneGpu::new(&device, format);
    scene.prepare_context_pipeline(&device, &app.curve);
    scene.prepare_electric_pipeline(
        &device,
        if app.curve.is_changing_attractor() {
            gpu::Palette::Gold
        } else {
            app.palette
        },
    );
    if app.camera.auto_tracking() && !app.curve.is_changing_attractor() {
        scene.prepare_auto_capture(&device);
    }
    let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);
    let depth = gpu::depth_texture(&device, w, h);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Offscreen capture"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let ctx = crate::fonts::context();
    App::apply_style(&ctx);
    // Give native egui Areas their initial sizing/fade frames while exercising the same GPU path.
    for i in 0..4 {
        app.update_holiday_capture(local_time, holiday_preview);
        app.update_train_capture(local_time, train_age);
        scene.prepare_attractor_preview(
            &device,
            &queue,
            &app.curve,
            app.revision,
            app.camera.speed(),
            0.,
        );
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(w as f32, h as f32),
                )),
                time: Some(i as f64 * 0.2 + if i == 3 { idle.unwrap_or(0.) } else { 0. }),
                ..Default::default()
            },
            |ctx| app.ui(ctx),
        );
        let vp = Viewport::for_scene(w, h, app.editor, app.focus, 1.);
        scene.set_particle_palette(app.particle_palette_matches());
        scene.set_new_year(
            app.holiday.active(),
            app.holiday.greeting_age().is_some(),
            app.holiday.age(),
        );
        scene.prepare(
            &queue,
            &app.curve,
            app.revision,
            &mut app.camera,
            app.palette,
            app.point_effect,
            vp,
            0.,
        );
        gpu::encode_frame(
            &device,
            &queue,
            &scene,
            &mut ui,
            &view,
            &depth,
            vp,
            &ctx,
            output,
            [w, h],
        );
    }
    for frame_index in 0..frames {
        if frame_index > 0 {
            let dt = 1. / capture_hz as f32;
            if app.experiment_fps == ExperimentFps::Current {
                app.camera.advance(dt, false);
            } else {
                advance_experiment(&mut app.camera, dt, false);
            }
            let elapsed = f64::from(frame_index) / f64::from(capture_hz);
            let current_time = local_time.advance(elapsed);
            app.update_holiday_capture(current_time, holiday_preview);
            app.update_train_capture(current_time, train_age.map(|age| age + elapsed as f32));
            scene.prepare_attractor_preview(
                &device,
                &queue,
                &app.curve,
                app.revision,
                app.camera.speed(),
                frame_index as f32 / capture_hz as f32,
            );
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(w as f32, h as f32),
                    )),
                    time: Some(
                        0.6 + idle.unwrap_or(0.) + f64::from(frame_index) / f64::from(capture_hz),
                    ),
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            );
            let vp = Viewport::for_scene(w, h, app.editor, app.focus, 1.);
            scene.set_particle_palette(app.particle_palette_matches());
            scene.set_new_year(
                app.holiday.active(),
                app.holiday.greeting_age().is_some(),
                app.holiday.age(),
            );
            scene.prepare(
                &queue,
                &app.curve,
                app.revision,
                &mut app.camera,
                app.palette,
                app.point_effect,
                vp,
                frame_index as f32 / capture_hz as f32,
            );
            gpu::encode_frame(
                &device,
                &queue,
                &scene,
                &mut ui,
                &view,
                &depth,
                vp,
                &ctx,
                output,
                [w, h],
            );
        }
        let bytes_per_row = w * 4;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Capture readback"),
            size: (bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(enc.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = sender.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        receiver.recv()??;
        let mapped = buffer.slice(..).get_mapped_range();
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let mut lit = 0usize;
        for rgba in mapped.chunks_exact(4) {
            if rgba[..3].iter().any(|&v| v > 8) {
                lit += 1
            }
            rgb.extend_from_slice(&rgba[..3]);
        }
        drop(mapped);
        buffer.unmap();
        if lit < 100 {
            return Err("Offscreen rendering produced no visible scene".into());
        }
        use std::io::Write;
        let path = if frames == 1 {
            path.to_owned()
        } else {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
            path.with_file_name(format!("{stem}-{frame_index:03}.ppm"))
        };
        let mut file = std::fs::File::create(&path)?;
        write!(file, "P6\n{w} {h}\n255\n")?;
        file.write_all(&rgb)?;
        eprintln!("Captured {lit} non-black pixels: {}", path.display());
    }
    Ok(())
}

fn next_orbit_deadline(deadline: Instant, now: Instant, interval: Duration) -> Instant {
    if now < deadline {
        return deadline;
    }
    let periods = now.duration_since(deadline).as_nanos() / interval.as_nanos() + 1;
    deadline + interval.saturating_mul(periods.min(u32::MAX as u128) as u32)
}
// Keep the absolute time grid, but skip a nearly due slot after a delayed
// experimental frame rather than render a catch-up burst.
fn next_experiment_deadline(deadline: Instant, now: Instant, interval: Duration) -> Instant {
    let next = next_orbit_deadline(deadline, now, interval);
    if next.duration_since(now) < interval / 2 {
        next + interval
    } else {
        next
    }
}
// Isolate presentation modes using an identical hard cap without catch-up.
fn consume_test_redraw(next: &mut Instant, now: Instant, interval: Duration) -> bool {
    if now < *next {
        return false;
    }
    *next = now + interval;
    true
}
// The normal camera already advances from elapsed time. The experiment keeps
// that speed across rates and subdivides occasional missed frames so its
// internal tracking clamp does not turn a missed presentation into slow motion.
fn advance_experiment(camera: &mut Camera, dt: f32, can_orbit: bool) {
    let mut remaining = dt.clamp(0., 0.5);
    while remaining > 0. {
        let step = remaining.min(0.05);
        camera.advance(step, can_orbit);
        remaining -= step;
    }
}
fn advance_playback(
    camera: &mut Camera,
    rate: ExperimentFps,
    dt: f32,
    can_orbit: bool,
    paused: bool,
) {
    if paused {
        return;
    }
    if rate == ExperimentFps::Current {
        camera.advance(dt, can_orbit);
    } else {
        advance_experiment(camera, dt, can_orbit);
    }
}
#[cfg(test)]
mod pacing_tests {
    use super::*;
    #[test]
    fn capped_presentation_test_never_catches_up() {
        let start = Instant::now();
        let period = Duration::from_secs_f64(1. / 60.);
        let mut next = start;
        let mut accepted = Vec::new();
        for ticks in 0..=240 {
            let now = start + Duration::from_secs_f64(ticks as f64 / 240.);
            if consume_test_redraw(&mut next, now, period) { accepted.push(now); }
        }
        assert!(accepted.len() <= 61 && accepted.len() >= 48);
        assert!(accepted.windows(2).all(|pair| pair[1].duration_since(pair[0]) >= period));
        let late = start + Duration::from_secs(2);
        assert!(consume_test_redraw(&mut next, late, period));
        assert!(!consume_test_redraw(&mut next, late + period / 2, period));
    }
    #[test]
    fn experiment_30fps_at_100hz_has_bounded_vblank_cadence() {
        let start = Instant::now();
        let interval = Duration::from_secs_f64(1. / 30.);
        let mut next = start;
        let mut presented = Vec::new();
        // Idealized 100 Hz presentation opportunities; this proves the
        // deadline policy, not actual driver/compositor presentation.
        for tick in 0..=100 {
            let now = start + Duration::from_millis(tick * 10);
            if now >= next {
                presented.push(now);
                next = next_experiment_deadline(next, now, interval);
            }
        }
        assert_eq!(presented.len(), 31);
        for pair in presented.windows(2) {
            let gap = pair[1].duration_since(pair[0]).as_millis();
            assert!(gap == 30 || gap == 40);
        }
        let late = start + Duration::from_millis(65);
        let next = next_experiment_deadline(start, late, interval);
        assert!(next.duration_since(late) >= interval / 2);
    }
    #[test]
    fn experimental_elapsed_speed_is_independent_of_requested_frame_rate() {
        for follow in [Follow::Orbit, Follow::Center, Follow::Chase] {
            let run = |hz: u32| {
                let mut camera = Camera::default();
                camera.set_follow(follow);
                for _ in 0..hz {
                    advance_experiment(&mut camera, 1. / hz as f32, false);
                }
                camera.phase
            };
            let reference = run(100);
            assert!((run(30) - reference).abs() < 0.001);
            assert!((run(60) - reference).abs() < 0.001);
            let mut camera = Camera::default();
            camera.set_follow(follow);
            advance_experiment(&mut camera, 0.1, false);
            let mut fine = Camera::default();
            fine.set_follow(follow);
            for _ in 0..10 {
                advance_experiment(&mut fine, 0.01, false);
            }
            assert!((camera.phase - fine.phase).abs() < 0.001);
        }
    }
    #[test]
    fn paused_redraw_event_does_not_request_itself() {
        assert!(!paused_event_needs_redraw(
            &WindowEvent::RedrawRequested,
            true
        ));
        assert!(paused_event_needs_redraw(
            &WindowEvent::Focused(true),
            false
        ));
        assert!(paused_event_needs_redraw(
            &WindowEvent::Occluded(false),
            true
        ));
    }
    #[test]
    fn paused_playback_freezes_auto_dwell_and_scene_time_until_resume() {
        let start = Instant::now();
        let mut clock = PlaybackClock::default();
        for rate in ExperimentFps::ALL {
            let mut camera = Camera::default();
            camera.enable_auto_tracking_from_current();
            for _ in 0..99 {
                advance_playback(&mut camera, rate, 0.1, true, false);
            }
            assert_eq!(camera.follow, Follow::Orbit);
            let before = format!("{camera:?}");
            let phase = camera.phase;
            for _ in 0..100 {
                advance_playback(&mut camera, rate, 1., true, true);
            }
            assert_eq!(
                format!("{camera:?}"),
                before,
                "all camera/Auto state remains frozen"
            );
            advance_playback(&mut camera, rate, 0.1, true, false);
            assert_eq!(
                camera.follow,
                Follow::Center,
                "resume the remaining dwell, not the wall time"
            );
            assert!(camera.phase > phase);
            let before = format!("{camera:?}");
            advance_playback(&mut camera, rate, 60., true, true);
            assert_eq!(
                format!("{camera:?}"),
                before,
                "freeze an in-progress transition"
            );
        }
        let stop = start + Duration::from_secs(3);
        assert!(clock.sync(stop, true));
        assert_eq!(
            clock.elapsed(start, stop + Duration::from_secs(30)),
            Duration::from_secs(3)
        );
        assert!(clock.sync(stop + Duration::from_secs(30), false));
        assert_eq!(
            clock.elapsed(start, stop + Duration::from_secs(30)),
            Duration::from_secs(3)
        );
        assert_eq!(
            clock.elapsed(start, stop + Duration::from_secs(31)),
            Duration::from_secs(4)
        );
    }
    #[test]
    fn orbit_deadline_does_not_drift_and_skips_missed_intervals() {
        let start = Instant::now();
        let interval = Duration::from_millis(33);
        assert_eq!(
            next_orbit_deadline(start, start + Duration::from_millis(2), interval),
            start + interval
        );
        assert_eq!(
            next_orbit_deadline(start, start + Duration::from_millis(100), interval),
            start + interval * 4
        );
        assert_eq!(
            next_orbit_deadline(start + interval, start, interval),
            start + interval
        );
    }
}
#[derive(Default)]
struct PlaybackClock {
    paused_at: Option<Instant>,
    paused_total: Duration,
}
impl PlaybackClock {
    fn sync(&mut self, now: Instant, paused: bool) -> bool {
        match (self.paused_at, paused) {
            (None, true) => {
                self.paused_at = Some(now);
                true
            }
            (Some(at), false) => {
                self.paused_total += now.saturating_duration_since(at);
                self.paused_at = None;
                true
            }
            _ => false,
        }
    }
    fn elapsed(&self, start: Instant, now: Instant) -> Duration {
        self.paused_at
            .unwrap_or(now)
            .saturating_duration_since(start)
            .saturating_sub(self.paused_total)
    }
}
fn paused_event_needs_redraw(event: &WindowEvent, egui_repaint: bool) -> bool {
    // egui-winit reports repaint=true for RedrawRequested itself.
    // Requesting another redraw in response creates an infinite feedback loop.
    !matches!(event, WindowEvent::RedrawRequested)
        && (egui_repaint
            || matches!(
                event,
                WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::Focused(_)
                    | WindowEvent::Occluded(false)
            ))
}
fn effective_timer_hz(rate: ExperimentFps, full_rate: bool, max_active: bool) -> Option<u32> {
    if rate.test_present_mode().is_some() {
        Some(60)
    } else if max_active {
        None
    } else {
        rate.timer_hz(full_rate)
    }
}
#[cfg(test)]
#[test]
fn max_fps_overrides_then_restores_every_experimental_cap() {
    for rate in ExperimentFps::ALL {
        for full_rate in [false, true] {
            assert_eq!(effective_timer_hz(rate, full_rate, true), rate.test_present_mode().map(|_| 60));
            assert_eq!(
                effective_timer_hz(rate, full_rate, false),
                rate.timer_hz(full_rate)
            );
        }
    }
}

fn benchmark_scene_signature(
    app: &App,
) -> (
    u64,
    gpu::Palette,
    gpu::PointEffect,
    camera::View,
    Follow,
    [u32; 8],
) {
    (
        app.revision,
        app.palette,
        app.point_effect,
        app.camera.view,
        app.camera.follow,
        [
            app.camera.zoom.to_bits(),
            app.camera.speed().to_bits(),
            app.camera.auto_tracking() as u32,
            app.editor as u32,
            app.focus as u32,
            app.settings as u32,
            app.diagnostics_enabled() as u32,
            app.experiment_fps as u32,
        ],
    )
}
fn startup_app(options: &host::Options) -> Result<App, String> {
    // Only ordinary desktop/viewer launches get the interactive defaults.
    // Keep explicit capture, camera and timed benchmark workloads unchanged.
    let interactive = matches!(options.mode, Mode::Fullscreen | Mode::Window)
        && options.capture.is_none()
        && options.curve.is_none()
        && options.seconds.is_none()
        && !options.focus
        && !options.follow
        && !options.chase
        && !options.auto_track
        && options.experiment_fps == ExperimentFps::Current;
    let mut app = if interactive {
        App::new_interactive(options.profile.clone())?
    } else {
        App::new(options.profile.clone(), options.mode == Mode::Configure)?
    };
    app.experiment_fps_available = true;
    app.experiment_fps = options.experiment_fps;
    if options.follow {
        app.camera.set_follow(Follow::Center);
    }
    if options.chase {
        app.camera.set_follow(Follow::Chase);
    }
    if options.auto_track {
        app.camera.enable_auto_tracking_from_current();
    }
    if let Some(name) = &options.curve {
        app.choose_named(name)?;
    }
    app.focus = options.focus;
    Ok(app)
}

#[cfg(test)]
mod startup_defaults_tests {
    use super::*;
    use crate::{
        camera::View,
        gpu::{Palette, PointEffect},
    };
    use std::{fs, path::PathBuf};

    fn profile(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mathsaver-startup-defaults-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn launch(path: &Path, args: &[&str]) -> App {
        let mut arguments = vec!["--profile".to_string(), path.to_str().unwrap().to_string()];
        arguments.extend(args.iter().map(|arg| arg.to_string()));
        startup_app(&host::parse_options(&arguments).unwrap()).unwrap()
    }

    #[test]
    fn startup_defaults_fresh_window_and_fullscreen() {
        for (name, args) in [("window", &["--window"][..]), ("fullscreen", &["/s"][..])] {
            let path = profile(name);
            let mut app = launch(&path, args);
            assert_eq!(app.current_formula.name, "Christmas tree");
            assert!(app.curve.xy_upright);
            assert_eq!(app.palette, Palette::Garland);
            assert_eq!(app.point_effect, PointEffect::ChristmasStar);
            assert!(app.camera.auto_tracking());
            assert_eq!(app.camera.follow, Follow::Orbit);
            assert_eq!(app.camera.view, View::Iso);
            assert_eq!(app.camera.view.shader_index(&app.curve), 0);
            assert_eq!(
                (app.camera.yaw, app.camera.pitch, app.camera.zoom),
                (0., 0., 1.)
            );
            // First tour and initial camera advancement keep the upright pose.
            app.start_tour();
            app.camera.advance(1. / 30., true);
            assert_eq!(app.camera.follow, Follow::Orbit);
            assert_eq!(app.camera.pitch, 0.);
            assert!(app.camera.auto_tracking());
            // Auto advances directly to its first Center flight after the dwell;
            // it does not start in a tilted/chase camera.
            for _ in 0..(app.camera.auto_interval() * 2) {
                app.camera.advance(0.5, true);
            }
            assert_eq!(app.camera.follow, Follow::Center);
            assert!(app.camera.auto_tracking());
            let head = app.curve.track(app.camera.phase);
            let flight = app.camera.transition_pose(&app.curve, head, None).unwrap();
            assert!(flight.up.dot(glam::Vec3::NEG_Y) > 0.999);
            assert!(
                !path.join("curves.json").exists(),
                "opening must not rewrite a profile"
            );
            fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn startup_defaults_existing_profile_preserves_explicit_choices() {
        let path = profile("saved");
        let formula = crate::curve::builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Trefoil")
            .unwrap();
        let data = serde_json::json!({
            "selected": formula, "curves": [], "palette": "Silver",
            "point_effect": "Spark Flint", "speed": 0.25
        });
        let file = path.join("curves.json");
        let bytes = serde_json::to_vec(&data).unwrap();
        fs::write(&file, &bytes).unwrap();
        let app = launch(&path, &["--window"]);
        assert_eq!(app.current_formula.name, "Trefoil");
        assert_eq!(app.palette, Palette::Silver);
        assert_eq!(app.point_effect, PointEffect::SparkFlint);
        assert_eq!(app.camera.speed(), 0.25);
        assert!(app.camera.auto_tracking());
        assert_eq!(fs::read(file).unwrap(), bytes);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn startup_defaults_preserve_explicit_camera_and_capture_workloads() {
        let path = profile("capture");
        let capture = launch(&path, &["--capture", "unused.ppm"]);
        assert_eq!(capture.camera.follow, Follow::Orbit);
        assert!(!capture.camera.auto_tracking());
        assert_eq!(capture.point_effect, PointEffect::Comet);
        let explicit = launch(&path, &["--window", "--chase"]);
        assert_eq!(explicit.camera.follow, Follow::Chase);
        assert!(!explicit.camera.auto_tracking());
        assert_eq!(explicit.point_effect, PointEffect::Comet);
        let timed = launch(&path, &["--window", "--seconds", "2"]);
        assert!(!timed.camera.auto_tracking());
        assert_eq!(timed.point_effect, PointEffect::Comet);
        let explicit_curve = launch(&path, &["--window", "--curve", "Trefoil"]);
        assert_eq!(explicit_curve.current_formula.name, "Trefoil");
        assert!(!explicit_curve.camera.auto_tracking());
        assert_eq!(explicit_curve.point_effect, PointEffect::Comet);
        let config = launch(&path, &["/c"]);
        assert!(config.editor);
        assert!(!config.camera.auto_tracking());
        assert_eq!(config.point_effect, PointEffect::Comet);
        fs::remove_dir_all(path).unwrap();
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--build-info") {
        if args.len() != 2 {
            return Err("Use --build-info NEW_OUTPUT_FILE".into());
        }
        build_info::write_report(Path::new(&args[1]))?;
        return Ok(());
    }
    if args
        .first()
        .is_some_and(|arg| arg == "--export-stable-profile")
    {
        if args.len() != 3 {
            return Err("Use --export-stable-profile SOURCE.json NEW_DESTINATION.json".into());
        }
        storage::export_stable_compatible_profile(Path::new(&args[1]), Path::new(&args[2]))?;
        return Ok(());
    }
    let options = host::parse_options(&args)?;
    if options.help {
        println!("MathSaver: --experiment-fps current|30|60|display (session only), --capture-refresh-hz N (display capture only), /s fullscreen, /c collection/settings, /p HWND embedded preview, --window, --backend auto|dx12|vulkan, --adapter-vendor nvidia, --seconds N, --profile SEPARATE_DIRECTORY, --export-stable-profile SOURCE.json NEW_DESTINATION.json, --build-info NEW_OUTPUT_FILE, --follow, --auto-track, --focus, --curve NAME, --garland, --capture FILE.ppm [--capture-phase N] [--capture-settings] [--capture-menu] [--capture-tour 1-4] [--capture-xy|--capture-xz|--capture-yz] [--capture-zoom N] [--capture-diagnostics] [--capture-palette] [--capture-size WIDTHxHEIGHT] [--capture-frames N] [--capture-idle-seconds N] [--capture-local-time YYYY-MM-DDTHH:MM:SS] [--capture-new-year-preview] [--capture-train-age -1..42]; Fade cycles Auto/Hide/Always; F figure-only toggle, G camera, Esc exit");
        return Ok(());
    }
    let mut app = startup_app(&options)?;
    if let Some(path) = &options.capture {
        app.benchmark.available = true; // Show the real desktop control in static capture, without starting it.
        if let Some(view) = options.capture_view {
            if app.camera.follow == Follow::Chase {
                app.camera.set_follow(Follow::Orbit);
            }
            app.camera.view = view;
            app.camera.yaw = 0.;
            app.camera.pitch = 0.;
        }
        if let Some(zoom) = options.capture_zoom {
            app.camera.capture_zoom(zoom);
        }
        if options.capture_menu {
            app.editor = true;
            app.settings = false;
            app.focus = false;
        }
        if options.capture_settings {
            app.editor = false;
            app.settings = true;
            app.focus = false;
        }
        if let Some(phase) = options.capture_phase {
            app.camera.phase = f64::from(phase);
        }
        if options.garland {
            app.palette = gpu::Palette::Garland;
        }
        if options.capture_palette {
            app.editor = false;
            app.settings = true;
            app.focus = false;
        }
        if let Some(step) = options.capture_tour {
            app.editor = false;
            app.settings = false;
            app.focus = false;
            let mut tour = tour::Tour::new(false, false);
            tour.step = step - 1;
            app.tour = Some(tour);
        }
        if options.capture_diagnostics {
            app.toggle_diagnostics(true);
        }
        let capture_hz = options
            .experiment_fps
            .capture_hz(options.capture_refresh_hz.unwrap_or(60));
        return capture(
            &mut app,
            path,
            options.capture_frames,
            options.capture_size.unwrap_or([1280, 720]),
            options.capture_idle,
            options
                .capture_local_time
                .unwrap_or_else(|| holiday::LocalTime::parse("2026-12-29T21:45:00").unwrap()),
            options.capture_new_year_preview,
            options.capture_train_age,
            capture_hz,
            options.backend,
            options.adapter_nvidia,
        );
    }
    if options.garland {
        app.palette = gpu::Palette::Garland;
    }
    // Never in the small system preview or over the collection editor.
    if matches!(options.mode, Mode::Fullscreen | Mode::Window) && !options.focus {
        app.start_tour();
    }
    app.preview = matches!(options.mode, Mode::Preview(_));
    app.measure_load = true;
    app.benchmark.available = matches!(options.mode, Mode::Fullscreen | Mode::Window);
    let mut builder = EventLoopBuilder::new();
    #[cfg(target_os = "linux")]
    if matches!(options.mode, Mode::Preview(_)) {
        use winit::platform::x11::EventLoopBuilderExtX11;
        builder.with_x11();
    }
    let event_loop = builder.build()?;
    if !matches!(options.mode, Mode::Preview(_)) {
        app.display_choices = host::display_choices(&event_loop);
    }
    let fullscreen = host::fullscreen_plan(&event_loop, options.mode, app.display.as_deref());
    let window = Arc::new(host::create_window(
        &event_loop,
        options.mode,
        fullscreen.as_ref(),
    )?);
    let mut renderer = pollster::block_on(Renderer::new(
        window.clone(),
        options.backend,
        options.adapter_nvidia,
    ))?;
    let mut blackouts = Vec::new();
    if let Some(plan) = &fullscreen {
        for monitor in &plan.black {
            let secondary = Arc::new(host::create_black_window(&event_loop, monitor)?);
            blackouts.push(pollster::block_on(blackout::BlackWindow::new(
                secondary,
                &renderer,
                monitor.size(),
            ))?);
        }
        // Only show initialized black surfaces once all have succeeded.
        for black in &blackouts {
            black.show();
        }
        // Fullscreen was explicitly requested. Return keyboard interaction
        // to the scene once (some desktop compositors ignore inactive hints).
        if !blackouts.is_empty() {
            window.focus_window();
        }
    }
    app.set_adapter(
        &renderer.adapter_name,
        load::AdapterKey::from_info(&renderer.adapter.get_info()),
    );
    let context = crate::fonts::context();
    App::apply_style(&context);
    let mut state = egui_winit::State::new(
        context.clone(),
        egui::ViewportId::ROOT,
        window.as_ref(),
        Some(window.scale_factor() as f32),
        Some(renderer.device.limits().max_texture_dimension_2d as usize),
    );
    let start = Instant::now();
    let mut last = start;
    let mut next = start;
    let mut active_experiment = app.experiment_fps;
    let mut last_parent_check = start;
    let mut frames = 0u64;
    let mut occluded = false;
    let mut drawable = true;
    let mut drag = false;
    let mut cursor = PhysicalPosition::new(0.0, 0.0);
    let mut last_left: Option<(Instant, PhysicalPosition<f64>)> = None;
    let mut modifiers = ModifiersState::default();
    let mut shortcuts = Vec::new();
    let mut benchmark_signature = None;
    let mut max_fps_active = false;
    let mut active_test_mode = None;
    let mut previous_max_fps_active = false;
    let mut playback_clock = PlaybackClock::default();
    let mut paused_repaint_at: Option<Instant> = None;
    let mut last_paused_input = start;
    event_loop.run(move |event, target| {
        match event {
            Event::WindowEvent { window_id, event } if window_id != window.id() => {
                if let Some(black) = blackouts.iter_mut().find(|b| b.window.id() == window_id) {
                    match event {
                        WindowEvent::CloseRequested | WindowEvent::Destroyed => target.exit(),
                        WindowEvent::KeyboardInput { event, .. }
                            if event.state == ElementState::Pressed
                                && event.logical_key == Key::Named(NamedKey::Escape) =>
                        {
                            target.exit()
                        }
                        WindowEvent::Resized(size) => {
                            if let Err(e) = black.resize(&renderer, size) {
                                eprintln!("Secondary display resize failed: {e}");
                                target.exit();
                            }
                        }
                        WindowEvent::ScaleFactorChanged { .. } => {
                            let size = black.window.inner_size();
                            if let Err(e) = black.resize(&renderer, size) {
                                eprintln!("Secondary display resize failed: {e}");
                                target.exit();
                            }
                        }
                        WindowEvent::Occluded(false) => black.window.request_redraw(),
                        WindowEvent::RedrawRequested => {
                            if let Err(e) = black.paint(&renderer) {
                                eprintln!("Secondary display clear failed: {e}");
                                target.exit();
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::WindowEvent { window_id, event } if window_id == window.id() => {
                let response = state.on_window_event(window.as_ref(), &event);
                if app.paused && paused_event_needs_redraw(&event, response.repaint) {
                    last_paused_input = Instant::now();
                    window.request_redraw();
                }
                match event {
                    WindowEvent::CloseRequested | WindowEvent::Destroyed => target.exit(),
                    WindowEvent::Focused(false) => {
                        app.benchmark.stop("focus lost");
                        if max_fps_active {
                            renderer.set_benchmark_stage(false, false);
                            max_fps_active = false;
                            app.reset_present_clock();
                        }
                        drag = false;
                        shortcuts.clear();
                    }
                    WindowEvent::Resized(size) => {
                        app.benchmark.stop("display resized");
                        if max_fps_active {
                            renderer.set_benchmark_stage(false, false);
                            max_fps_active = false;
                        }
                        drawable = size.width > 0 && size.height > 0;
                        renderer.resize(size);
                        last = Instant::now();
                        app.reset_present_clock();
                    }
                    WindowEvent::Occluded(value) => {
                        if value {
                            app.benchmark.stop("window occluded");
                            if max_fps_active {
                                renderer.set_benchmark_stage(false, false);
                                max_fps_active = false;
                            }
                        }
                        occluded = value;
                        last = Instant::now();
                        app.reset_present_clock();
                    }
                    WindowEvent::ModifiersChanged(value) => modifiers = value.state(),
                    WindowEvent::KeyboardInput { event, .. }
                        if event.state == ElementState::Pressed && !event.repeat =>
                    {
                        if event.logical_key == Key::Named(NamedKey::Escape) {
                            if app.benchmark.active() || app.benchmark.requested {
                                app.benchmark.stop("Escape");
                                if max_fps_active {
                                    renderer.set_benchmark_stage(false, false);
                                    max_fps_active = false;
                                    app.reset_present_clock();
                                }
                            } else {
                                target.exit();
                            }
                        } else if !modifiers.control_key()
                            && !modifiers.alt_key()
                            && !modifiers.super_key()
                        {
                            match event.physical_key {
                                PhysicalKey::Code(KeyCode::KeyF) => shortcuts.push(egui::Key::F),
                                PhysicalKey::Code(KeyCode::KeyG) => shortcuts.push(egui::Key::G),
                                PhysicalKey::Code(KeyCode::Space) => {
                                    shortcuts.push(egui::Key::Space)
                                }
                                _ => {}
                            }
                            if !app.typing && !response.consumed {
                                match event.logical_key.as_ref() {
                                    Key::Character("+" | "=") => app.camera.change_zoom(1.15),
                                    Key::Character("-") => app.camera.change_zoom(1. / 1.15),
                                    _ => {}
                                }
                            }
                        }
                    }
                    WindowEvent::CursorMoved { position, .. } => {
                        if drag {
                            let scale = window.scale_factor() as f32;
                            app.camera.drag(
                                (position.x - cursor.x) as f32 / scale,
                                (position.y - cursor.y) as f32 / scale,
                            );
                        }
                        cursor = position;
                    }
                    WindowEvent::MouseInput {
                        state: pressed,
                        button: MouseButton::Right,
                        ..
                    } => {
                        if pressed == ElementState::Released {
                            drag = false;
                        } else if !response.consumed && !context.is_pointer_over_area() {
                            drag = true;
                        }
                    }
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        button: MouseButton::Left,
                        ..
                    } if !response.consumed && !context.is_pointer_over_area() => {
                        let now = Instant::now();
                        if last_left.is_some_and(|(t, p)| {
                            now.duration_since(t) < Duration::from_millis(400)
                                && (p.x - cursor.x).hypot(p.y - cursor.y) < 6.
                        }) {
                            app.reset_camera();
                            last_left = None;
                        } else {
                            last_left = Some((now, cursor));
                        }
                    }
                    WindowEvent::MouseWheel { delta, .. }
                        if !response.consumed && !context.is_pointer_over_area() =>
                    {
                        let y = match delta {
                            MouseScrollDelta::LineDelta(_, y) => y * 0.105,
                            MouseScrollDelta::PixelDelta(p) => {
                                (p.y / window.scale_factor()) as f32 * 0.0015
                            }
                        };
                        app.camera.change_zoom(y.exp());
                    }
                    WindowEvent::RedrawRequested if !occluded && drawable => {
                        let now = Instant::now();
                        if !app.paused && app.experiment_fps != ExperimentFps::Current {
                            if let Some(hz) = effective_timer_hz(
                                app.experiment_fps,
                                app.full_rate(),
                                max_fps_active,
                            ) {
                                // Unsolicited redraws are also bounded; consume
                                // the deadline on actual render, not its request.
                                let interval = Duration::from_secs_f64(1. / f64::from(hz));
                                if app.experiment_fps.test_present_mode().is_some() {
                                    if !consume_test_redraw(&mut next, now, interval) { return; }
                                } else {
                                    if now < next { return; }
                                    next = next_experiment_deadline(next, now, interval);
                                }
                            }
                        }
                        advance_playback(
                            &mut app.camera,
                            app.experiment_fps,
                            now.duration_since(last).as_secs_f32(),
                            !drag && !app.editor && !app.curve.is_changing_attractor(),
                            app.paused,
                        );
                        last = now;
                        let mut input = state.take_egui_input(window.as_ref());
                        // A global Space must not also activate egui's focused
                        // button. Keep it as text in the editor or a text field.
                        if input.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: egui::Key::Space,
                                    ..
                                }
                            ) || matches!(e, egui::Event::Text(text) if text == " ")
                        }) && !modifiers.control_key()
                            && !modifiers.alt_key()
                            && !modifiers.super_key()
                            && !app.editor
                            && !app.typing
                            && !input.events.iter().any(|e| {
                                matches!(e, egui::Event::PointerButton { pressed: true, .. })
                            })
                        {
                            input.events.retain(|e| {
                                !matches!(
                                    e,
                                    egui::Event::Key {
                                        key: egui::Key::Space,
                                        ..
                                    }
                                ) && !matches!(e, egui::Event::Text(text) if text == " ")
                            });
                        }
                        if shortcuts.contains(&egui::Key::Space) && !app.editor && !app.typing {
                            app.wake_ui();
                        }
                        if app.curve.is_changing_attractor() {
                            renderer.scene.prepare_attractor_preview(
                                &renderer.device,
                                &renderer.queue,
                                &app.curve,
                                app.revision,
                                app.camera.speed(),
                                playback_clock.elapsed(start, now).as_secs_f32(),
                            );
                        }
                        app.update_holiday_live(now);
                        let mut output = if !shortcuts.is_empty() && app.station_shortcut_context()
                        {
                            context.run(input, |ctx| {
                                app.ui_with_station_shortcuts(ctx, &mut shortcuts)
                            })
                        } else {
                            context.run(input, |ctx| app.ui(ctx))
                        };
                        // UI first: a text field clicked in this same frame must protect typed F/G.
                        for key in shortcuts.drain(..) {
                            app.native_shortcut(&context, key);
                        }
                        let playback_changed = playback_clock.sync(now, app.paused);
                        if playback_changed {
                            last = now;
                            next = now;
                            last_paused_input = now;
                            app.reset_present_clock();
                            app.benchmark.reset_comparison();
                        }
                        paused_repaint_at = if app.paused {
                            let ui_delay = output
                                .viewport_output
                                .get(&egui::ViewportId::ROOT)
                                .map(|v| v.repaint_delay)
                                .unwrap_or(Duration::MAX);
                            let recent_input = now.saturating_duration_since(last_paused_input)
                                < Duration::from_secs(1);
                            app.paused_redraw_delay(&context, ui_delay, recent_input)
                                .and_then(|delay| {
                                    now.checked_add(delay.max(Duration::from_millis(16)))
                                })
                        } else {
                            None
                        };
                        state.handle_platform_output(
                            window.as_ref(),
                            std::mem::take(&mut output.platform_output),
                        );
                        let signature = if app.benchmark.available
                            && (app.settings || app.benchmark.active())
                        {
                            Some(benchmark_scene_signature(&app))
                        } else {
                            None
                        };
                        if signature != benchmark_signature {
                            app.benchmark.reset_comparison();
                            benchmark_signature = signature;
                        }
                        if app.experiment_fps.test_present_mode().is_some() {
                            app.benchmark.stop("presentation test");
                        } else if app.paused {
                            app.benchmark.stop("motion paused");
                        } else if app.benchmark.requested && !app.benchmark.active() {
                            app.benchmark.start(renderer.benchmark_mode_name());
                        } else if !app.benchmark.requested && app.benchmark.active() {
                            app.benchmark.stop("unchecked");
                        }
                        if app.benchmark.active() != max_fps_active {
                            let desired = app.benchmark.active();
                            max_fps_active = renderer.set_benchmark_stage(desired, desired);
                            if desired && !max_fps_active {
                                app.benchmark.stop("non-FIFO mode unavailable");
                            }
                            app.reset_present_clock();
                        }
                        let requested_test = if app.paused { None } else { app.experiment_fps.test_present_mode() };
                        if !max_fps_active && active_test_mode != requested_test {
                            renderer.set_test_present_mode(requested_test);
                            active_test_mode = requested_test;
                            app.reset_present_clock();
                        }
                        let [w, h] = renderer.dimensions();
                        let vp = Viewport::for_scene(
                            w,
                            h,
                            app.editor,
                            app.focus,
                            window.scale_factor() as f32,
                        );
                        match renderer.scene.poll_auto_pipeline(
                            &renderer.device,
                            app.camera.auto_tracking() && !app.curve.is_changing_attractor(),
                        ) {
                            Ok(ready) => app.camera.set_auto_pipeline_ready(ready),
                            Err(()) => {
                                app.camera.cancel_auto_pipeline();
                                app.surface_error("Auto camera pipeline unavailable");
                                eprintln!(
                                    "Auto camera pipeline unavailable; retaining current view"
                                );
                            }
                        }
                        renderer
                            .scene
                            .set_particle_palette(app.particle_palette_matches());
                        renderer.scene.set_new_year(
                            app.holiday.active() && !app.focus,
                            app.holiday.greeting_age().is_some() && !app.focus,
                            app.holiday.age(),
                        );
                        let scene_elapsed = playback_clock.elapsed(
                            start,
                            if playback_changed || app.curve.is_changing_attractor() {
                                now
                            } else {
                                Instant::now()
                            },
                        );
                        renderer
                            .scene
                            .prepare_context_pipeline(&renderer.device, &app.curve);
                        renderer.scene.prepare_electric_pipeline(
                            &renderer.device,
                            if app.curve.is_changing_attractor() {
                                gpu::Palette::Gold
                            } else {
                                app.palette
                            },
                        );
                        renderer.scene.prepare(
                            &renderer.queue,
                            &app.curve,
                            app.revision,
                            &mut app.camera,
                            app.palette,
                            app.point_effect,
                            vp,
                            scene_elapsed.as_secs_f32(),
                        );
                        app.record_cache_update(renderer.scene.take_cache_event());
                        renderer.scene.poll_specialized_ribbon(&renderer.device);
                        let test_diagnostics = app.diagnostics_enabled() && app.experiment_fps.test_present_mode().is_some() && !app.paused;
                        let prepare_ms = test_diagnostics.then(|| now.elapsed().as_secs_f64() * 1000.);
                        match renderer.render(vp, &context, output, test_diagnostics) {
                            Ok(phases) => {
                                if let (Some(phases), Some(prepare_ms)) = (phases, prepare_ms) {
                                    app.record_test_phases(prepare_ms, phases, renderer.present_mode(), renderer.dimensions());
                                }
                                frames += 1;
                                let elapsed = start.elapsed().as_secs_f64();
                                app.record_present(elapsed);
                                if !app.paused
                                    && app.benchmark.available
                                    && (app.settings || app.benchmark.active())
                                {
                                    app.benchmark.present(
                                        elapsed,
                                        app.settings,
                                        renderer.take_benchmark_gpu_ms(),
                                    );
                                }
                            }
                            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                                app.benchmark.stop("surface lost");
                                if max_fps_active {
                                    renderer.set_benchmark_stage(false, false);
                                    max_fps_active = false;
                                }
                                app.surface_error("Lost/outdated surface");
                                app.reset_present_clock();
                                renderer.resize(window.inner_size());
                                if app.paused {
                                    paused_repaint_at = Some(now + Duration::from_millis(250));
                                }
                            }
                            Err(wgpu::SurfaceError::OutOfMemory) => {
                                app.surface_error("GPU out of memory");
                                target.exit();
                            }
                            Err(wgpu::SurfaceError::Timeout) => {
                                app.benchmark.stop("surface timeout");
                                if max_fps_active {
                                    renderer.set_benchmark_stage(false, false);
                                    max_fps_active = false;
                                    app.reset_present_clock();
                                }
                                app.surface_error("Surface timeout");
                                if app.paused {
                                    paused_repaint_at = Some(now + Duration::from_millis(250));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::AboutToWait => {
                let now = Instant::now();
                if options
                    .seconds
                    .is_some_and(|s| start.elapsed().as_secs() >= s)
                {
                    target.exit();
                    return;
                }
                if now.duration_since(last_parent_check) >= Duration::from_millis(500) {
                    last_parent_check = now;
                    if app.diagnostics_enabled() {
                        if let Some(mhz) = window
                            .current_monitor()
                            .and_then(|m| m.refresh_rate_millihertz())
                        {
                            app.refresh_hz = mhz as f32 / 1000.;
                        }
                    }
                    // If any monitor is added, removed, moved, or changes DPI,
                    // close this session instead of leaving a stale black window
                    // on the wrong screen. The next launch selects the new topology.
                    if fullscreen.as_ref().is_some_and(|p| !p.unchanged(&window)) {
                        target.exit();
                        return;
                    }
                    if let Mode::Preview(id) = options.mode {
                        if let Some(size) = host::parent_size(id) {
                            if window.inner_size() != size {
                                if let Some(actual) = window.request_inner_size(size) {
                                    renderer.resize(actual)
                                }
                            }
                        } else {
                            target.exit();
                            return;
                        }
                    }
                }
                let rate = app.experiment_fps;
                let timer_hz = effective_timer_hz(rate, app.full_rate(), max_fps_active);
                if active_experiment != rate || previous_max_fps_active != max_fps_active {
                    previous_max_fps_active = max_fps_active;
                    active_experiment = rate;
                    next = timer_hz
                        .map_or(now, |hz| last + Duration::from_secs_f64(1. / f64::from(hz)));
                    app.reset_present_clock();
                }
                if occluded || !drawable {
                    next = now;
                    target
                        .set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(500)));
                } else if app.paused {
                    if app.update_holiday_live(now) && !app.focus {
                        window.request_redraw();
                    }
                    if paused_repaint_at.is_some_and(|at| now >= at) {
                        paused_repaint_at = None;
                        window.request_redraw();
                    }
                    // Keep topology/preview checks alive without submitting
                    // a frame merely because the display refreshes.
                    let maintenance = last_parent_check + Duration::from_millis(500);
                    target.set_control_flow(ControlFlow::WaitUntil(
                        paused_repaint_at.map_or(maintenance, |at| at.min(maintenance)),
                    ));
                } else if let Some(hz) = timer_hz {
                    if now >= next {
                        window.request_redraw();
                        if rate == ExperimentFps::Current {
                            next = next_orbit_deadline(
                                next,
                                now,
                                Duration::from_secs_f64(1. / f64::from(hz)),
                            );
                        }
                    }
                    target.set_control_flow(ControlFlow::WaitUntil(next));
                } else {
                    // FIFO paces normal display-rate operation; non-FIFO allows
                    // the explicit temporary Max FPS experiment.
                    window.request_redraw();
                    next = now;
                    target.set_control_flow(ControlFlow::Poll);
                }
            }
            Event::LoopExiting => {
                for black in &blackouts {
                    black.window.set_visible(false);
                }
                blackouts.clear();
                let elapsed = start.elapsed().as_secs_f64();
                eprintln!(
                    "Presented {frames} frames in {elapsed:.3}s ({:.1} fps)",
                    frames as f64 / elapsed.max(0.001)
                );
            }
            _ => {}
        }
    })?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        let message = format!("MathSaver: {e}");
        eprintln!("{message}");
        let args: Vec<String> = std::env::args().skip(1).collect();
        // Explicit file-only operations must not alter live profiles on failure.
        if args
            .first()
            .is_some_and(|arg| matches!(arg.as_str(), "--export-stable-profile" | "--build-info"))
        {
            std::process::exit(1);
        }
        let options = host::parse_options(&args).ok();
        if let Ok(store) = storage::Store::new(options.as_ref().and_then(|o| o.profile.clone())) {
            store.write_error(&message);
        }
        #[cfg(target_os = "windows")]
        if options
            .as_ref()
            .is_some_and(|o| matches!(o.mode, Mode::Configure | Mode::Window))
        {
            host::show_error(&message);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod font_feature_tests {
    #[test]
    fn upstream_default_fonts_are_not_compiled_in() {
        assert!(egui::FontDefinitions::builtin_font_names().is_empty());
    }
}
