// Generated into an ephemeral tree copy by ci/loop_adapter.py. Never shipped.
//
// The event loop closure of `run()` is not callable. The adapter copies its
// text unchanged into `drive()`; only the wall clock is replaced. Window,
// renderer and egui-winit are fakes with the names the closure already uses.
// A new renderer/window call in the product does not compile here: fail closed,
// then extend this file in a reviewed change.
#![allow(warnings, clippy::all)]
use super::*;
use std::{cell::Cell, collections::VecDeque, rc::Rc};
use winit::{
    dpi::PhysicalSize,
    event::{DeviceId, TouchPhase},
    window::WindowId,
};

const HAS_AUTO: bool = __HAS_AUTO__;
const HAS_FPS: bool = __HAS_FPS__;
const HAS_PAUSE: bool = __HAS_PAUSE__;
const HAS_STATION: bool = __HAS_STATION__;

const MS: u64 = 1_000_000;
const SECOND: u64 = 1_000 * MS;
// Boundaries lie between 1/30, 1/60 and 1/120 s ticks. A window from 0 s would
// count the frame at both ends (1801, not 1800).
const FROM: u64 = 5 * SECOND + 10 * MS;
const TO: u64 = FROM + 60 * SECOND;
const SCENE: (f64, f64) = (640., 360.);

struct Clock {
    base: Instant,
    ns: Cell<u64>,
}
impl Clock {
    fn now(&self) -> Instant {
        self.base + Duration::from_nanos(self.ns.get())
    }
    fn ns_of(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.base).as_nanos() as u64
    }
    fn advance_to(&self, ns: u64) {
        self.ns.set(self.ns.get().max(ns));
    }
}

struct FakeMonitor;
impl FakeMonitor {
    fn refresh_rate_millihertz(&self) -> Option<u32> {
        Some(60_000)
    }
}
struct FakeWindow {
    redraw: Cell<bool>,
}
impl FakeWindow {
    fn id(&self) -> WindowId {
        // SAFETY: only compared for equality, never given to winit.
        unsafe { WindowId::dummy() }
    }
    fn request_redraw(&self) {
        self.redraw.set(true); // coalesced, as in winit
    }
    fn scale_factor(&self) -> f64 {
        1.
    }
    fn inner_size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(1280, 720)
    }
    fn request_inner_size(&self, size: PhysicalSize<u32>) -> Option<PhysicalSize<u32>> {
        Some(size)
    }
    fn current_monitor(&self) -> Option<FakeMonitor> {
        Some(FakeMonitor)
    }
    fn set_visible(&self, _: bool) {}
}
struct FakePlan;
impl FakePlan {
    fn unchanged(&self, _: &FakeWindow) -> bool {
        true
    }
}
struct FakeBlack {
    window: Arc<FakeWindow>,
}
impl FakeBlack {
    fn resize(&mut self, _: &FakeRenderer, _: PhysicalSize<u32>) -> Result<(), String> {
        Ok(())
    }
    fn paint(&mut self, _: &FakeRenderer) -> Result<(), String> {
        Ok(())
    }
}
struct FakeTarget {
    flow: Cell<ControlFlow>,
    exited: Cell<bool>,
}
impl FakeTarget {
    fn exit(&self) {
        self.exited.set(true);
    }
    fn set_control_flow(&self, flow: ControlFlow) {
        self.flow.set(flow);
    }
}

