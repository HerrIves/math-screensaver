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
#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub seconds: Option<u64>,
    pub profile: Option<std::path::PathBuf>,
    pub follow: bool,
    pub focus: bool,
    pub help: bool,
    pub capture: Option<std::path::PathBuf>,
    pub capture_phase: Option<f32>,
    pub capture_settings: bool,
    pub capture_view: Option<crate::camera::View>,
    pub capture_tour: Option<usize>,
    pub capture_zoom: Option<f32>,
    pub capture_diagnostics: bool,
    pub capture_palette: bool,
    pub capture_size: Option<[u32; 2]>,
    pub capture_frames: u32,
    pub garland: bool,
    pub curve: Option<String>,
    pub chase: bool,
}
fn launch_mode_without_explicit_mode(no_arguments: bool, macos: bool) -> Mode {
    // The sandboxed ScreenSaverView host may not pass NSWorkspace arguments.
    // Finder/no-argument Mac launches therefore open configuration safely;
    // Windows/Linux and explicit --fullscreen behavior remain unchanged.
    if macos && no_arguments {
        Mode::Configure
    } else {
        Mode::Fullscreen
    }
}
pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut opt = Options {
        mode: launch_mode_without_explicit_mode(args.is_empty(), cfg!(target_os = "macos")),
        seconds: None,
        profile: None,
        follow: false,
        focus: false,
        help: false,
        capture: None,
        capture_phase: None,
        capture_settings: false,
        capture_view: None,
        capture_tour: None,
        capture_zoom: None,
        capture_diagnostics: false,
        capture_palette: false,
        capture_size: None,
        capture_frames: 1,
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
            "--follow" => opt.follow = true,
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
                if !(1..=360).contains(&n) {
                    return Err("Invalid capture frame count".into());
                }
                opt.capture_frames = n;
            }
            "--capture" => {
                i += 1;
                opt.capture = Some(args.get(i).ok_or("Missing capture path")?.into());
            }
            "--capture-settings" => opt.capture_settings = true,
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
    if (opt.capture_diagnostics || opt.capture_palette || opt.capture_size.is_some())
        && opt.capture.is_none()
    {
        return Err("Capture diagnostics/size requires --capture".into());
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
    if opt.capture_phase.is_some() && opt.capture.is_none() {
        return Err("Capture phase requires --capture".into());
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
    let selected = requested.and_then(|key| {
        screen_options(displays)
            .into_iter()
            .find(|(_, d)| d.key == key)
            .map(|(i, _)| i)
    });
    #[cfg(target_os = "macos")]
    let selected = selected.or_else(|| requested.and_then(|key| legacy_mac_screen(displays, key)));
    selected.or_else(|| select_displays(displays))
}
#[cfg(any(target_os = "macos", test))]
fn legacy_mac_screen(displays: &[Display], key: &str) -> Option<usize> {
    // Older Mac preview builds used monitor model names instead of CoreGraphics
    // UUIDs. Accept a unique legacy match; never guess between identical names.
    let mut matches = displays.iter().enumerate().filter(|(_, d)| {
        d.width > 0
            && d.height > 0
            && (key == format!("id:{}", d.name)
                || key == format!("pos:{}:{}:{}", d.name, d.position.0, d.position.1))
    });
    let (i, _) = matches.next()?;
    if matches.next().is_none() {
        Some(i)
    } else {
        None
    }
}
// The OS-hosted saver and standalone Mac window use the same validated profile
// key, physical-diagonal preference, display ordering and disconnected fallback.
#[cfg(all(target_os = "macos", feature = "macos-saver"))]
pub(crate) fn macos_selected_display(
    screens: &[crate::macos_display::NativeScreen],
    requested: Option<&str>,
) -> Option<u32> {
    let displays: Vec<_> = screens
        .iter()
        .filter_map(|s| crate::macos_display::metadata(*s))
        .collect();
    let shared: Vec<_> = displays
        .iter()
        .map(|d| Display {
            width: d.width,
            height: d.height,
            primary: d.primary,
            name: d.name.clone(),
            physical: d.physical,
            position: d.position,
            identity: d.identity.clone(),
        })
        .collect();
    selected_screen(&shared, requested).map(|i| displays[i].id)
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
    #[cfg(target_os = "macos")]
    let physical = {
        use winit::platform::macos::MonitorHandleExtMacOS;
        monitors
            .iter()
            .map(|m| {
                if with_physical {
                    crate::macos_display::physical(m.native_id())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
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
            #[cfg(target_os = "macos")]
            let identity = {
                use winit::platform::macos::MonitorHandleExtMacOS;
                crate::macos_display::identity(m.native_id())
            };
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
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
    fn mac_finder_no_args_is_configuration_and_explicit_fullscreen_still_wins() {
        assert_eq!(
            launch_mode_without_explicit_mode(true, true),
            Mode::Configure
        );
        assert_eq!(
            launch_mode_without_explicit_mode(true, false),
            Mode::Fullscreen
        );
        assert_eq!(
            launch_mode_without_explicit_mode(false, true),
            Mode::Fullscreen
        );
        // An actual XScreenSaver host may explicitly supply a preview window
        // through its environment; do not make that supported entrypoint a test failure.
        if !cfg!(target_os = "linux") || std::env::var_os("XSCREENSAVER_WINDOW").is_none() {
            assert_eq!(
                parse_options(&[]).unwrap().mode,
                launch_mode_without_explicit_mode(true, cfg!(target_os = "macos"))
            );
        }
        assert_eq!(
            parse_options(&["--fullscreen".into()]).unwrap().mode,
            Mode::Fullscreen
        );
        assert_eq!(
            parse_options(&["--configure".into()]).unwrap().mode,
            Mode::Configure
        );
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
    fn legacy_mac_monitor_key_matches_only_unique_display() {
        let mut d = vec![
            Display {
                width: 2560,
                height: 1600,
                primary: true,
                name: "Monitor #1".into(),
                identity: "mac-uuid:a".into(),
                position: (0, 0),
                physical: Some((28, 18)),
            },
            Display {
                width: 3840,
                height: 2160,
                primary: false,
                name: "Monitor #2".into(),
                identity: "mac-uuid:b".into(),
                position: (2560, 0),
                physical: Some((60, 34)),
            },
        ];
        assert_eq!(legacy_mac_screen(&d, "id:Monitor #1"), Some(0));
        assert_eq!(selected_screen(&d, Some("id:mac-uuid:b")), Some(1));
        d[1].name = d[0].name.clone();
        assert_eq!(legacy_mac_screen(&d, "id:Monitor #1"), None);
        assert_eq!(legacy_mac_screen(&d, "pos:Monitor #1:2560:0"), Some(1));
        assert_eq!(legacy_mac_screen(&d, "id:missing"), None);
        assert_eq!(select_displays(&d), Some(1));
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
