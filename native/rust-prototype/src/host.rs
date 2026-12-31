use raw_window_handle::RawWindowHandle;
#[cfg(target_os = "windows")]
use std::num::NonZeroIsize;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::EventLoop,
    monitor::MonitorHandle,
    window::{Fullscreen, Window, WindowBuilder},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Fullscreen,
    Configure,
    Window,
    Preview(isize),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExperimentFps {
    #[default]
    Current,
    Thirty,
    Sixty,
    Display,
    TestFifo60,
    TestMailbox60,
    TestImmediate60,
}
impl ExperimentFps {
    pub const ALL: [Self; 7] = [Self::Current, Self::Thirty, Self::Sixty, Self::Display, Self::TestFifo60, Self::TestMailbox60, Self::TestImmediate60];
    pub fn label(self) -> &'static str {
        match self {
            Self::Current => "Current (automatic)",
            Self::Thirty => "30 FPS",
            Self::Sixty => "60 FPS",
            Self::Display => "Display rate",
            Self::TestFifo60 => "60 FPS · FIFO test",
            Self::TestMailbox60 => "60 FPS · Mailbox test",
            Self::TestImmediate60 => "60 FPS · Immediate test (tearing possible)",
        }
    }
    pub fn test_present_mode(self) -> Option<wgpu::PresentMode> {
        match self {
            Self::TestFifo60 => Some(wgpu::PresentMode::Fifo),
            Self::TestMailbox60 => Some(wgpu::PresentMode::Mailbox),
            Self::TestImmediate60 => Some(wgpu::PresentMode::Immediate),
            _ => None,
        }
    }
    pub fn timer_hz(self, full_rate: bool) -> Option<u32> {
        match self {
            Self::Current if full_rate => None,
            Self::Current | Self::Thirty => Some(30),
            Self::Sixty | Self::TestFifo60 | Self::TestMailbox60 | Self::TestImmediate60 => Some(60),
            Self::Display => None,
        }
    }
    pub fn target(self, display_hz: f32, full_rate: bool) -> f32 {
        match self.timer_hz(full_rate) {
            Some(hz) if self == Self::Current => hz as f32,
            Some(hz) => (hz as f32).min(display_hz),
            None => display_hz,
        }
    }
    pub fn capture_hz(self, display_hz: u32) -> u32 {
        match self {
            Self::Current | Self::Sixty | Self::TestFifo60 | Self::TestMailbox60 | Self::TestImmediate60 => 60,
            Self::Thirty => 30,
            Self::Display => display_hz,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub backend: crate::gpu::BackendChoice,
    pub adapter_nvidia: bool,
    pub seconds: Option<u64>,
    pub profile: Option<std::path::PathBuf>,
    pub follow: bool,
    pub auto_track: bool,
    pub experiment_fps: ExperimentFps,
    pub capture_refresh_hz: Option<u32>,
    pub focus: bool,
    pub help: bool,
    pub capture: Option<std::path::PathBuf>,
    pub capture_phase: Option<f32>,
    pub capture_settings: bool,
    pub capture_menu: bool,
    pub capture_view: Option<crate::camera::View>,
    pub capture_tour: Option<usize>,
    pub capture_zoom: Option<f32>,
    pub capture_diagnostics: bool,
    pub capture_palette: bool,
    pub capture_size: Option<[u32; 2]>,
    pub capture_frames: u32,
    pub capture_idle: Option<f64>,
    pub capture_local_time: Option<crate::holiday::LocalTime>,
    pub capture_new_year_preview: bool,
    pub capture_train_age: Option<f32>,
    pub garland: bool,
    pub curve: Option<String>,
    pub chase: bool,
}
pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut opt = Options {
        mode: Mode::Fullscreen,
        backend: crate::gpu::BackendChoice::Auto,
        adapter_nvidia: false,
        seconds: None,
        profile: None,
        follow: false,
        auto_track: false,
        experiment_fps: ExperimentFps::Current,
        capture_refresh_hz: None,
        focus: false,
        help: false,
        capture: None,
        capture_phase: None,
        capture_settings: false,
        capture_menu: false,
        capture_view: None,
        capture_tour: None,
        capture_zoom: None,
        capture_diagnostics: false,
        capture_palette: false,
        capture_size: None,
        capture_frames: 1,
        capture_idle: None,
        capture_local_time: None,
        capture_new_year_preview: false,
        capture_train_age: None,
        garland: false,
        curve: None,
        chase: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let lower = arg.to_ascii_lowercase();
        match lower.as_str() {
            "/s" | "-s" | "--fullscreen" => opt.mode = Mode::Fullscreen,
            "/c" | "-c" | "--configure" => opt.mode = Mode::Configure,
            "--window" => opt.mode = Mode::Window,
            "--backend" => {
                i += 1;
                opt.backend = match args
                    .get(i)
                    .ok_or("Missing backend: auto, dx12 or vulkan")?
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "auto" => crate::gpu::BackendChoice::Auto,
                    "dx12" => crate::gpu::BackendChoice::Dx12,
                    "vulkan" => crate::gpu::BackendChoice::Vulkan,
                    _ => return Err("Unknown backend: use auto, dx12 or vulkan".into()),
                };
            }
            "--adapter-vendor" => {
                i += 1;
                let vendor = args.get(i).ok_or("Missing adapter vendor: nvidia")?;
                if !vendor.eq_ignore_ascii_case("nvidia") {
                    return Err("Unknown adapter vendor: use nvidia".into());
                }
                opt.adapter_nvidia = true;
            }
            "--follow" => opt.follow = true,
            "--auto-track" => opt.auto_track = true,
            "--experiment-fps" => {
                i += 1;
                opt.experiment_fps = match args.get(i).map(|s| s.to_ascii_lowercase()).as_deref() {
                    Some("current") => ExperimentFps::Current,
                    Some("30") => ExperimentFps::Thirty,
                    Some("60") => ExperimentFps::Sixty,
                    Some("display") => ExperimentFps::Display,
                    Some("60-fifo-test") => ExperimentFps::TestFifo60,
                    Some("60-mailbox-test") => ExperimentFps::TestMailbox60,
                    Some("60-immediate-test") => ExperimentFps::TestImmediate60,
                    _ => return Err("Experiment FPS: choose current, 30, 60, display, 60-fifo-test, 60-mailbox-test or 60-immediate-test".into()),
                };
            }
            "--capture-refresh-hz" => {
                i += 1;
                let hz = args
                    .get(i)
                    .ok_or("Missing capture refresh rate")?
                    .parse::<u32>()
                    .map_err(|_| "Invalid capture refresh rate")?;
                if !(20..=360).contains(&hz) {
                    return Err("Capture refresh rate: 20–360 Hz".into());
                }
                opt.capture_refresh_hz = Some(hz);
            }
            "--chase" => opt.chase = true,
            "--focus" => opt.focus = true,
            "--garland" => opt.garland = true,
            "--curve" => {
                i += 1;
                opt.curve = Some(args.get(i).ok_or("Missing curve name")?.clone());
            }
            "--capture-frames" => {
                i += 1;
                let n = args
                    .get(i)
                    .ok_or("Missing capture frame count")?
                    .parse::<u32>()
                    .map_err(|_| "Invalid capture frame count")?;
                if !(1..=900).contains(&n) {
                    return Err("Invalid capture frame count".into());
                }
                opt.capture_frames = n;
            }
            "--capture" => {
                i += 1;
                opt.capture = Some(args.get(i).ok_or("Missing capture path")?.into());
            }
            "--capture-settings" => opt.capture_settings = true,
            "--capture-menu" => opt.capture_menu = true,
            "--capture-xy" => opt.capture_view = Some(crate::camera::View::Xy),
            "--capture-xz" => opt.capture_view = Some(crate::camera::View::Xz),
            "--capture-yz" => opt.capture_view = Some(crate::camera::View::Yz),
            "--capture-tour" => {
                i += 1;
                let step = args
                    .get(i)
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=crate::tour::STEPS.len()).contains(n))
                    .ok_or("Tour step must be 1 to 4")?;
                opt.capture_tour = Some(step);
            }
            "--capture-diagnostics" => opt.capture_diagnostics = true,
            "--capture-palette" => opt.capture_palette = true,
            "--capture-size" => {
                i += 1;
                let value = args.get(i).ok_or("Missing capture dimensions")?;
                let (w, h) = value.split_once('x').ok_or("Use WIDTHxHEIGHT")?;
                let w = w.parse::<u32>().map_err(|_| "Invalid capture width")?;
                let h = h.parse::<u32>().map_err(|_| "Invalid capture height")?;
                if !(320..=4096).contains(&w) || !(240..=2160).contains(&h) || w % 64 != 0 {
                    return Err(
                        "Capture width must be divisible by 64, dimensions 320x240 to 4096x2160"
                            .into(),
                    );
                }
                opt.capture_size = Some([w, h]);
            }
            "--capture-idle-seconds" => {
                i += 1;
                let seconds = args
                    .get(i)
                    .ok_or("Missing capture idle seconds")?
                    .parse::<f64>()
                    .map_err(|_| "Invalid capture idle seconds")?;
                if !seconds.is_finite() || !(0. ..=60.).contains(&seconds) {
                    return Err("Capture idle seconds must be 0..60".into());
                }
                opt.capture_idle = Some(seconds);
            }
            "--capture-new-year-preview" => opt.capture_new_year_preview = true,
            "--capture-train-age" => {
                i += 1;
                let age = args
                    .get(i)
                    .ok_or("Missing train capture age")?
                    .parse::<f32>()
                    .map_err(|_| "Invalid train capture age")?;
                if !age.is_finite() || !(-1. ..=crate::train_clock::LENGTH).contains(&age) {
                    return Err("Train capture age must be -1..42 seconds".into());
                }
                opt.capture_train_age = Some(age);
            }
            "--capture-local-time" => {
                i += 1;
                opt.capture_local_time = Some(
                    args.get(i)
                        .and_then(|v| crate::holiday::LocalTime::parse(v))
                        .ok_or("Capture local time: YYYY-MM-DDTHH:MM:SS")?,
                );
            }
            "--capture-zoom" => {
                i += 1;
                let zoom = args
                    .get(i)
                    .ok_or("Missing capture zoom")?
                    .parse::<f32>()
                    .map_err(|_| "Invalid capture zoom")?;
                if !zoom.is_finite() || !(0.25..=crate::camera::MAX_ZOOM).contains(&zoom) {
                    return Err("Invalid capture zoom".into());
                }
                opt.capture_zoom = Some(zoom);
            }
            "--capture-phase" => {
                i += 1;
                let phase = args
                    .get(i)
                    .ok_or("Missing capture phase")?
                    .parse::<f32>()
                    .map_err(|_| "Invalid capture phase")?;
                if !phase.is_finite() || !(0. ..=100000.).contains(&phase) {
                    return Err("Invalid capture phase".into());
                }
                opt.capture_phase = Some(phase);
            }
            "--help" | "-h" => opt.help = true,
            "--seconds" => {
                i += 1;
                let n = args
                    .get(i)
                    .ok_or("Missing seconds")?
                    .parse::<u64>()
                    .map_err(|_| "Invalid seconds")?;
                if n == 0 {
                    return Err("Seconds must be positive".into());
                }
                opt.seconds = Some(n);
            }
            "--profile" => {
                i += 1;
                opt.profile = Some(args.get(i).ok_or("Missing profile path")?.into());
            }
            "/p" | "-p" => {
                i += 1;
                let h = parse_handle(args.get(i).ok_or("Missing preview handle")?)?;
                opt.mode = Mode::Preview(h)
            }
            _ if lower.starts_with("/p:") || lower.starts_with("-p:") => {
                opt.mode = Mode::Preview(parse_handle(&arg[3..])?)
            }
            _ if lower.starts_with("/c:") => opt.mode = Mode::Configure,
            _ => return Err(format!("Unknown argument: {arg}")),
        }
        i += 1;
    }
    #[cfg(target_os = "linux")]
    if args.is_empty() {
        if let Ok(h) = std::env::var("XSCREENSAVER_WINDOW") {
            opt.mode = Mode::Preview(parse_handle(&h)?);
        }
    }
    if opt.adapter_nvidia && opt.backend == crate::gpu::BackendChoice::Auto {
        return Err("--adapter-vendor requires --backend dx12 or vulkan".into());
    }
    if (opt.capture_diagnostics || opt.capture_palette || opt.capture_size.is_some())
        && opt.capture.is_none()
    {
        return Err("Capture diagnostics/size requires --capture".into());
    }
    if opt.capture_idle.is_some() && opt.capture.is_none() {
        return Err("Capture idle seconds requires --capture".into());
    }
    if (opt.capture_local_time.is_some() || opt.capture_new_year_preview) && opt.capture.is_none() {
        return Err("Capture local time requires --capture".into());
    }
    if opt.capture_train_age.is_some() && (opt.capture.is_none() || opt.capture_new_year_preview) {
        return Err(
            "Train preview requires --capture and cannot combine with New Year preview".into(),
        );
    }
    if opt.capture_zoom.is_some() && opt.capture.is_none() {
        return Err("Capture zoom requires --capture".into());
    }
    if opt.capture_view.is_some() && opt.capture.is_none() {
        return Err("Capture projection requires --capture".into());
    }
    if opt.capture_settings && opt.capture.is_none() {
        return Err("Capture settings requires --capture".into());
    }
    if opt.capture_menu
        && (opt.capture.is_none()
            || opt.capture_settings
            || opt.capture_palette
            || opt.capture_tour.is_some())
    {
        return Err("Capture menu requires --capture without another menu state".into());
    }
    if opt.capture_phase.is_some() && opt.capture.is_none() {
        return Err("Capture phase requires --capture".into());
    }
    if opt.capture_refresh_hz.is_some()
        && (opt.capture.is_none() || opt.experiment_fps != ExperimentFps::Display)
    {
        return Err("Capture refresh rate requires --capture and --experiment-fps display".into());
    }
    if opt.capture_frames > 360 && opt.capture_train_age.is_none() {
        return Err("Ordinary capture frame count must be 1..360".into());
    }
    if opt.capture_frames > 1 && opt.capture.is_none() {
        return Err("Capture frames requires --capture".into());
    }
    Ok(opt)
}
fn parse_handle(s: &str) -> Result<isize, String> {
    let s = s.trim();
    let n = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        isize::from_str_radix(hex, 16)
    } else {
        s.parse()
    }
    .map_err(|_| "Invalid preview handle")?;
    if n == 0 {
        return Err("Invalid zero preview handle".into());
    }
    Ok(n)
}
#[derive(Clone, Debug)]
struct Display {
    width: u32,
    height: u32,
    primary: bool,
    name: String,
    physical: Option<(u8, u8)>,
    position: (i32, i32),
    identity: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenOption {
    pub key: String,
    pub label: String,
}
fn screen_options(displays: &[Display]) -> Vec<(usize, ScreenOption)> {
    let mut usable: Vec<_> = displays
        .iter()
        .enumerate()
        .filter(|(_, d)| d.width > 0 && d.height > 0)
        .collect();
    // Primary first, then desktop position and name, independent of OS enumeration order.
    usable.sort_by(|(_, a), (_, b)| {
        b.primary
            .cmp(&a.primary)
            .then(a.position.cmp(&b.position))
            .then(a.name.cmp(&b.name))
            .then(a.identity.cmp(&b.identity))
    });
    let mut result = Vec::new();
    let mut rectangles = Vec::new();
    for (i, d) in usable {
        let rect = (d.position, d.width, d.height);
        if rectangles.contains(&rect) {
            continue;
        } // mirrored outputs are one desktop rectangle
        rectangles.push(rect);
        let unique = !d.identity.is_empty()
            && displays
                .iter()
                .filter(|other| other.identity == d.identity)
                .count()
                == 1;
        let key = if unique {
            format!("id:{}", d.identity)
        } else {
            format!("pos:{}:{}:{}", d.identity, d.position.0, d.position.1)
        };
        // Windows only offers device paths such as \\.\DISPLAY11, which mean nothing to a person.
        let name = if d.name.is_empty() || d.name.starts_with(r"\\.\") {
            String::new()
        } else {
            format!(" · {}", d.name)
        };
        let label = format!(
            "Screen {}{name} · {}×{}{}",
            result.len() + 1,
            d.width,
            d.height,
            if d.primary { " (primary)" } else { "" }
        );
        result.push((i, ScreenOption { key, label }));
    }
    result
}
fn selected_screen(displays: &[Display], requested: Option<&str>) -> Option<usize> {
    requested
        .and_then(|key| {
            screen_options(displays)
                .into_iter()
                .find(|(_, d)| d.key == key)
                .map(|(i, _)| i)
        })
        .or_else(|| select_displays(displays))
}
fn select_displays(displays: &[Display]) -> Option<usize> {
    let usable: Vec<_> = displays
        .iter()
        .enumerate()
        .filter(|(_, d)| d.width > 0 && d.height > 0)
        .collect();
    let physical = usable
        .iter()
        .all(|(_, d)| d.physical.is_some_and(|(w, h)| w > 0 && h > 0));
    let metric = |d: &Display| -> u64 {
        if physical {
            let (w, h) = d.physical.unwrap();
            u64::from(w).pow(2) + u64::from(h).pow(2)
        } else {
            u64::from(d.width) * u64::from(d.height)
        }
    };
    usable
        .into_iter()
        .max_by(|(_, a), (_, b)| {
            metric(a)
                .cmp(&metric(b))
                .then(a.primary.cmp(&b.primary))
                .then_with(|| b.name.to_lowercase().cmp(&a.name.to_lowercase()))
        })
        .map(|(i, _)| i)
}
#[cfg(any(target_os = "windows", test))]
fn read_edid(data: &[u8]) -> Option<(u8, u8)> {
    if data.len() < 128 || data[..8] != [0, 255, 255, 255, 255, 255, 255, 0] || data[18] != 1 {
        return None;
    }
    if data[..128].iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0 {
        return None;
    }
    if data[21] == 0 || data[22] == 0 {
        return None;
    }
    Some((data[21], data[22]))
}
#[derive(Debug, PartialEq, Eq)]
struct FullscreenIndices {
    scene: Option<usize>,
    black: Vec<usize>,
}
fn fullscreen_indices(
    mode: Mode,
    displays: &[Display],
    requested: Option<&str>,
) -> FullscreenIndices {
    if mode != Mode::Fullscreen {
        return FullscreenIndices {
            scene: None,
            black: vec![],
        };
    }
    let scene = selected_screen(displays, requested);
    let black = displays
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            (scene.is_some() && Some(i) != scene && d.width > 0 && d.height > 0).then_some(i)
        })
        .collect();
    FullscreenIndices { scene, black }
}
#[derive(Clone)]
struct MonitorGeometry {
    monitor: MonitorHandle,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}