struct FakeScene;
impl FakeScene {
    fn prepare(
        &mut self,
        _: &(),
        _: &curve::Curve,
        _: u64,
        _: &mut camera::Camera,
        _: gpu::Palette,
        _: gpu::PointEffect,
        _: Viewport,
        _: f32,
    ) {
    }
    fn take_cache_event(&mut self) -> Option<(u32, f32, bool)> {
        None
    }
    // Idealization: the Auto program is ready before the first switch.
    fn poll_auto_pipeline(&mut self, _: &(), _: bool) -> Result<bool, ()> {
        Ok(true)
    }
    fn prepare_attractor_preview(&mut self, _: &(), _: &(), _: &curve::Curve, _: u64, _: f32, _: f32) {}
    fn prepare_context_pipeline(&mut self, _: &(), _: &curve::Curve) {}
    fn prepare_electric_pipeline(&mut self, _: &(), _: gpu::Palette) {}
    fn poll_specialized_ribbon(&mut self, _: &()) {}
    fn set_particle_palette(&mut self, _: bool) {}
    fn set_new_year(&mut self, _: bool, _: bool, _: Option<f32>) {}
}
/// FIFO presentation: one queued frame. A render blocks until the previous
/// frame reaches the screen, then its own frame waits for the next vblank.
struct FakeRenderer {
    scene: FakeScene,
    device: (),
    queue: (),
    clock: Rc<Clock>,
    hz: u64,
    shown: u64,
    frames: Vec<u64>,
    track: Option<(f64, f64)>,
}
impl FakeRenderer {
    fn vblank(&self, k: u64) -> u64 {
        (u128::from(k) * u128::from(SECOND) / u128::from(self.hz)) as u64
    }
    fn next_vblank(&self, at: u64) -> u64 {
        let mut k = (u128::from(at) * u128::from(self.hz) / u128::from(SECOND)) as u64;
        while self.vblank(k) <= at {
            k += 1;
        }
        self.vblank(k)
    }
    fn dimensions(&self) -> [u32; 2] {
        [1280, 720]
    }
    fn resize(&mut self, _: PhysicalSize<u32>) {}
    fn benchmark_mode_name(&self) -> Option<&'static str> {
        None
    }
    fn set_benchmark_stage(&mut self, _: bool, _: bool) -> bool {
        false
    }
    fn take_benchmark_gpu_ms(&mut self) -> Option<f64> {
        None
    }
    fn render(
        &mut self,
        _: Viewport,
        _: &egui::Context,
        output: egui::FullOutput,
    ) -> Result<(), wgpu::SurfaceError> {
        self.clock.advance_to(self.shown);
        let now = self.clock.ns.get();
        self.frames.push(now);
        self.shown = self.next_vblank(now);
        // The Track control as really drawn: ring 9 around a dot/ring 3. The
        // Fade control has a ring 9 around a dot 1.8, so it does not match.
        let circles: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Circle(c) => Some((c.center, c.radius)),
                _ => None,
            })
            .collect();
        let mut found = circles.iter().filter(|(at, r)| {
            *r == 9. && circles.iter().any(|(b, q)| *q == 3. && b.distance(*at) < 0.01)
        });
        self.track = found.next().map(|(at, _)| (f64::from(at.x), f64::from(at.y)));
        assert!(found.next().is_none(), "Track control is ambiguous: update the adapter");
        Ok(())
    }
}

/// Same translation and `consumed` rules as egui-winit 0.27.2 for the mouse.
struct FakeState {
    context: egui::Context,
    clock: Rc<Clock>,
    pointer: Option<egui::Pos2>,
    events: Vec<egui::Event>,
}
impl FakeState {
    fn on_window_event(&mut self, _: &FakeWindow, event: &WindowEvent) -> egui_winit::EventResponse {
        let consumed = match event {
            WindowEvent::CursorMoved { position, .. } => {
                let at = egui::pos2(position.x as f32, position.y as f32);
                self.pointer = Some(at);
                self.events.push(egui::Event::PointerMoved(at));
                self.context.is_using_pointer()
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => egui::PointerButton::Primary,
                    other => panic!("no reviewed translation for {other:?}"),
                };
                if let Some(pos) = self.pointer {
                    self.events.push(egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: *state == ElementState::Pressed,
                        modifiers: Default::default(),
                    });
                }
                self.context.wants_pointer_input()
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let MouseScrollDelta::LineDelta(x, y) = delta else {
                    panic!("no reviewed translation for {delta:?}")
                };
                self.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(*x, *y),
                    modifiers: Default::default(),
                });
                self.events.push(egui::Event::Scroll(egui::vec2(*x, *y) * 50.));
                self.context.wants_pointer_input()
            }
            WindowEvent::RedrawRequested | WindowEvent::Occluded(_) => false,
            other => panic!("no reviewed translation for {other:?}"),
        };
        egui_winit::EventResponse { repaint: true, consumed }
    }
    fn take_egui_input(&mut self, window: &FakeWindow) -> egui::RawInput {
        let size = window.inner_size();
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size.width as f32, size.height as f32),
            )),
            time: Some(self.clock.ns.get() as f64 / SECOND as f64),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        }
    }
    fn handle_platform_output(&mut self, _: &FakeWindow, _: egui::PlatformOutput) {}
}

