//! Processor, memory, graphics and power readings for the diagnostics panel.
//!
//! A background thread reads them once per second, only while diagnostics is
//! on. It uses ordinary performance counters: no administrator rights, no
//! driver, nothing is sent. A reading that the system does not offer stays
//! `None`; it is never shown as zero.
use std::{
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_secs(1);
/// An older reading no longer describes the present.
const STALE: Duration = Duration::from_secs(3);

/// Percent of the busiest graphics engine, split by who uses that engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuLoad {
    pub total: f32,
    pub saver: f32,
    pub windows: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub gpu: Option<GpuLoad>,
    /// Percent of all processor cores together, as in Task Manager.
    pub cpu: Option<f32>,
    pub memory_mb: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub chip_watts: Option<f32>,
}
impl Load {
    /// Fixed schema without process names or paths, for the local log.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(g) = self.gpu {
            parts.push(format!(
                "load GPU {:.0}% (saver {:.0}, Windows {:.0})",
                g.total, g.saver, g.windows
            ));
        }
        let mut add = |name: &str, value: Option<f32>, digits: usize, unit: &str| {
            if let Some(v) = value {
                parts.push(format!("{name} {v:.digits$}{unit}"));
            }
        };
        add("CPU", self.cpu, 1, "%");
        add("RAM", self.memory_mb, 0, " MB");
        add("GPU power", self.gpu_watts, 1, " W");
        add("chip", self.chip_watts, 1, " W");
        parts.join(", ")
    }
}

pub struct Sampler {
    latest: Arc<Mutex<Option<(Instant, Load)>>>,
    /// Dropping the sampler closes this channel, and the thread ends.
    _stop: Sender<()>,
}
impl Sampler {
    pub fn start() -> Option<Self> {
        let (stop, stopped) = channel::<()>();
        let latest = Arc::new(Mutex::new(None));
        let shared = latest.clone();
        std::thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || {
                let mut probe = system::Probe::new();
                // Rates need two readings, so the first value comes after one period.
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(PERIOD) {
                    let load = probe.read();
                    if let Ok(mut slot) = shared.lock() {
                        *slot = Some((Instant::now(), load));
                    }
                }
            })
            .ok()?;
        Some(Self {
            latest,
            _stop: stop,
        })
    }
    pub fn latest(&self) -> Option<Load> {
        let (at, load) = (*self.latest.lock().ok()?)?;
        (at.elapsed() < STALE).then_some(load)
    }
}

