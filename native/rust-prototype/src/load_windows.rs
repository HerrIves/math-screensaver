//! Windows adapter identity and optional, read-only NVIDIA driver telemetry.
//! Loaded and queried on the diagnostics worker only. No shell, external
//! utility, search-path DLL loading, or change to GPU settings.
use super::{unique_match, AdapterKey, Load};
use std::{
    ffi::{c_void, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Component, PathBuf, Prefix},
    ptr::null_mut,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE,
    DXGI_ERROR_NOT_FOUND,
};

pub(super) fn adapter_luid(key: AdapterKey) -> Option<u64> {
    if key.vendor == 0 || key.device == 0 {
        return None;
    }
    // SAFETY: the generated COM bindings own and release the factory and
    // each adapter; GetDesc1 writes into the supplied structure.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
    let mut adapters = Vec::new();
    for index in 0..64 {
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => {
                return unique_match(key, &adapters);
            }
            Err(_) => return None,
        };
        let mut desc = DXGI_ADAPTER_DESC1::default();
        unsafe { adapter.GetDesc1(&mut desc).ok()? };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let luid = (u64::from(desc.AdapterLuid.HighPart as u32) << 32)
            | u64::from(desc.AdapterLuid.LowPart);
        if desc.VendorId == 0 || desc.DeviceId == 0 {
            // An incompletely described hardware adapter might be the renderer.
            return None;
        }
        adapters.push(Some((desc.VendorId, desc.DeviceId, luid)));
    }
    None // enumeration didn't terminate: do not infer uniqueness
}

type Module = *mut c_void;
type Device = *mut c_void;
type Status = i32;
type Init = unsafe extern "C" fn() -> Status;
type Shutdown = unsafe extern "C" fn() -> Status;
type Count = unsafe extern "C" fn(*mut u32) -> Status;
type HandleByIndex = unsafe extern "C" fn(u32, *mut Device) -> Status;
type Pci = unsafe extern "C" fn(Device, *mut PciInfo) -> Status;
type Power = unsafe extern "C" fn(Device, *mut u32) -> Status;
type Clock = unsafe extern "C" fn(Device, u32, *mut u32) -> Status;
type Energy = unsafe extern "C" fn(Device, *mut u64) -> Status;

