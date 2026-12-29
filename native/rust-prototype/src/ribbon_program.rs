//! The steady ribbon fragment shader with the material and camera mode baked in.
//!
//! These values never change within a draw, but the shared shader reads them at
//! run time, so every fragment carries the code of all materials. As constants,
//! they let the compiler drop the unused branches. The formulas stay the same.

use std::{
    borrow::Cow,
    io,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

/// Everything that is a constant in one specialized ribbon program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RibbonKey {
    pub material: u8,
    pub garland: bool,
    /// `Follow` as the shader sees it: orbit 0, center 1, chase 2.
    pub follow: u8,
    /// The vertex program: packed and indexed draws use `compact_vs`.
    pub compact: bool,
}

const ENTRY: &str = "@fragment\nfn fs(v:VertexOut)->@location(0) vec4<f32>{\n";
// Ribbon geometry always has kind 0; particles keep the shared program.
const RIBBON_ENTRY: &str = "@fragment\nfn fs(ribbon:VertexOut)->@location(0) vec4<f32>{\n    var v=ribbon;\n    v.kind=0u;\n";

const POSITION: &str = "@builtin(position) pos:";

/// The shared shader, which also supplies the vertex program of every ribbon.
///
/// A Vulkan driver compiles the vertex code again for each fragment program.
/// Intel's rounds positions differently for one that reads fewer inputs, which
/// changed a few colour values by 2 of 255. `@invariant` forbids that. DirectX
/// compiles the two separately, so it needs no mark and keeps its programs.
pub(super) fn shared_source(vulkan: bool) -> Cow<'static, str> {
    let steady = include_str!("trefoil.wgsl");
    if !vulkan || std::env::var("RIBBON_MARK").as_deref() == Ok("0") {
        return steady.into();
    }
    assert_eq!(
        steady.matches(POSITION).count(),
        1,
        "ribbon position anchor"
    );
    steady
        .replace(POSITION, "@builtin(position) @invariant pos:")
        .into()
}

pub(super) fn source(key: RibbonKey) -> String {
    let mut source = source_from(include_str!("trefoil.wgsl"), key);
    if trim_mode() > 0 {
        source = only(&source, &["fs"]);
    }
    // A program no driver has seen before, for the price of a cold compilation.
    let Ok(salt) = std::env::var("RIBBON_SALT") else { return source };
    source.replace("    v.kind=0u;\n", &format!("    v.kind=0u;\n    if(ribbon.pos.x < -{salt}.0){{discard;}}\n"))
}

fn source_from(steady: &str, key: RibbonKey) -> String {
    let steady = steady.replace("\r\n", "\n");
    assert_eq!(
        steady.matches(ENTRY).count(),
        1,
        "ribbon shader entry anchor"
    );
    let mut shader = steady.replace(ENTRY, RIBBON_ENTRY);
    if std::env::var("RIBBON_KEEP").as_deref() == Ok("1") {
        shader = shader.replace(RIBBON_ENTRY, &format!("{RIBBON_ENTRY}    if p.scene.y<0.0 {{return vec4<f32>(ribbon.uv,ribbon.freshness,ribbon.depth)+vec4<f32>(ribbon.spot,f32(ribbon.kind),ribbon.radius,ribbon.camera_z);}}\n"));
    }
    for (runtime, constant) in [
        ("p.geometry.w", "RIBBON_MATERIAL"),
        ("p.tint.w", "RIBBON_GARLAND"),
        ("p.camera.z", "RIBBON_FOLLOW"),
    ] {
        assert!(shader.contains(runtime), "ribbon shader value {runtime}");
        shader = shader.replace(runtime, constant);
    }
    format!(
        "const RIBBON_MATERIAL:f32={}.0;\nconst RIBBON_GARLAND:f32={}.0;\nconst RIBBON_FOLLOW:f32={}.0;\n{shader}",
        key.material,
        u8::from(key.garland),
        key.follow,
    )
}