#[derive(Clone, Copy)]
enum Step {
    Move(f64, f64),
    /// Move to the Track control at the position of the last drawn frame.
    MoveToTrack,
    Left(bool),
    Wheel(f32),
    Occluded(bool),
    /// winit's KeyEvent has private fields. Start one line later, at the queue
    /// that the KeyboardInput arm fills. The key decoding itself is NOT covered.
    Key(egui::Key),
    Setup(fn(&mut App)),
    Probe,
}
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    mode: String,
    zoom: f32,
    paused: bool,
}
struct Trace {
    frames: Vec<u64>,
    seen: Vec<Seen>,
}
impl Trace {
    fn counted(&self) -> usize {
        self.frames.iter().filter(|t| (FROM..TO).contains(*t)).count()
    }
}

fn paused(app: &App) -> bool {
    __PAUSED__
}
fn mode(app: &App) -> String {
    __MODE__
}
fn arm_station(app: &mut App) {
    __ARM_STATION__
}

/// The real start-up text of `run()` up to the capture branch.
fn boot(args: &[String]) -> Result<(App, host::Options), Box<dyn std::error::Error>> {
    let options = host::parse_options(args)?;
__BOOT__
    Ok((app, options))
}

fn drive(name: &str, args: &[&str], hz: u64, late: u64, steps: Vec<(u64, Step)>, end: u64) -> Trace {
    let profile = std::env::temp_dir().join(format!("mathsaver-loop-{name}-{hz}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&profile);
    std::fs::create_dir_all(&profile).unwrap();
    let mut arguments: Vec<String> = vec![
        "--window".into(),
        "--profile".into(),
        profile.to_str().unwrap().into(),
    ];
    arguments.extend(args.iter().map(|a| a.to_string()));
    let (mut app, options) = boot(&arguments).unwrap();

    let clock = Rc::new(Clock { base: Instant::now(), ns: Cell::new(0) });
    let window = Arc::new(FakeWindow { redraw: Cell::new(false) });
    let fullscreen: Option<FakePlan> = None;
    let mut blackouts: Vec<FakeBlack> = Vec::new();
    let mut renderer = FakeRenderer {
        scene: FakeScene,
        device: (),
        queue: (),
        clock: clock.clone(),
        hz,
        shown: 0,
        frames: Vec::new(),
        track: None,
    };
    let context = __CONTEXT__;
    App::apply_style(&context);
    let mut state = FakeState {
        context: context.clone(),
        clock: clock.clone(),
        pointer: None,
        events: Vec::new(),
    };
    let loop_target = FakeTarget {
        flow: Cell::new(ControlFlow::Wait),
        exited: Cell::new(false),
    };
    let target = &loop_target;
    let mut steps: VecDeque<(u64, Step)> = steps.into();
    assert!(steps.iter().zip(steps.iter().skip(1)).all(|(a, b)| a.0 <= b.0), "unsorted steps");
    let mut seen = Vec::new();

    // ---- product text: state of the loop ----
__STATE__
    // ---- end of product text ----

    // winit 0.29 X11 order: input, one coalesced redraw, AboutToWait, sleep.
    #[derive(PartialEq)]
    enum Stage {
        Input,
        Redraw,
        Wait,
    }
    let mut stage = Stage::Input;
    let mut stuck = (0u64, 0u32);
    while clock.ns.get() < end {
        stuck = if stuck.0 == clock.ns.get() { (stuck.0, stuck.1 + 1) } else { (clock.ns.get(), 0) };
        assert!(stuck.1 < 10_000, "{name}: event loop spins without progress");
        let own = |event| Event::WindowEvent { window_id: window.id(), event };
        // SAFETY: the product ignores the device id.
        let device_id = unsafe { DeviceId::dummy() };
        let event: Event<()> = match stage {
            Stage::Input => {
                if !steps.front().is_some_and(|s| s.0 <= clock.ns.get()) {
                    stage = Stage::Redraw;
                    continue;
                }
                match steps.pop_front().unwrap().1 {
                    Step::Move(x, y) => own(WindowEvent::CursorMoved {
                        device_id,
                        position: PhysicalPosition::new(x, y),
                    }),
                    Step::MoveToTrack => {
                        let (x, y) = renderer.track.expect("Track control is not drawn");
                        own(WindowEvent::CursorMoved {
                            device_id,
                            position: PhysicalPosition::new(x, y),
                        })
                    }
                    Step::Left(down) => own(WindowEvent::MouseInput {
                        device_id,
                        state: if down { ElementState::Pressed } else { ElementState::Released },
                        button: MouseButton::Left,
                    }),
                    Step::Wheel(y) => own(WindowEvent::MouseWheel {
                        device_id,
                        delta: MouseScrollDelta::LineDelta(0., y),
                        phase: TouchPhase::Moved,
                    }),
                    Step::Occluded(value) => own(WindowEvent::Occluded(value)),
                    Step::Key(key) => {
                        shortcuts.push(key);
                        continue;
                    }
                    Step::Setup(change) => {
                        change(&mut app);
                        continue;
                    }
                    Step::Probe => {
                        seen.push(Seen { mode: mode(&app), zoom: app.camera.zoom, paused: paused(&app) });
                        continue;
                    }
                }
            }
            Stage::Redraw => {
                stage = Stage::Wait;
                if !window.redraw.replace(false) {
                    continue;
                }
                own(WindowEvent::RedrawRequested)
            }
            Stage::Wait => {
                stage = Stage::Input;
                Event::AboutToWait
            }
        };
        let sleeps = matches!(event, Event::AboutToWait);
        (|| {
            // ---- product text: body of the event loop closure ----
__BODY__
            // ---- end of product text ----
        })();
        assert!(!target.exited.get(), "{name}: the product closed the loop");
        if sleeps && !window.redraw.get() {
            let now = clock.ns.get();
            let input = steps.front().map_or(u64::MAX, |s| s.0);
            let timer = match target.flow.get() {
                ControlFlow::Poll => now,
                ControlFlow::Wait => u64::MAX,
                ControlFlow::WaitUntil(at) => {
                    let at = clock.ns_of(at);
                    if at > now { at + late } else { now }
                }
            };
            clock.advance_to(timer.min(input).min(end));
        }
    }
    let _ = std::fs::remove_dir_all(&profile);
    Trace { frames: std::mem::take(&mut renderer.frames), seen }
}

fn at_ms(ms: u64, step: Step) -> (u64, Step) {
    (ms * MS, step)
}
/// 1000 mouse reports per second over the scene, inside one pixel.
fn mouse_1000_hz() -> Vec<(u64, Step)> {
    (0..TO / MS)
        .map(|ms| at_ms(ms, Step::Move(SCENE.0 + (ms % 2) as f64 * 0.5, SCENE.1)))
        .collect()
}

#[test]
fn schedule_exact_counts() {
    let trefoil = ["--curve", "Trefoil"];
    let with = |more: &[&'static str]| -> Vec<&'static str> { [&trefoil[..], more].concat() };
    let mut wrong = Vec::new();
    let mut check = |name: &str, args: &[&str], hz: u64, late: u64, steps, expected: usize| {
        let frames = drive(name, args, hz, late, steps, TO).counted();
        println!("GATE_SCHEDULE {name} hz={hz} frames={frames} expected={expected}");
        if frames != expected {
            wrong.push(format!("{name} at {hz} Hz: {frames}, expected {expected}"));
        }
    };
    for (hz, display) in [(60, 3600), (120, 7200)] {
        check("current-orbit", &with(&[]), hz, 0, vec![], 1800);
        check("current-center", &with(&["--follow"]), hz, 0, vec![], display);
        check("current-chase", &with(&["--chase"]), hz, 0, vec![], display);
        let zoom = vec![
            at_ms(1000, Step::Move(SCENE.0, SCENE.1)),
            at_ms(1100, Step::Wheel(5.)),
        ];
        check("current-orbit-zoomed", &with(&[]), hz, 0, zoom, display);
        if HAS_FPS {
            for (name, more) in [("orbit", None), ("center", Some("--follow")), ("chase", Some("--chase"))] {
                let args = |rate| {
                    let mut args = with(&["--experiment-fps", rate]);
                    args.extend(more);
                    args
                };
                check(&format!("thirty-{name}"), &args("30"), hz, 0, vec![], 1800);
                check(&format!("display-{name}"), &args("display"), hz, 0, vec![], display);
            }
        }
        if HAS_AUTO {
            // Prediction of an independent Python model, not yet a measured
            // reference: ci/loop_model.py. Freeze only after a reviewed run.
            let auto = if hz == 60 { 3058 } else { 5563 };
            check("current-auto", &with(&["--auto-track"]), hz, 0, vec![], auto);
        }
        if HAS_AUTO && HAS_FPS {
            let args = |rate| with(&["--auto-track", "--experiment-fps", rate]);
            check("thirty-auto", &args("30"), hz, 0, vec![], 1800);
            check("display-auto", &args("display"), hz, 0, vec![], display);
        }
    }
    // A timer that always wakes 2 ms late must not lose or add frames.
    check("current-orbit-late-timer", &with(&[]), 60, 2 * MS, vec![], 1800);
    // Unpaused input must not add frames.
    check("current-orbit-mouse", &with(&[]), 60, 0, mouse_1000_hz(), 1800);
    check("current-center-mouse", &with(&["--follow"]), 60, 0, mouse_1000_hz(), 3600);
    let hidden = vec![at_ms(1000, Step::Occluded(true))];
    check("occluded", &with(&["--follow"]), 60, 0, hidden, 0);
    if HAS_PAUSE {
        let pause = vec![at_ms(1000, Step::Key(egui::Key::Space))];
        check("paused-idle", &with(&[]), 60, 0, pause, 0);
        let mut busy = mouse_1000_hz();
        busy.insert(1001, at_ms(1000, Step::Key(egui::Key::Space)));
        check("paused-mouse", &with(&[]), 60, 0, busy, 3600);
    }
    for (name, present) in [
        ("experiment-fps", HAS_FPS),
        ("auto", HAS_AUTO),
        ("pause", HAS_PAUSE),
    ] {
        if !present {
            println!("GATE_SCHEDULE {name} not_supported_on_target");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn click(at: u64, out: &mut Vec<(u64, Step)>) {
    out.push(at_ms(at, Step::Left(true)));
    out.push(at_ms(at + 60, Step::Left(false)));
}
fn modes(trace: &Trace) -> Vec<&str> {
    trace.seen.iter().map(|s| s.mode.as_str()).collect()
}

#[test]
fn input_track_button_visits_every_mode() {
    let mut steps = vec![at_ms(1000, Step::MoveToTrack)];
    for i in 0..5 {
        click(1500 + i * 1000, &mut steps);
        steps.push(at_ms(2000 + i * 1000, Step::Probe));
    }
    let trace = drive("track", &["--curve", "Trefoil"], 60, 0, steps, 7 * SECOND);
    println!("GATE_INPUT track-button {:?}", modes(&trace));
    let expected: &[&str] = if HAS_AUTO {
        &["Center", "Chase", "Auto", "Orbit", "Center"]
    } else {
        &["Center", "Chase", "Orbit", "Center", "Chase"]
    };
    assert_eq!(modes(&trace), expected);
}

/// PR #111: a slow render queues two complete clicks before one UI frame.
#[test]
fn input_track_button_keeps_two_clicks_before_one_frame() {
    let mut steps = vec![at_ms(1000, Step::MoveToTrack)];
    // The same instant: all four events arrive before the next redraw.
    for down in [true, false, true, false] {
        steps.push(at_ms(1500, Step::Left(down)));
    }
    steps.push(at_ms(2000, Step::Probe));
    let trace = drive("coalesced", &["--curve", "Trefoil"], 60, 0, steps, 3 * SECOND);
    println!("GATE_INPUT coalesced-track-clicks {:?}", modes(&trace));
    assert_eq!(modes(&trace), ["Chase"]);
}

/// Two quick clicks on the control are two steps, never a camera reset.
#[test]
fn input_double_click_on_control_does_not_reset() {
    let mut steps = vec![
        at_ms(900, Step::Move(SCENE.0, SCENE.1)),
        at_ms(950, Step::Wheel(2.)),
        at_ms(1000, Step::MoveToTrack),
    ];
    click(1500, &mut steps);
    click(1700, &mut steps);
    click(2500, &mut steps);
    if HAS_AUTO {
        click(3500, &mut steps);
    }
    steps.push(at_ms(4500, Step::Probe));
    let trace = drive("control", &["--curve", "Trefoil"], 60, 0, steps, 5 * SECOND);
    println!("GATE_INPUT double-click-on-control {:?}", trace.seen);
    // Back in Orbit with the chosen magnification: reset() would give 1.0.
    assert_eq!(modes(&trace), ["Orbit"]);
    assert!((trace.seen[0].zoom - (2f32 * 0.105).exp()).abs() < 1e-4);
}

#[test]
fn input_double_click_resets_only_inside_time_and_distance() {
    // Orbit below zoom 1.5: rendering does not block, delivery times are exact.
    for (gap, dx, resets) in [(399, 0., true), (400, 0., false), (100, 5.9, true), (100, 6., false)] {
        let steps = vec![
            at_ms(1000, Step::Move(SCENE.0, SCENE.1)),
            at_ms(1100, Step::Wheel(2.)),
            at_ms(2000, Step::Left(true)),
            at_ms(2010, Step::Left(false)),
            at_ms(2020, Step::Move(SCENE.0 + dx, SCENE.1)),
            at_ms(2000 + gap, Step::Left(true)),
            at_ms(2010 + gap, Step::Left(false)),
            at_ms(3000, Step::Probe),
        ];
        let trace = drive("boundary", &["--curve", "Trefoil"], 60, 0, steps, 4 * SECOND);
        println!("GATE_INPUT double-click gap_ms={gap} dx={dx} {:?}", trace.seen);
        assert_eq!(trace.seen[0].zoom == 1., resets, "gap {gap} ms, distance {dx} px");
    }
}

#[test]
fn input_double_click_returns_every_mode_to_orbit() {
    let mut starts = vec!["--follow", "--chase"];
    if HAS_AUTO {
        starts.push("--auto-track");
    }
    for start in starts {
        let mut steps = vec![at_ms(1000, Step::Move(SCENE.0, SCENE.1))];
        click(2000, &mut steps);
        click(2200, &mut steps);
        steps.push(at_ms(3000, Step::Probe));
        steps.push(at_ms(20_000, Step::Probe)); // Auto must stay off
        let trace = drive("reset", &["--curve", "Trefoil", start], 60, 0, steps, 21 * SECOND);
        println!("GATE_INPUT reset-from {start} {:?}", trace.seen);
        assert_eq!(modes(&trace), ["Orbit", "Orbit"], "{start}");
        assert_eq!(trace.seen[0].zoom, 1., "{start}");
    }
}

/// Regression fixed by f88cc7f: the station scene suspends tracking and gives
/// it back at its end (42 s). A double click in between must cancel that.
#[test]
fn input_double_click_cancels_station_restore() {
    if !HAS_STATION {
        println!("GATE_INPUT station-reset not_supported_on_target");
        return;
    }
    let prepare: fn(&mut App) = |app| {
        app.camera.set_follow(Follow::Center);
        app.camera.choose_projection(camera::View::Yz);
        arm_station(app);
    };
    let run = |double_click: bool| {
        let mut steps = vec![
            at_ms(1000, Step::Move(SCENE.0, SCENE.1)),
            at_ms(1100, Step::Setup(prepare)),
            at_ms(1500, Step::Probe),
        ];
        if double_click {
            click(2000, &mut steps);
            click(2200, &mut steps);
        }
        steps.push(at_ms(3000, Step::Probe));
        steps.push(at_ms(50_000, Step::Probe));
        drive("station", &["--curve", "Sin-Cos Map"], 60, 0, steps, 51 * SECOND)
    };
    // Control: without the click the scene does give Center back.
    let control = run(false);
    println!("GATE_INPUT station-control {:?}", modes(&control));
    assert_eq!(modes(&control), ["Orbit", "Orbit", "Center"]);
    let reset = run(true);
    println!("GATE_INPUT station-reset {:?}", modes(&reset));
    assert_eq!(modes(&reset), ["Orbit", "Orbit", "Orbit"]);
}