/// NVML nvmlPciInfo_t, via nvmlDeviceGetPciInfo_v3.
/// ABI checked against NVIDIA/go-nvml v0.12.0-1 pkg/nvml/nvml.h.
#[repr(C)]
struct PciInfo {
    bus_id_legacy: [u8; 16],
    domain: u32,
    bus: u32,
    device: u32,
    pci_device_id: u32,
    pci_subsystem_id: u32,
    bus_id: [u8; 32],
}
const _: () = assert!(std::mem::size_of::<PciInfo>() == 68);

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn LoadLibraryExW(name: *const u16, file: Module, flags: u32) -> Module;
    fn GetProcAddress(module: Module, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: Module) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(
        folder: *const windows::core::GUID,
        flags: u32,
        token: Module,
        path: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(pointer: *mut c_void);
}
const FOLDERID_PROGRAM_FILES_X64: windows::core::GUID =
    windows::core::GUID::from_u128(0x6d809377_6af0_444b_8957_a3773f02200e);
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x100;
fn system_directory() -> Option<PathBuf> {
    let mut buffer = [0u16; 32768];
    // SAFETY: valid UTF-16 output buffer.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}
fn program_files() -> Option<PathBuf> {
    let mut pointer = null_mut();
    // SAFETY: valid known-folder GUID and out pointer. The OS-allocated
    // returned string is released even when it cannot be used.
    let status =
        unsafe { SHGetKnownFolderPath(&FOLDERID_PROGRAM_FILES_X64, 0, null_mut(), &mut pointer) };
    if status < 0 || pointer.is_null() {
        if !pointer.is_null() {
            unsafe { CoTaskMemFree(pointer.cast()) };
        }
        return None;
    }
    let path = unsafe {
        let mut len = 0;
        while len < 32768 && *pointer.add(len) != 0 {
            len += 1;
        }
        let path = (len < 32768).then(|| {
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(
                pointer, len,
            )))
        });
        CoTaskMemFree(pointer.cast());
        path
    };
    path
}
struct Library {
    module: Module,
    shutdown: Option<Shutdown>,
}
impl Library {
    fn open() -> Option<Self> {
        // NVIDIA documents System32 for DCH, Program Files/NVSMI for the
        // standard driver. Both roots come from Windows, never PATH, CWD,
        // user-specified paths or the application directory.
        let paths = [
            system_directory().map(|p| p.join("nvml.dll")),
            program_files().map(|p| p.join("NVIDIA Corporation").join("NVSMI").join("nvml.dll")),
        ];
        for path in paths.into_iter().flatten() {
            if !matches!(
                path.components().next(),
                Some(Component::Prefix(prefix))
                    if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
            ) || !path.is_absolute()
            {
                continue;
            }
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: full local path and explicit dependency search limited
            // to its protected driver folder and System32. No global
            // process DLL-search setting is changed.
            let module = unsafe {
                LoadLibraryExW(
                    wide.as_ptr(),
                    null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
                )
            };
            if !module.is_null() {
                return Some(Self {
                    module,
                    shutdown: None,
                });
            }
        }
        None
    }
    fn symbol(&self, name: &'static [u8]) -> *mut c_void {
        // SAFETY: loaded module, only static NUL-terminated NVML API names.
        unsafe { GetProcAddress(self.module, name.as_ptr()) }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: call shutdown exactly once if init succeeded, then unload.
        unsafe {
            if let Some(shutdown) = self.shutdown {
                shutdown();
            }
            FreeLibrary(self.module);
        }
    }
}
macro_rules! symbol {
    ($lib:expr, $name:literal, $kind:ty) => {{
        let address = $lib.symbol(concat!($name, "\0").as_bytes());
        // SAFETY: the official symbol has the exact NVML C ABI type below.
        (!address.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, $kind>(address) })
    }};
}
pub(super) struct Nvml {
    _library: Library,
    device: Device,
    power: Option<Power>,
    clock: Option<Clock>,
    energy: Option<Energy>,
}
impl Nvml {
    pub(super) fn open(key: AdapterKey) -> Option<Self> {
        if key.vendor != 0x10de {
            return None;
        }
        let mut lib = Library::open()?;
        let init = symbol!(lib, "nvmlInit_v2", Init)?;
        let shutdown = symbol!(lib, "nvmlShutdown", Shutdown)?;
        let count = symbol!(lib, "nvmlDeviceGetCount_v2", Count)?;
        let get_handle = symbol!(lib, "nvmlDeviceGetHandleByIndex_v2", HandleByIndex)?;
        let pci = symbol!(lib, "nvmlDeviceGetPciInfo_v3", Pci)?;
        // SAFETY: library stays loaded until after shutdown. All calls are read-only.
        if unsafe { init() } != 0 {
            return None;
        }
        lib.shutdown = Some(shutdown);
        let mut n = 0;
        if unsafe { count(&mut n) } != 0 || n == 0 || n > 64 {
            return None;
        }
        let mut inventory = Vec::new();
        for index in 0..n {
            let mut handle = null_mut();
            if unsafe { get_handle(index, &mut handle) } != 0 || handle.is_null() {
                return None;
            }
            let mut info: PciInfo = unsafe { std::mem::zeroed() };
            if unsafe { pci(handle, &mut info) } != 0 || info.pci_device_id == 0 {
                return None;
            }
            // PCI device ID is the high 16 bits, vendor the low 16 bits.
            inventory.push(Some((
                info.pci_device_id & 0xffff,
                info.pci_device_id >> 16,
                handle,
            )));
        }
        let device = unique_match(key, &inventory)?;
        let power = symbol!(lib, "nvmlDeviceGetPowerUsage", Power);
        let clock = symbol!(lib, "nvmlDeviceGetClockInfo", Clock);
        let energy = symbol!(lib, "nvmlDeviceGetTotalEnergyConsumption", Energy);
        Some(Self {
            _library: lib,
            device,
            power,
            clock,
            energy,
        })
    }
    pub(super) fn read(&self, load: &mut Load) {
        read_metrics(self.device, self.power, self.clock, self.energy, load);
    }
}
fn read_metrics(
    device: Device,
    power: Option<Power>,
    clock: Option<Clock>,
    energy: Option<Energy>,
    load: &mut Load,
) {
    // A missing symbol, unsupported sensor or failed call yields None.
    // NVML power is board/circuitry power (mW), not process power.
    let mut value = 0;
    load.gpu_watts = power
        .and_then(|get| (unsafe { get(device, &mut value) } == 0).then_some(value as f32 / 1000.));
    let mhz = |kind| {
        let mut mhz = 0;
        clock.and_then(|get| (unsafe { get(device, kind, &mut mhz) } == 0).then_some(mhz))
    };
    load.graphics_mhz = mhz(0); // NVML_CLOCK_GRAPHICS
    load.memory_mhz = mhz(2); // NVML_CLOCK_MEM
    let mut mj = 0;
    load.board_energy_j =
        energy.and_then(|get| (unsafe { get(device, &mut mj) } == 0).then_some(mj as f64 / 1000.));
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn mock_power(_: Device, out: *mut u32) -> Status {
        *out = 126500;
        0
    }
    unsafe extern "C" fn mock_clock(_: Device, kind: u32, out: *mut u32) -> Status {
        if kind == 0 {
            *out = 1700;
            0
        } else {
            // Even if a failing API modifies its buffer, discard the value.
            *out = 9999;
            3
        }
    }
    unsafe extern "C" fn mock_energy(_: Device, out: *mut u64) -> Status {
        *out = 42000;
        0
    }
    #[test]
    fn nvml_units_and_unsupported_or_missing_functions_are_handled() {
        let mut load = Load {
            chip_watts: Some(14.2),
            ..Load::default()
        };
        read_metrics(
            null_mut(),
            Some(mock_power),
            Some(mock_clock),
            Some(mock_energy),
            &mut load,
        );
        assert_eq!(load.gpu_watts, Some(126.5));
        assert_eq!(load.graphics_mhz, Some(1700));
        assert_eq!(load.memory_mhz, None);
        assert_eq!(load.board_energy_j, Some(42.));
        assert_eq!(load.chip_watts, Some(14.2));
        read_metrics(null_mut(), None, None, None, &mut load);
        assert_eq!(load.gpu_watts, None);
        assert_eq!(load.graphics_mhz, None);
        assert_eq!(load.memory_mhz, None);
        assert_eq!(load.board_energy_j, None);
        assert_eq!(load.chip_watts, Some(14.2));
    }
}