/// Only the functions that `entries` use. Everything else stays as it is.
pub(super) fn only(source: &str, entries: &[&str]) -> String {
    let source = source.replace("\r\n", "\n");
    let mut items: Vec<(&str, String)> = Vec::new();
    let mut lines = source.lines();
    let mut attribute = String::new();
    while let Some(line) = lines.next() {
        if matches!(line.trim_end(), "@vertex" | "@fragment") {
            attribute = format!("{line}\n");
            continue;
        }
        let mut text = std::mem::take(&mut attribute) + line + "\n";
        let mut name = "";
        if let Some(rest) = line.strip_prefix("fn ") {
            name = rest.split('(').next().unwrap();
            let one_line = line.matches('{').count() == line.matches('}').count()
                && line.trim_end().ends_with('}');
            while !one_line {
                let line = lines.next().expect("end of a shader function");
                text += line;
                text.push('\n');
                if line == "}" {
                    break;
                }
            }
        }
        items.push((name, text));
    }
    let mut used: Vec<&str> = entries.to_vec();
    let mut next = 0;
    while next < used.len() {
        let (_, text) = items.iter().find(|i| i.0 == used[next]).expect("shader function");
        next += 1;
        for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if !used.contains(&word) {
                if let Some(item) = items.iter().find(|i| !i.0.is_empty() && i.0 == word) {
                    used.push(item.0);
                }
            }
        }
    }
    let kept = items.iter().filter(|i| i.0.is_empty() || used.contains(&i.0));
    kept.map(|i| i.1.as_str()).collect()
}
pub(super) fn trim_mode() -> u32 {
    std::env::var("RIBBON_TRIM").map_or(0, |v| v.parse().unwrap())
}

/// Finished programs, and at most one in the making.
///
/// Generic, so that the tests can drive it without a graphics device.
pub(super) struct RibbonCache<T> {
    /// Least recently used first.
    ready: Vec<(RibbonKey, T)>,
    loading: Option<(RibbonKey, Receiver<T>)>,
    /// Compilation is deterministic, so these keys are not tried again.
    failed: Vec<RibbonKey>,
    failed_starts: u32,
    next_start: Option<Instant>,
}

impl<T> RibbonCache<T> {
    /// Switching back to a recent palette or camera mode needs no compilation.
    pub const CAPACITY: usize = 8;
    /// A worker thread that cannot start may be a passing shortage.
    const START_ATTEMPTS: u32 = 3;
    const START_DELAY: Duration = Duration::from_secs(5);

    pub fn new() -> Self {
        Self {
            ready: Vec::new(),
            loading: None,
            failed: Vec::new(),
            failed_starts: 0,
            next_start: None,
        }
    }

    pub fn get(&self, key: RibbonKey) -> Option<&T> {
        self.ready
            .iter()
            .find(|(ready, _)| *ready == key)
            .map(|(_, program)| program)
    }