/// `pid_123_luid_0x0_0xABC_phys_0_eng_0_engtype_3D` -> (123, adapter, engine).
#[cfg(any(windows, test))]
fn engine(instance: &str) -> Option<(u32, &str, &str)> {
    let (pid, rest) = instance.strip_prefix("pid_")?.split_once('_')?;
    let engine = rest.split_once("_engtype_").map_or(rest, |(e, _)| e);
    let adapter = engine.split_once("_phys_")?.0;
    Some((pid.parse().ok()?, adapter, engine))
}
/// Task Manager's rule: an adapter is as busy as its busiest engine. Only the
/// adapters that this process uses count, so a second graphics card does not mix in.
/// `known` keeps them for the seconds without own work; without any there is no reading.
#[cfg(any(windows, test))]
fn gpu_load(
    readings: &[(String, f32)],
    own: u32,
    windows: &[u32],
    known: &mut Vec<String>,
) -> Option<GpuLoad> {
    let parsed: Vec<_> = readings
        .iter()
        .filter_map(|(name, value)| Some((engine(name)?, *value)))
        .collect();
    let own_adapters = |least: f32| {
        let mut found: Vec<String> = parsed
            .iter()
            .filter(|((pid, ..), value)| *pid == own && *value > least)
            .map(|((_, adapter, _), _)| adapter.to_string())
            .collect();
        found.sort();
        found.dedup();
        found
    };
    let working = own_adapters(0.);
    if !working.is_empty() {
        *known = working;
    }
    let mut used = known.clone();
    if used.is_empty() {
        // Open but idle on one card is certain; on several it is not.
        used = own_adapters(-1.);
        if used.len() != 1 {
            return None;
        }
    }
    let mut engines = std::collections::BTreeMap::<&str, GpuLoad>::new();
    for ((pid, adapter, engine), value) in parsed {
        if !used.iter().any(|u| u == adapter) {
            continue;
        }
        let e = engines.entry(engine).or_insert(GpuLoad {
            total: 0.,
            saver: 0.,
            windows: 0.,
        });
        e.total += value;
        if pid == own {
            e.saver += value;
        } else if windows.contains(&pid) {
            e.windows += value;
        }
    }
    let mut busiest = engines
        .into_values()
        .max_by(|a, b| a.total.total_cmp(&b.total))?;
    if busiest.total > 100. {
        let scale = 100. / busiest.total;
        busiest.saver *= scale;
        busiest.windows *= scale;
        busiest.total = 100.;
    }
    Some(busiest)
}
/// The meter covers the graphics part of an Intel chip, not a separate card.
/// The name does not tell them apart: Intel uses "Arc" for both.
pub fn on_intel_chip(info: &wgpu::AdapterInfo) -> bool {
    info.vendor == 0x8086 && info.device_type == wgpu::DeviceType::IntegratedGpu
}
/// Milliwatts by meter name -> (graphics, whole chip) in watts. `PP1` is the
/// graphics part of an Intel chip; `PKG` is the whole chip, once per socket.
#[cfg(any(windows, test))]
fn watts(readings: &[(String, f32)]) -> (Option<f32>, Option<f32>) {
    let sum = |suffix: &str| {
        let mut found = readings
            .iter()
            .filter(|(name, _)| name.to_ascii_uppercase().ends_with(suffix))
            .peekable();
        found.peek()?;
        Some(found.map(|(_, mw)| mw / 1000.).sum::<f32>())
    };
    // A meter without a sensor reads zero for the whole chip.
    match sum("_PKG").filter(|w| *w > 0.) {
        Some(chip) => (sum("_PP1"), Some(chip)),
        None => (None, None),
    }
}
#[cfg(any(windows, target_os = "linux"))]
fn cpu_percent(busy: f64, elapsed: Duration, cores: usize) -> Option<f32> {
    let available = elapsed.as_secs_f64() * cores as f64;
    (available > 0.).then(|| (busy / available * 100.).clamp(0., 100.) as f32)
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::{ffi::c_void, mem::size_of, ptr::null_mut};
    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CounterItem {
        name: *const u16,
        status: u32,
        value: f64,
    }
    #[repr(C)]
    struct MemoryCounters {
        size: u32,
        faults: u32,
        peak_working_set: usize,
        working_set: usize,
        other: [usize; 6],
    }
    #[repr(C)]
    struct ProcessEntry {
        size: u32,
        usage: u32,
        pid: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        name: [u16; 260],
    }
    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut Handle) -> u32;
        fn PdhAddEnglishCounterW(
            query: Handle,
            path: *const u16,
            user: usize,
            counter: *mut Handle,
        ) -> u32;
        fn PdhCollectQueryData(query: Handle) -> u32;
        fn PdhGetFormattedCounterArrayW(
            counter: Handle,
            format: u32,
            bytes: *mut u32,
            count: *mut u32,
            items: *mut CounterItem,
        ) -> u32;
        fn PdhCloseQuery(query: Handle) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn GetProcessTimes(
            process: Handle,
            created: *mut u64,
            exited: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
        fn K32GetProcessMemoryInfo(process: Handle, out: *mut MemoryCounters, size: u32) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    const MORE_DATA: u32 = 0x8000_07D2;
    const AS_DOUBLE_UNCAPPED: u32 = 0x200 | 0x8000;
    const SNAPSHOT_PROCESSES: u32 = 2;

    struct Query {
        query: Handle,
        gpu: Option<Handle>,
        power: Option<Handle>,
    }
    impl Query {
        fn open() -> Option<Self> {
            let mut query = null_mut();
            // SAFETY: the out-pointer is valid; the handle is closed in Drop.
            if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
                return None;
            }
            // English names work in every display language of Windows.
            let add = |path: &str| {
                let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
                let mut counter = null_mut();
                // SAFETY: open query, NUL-terminated path, valid out-pointer.
                let ok =
                    unsafe { PdhAddEnglishCounterW(query, wide.as_ptr(), 0, &mut counter) } == 0;
                ok.then_some(counter)
            };
            let gpu = add(r"\GPU Engine(*)\Utilization Percentage");
            let power = add(r"\Energy Meter(*)\Power");
            let q = Self { query, gpu, power };
            q.collect();
            Some(q)
        }
        fn collect(&self) -> bool {
            // SAFETY: the query stays open for the lifetime of self.
            unsafe { PdhCollectQueryData(self.query) == 0 }
        }
        fn values(&self, counter: Option<Handle>) -> Option<Vec<(String, f32)>> {
            let counter = counter?;
            let item = size_of::<CounterItem>();
            let mut buffer: Vec<u64> = Vec::new();
            // Processes start between the two calls, so the size can change once or twice.
            for _ in 0..4 {
                let mut bytes = (buffer.len() * 8) as u32;
                let mut count = 0;
                let target = if buffer.is_empty() {
                    null_mut()
                } else {
                    buffer.as_mut_ptr().cast()
                };
                // SAFETY: target has room for `bytes` bytes and is 8-byte aligned.
                let status = unsafe {
                    PdhGetFormattedCounterArrayW(
                        counter,
                        AS_DOUBLE_UNCAPPED,
                        &mut bytes,
                        &mut count,
                        target,
                    )
                };
                if status == MORE_DATA {
                    buffer = vec![0; bytes as usize / 8 + 128];
                    continue;
                }
                if status != 0 || buffer.is_empty() || count as usize * item > buffer.len() * 8 {
                    return None;
                }
                // SAFETY: the call filled `count` items; names point into the same buffer.
                let items = unsafe { std::slice::from_raw_parts(target, count as usize) };
                return Some(
                    items
                        .iter()
                        .filter(|i| i.status <= 1 && i.value.is_finite() && !i.name.is_null())
                        .map(|i| (unsafe { text(i.name) }, i.value.max(0.) as f32))
                        .collect(),
                );
            }
            None
        }
    }
    impl Drop for Query {
        fn drop(&mut self) {
            // SAFETY: closes the query and its counters once.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
    /// SAFETY: `p` must point to a NUL-terminated string.
    unsafe fn text(p: *const u16) -> String {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    pub struct Probe {
        query: Option<Query>,
        cores: usize,
        clock: Instant,
        busy: Option<f64>,
        compositors: Vec<u32>,
        /// Adapters on which this process last did graphics work.
        adapters: Vec<String>,
        reads: u32,
    }
    impl Probe {
        pub fn new() -> Self {
            Self {
                query: Query::open(),
                cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
                clock: Instant::now(),
                busy: busy_seconds(),
                compositors: compositors(),
                adapters: Vec::new(),
                reads: 0,
            }
        }
        pub fn read(&mut self) -> Load {
            self.reads += 1;
            // The compositor restarts very rarely.
            if self.reads % 30 == 0 {
                self.compositors = compositors();
            }
            let (now, busy) = (Instant::now(), busy_seconds());
            let cpu = busy.zip(self.busy).and_then(|(now_busy, before)| {
                cpu_percent(now_busy - before, now - self.clock, self.cores)
            });
            (self.clock, self.busy) = (now, busy);
            let mut load = Load {
                cpu,
                memory_mb: memory_mb(),
                ..Load::default()
            };
            if let Some(q) = self.query.as_ref().filter(|q| q.collect()) {
                load.gpu = q.values(q.gpu).and_then(|v| {
                    gpu_load(
                        &v,
                        std::process::id(),
                        &self.compositors,
                        &mut self.adapters,
                    )
                });
                (load.gpu_watts, load.chip_watts) =
                    q.values(q.power).map_or((None, None), |v| watts(&v));
            }
            load
        }
    }
    fn busy_seconds() -> Option<f64> {
        let (mut created, mut exited, mut kernel, mut user) = (0, 0, 0, 0);
        // SAFETY: the pseudo handle needs no closing; FILETIME is two u32, read as one u64.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        (ok != 0).then(|| (kernel + user) as f64 / 1e7)
    }
    fn memory_mb() -> Option<f32> {
        let size = size_of::<MemoryCounters>() as u32;
        // SAFETY: plain integers; the call writes at most `size` bytes.
        unsafe {
            let mut m: MemoryCounters = std::mem::zeroed();
            m.size = size;
            (K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size) != 0)
                .then(|| m.working_set as f32 / (1024. * 1024.))
        }
    }
    /// Process ids of the Windows compositor, dwm.exe (one per session).
    fn compositors() -> Vec<u32> {
        let mut found = Vec::new();
        // SAFETY: the entry has its size set; the snapshot handle is closed below.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(SNAPSHOT_PROCESSES, 0);
            if snapshot as isize == -1 {
                return found;
            }
            let mut entry: ProcessEntry = std::mem::zeroed();
            entry.size = size_of::<ProcessEntry>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                let end = entry.name.iter().position(|&c| c == 0).unwrap_or(260);
                if String::from_utf16_lossy(&entry.name[..end]).eq_ignore_ascii_case("dwm.exe") {
                    found.push(entry.pid);
                }
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        found
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    /// Processor and memory only: there is no common graphics or power counter
    /// that works without administrator rights.
    pub struct Probe {
        cores: usize,
        clock: Instant,
        busy: Option<f64>,
    }
    impl Probe {
        pub fn new() -> Self {
            Self {
                cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
                clock: Instant::now(),
                busy: busy_seconds(),
            }
        }
        pub fn read(&mut self) -> Load {
            let (now, busy) = (Instant::now(), busy_seconds());
            let cpu = busy.zip(self.busy).and_then(|(now_busy, before)| {
                cpu_percent(now_busy - before, now - self.clock, self.cores)
            });
            (self.clock, self.busy) = (now, busy);
            Load {
                cpu,
                memory_mb: memory_mb(),
                ..Load::default()
            }
        }
    }
    fn busy_seconds() -> Option<f64> {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        // The process name is in brackets and can contain spaces.
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
        let user: f64 = fields.next()?.parse().ok()?;
        let kernel: f64 = fields.next()?.parse().ok()?;
        // Linux reports these times in 1/100 s.
        Some((user + kernel) / 100.)
    }
    fn memory_mb() -> Option<f32> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
        let kb: f32 = line.split_whitespace().next()?.parse().ok()?;
        Some(kb / 1024.)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    pub struct Probe;
    impl Probe {
        pub fn new() -> Self {
            Self
        }
        pub fn read(&mut self) -> super::Load {
            super::Load::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn named(list: &[(&str, f32)]) -> Vec<(String, f32)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }
    #[test]
    fn gpu_load_is_the_busiest_engine_split_by_process() {
        let readings = named(&[
            ("pid_7_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 24.),
            ("pid_9_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 25.),
            ("pid_5_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 1.),
            ("pid_5_luid_0x0_0xA_phys_0_eng_1_engtype_VideoDecode", 30.),
            // Another card that the saver does not use.
            ("pid_5_luid_0x0_0xB_phys_0_eng_0_engtype_3D", 90.),
            ("unexpected", 99.),
        ]);
        let g = gpu_load(&readings, 7, &[9], &mut Vec::new()).unwrap();
        assert_eq!((g.total, g.saver, g.windows), (50., 24., 25.));
    }
    #[test]
    fn gpu_load_at_zero_above_hundred_and_missing() {
        let name = "pid_7_luid_0x0_0xA_phys_0_eng_0_engtype_3D";
        let other = "pid_8_luid_0x0_0xA_phys_0_eng_0_engtype_3D";
        let g = gpu_load(&named(&[(name, 0.), (other, 0.)]), 7, &[], &mut Vec::new()).unwrap();
        assert_eq!((g.total, g.saver, g.windows), (0., 0., 0.));
        let g = gpu_load(
            &named(&[(name, 80.), (other, 80.)]),
            7,
            &[],
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!((g.total, g.saver), (100., 50.));
        assert_eq!(gpu_load(&[], 7, &[], &mut Vec::new()), None);
    }
    #[test]
    fn gpu_load_never_shows_a_card_that_the_saver_is_not_known_to_use() {
        let own_a = "pid_7_luid_0x0_0xA_phys_0_eng_0_engtype_3D";
        let own_b = "pid_7_luid_0x0_0xB_phys_0_eng_0_engtype_3D";
        let game_a = "pid_5_luid_0x0_0xA_phys_0_eng_0_engtype_3D";
        let game_b = "pid_5_luid_0x0_0xB_phys_0_eng_0_engtype_3D";
        let mut known = Vec::new();
        let mut total =
            |list: &[(&str, f32)]| gpu_load(&named(list), 7, &[], &mut known).map(|g| g.total);
        // Nothing of the saver yet, or idle on two cards: unknown, not the busy card.
        assert_eq!(total(&[(game_a, 5.), (game_b, 90.)]), None);
        let idle = [(own_a, 0.), (own_b, 0.), (game_a, 5.), (game_b, 90.)];
        assert_eq!(total(&idle), None);
        // Idle on one card only: that card.
        assert_eq!(total(&[(own_a, 0.), (game_a, 5.), (game_b, 90.)]), Some(5.));
        assert_eq!(total(&idle), None);
        // Once it has worked on a card, an idle second still shows that card.
        assert_eq!(
            total(&[(own_a, 20.), (game_a, 5.), (game_b, 90.)]),
            Some(25.)
        );
        assert_eq!(total(&idle), Some(5.));
        assert_eq!(total(&[(game_a, 5.), (game_b, 90.)]), Some(5.));
        // It moves to the other card; then that card disappears.
        assert_eq!(total(&[(own_a, 0.), (own_b, 3.), (game_b, 90.)]), Some(93.));
        assert_eq!(total(&[(game_a, 5.)]), None);
    }
    #[test]
    fn chip_power_belongs_only_to_integrated_intel_graphics() {
        use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other};
        let info = |name: &str, vendor, device_type| wgpu::AdapterInfo {
            name: name.into(),
            vendor,
            device: 0,
            device_type,
            driver: String::new(),
            driver_info: String::new(),
            backend: wgpu::Backend::Vulkan,
        };
        for (name, vendor, kind, expected) in [
            ("Intel(R) Iris(R) Xe Graphics", 0x8086, IntegratedGpu, true),
            ("Intel(R) Arc(TM) Graphics", 0x8086, IntegratedGpu, true),
            ("Intel(R) Arc(TM) A770 Graphics", 0x8086, DiscreteGpu, false),
            ("Intel(R) Graphics", 0x8086, Other, false),
            ("AMD Radeon(TM) Graphics", 0x1002, IntegratedGpu, false),
            ("NVIDIA GeForce RTX 4070", 0x10de, DiscreteGpu, false),
            ("llvmpipe", 0x10005, Cpu, false),
        ] {
            assert_eq!(on_intel_chip(&info(name, vendor, kind)), expected, "{name}");
        }
    }
    #[test]
    fn power_is_in_watts_and_absent_without_a_sensor() {
        let all = named(&[
            ("RAPL_Package0_PKG", 14200.),
            ("RAPL_Package0_PP0", 3000.),
            ("RAPL_Package0_PP1", 5200.),
            ("_Total", 0.),
        ]);
        assert_eq!(watts(&all), (Some(5.2), Some(14.2)));
        assert_eq!(watts(&all[..1]), (None, Some(14.2)));
        assert_eq!(watts(&named(&[("RAPL_Package0_PKG", 0.)])), (None, None));
        assert_eq!(watts(&[]), (None, None));
    }
    #[test]
    fn log_text_has_only_the_readings_that_exist() {
        let mut load = Load::default();
        assert_eq!(load.describe(), "");
        load.cpu = Some(4.14);
        load.gpu_watts = Some(5.);
        assert_eq!(load.describe(), "CPU 4.1%, GPU power 5.0 W");
    }
    /// The real counters of this computer, through the real thread.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn sampler_reads_this_process_and_stops_when_dropped() {
        let sampler = Sampler::start().unwrap();
        assert_eq!(sampler.latest(), None);
        let deadline = Instant::now() + Duration::from_secs(20);
        let load = loop {
            if let Some(load) = sampler.latest() {
                break load;
            }
            assert!(Instant::now() < deadline, "no reading");
            std::thread::sleep(Duration::from_millis(50));
        };
        eprintln!("This computer: {}", load.describe());
        assert!((0. ..=100.).contains(&load.cpu.unwrap()));
        assert!(load.memory_mb.unwrap() > 1.);
        let shared = Arc::downgrade(&sampler.latest);
        drop(sampler);
        while shared.strong_count() > 0 {
            assert!(Instant::now() < deadline, "thread still runs");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