impl MonitorGeometry {
    fn new(monitor: MonitorHandle) -> Self {
        Self {
            position: monitor.position(),
            size: monitor.size(),
            scale: monitor.scale_factor(),
            monitor,
        }
    }
    fn matches(&self, other: &Self) -> bool {
        self.monitor == other.monitor
            && self.position == other.position
            && self.size == other.size
            && self.scale == other.scale
    }
}
pub struct FullscreenPlan {
    pub scene: Option<MonitorHandle>,
    pub black: Vec<MonitorHandle>,
    topology: Vec<MonitorGeometry>,
}
impl FullscreenPlan {
    pub fn unchanged(&self, window: &Window) -> bool {
        let current: Vec<_> = window
            .available_monitors()
            .map(MonitorGeometry::new)
            .collect();
        current.len() == self.topology.len()
            && self
                .topology
                .iter()
                .all(|m| current.iter().any(|n| m.matches(n)))
    }
}
fn discover_displays(
    event_loop: &EventLoop<()>,
    with_physical: bool,
) -> (Vec<MonitorHandle>, Vec<Display>) {
    let monitors: Vec<_> = event_loop.available_monitors().collect();
    let primary = event_loop.primary_monitor();
    #[cfg(target_os = "windows")]
    let physical = if with_physical {
        windows::physical_dimensions(&monitors)
    } else {
        vec![None; monitors.len()]
    };
    #[cfg(not(target_os = "windows"))]
    let physical = {
        let _ = with_physical;
        vec![None; monitors.len()]
    };
    let displays: Vec<_> = monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let size = m.size();
            let name = m.name().unwrap_or_default();
            #[cfg(target_os = "windows")]
            let identity = windows::active_interface(&name).unwrap_or_else(|| name.clone());
            #[cfg(not(target_os = "windows"))]
            let identity = name.clone();
            Display {
                width: size.width,
                height: size.height,
                primary: primary.as_ref() == Some(m),
                name,
                physical: physical[i],
                position: (m.position().x, m.position().y),
                identity,
            }
        })
        .collect();
    (monitors, displays)
}
pub fn display_choices(event_loop: &EventLoop<()>) -> Vec<ScreenOption> {
    let (_, displays) = discover_displays(event_loop, false);
    screen_options(&displays)
        .into_iter()
        .map(|(_, d)| d)
        .collect()
}
pub fn fullscreen_plan(
    event_loop: &EventLoop<()>,
    mode: Mode,
    requested: Option<&str>,
) -> Option<FullscreenPlan> {
    if mode != Mode::Fullscreen {
        return None;
    }
    let (monitors, displays) = discover_displays(event_loop, true);
    let indices = fullscreen_indices(mode, &displays, requested);
    if let Some(selected) = indices.scene {
        eprintln!("Selected monitor: {:?}, {}x{}, physical size {:?} cm (physical comparison only if all known)",
            displays[selected].name,displays[selected].width,displays[selected].height,displays[selected].physical);
    }
    // A mirrored output can be represented twice by some systems. A black
    // window cannot cover one copy independently; skip overlapping mirroring
    // of the actual scene rectangle rather than blacking out the scene.
    let scene = indices.scene.map(|i| monitors[i].clone());
    let black = indices
        .black
        .into_iter()
        .map(|i| monitors[i].clone())
        .filter(|m| {
            scene
                .as_ref()
                .is_none_or(|s| m.position() != s.position() || m.size() != s.size())
        })
        .collect();
    Some(FullscreenPlan {
        scene,
        black,
        topology: monitors.into_iter().map(MonitorGeometry::new).collect(),
    })
}
pub fn create_black_window(
    event_loop: &EventLoop<()>,
    monitor: &MonitorHandle,
) -> Result<Window, Box<dyn std::error::Error>> {
    Ok(WindowBuilder::new()
        .with_title("Math Screensaver")
        .with_position(monitor.position())
        .with_inner_size(monitor.size())
        .with_fullscreen(Some(Fullscreen::Borderless(Some(monitor.clone()))))
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(false)
        .with_visible(false)
        .with_active(false)
        .build(event_loop)?)
}
pub fn create_window(
    event_loop: &EventLoop<()>,
    mode: Mode,
    plan: Option<&FullscreenPlan>,
) -> Result<Window, Box<dyn std::error::Error>> {
    let mut builder = WindowBuilder::new()
        .with_title("Math Screensaver")
        .with_inner_size(PhysicalSize::new(1100, 720));
    match mode {
        Mode::Fullscreen => {
            let monitor = plan.and_then(|p| p.scene.clone());
            if let Some(m) = &monitor {
                builder = builder
                    .with_position(m.position())
                    .with_inner_size(m.size());
            }
            builder = builder
                .with_fullscreen(Some(Fullscreen::Borderless(monitor)))
                .with_decorations(false);
        }
        Mode::Configure => {}
        Mode::Window => builder = builder.with_inner_size(PhysicalSize::new(1280, 720)),
        Mode::Preview(id) => {
            let size = parent_size(id).ok_or("Preview parent unavailable or has no usable size")?;
            let parent =
                parent_handle(id).ok_or("Embedded preview unsupported on this platform")?;
            // The caller's handle is checked immediately above; no parent lock/auth settings are changed.
            builder = unsafe { builder.with_parent_window(Some(parent)) }
                .with_inner_size(size)
                .with_position(PhysicalPosition::new(0, 0))
                .with_decorations(false)
                .with_resizable(false);
        }
    }
    Ok(builder.build(event_loop)?)
}
pub fn parent_size(id: isize) -> Option<PhysicalSize<u32>> {
    #[cfg(target_os = "windows")]
    {
        windows::client_size(id)
    }
    #[cfg(target_os = "linux")]
    {
        linux::client_size(id)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = id;
        None
    }
}
fn parent_handle(id: isize) -> Option<RawWindowHandle> {
    #[cfg(target_os = "windows")]
    {
        Some(RawWindowHandle::Win32(
            raw_window_handle::Win32WindowHandle::new(NonZeroIsize::new(id)?),
        ))
    }
    #[cfg(target_os = "linux")]
    {
        if id <= 0 {
            return None;
        }
        Some(RawWindowHandle::Xlib(
            raw_window_handle::XlibWindowHandle::new(id as _),
        ))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = id;
        None
    }
}
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    pub fn client_size(id: isize) -> Option<PhysicalSize<u32>> {
        let x = x11_dl::xlib::Xlib::open().ok()?;
        unsafe {
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let mut attrs: x11_dl::xlib::XWindowAttributes = std::mem::zeroed();
            let ok = (x.XGetWindowAttributes)(display, id as _, &mut attrs);
            (x.XCloseDisplay)(display);
            if ok == 0 || attrs.width <= 0 || attrs.height <= 0 {
                None
            } else {
                Some(PhysicalSize::new(attrs.width as u32, attrs.height as u32))
            }
        }
    }
}
#[cfg(target_os = "windows")]
pub fn show_error(message: &str) {
    windows::show_error(message)
}
#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::{
        ffi::c_void,
        mem::{size_of, zeroed},
        ptr,
    };
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    #[repr(C)]
    struct DisplayDevice {
        size: u32,
        name: [u16; 32],
        description: [u16; 128],
        flags: u32,
        id: [u16; 128],
        key: [u16; 128],
    }
    #[repr(C)]
    struct Interface {
        size: u32,
        class: Guid,
        flags: u32,
        reserved: usize,
    }
    #[repr(C)]
    struct DevInfo {
        size: u32,
        class: Guid,
        instance: u32,
        reserved: usize,
    }
    #[link(name = "user32")]
    extern "system" {
        fn IsWindow(hwnd: isize) -> i32;
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn EnumDisplayDevicesW(
            device: *const u16,
            index: u32,
            out: *mut DisplayDevice,
            flags: u32,
        ) -> i32;
    }
    #[link(name = "setupapi")]
    extern "system" {
        fn SetupDiCreateDeviceInfoList(class: *const Guid, parent: isize) -> isize;
        fn SetupDiOpenDeviceInterfaceW(
            set: isize,
            path: *const u16,
            flags: u32,
            out: *mut Interface,
        ) -> i32;
        fn SetupDiGetDeviceInterfaceDetailW(
            set: isize,
            iface: *mut Interface,
            detail: *mut c_void,
            size: u32,
            required: *mut u32,
            info: *mut DevInfo,
        ) -> i32;
        fn SetupDiOpenDevRegKey(
            set: isize,
            info: *mut DevInfo,
            scope: u32,
            profile: u32,
            kind: u32,
            access: u32,
        ) -> isize;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegQueryValueExW(
            key: isize,
            name: *const u16,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    struct DeviceList(isize);
    impl Drop for DeviceList {
        fn drop(&mut self) {
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
    struct RegKey(isize);
    impl Drop for RegKey {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    pub fn show_error(message: &str) {
        unsafe {
            MessageBoxW(
                0,
                wide(message).as_ptr(),
                wide("Math Screensaver").as_ptr(),
                0x10,
            );
        }
    }
    pub fn client_size(id: isize) -> Option<PhysicalSize<u32>> {
        unsafe {
            let mut r: Rect = zeroed();
            if IsWindow(id) == 0
                || GetClientRect(id, &mut r) == 0
                || r.right <= r.left
                || r.bottom <= r.top
            {
                return None;
            }
            Some(PhysicalSize::new(
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
            ))
        }
    }
    pub(super) fn active_interface(name: &str) -> Option<String> {
        let name = wide(name);
        let mut ids = Vec::new();
        for i in 0..64 {
            let mut dev: DisplayDevice = unsafe { zeroed() };
            dev.size = size_of::<DisplayDevice>() as u32;
            if unsafe { EnumDisplayDevicesW(name.as_ptr(), i, &mut dev, 1) } == 0 {
                break;
            }
            if dev.flags & 1 == 0 {
                continue;
            }
            let end = dev.id.iter().position(|&x| x == 0).unwrap_or(dev.id.len());
            let id = String::from_utf16(&dev.id[..end]).ok()?;
            if id.is_empty() {
                return None;
            }
            if !ids.iter().any(|old: &String| old.eq_ignore_ascii_case(&id)) {
                ids.push(id)
            }
            if i == 63 {
                return None;
            }
        }
        if ids.len() == 1 {
            ids.pop()
        } else {
            None
        }
    }
    fn monitor_dimensions(interface: &str) -> Option<(u8, u8)> {
        unsafe {
            let raw = SetupDiCreateDeviceInfoList(ptr::null(), 0);
            if raw == -1 {
                return None;
            }
            let set = DeviceList(raw);
            let mut iface: Interface = zeroed();
            iface.size = size_of::<Interface>() as u32;
            let path = wide(interface);
            if SetupDiOpenDeviceInterfaceW(set.0, path.as_ptr(), 0, &mut iface) == 0 {
                return None;
            }
            let mut info: DevInfo = zeroed();
            info.size = size_of::<DevInfo>() as u32;
            let mut required = 0;
            SetupDiGetDeviceInterfaceDetailW(
                set.0,
                &mut iface,
                ptr::null_mut(),
                0,
                &mut required,
                &mut info,
            );
            if !(8..=65536).contains(&required) {
                return None;
            }
            let mut data = vec![0u64; (required as usize + 7) / 8];
            *(data.as_mut_ptr() as *mut u32) = if size_of::<usize>() == 8 { 8 } else { 6 };
            if SetupDiGetDeviceInterfaceDetailW(
                set.0,
                &mut iface,
                data.as_mut_ptr().cast(),
                required,
                &mut required,
                &mut info,
            ) == 0
            {
                return None;
            }
            let raw_key = SetupDiOpenDevRegKey(set.0, &mut info, 1, 0, 1, 0x20019); // KEY_READ
            if raw_key == -1 {
                return None;
            }
            let key = RegKey(raw_key);
            let edid = wide("EDID");
            let mut size = 0;
            let mut kind = 0;
            if RegQueryValueExW(
                key.0,
                edid.as_ptr(),
                ptr::null_mut(),
                &mut kind,
                ptr::null_mut(),
                &mut size,
            ) != 0
                || kind != 3
                || !(128..=65536).contains(&size)
            {
                return None;
            }
            let mut bytes = vec![0u8; size as usize];
            if RegQueryValueExW(
                key.0,
                edid.as_ptr(),
                ptr::null_mut(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut size,
            ) != 0
                || kind != 3
            {
                return None;
            }
            bytes.truncate(size as usize);
            read_edid(&bytes)
        }
    }
    pub fn physical_dimensions(monitors: &[MonitorHandle]) -> Vec<Option<(u8, u8)>> {
        let ids: Vec<_> = monitors
            .iter()
            .map(|m| m.name().and_then(|n| active_interface(&n)))
            .collect();
        ids.iter()
            .map(|item| {
                item.as_ref().and_then(|id| {
                    if ids
                        .iter()
                        .flatten()
                        .filter(|x| x.eq_ignore_ascii_case(id))
                        .count()
                        != 1
                    {
                        return None;
                    }
                    monitor_dimensions(id)
                })
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn experiment_fps_is_explicit_and_never_changes_default_policy() {
        let parse =
            |args: &[&str]| parse_options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let current = parse(&[]).unwrap().experiment_fps;
        assert_eq!(current, ExperimentFps::Current);
        assert_eq!(current.timer_hz(false), Some(30));
        assert_eq!(current.timer_hz(true), None);
        for (text, mode, timer) in [
            ("30", ExperimentFps::Thirty, Some(30)),
            ("60", ExperimentFps::Sixty, Some(60)),
            ("display", ExperimentFps::Display, None),
            ("60-fifo-test", ExperimentFps::TestFifo60, Some(60)),
            ("60-mailbox-test", ExperimentFps::TestMailbox60, Some(60)),
            ("60-immediate-test", ExperimentFps::TestImmediate60, Some(60)),
        ] {
            let got = parse(&["--experiment-fps", text]).unwrap().experiment_fps;
            assert_eq!(got, mode);
            assert_eq!(got.timer_hz(false), timer);
            assert_eq!(got.timer_hz(true), timer);
        }
        let opt = parse(&[
            "--experiment-fps",
            "display",
            "--capture",
            "f.ppm",
            "--capture-refresh-hz",
            "100",
        ])
        .unwrap();
        assert_eq!(
            opt.experiment_fps
                .capture_hz(opt.capture_refresh_hz.unwrap()),
            100
        );
        assert!(parse(&["--experiment-fps", "0"]).is_err());
        assert!(parse(&["--capture-refresh-hz", "100"]).is_err());
        assert!(parse(&[
            "--experiment-fps",
            "30",
            "--capture",
            "f.ppm",
            "--capture-refresh-hz",
            "100"
        ])
        .is_err());
    }
    #[test]
    fn train_capture_age_is_bounded_and_exclusive_to_capture() {
        let parse =
            |args: &[&str]| parse_options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (text, age) in [("-1", -1.), ("4.4", 4.4), ("42", 42.)] {
            let got = parse(&["--capture", "f.ppm", "--capture-train-age", text]).unwrap();
            assert_eq!(got.capture_train_age, Some(age));
        }
        for invalid in ["NaN", "inf", "-1.1", "42.1"] {
            assert!(parse(&["--capture", "f.ppm", "--capture-train-age", invalid]).is_err());
        }
        assert!(parse(&["--capture-train-age", "1"]).is_err());
        let long = parse(&[
            "--capture",
            "f.ppm",
            "--capture-train-age",
            "0",
            "--capture-frames",
            "840",
        ])
        .unwrap();
        assert_eq!(long.capture_frames, 840);
        assert!(parse(&["--capture", "f.ppm", "--capture-frames", "840"]).is_err());
        assert!(parse(&[
            "--capture",
            "f.ppm",
            "--capture-train-age",
            "1",
            "--capture-new-year-preview",
        ])
        .is_err());
    }
    #[test]
    fn idle_capture_requires_capture_and_finite_bounded_time() {
        let parse =
            |args: &[&str]| parse_options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            parse(&["--capture", "frame.ppm", "--capture-idle-seconds", "4"])
                .unwrap()
                .capture_idle,
            Some(4.)
        );
        assert!(parse(&["--capture-idle-seconds", "4"]).is_err());
        for v in ["NaN", "inf", "-1", "61"] {
            assert!(parse(&["--capture", "frame.ppm", "--capture-idle-seconds", v]).is_err());
        }
    }
    #[test]
    fn capture_explicit_side_and_zoom_64_bounds() {
        use crate::camera::View;
        let parse = |args: &[&str]| {
            super::parse_options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        };
        for (flag, view) in [
            ("--capture-xy", View::Xy),
            ("--capture-xz", View::Xz),
            ("--capture-yz", View::Yz),
        ] {
            let opt = parse(&["--capture", "sample.ppm", flag, "--capture-zoom", "64"]).unwrap();
            assert_eq!(opt.capture_view, Some(view));
            assert_eq!(opt.capture_zoom, Some(64.));
            assert!(parse(&[flag]).is_err());
        }
        assert!(parse(&["--capture", "sample.ppm", "--capture-zoom", "64.1"]).is_err());
    }
    #[test]
    fn backend_argument_defaults_and_rejects_invalid_values() {
        use crate::gpu::BackendChoice;
        let parse =
            |args: &[&str]| parse_options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap().backend, BackendChoice::Auto);
        for (name, choice) in [
            ("auto", BackendChoice::Auto),
            ("DX12", BackendChoice::Dx12),
            ("vulkan", BackendChoice::Vulkan),
        ] {
            assert_eq!(
                parse(&["--window", "--backend", name]).unwrap().backend,
                choice
            );
            assert_eq!(
                parse(&["--capture", "frame.ppm", "--backend", name])
                    .unwrap()
                    .backend,
                choice
            );
        }
        assert!(parse(&["--backend"]).is_err());
        assert!(parse(&["--backend", "cuda"]).is_err());
        assert!(!parse(&[]).unwrap().adapter_nvidia);
        assert!(
            parse(&["--backend", "dx12", "--adapter-vendor", "NVIDIA"])
                .unwrap()
                .adapter_nvidia
        );
        assert!(parse(&["--adapter-vendor", "nvidia"]).is_err());
        assert!(parse(&["--backend", "vulkan", "--adapter-vendor"]).is_err());
        assert!(parse(&["--backend", "vulkan", "--adapter-vendor", "intel"]).is_err());
    }
    #[test]
    fn args_and_parent_are_validated() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_options(&args(&["/p:123"])).unwrap().mode,
            Mode::Preview(123)
        );
        assert_eq!(
            parse_options(&args(&["/p", "0xFF"])).unwrap().mode,
            Mode::Preview(255)
        );
        assert!(parse_options(&args(&["/p", "0"])).is_err());
        assert!(parse_options(&args(&["/p"])).is_err());
        assert_eq!(parse_options(&args(&["/c"])).unwrap().mode, Mode::Configure);
    }
    #[test]
    fn largest_monitor_prefers_valid_physical_or_pixel_fallback() {
        let mut d = vec![
            Display {
                width: 3840,
                height: 2160,
                primary: true,
                name: "a".into(),
                identity: "a".into(),
                position: (0, 0),
                physical: Some((25, 15)),
            },
            Display {
                width: 1920,
                height: 1080,
                primary: false,
                name: "b".into(),
                identity: "b".into(),
                position: (1920, 0),
                physical: Some((70, 40)),
            },
        ];
        assert_eq!(select_displays(&d), Some(1));
        d[1].physical = None;
        assert_eq!(select_displays(&d), Some(0));
        d[1].width = 3840;
        d[1].height = 2160;
        assert_eq!(select_displays(&d), Some(0));
    }
    #[test]
    fn fullscreen_plan_covers_all_other_usable_displays_only_in_fullscreen() {
        let mut d = vec![
            Display {
                width: 3840,
                height: 2160,
                primary: true,
                name: "4K laptop".into(),
                identity: "4K laptop".into(),
                position: (0, 0),
                physical: Some((25, 15)),
            },
            Display {
                width: 1920,
                height: 1080,
                primary: false,
                name: "large TV".into(),
                identity: "large TV".into(),
                position: (1920, 0),
                physical: Some((70, 40)),
            },
            Display {
                width: 1280,
                height: 1024,
                primary: false,
                name: "side display".into(),
                identity: "side display".into(),
                position: (3840, 0),
                physical: Some((30, 20)),
            },
            Display {
                width: 0,
                height: 0,
                primary: false,
                name: "detached".into(),
                identity: "detached".into(),
                position: (3840, 0),
                physical: None,
            },
        ];
        let p = fullscreen_indices(Mode::Fullscreen, &d, None);
        assert_eq!(p.scene, Some(1));
        assert_eq!(p.black, vec![0, 2]);
        for mode in [Mode::Configure, Mode::Window, Mode::Preview(42)] {
            let p = fullscreen_indices(mode, &d, None);
            assert_eq!(p.scene, None);
            assert!(p.black.is_empty());
        }
        d[1].physical = None;
        let p = fullscreen_indices(Mode::Fullscreen, &d, None);
        assert_eq!(p.scene, Some(0));
        assert_eq!(p.black, vec![1, 2]);
        assert!(fullscreen_indices(Mode::Fullscreen, &d[..1], None)
            .black
            .is_empty());
        assert_eq!(fullscreen_indices(Mode::Fullscreen, &[], None).scene, None);
    }
    #[test]
    fn explicit_screen_identity_survives_reordering_and_disconnect_falls_back() {
        let first = Display {
            width: 1920,
            height: 1080,
            primary: true,
            name: "Laptop".into(),
            physical: None,
            position: (0, 0),
            identity: "a".into(),
        };
        let second = Display {
            width: 2560,
            height: 1440,
            primary: false,
            name: "External".into(),
            physical: None,
            position: (-2560, 0),
            identity: "b".into(),
        };
        let d = [second.clone(), first.clone()];
        let opts = screen_options(&d);
        assert_eq!(opts[0].0, 1);
        assert!(opts[0].1.label.starts_with("Screen 1 · Laptop"));
        assert!(opts[1].1.label.starts_with("Screen 2 · External"));
        let mut windows = first.clone();
        windows.name = r"\\.\DISPLAY11".into();
        assert_eq!(
            screen_options(&[windows])[0].1.label,
            "Screen 1 · 1920×1080 (primary)"
        );
        let key = &opts[0].1.key;
        assert_eq!(
            fullscreen_indices(Mode::Fullscreen, &d, Some(key)),
            FullscreenIndices {
                scene: Some(1),
                black: vec![0]
            }
        );
        assert_eq!(
            fullscreen_indices(
                Mode::Fullscreen,
                &[first.clone(), second.clone()],
                Some(key)
            )
            .scene,
            Some(0)
        );
        assert_eq!(
            fullscreen_indices(Mode::Fullscreen, &[second.clone()], Some(key)).scene,
            Some(0)
        );
        assert_eq!(
            fullscreen_indices(Mode::Configure, &d, Some(key)).scene,
            None
        );
        let mirrored = Display {
            position: first.position,
            width: first.width,
            height: first.height,
            ..second
        };
        assert_eq!(screen_options(&[first, mirrored]).len(), 1);
    }
    #[test]
    fn edid_validation() {
        let mut data = [0u8; 128];
        data[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        data[18] = 1;
        data[21] = 55;
        data[22] = 30;
        data[127] = 0u8.wrapping_sub(data[..127].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
        assert_eq!(read_edid(&data), Some((55, 30)));
        data[40] = 1;
        assert_eq!(read_edid(&data), None);
    }
}