    /// Call once per frame with the key this frame draws.
    pub fn poll(
        &mut self,
        key: RibbonKey,
        now: Instant,
        start: impl FnOnce(RibbonKey) -> io::Result<Receiver<T>>,
    ) {
        // Before anything is stored: the key in use must never be the oldest.
        if let Some(at) = self.ready.iter().position(|(ready, _)| *ready == key) {
            self.ready[at..].rotate_left(1);
        }
        if let Some((loading, result)) = &self.loading {
            let loading = *loading;
            match result.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(program) => {
                    let capacity = std::env::var("RIBBON_CAPACITY").map_or(Self::CAPACITY, |v| v.parse().unwrap());
                    if self.ready.len() >= capacity {
                        self.ready.remove(0);
                    }
                    self.ready.push((loading, program));
                }
                Err(TryRecvError::Disconnected) => {
                    eprintln!("Ribbon program {loading:?} failed; keeping the shared one");
                    self.failed.push(loading);
                }
            }
            self.loading = None;
        }
        if self.get(key).is_some()
            || self.failed.contains(&key)
            || self.failed_starts == Self::START_ATTEMPTS
            || self.next_start.is_some_and(|at| now < at)
        {
            return;
        }
        match start(key) {
            Ok(result) => {
                self.loading = Some((key, result));
                self.failed_starts = 0;
                self.next_start = None;
            }
            Err(error) => {
                eprintln!("Ribbon program worker did not start: {error}");
                self.failed_starts += 1;
                self.next_start = Some(now + Self::START_DELAY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn every_specialized_ribbon_program_is_valid_wgsl() {
        for material in 0..=17 {
            for follow in 0..=2 {
                for garland in [false, true] {
                    let source = source(RibbonKey {
                        material,
                        garland,
                        follow,
                        compact: false,
                    });
                    let module = naga::front::wgsl::parse_str(&source).unwrap();
                    naga::valid::Validator::new(
                        naga::valid::ValidationFlags::all(),
                        naga::valid::Capabilities::all(),
                    )
                    .validate(&module)
                    .unwrap();
                }
            }
        }
    }

    #[test]
    fn only_vulkan_marks_the_position_as_invariant() {
        assert_eq!(shared_source(false), include_str!("trefoil.wgsl"));
        let module = naga::front::wgsl::parse_str(&shared_source(true)).unwrap();
        for entry in ["vs", "compact_vs"] {
            let entry = module.entry_points.iter().find(|e| e.name == entry);
            let output = entry.unwrap().function.result.as_ref().unwrap().ty;
            let naga::TypeInner::Struct { members, .. } = &module.types[output].inner else {
                panic!("vertex output is a struct")
            };
            assert_eq!(
                members[0].binding,
                Some(naga::Binding::BuiltIn(naga::BuiltIn::Position {
                    invariant: true
                }))
            );
        }
    }

    fn key(material: u8) -> RibbonKey {
        RibbonKey {
            material,
            garland: false,
            follow: 0,
            compact: false,
        }
    }

    fn never(_: RibbonKey) -> io::Result<Receiver<u8>> {
        panic!("unexpected compilation")
    }

    /// Compile `material` completely; the program is its own number.
    fn load(cache: &mut RibbonCache<u8>, material: u8, now: Instant) {
        let (tx, rx) = channel();
        cache.poll(key(material), now, |_| Ok(rx));
        assert_eq!(cache.get(key(material)), None, "not ready yet");
        tx.send(material).unwrap();
        cache.poll(key(material), now, never);
        assert_eq!(cache.get(key(material)), Some(&material));
    }

    #[test]
    fn a_program_is_offered_only_for_its_own_key() {
        let (mut cache, now) = (RibbonCache::new(), Instant::now());
        let (tx, rx) = channel();
        cache.poll(key(1), now, |_| Ok(rx));
        // The palette changes twice while the first program compiles.
        cache.poll(key(2), now, never);
        cache.poll(key(3), now, never);
        tx.send(1).unwrap();
        let (tx, rx) = channel();
        cache.poll(key(3), now, |wanted| {
            assert_eq!(wanted, key(3), "skip the palette nobody waits for");
            Ok(rx)
        });
        assert_eq!(cache.get(key(3)), None, "the late result is not for key 3");
        assert_eq!(cache.get(key(2)), None);
        assert_eq!(cache.get(key(1)), Some(&1));
        tx.send(3).unwrap();
        cache.poll(key(3), now, never);
        assert_eq!(cache.get(key(3)), Some(&3));
    }

    #[test]
    fn a_late_result_never_evicts_the_program_in_use() {
        let (mut cache, now) = (RibbonCache::new(), Instant::now());
        for material in 0..8 {
            load(&mut cache, material, now);
        }
        // 0 is the oldest. Start 8, return to 0, then 8 arrives.
        let (tx, rx) = channel();
        cache.poll(key(8), now, |_| Ok(rx));
        cache.poll(key(0), now, never);
        tx.send(8).unwrap();
        cache.poll(key(0), now, never);
        assert_eq!(cache.get(key(0)), Some(&0), "in use");
        assert_eq!(cache.get(key(1)), None, "least recently used");
        assert_eq!(cache.get(key(8)), Some(&8));
        assert_eq!(cache.ready.len(), RibbonCache::<u8>::CAPACITY);
    }

    #[test]
    fn a_failed_compilation_is_not_repeated_and_blocks_no_other_key() {
        let (mut cache, now) = (RibbonCache::new(), Instant::now());
        let (tx, rx) = channel::<u8>();
        cache.poll(key(1), now, |_| Ok(rx));
        drop(tx); // What a panicking worker does.
        cache.poll(key(1), now, never);
        cache.poll(key(1), now + Duration::from_secs(60), never);
        assert_eq!(cache.get(key(1)), None);
        load(&mut cache, 2, now);
    }

    #[test]
    fn a_worker_that_cannot_start_is_retried_later_and_only_three_times() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let refuse = |_| Err(io::Error::other("no thread"));
        let mut cache = RibbonCache::<u8>::new();
        cache.poll(key(1), at(0), refuse);
        cache.poll(key(1), at(4), never);
        load(&mut cache, 1, at(5));
        for seconds in [10, 15, 20] {
            cache.poll(key(2), at(seconds), refuse);
        }
        cache.poll(key(2), at(600), never);
        assert_eq!(cache.get(key(1)), Some(&1), "finished programs stay");
    }

    #[test]
    fn closing_during_a_compilation_leaves_the_worker_harmless() {
        let mut cache = RibbonCache::new();
        let (tx, rx) = channel();
        cache.poll(key(1), Instant::now(), |_| Ok(rx));
        drop(cache);
        assert!(tx.send(1).is_err());
    }

    #[test]
    fn specialized_source_is_identical_for_lf_and_crlf_checkouts() {
        let key = RibbonKey {
            material: 4,
            garland: false,
            follow: 2,
            compact: false,
        };
        let lf = include_str!("trefoil.wgsl").replace("\r\n", "\n");
        assert_eq!(
            source_from(&lf, key),
            source_from(&lf.replace('\n', "\r\n"), key)
        );
    }
}
