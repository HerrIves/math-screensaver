//! Public CoreGraphics metadata only; never captures, reconfigures or locks displays.
use std::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    width: f64,
    height: f64,
}
#[repr(C)]
struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
struct Rect {
    origin: Point,
    size: Size,
}
#[repr(C)]
struct UuidBytes {
    bytes: [u8; 16],
}
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(id: u32) -> *const c_void;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayScreenSize(id: u32) -> Size;
    fn CGDisplayPixelsWide(id: u32) -> usize;
    fn CGDisplayPixelsHigh(id: u32) -> usize;
    fn CGDisplayBounds(id: u32) -> Rect;
    fn CGDisplayModelNumber(id: u32) -> u32;
    fn CGDisplayIsMain(id: u32) -> u32;
    fn CGDisplayMirrorsDisplay(id: u32) -> u32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFUUIDGetUUIDBytes(uuid: *const c_void) -> UuidBytes;
    fn CFRelease(value: *const c_void);
}
pub(crate) fn identity(id: u32) -> String {
    // CGDirectDisplayID can change after a mode change; CoreGraphics' display
    // UUID is the stable identity also used by winit. The Create rule owns one retain.
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(id) };
    if uuid.is_null() {
        return format!("mac-id:{id}");
    }
    let bytes = unsafe { CFUUIDGetUUIDBytes(uuid).bytes };
    unsafe {
        CFRelease(uuid);
    }
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("mac-uuid:{hex}")
}
pub(crate) fn physical(id: u32) -> Option<(u8, u8)> {
    let s = unsafe { CGDisplayScreenSize(id) };
    let cm = |mm: f64| {
        let n = (mm / 10.).round();
        (n.is_finite() && (1. ..=255.).contains(&n)).then_some(n as u8)
    };
    Some((cm(s.width)?, cm(s.height)?))
}
/// Data supplied by the owning ScreenSaverView, not an arbitrary native handle.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NativeScreen {
    pub id: u32,
    pub scale: f64,
}
pub(crate) struct Metadata {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub position: (i32, i32),
    pub primary: bool,
    pub name: String,
    pub identity: String,
    pub physical: Option<(u8, u8)>,
}
pub(crate) fn metadata(screen: NativeScreen) -> Option<Metadata> {
    let NativeScreen { id, scale } = screen;
    if id == 0 || !scale.is_finite() || !(0.5..=8.).contains(&scale) {
        return None;
    }
    // Match winit 0.29.15's physical pixel/desktop coordinate conversion.
    let mirror = unsafe { CGDisplayMirrorsDisplay(id) };
    if mirror != 0 && mirror != id {
        return None;
    }
    let bounds = unsafe { CGDisplayBounds(id) };
    let width = (unsafe { CGDisplayPixelsWide(id) } as f64 * scale).round() as u32;
    let height = (unsafe { CGDisplayPixelsHigh(id) } as f64 * scale).round() as u32;
    if width == 0 || height == 0 {
        return None;
    }
    Some(Metadata {
        id,
        width,
        height,
        position: (
            (bounds.origin.x * scale).round() as i32,
            (bounds.origin.y * scale).round() as i32,
        ),
        primary: unsafe { CGDisplayIsMain(id) } != 0,
        name: format!("Monitor #{}", unsafe { CGDisplayModelNumber(id) }),
        identity: identity(id),
        physical: physical(id),
    })
}
