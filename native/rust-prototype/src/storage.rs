use crate::curve::{compile, Formula};
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_CURVES: usize = 256;
const TOUR_FILE: &str = "tour-seen";
const AUTO_INTERVAL_FILE: &str = "auto-camera-interval.txt";
const CLOCK_FILE: &str = "tree-clock-preferences.json";
pub type ClockPreferences = std::collections::BTreeMap<String, bool>;
pub const PROJECT_URL: &str = "https://github.com/HerrIves/math-screensaver";
const ISSUE_FORM: &str = "https://github.com/HerrIves/math-screensaver/issues/new";
// Conservative URL budget for browser/OS launch compatibility; never truncate.
const ISSUE_URL_MAX_BYTES: usize = 2000;

#[derive(Clone, Debug)]
pub struct CollectionProposal {
    json: String,
    title: String,
    body: String,
    url: String,
    can_prefill: bool,
}
impl CollectionProposal {
    pub fn from_formula(formula: &Formula) -> Result<Self, String> {
        compile(formula)?;
        let json = serde_json::to_string_pretty(formula).map_err(|e| e.to_string())?;
        // Keep the JSON lossless and inside a Markdown code fence. Its arbitrary
        // string fields cannot introduce a literal unescaped line break.
        let safe_name: String = formula
            .name
            .chars()
            .map(|c| {
                if c.is_control() {
                    ' '
                } else if c == '@' {
                    '＠'
                } else {
                    c
                }
            })
            .collect();
        let title = format!("Collection proposal: {}", safe_name.trim());
        let body = format!("Please consider this validated mathematical formula for the native collection.\n\n~~~json\n{json}\n~~~");
        let title_url = format!("{ISSUE_FORM}?title={}", query_encode(&title));
        let full = format!("{title_url}&body={}", query_encode(&body));
        let can_prefill = full.len() <= ISSUE_URL_MAX_BYTES;
        let url = if can_prefill { full } else { title_url };
        Ok(Self {
            json,
            title,
            body,
            url,
            can_prefill,
        })
    }
    pub fn json(&self) -> &str {
        &self.json
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn body(&self) -> &str {
        &self.body
    }
    pub fn can_prefill(&self) -> bool {
        self.can_prefill
    }
    pub fn matches_formula(&self, formula: &Formula) -> bool {
        serde_json::to_string_pretty(formula).is_ok_and(|json| json == self.json)
    }
    pub fn open_form(&self) -> Result<(), String> {
        self.open_form_with(open_approved)
    }
    fn open_form_with(
        &self,
        open: impl FnOnce(ApprovedLink<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        open(ApprovedLink::CollectionIssue(self))
    }
}
fn query_encode(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            // Fixed destination plus fully encoded UTF-8 data, never raw syntax.
            write!(&mut out, "%{byte:02X}").expect("writing to String cannot fail");
        }
    }
    out
}

pub const APPROVED_DONATION: &str = "https://www.paypal.com/qrcodes/p2pqrc/9BAKNHYAQLM94";
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LocalData {
    #[serde(default)]
    pub curves: Vec<Formula>,
    #[serde(default)]
    pub selected: Option<Formula>,
    #[serde(
        default,
        deserialize_with = "read_palette_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub palette: Option<String>,
    #[serde(
        default,
        deserialize_with = "read_palette",
        skip_serializing_if = "Option::is_none"
    )]
    pub point_effect: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "read_bool"
    )]
    pub match_particle_palette: bool,
    #[serde(
        default,
        deserialize_with = "read_speed",
        skip_serializing_if = "Option::is_none"
    )]
    pub speed: Option<f32>,
    #[serde(
        default,
        deserialize_with = "read_display",
        skip_serializing_if = "Option::is_none"
    )]
    pub display: Option<String>,
    /// Written by early test builds of the tour; accepted, ignored and dropped by
    /// the next save. The choice is a separate file now, see `Store::tour_seen`.
    #[serde(default, skip_serializing, rename = "tour_seen")]
    pub old_tour_seen: serde::de::IgnoredAny,
}
fn is_false(value: &bool) -> bool {
    !*value
}
fn read_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_bool()
        .unwrap_or(false))
}
// Retired IDs are accepted only as a palette choice. The old schema actually
// wrote names; leave every other historical conversion alone.
fn read_palette_choice<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    match value.as_u64() {
        Some(18) => Ok(Some("Electric Fork".into())),
        Some(19) => Ok(Some("Electric Gap".into())),
        _ => Ok(value.as_str().map(str::to_owned)),
    }
}
fn read_palette<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .map(str::to_owned))
}
fn read_display<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .filter(|s| s.len() <= 2048 && (s.starts_with("id:") || s.starts_with("pos:")))
        .map(str::to_owned))
}
fn read_speed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| {
            v.is_finite() && (crate::camera::MIN_SPEED..=crate::camera::MAX_SPEED).contains(v)
        }))
}
fn save_error(stage: &str, e: &std::io::Error) -> String {
    format!(
        "{stage} (profile/curves.json): {:?}, OS error {}. No existing file was changed.",
        e.kind(),
        e.raw_os_error()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "none".into())
    )
}
fn retry_replace(
    mut replace: impl FnMut() -> std::io::Result<()>,
    windows: bool,
    mut wait: impl FnMut(u64),
) -> std::io::Result<()> {
    for delay in [15, 30, 60, 120, 0] {
        match replace() {
            Ok(()) => return Ok(()),
            Err(e) if windows && delay != 0 && matches!(e.raw_os_error(), Some(32 | 33)) => {
                wait(delay)
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
#[derive(Debug)]
pub struct SaveFailure {
    message: String,
    recoverable: bool,
}
impl std::fmt::Display for SaveFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl SaveFailure {
    fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            recoverable: false,
        }
    }
    fn io(stage: &str, e: &std::io::Error) -> Self {
        Self::plain(save_error(stage, e))
    }
    pub fn can_recover(&self) -> bool {
        self.recoverable
    }
}
fn read_profile(path: &Path, strict: bool) -> Result<LocalData, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Local collection is too large; original file was not changed.".into());
    }
    let mut data: LocalData = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid local collection; original file kept.")?;
    if data.curves.len() > MAX_CURVES {
        return Err("Local collection exceeds the maximum number of curves.".into());
    }
    if data.curves.iter().any(|f| compile(f).is_err()) {
        return Err("Local collection contains an invalid formula; original file kept.".into());
    }
    if data.selected.as_ref().is_some_and(|f| compile(f).is_err()) {
        if strict {
            return Err("Invalid generation selection".into());
        }
        data.selected = None;
    }
    Ok(data)
}
/// Applies the changes made in this window (`base` -> `ours`) to the newest
/// `disk` list, so that formulas saved by another window are kept. Edits keep
/// their index in `ours`; new formulas are appended to it.
pub fn merge_curves(
    base: &[Formula],
    disk: &[Formula],
    ours: &[Formula],
    selected: Option<&Formula>,
) -> Vec<Formula> {
    if disk == base {
        return ours.to_vec();
    }
    let mut merged = disk.to_vec();
    for (i, formula) in ours.iter().enumerate() {
        match base.get(i) {
            Some(old) if old == formula => {
                // Edited in another window: its version wins, but the formula
                // that is open here must not disappear.
                if selected == Some(formula) && !merged.contains(formula) {
                    merged.push(formula.clone());
                }
            }
            // The editor never reorders or deletes collection entries.
            // Replace the exact unchanged slot only; do not overwrite a
            // different equal formula on a concurrent edit or external reorder.
            Some(old) if merged.get(i) == Some(old) => merged[i] = formula.clone(),
            Some(_) if merged.contains(formula) => {}
            Some(_) => merged.push(formula.clone()),
            None if merged.contains(formula) => {}
            None => merged.push(formula.clone()),
        }
    }
    merged
}
fn generation_key(name: &str) -> Option<(u128, u32, u16)> {
    let core = name.strip_prefix("curves-v1-")?.strip_suffix(".json")?;
    let mut parts = core.split('-');
    let t = parts.next()?;
    let p = parts.next()?;
    let c = parts.next()?;
    if parts.next().is_some()
        || t.len() != 39
        || p.len() != 10
        || c.len() != 3
        || !t
            .bytes()
            .chain(p.bytes())
            .chain(c.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((t.parse().ok()?, p.parse().ok()?, c.parse().ok()?))
}
fn generations(dir: &Path) -> Vec<((u128, u32, u16), PathBuf)> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            if !e.file_type().ok()?.is_file() {
                return None;
            }
            let name = e.file_name();
            Some((generation_key(name.to_str()?)?, e.path()))
        })
        .collect();
    out.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    out
}
#[cfg(windows)]
fn publish_new(temp: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let a: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
    let b: Vec<u16> = dest.as_os_str().encode_wide().chain(Some(0)).collect();
    // MOVEFILE_WRITE_THROUGH only: no replace-existing and no copy-across-volumes.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 8) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
#[cfg(not(windows))]
fn publish_new(temp: &Path, dest: &Path) -> std::io::Result<()> {
    // Atomic no-overwrite publication; the temp is removed by the caller.
    fs::hard_link(temp, dest)
}
const EXPERIMENTAL_PROFILE: &str = "profile-v1.1";
fn stable_profile_dir() -> Result<PathBuf, String> {
    ProjectDirs::from("io", "HerrIves", "MathSaver")
        .map(|p| p.data_local_dir().to_owned())
        .ok_or_else(|| "No local profile directory".into())
}
// Resolve existing ancestors (including symlinks/junctions) before comparing
// not-yet-created paths. This also handles relative/parent aliases.
fn directory_identity(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut existing = absolute.as_path();
    let mut missing = Vec::new();
    loop {
        match fs::canonicalize(existing) {
            Ok(mut resolved) => {
                for part in missing.into_iter().rev() {
                    if part == ".." {
                        resolved.pop();
                    } else {
                        resolved.push(part);
                    }
                }
                return Ok(resolved);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let part = existing
                    .components()
                    .next_back()
                    .ok_or("Cannot resolve profile directory")?;
                missing.push(part.as_os_str().to_os_string());
                existing = existing
                    .parent()
                    .ok_or("Cannot resolve profile directory")?;
            }
            Err(e) => return Err(format!("Cannot resolve profile directory: {e}")),
        }
    }
}
// Windows canonical names are not globally unique: an administrative UNC
// share can point at exactly the same files as a local drive. Experimental
// writable profiles and recovery destinations must be ordinary local disks;
// fail closed for network/device aliases instead of comparing their spelling.
#[cfg(windows)]
fn windows_local_path_prefix(path: &Path, require_disk: bool) -> bool {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => !require_disk,
    }
}
#[cfg(windows)]
fn ensure_local_profile_path(path: &Path) -> Result<(), String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    use std::path::{Component, Prefix};
    let rejected = || {
        "Choose an ordinary local disk for the experimental profile or recovery export. Network and device aliases are not supported.".to_owned()
    };
    if !windows_local_path_prefix(path, false) {
        return Err(rejected());
    }
    // Canonicalize existing ancestors, checking mapped drives and junctions
    // even when the requested child does not exist yet.
    let resolved = directory_identity(path)?;
    if !windows_local_path_prefix(&resolved, true) {
        return Err(rejected());
    }
    let Some(Component::Prefix(prefix)) = resolved.components().next() else {
        return Err(rejected());
    };
    let drive = match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
        _ => return Err(rejected()),
    };
    let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
    // DRIVE_REMOVABLE=2, DRIVE_FIXED=3, DRIVE_RAMDISK=6. Never permit
    // unknown/no-root, mapped remote or optical drives as writable profiles.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
        return Err(rejected());
    }
    Ok(())
}
#[cfg(not(windows))]
fn ensure_local_profile_path(_: &Path) -> Result<(), String> {
    Ok(())
}
fn same_directory(a: &Path, b: &Path) -> Result<bool, String> {
    let a = directory_identity(a)?;
    let b = directory_identity(b)?;
    #[cfg(windows)]
    {
        Ok(a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        Ok(a == b)
    }
}
/// Recover the 1.0-compatible portion into a separate JSON file; never modify
/// the source, publish over an existing file, or silently repair live profiles.
pub fn export_stable_compatible_profile(source: &Path, destination: &Path) -> Result<(), String> {
    let source_dir = source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let destination_dir = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stable = stable_profile_dir()?;
    ensure_local_profile_path(&stable)?;
    // The source must also resolve locally so a UNC alias cannot defeat the
    // separate-folder check for an otherwise local export destination.
    ensure_local_profile_path(source_dir)?;
    ensure_local_profile_path(destination_dir)?;
    if same_directory(source_dir, destination_dir)?
        || same_directory(&stable, destination_dir)?
        || same_directory(&stable.join(EXPERIMENTAL_PROFILE), destination_dir)?
    {
        return Err(
            "Export to a separate existing folder, not the source or live 1.0 profile.".into(),
        );
    }
    if destination.extension().and_then(|s| s.to_str()) != Some("json") {
        return Err("Choose a new .json export file.".into());
    }
    let mut data = compatible_projection(&read_profile(source, true)?)?;
    data.curves.retain(|f| f.fractal.is_none());
    if data.selected.as_ref().is_some_and(|f| f.fractal.is_some()) {
        data.selected = None;
    }
    let bytes = serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?;
    let temp = destination_dir.join(format!(
        ".compatible-{}-{}.tmp",
        std::process::id(),
        stamp()
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let result = file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string());
    drop(file);
    let result = result.and_then(|_| {
        if read_profile(&temp, true)? != data {
            return Err("Export did not validate.".into());
        }
        publish_new(&temp, destination)
            .map_err(|e| format!("Export could not create a new file (existing files kept): {e}"))
    });
    let _ = fs::remove_file(temp);
    result
}
const EXTENSION_JOURNAL: &str = "curves-extensions-v1.json";
const EXTENSION_REQUIRED: &str = "curves-extensions-v1.required";
// Full committed and pending profiles plus either one valid prior profile or
// a 2x exact byte witness of a bounded unreadable original, with JSON overhead.
const MAX_EXTENSION_BYTES: u64 = 5 * MAX_BYTES;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum UnreadableOriginal {
    ExactHex(String),
    Unverifiable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionRecord {
    generation: String,
    full: LocalData,
    // Required only for an unpublished transaction. An old writer may have
    // edited curves.json in place since this transaction was staged.
    before: Option<LocalData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unreadable_before: Option<UnreadableOriginal>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionJournal {
    committed: Option<ExtensionRecord>,
    pending: Option<ExtensionRecord>,
}

fn legacy_formula(f: &Formula) -> bool {
    use crate::curve::{FractalKind, RecurrenceKind};
    !f.is_changing_attractor()
        && f.fractal.as_ref().is_none_or(|v| {
            matches!(
                v.kind,
                FractalKind::KochSnowflake | FractalKind::HeighwayDragon
            )
        })
        && f.recurrence
            .as_ref()
            .is_none_or(|v| v.kind == RecurrenceKind::SinCosMap)
}

fn spatial_builtin_alias(f: &Formula) -> Option<Formula> {
    use crate::curve::FractalKind;
    let v = f.fractal.as_ref()?;
    // Only the canonical built-in selections are interchangeable. Never
    // reinterpret a user-authored spatial formula as its planar variant.
    let old_kind = match (f.name.as_str(), v.kind, v.depth.as_str()) {
        ("Koch snowflake", FractalKind::SpatialKoch, "5") => FractalKind::KochSnowflake,
        ("Heighway dragon", FractalKind::SpatialDragon, "11") => FractalKind::HeighwayDragon,
        _ => return None,
    };
    // Keep the retired canonical Koch alias for historical extension journals.
    // Recomputing a different projection after retirement would invalidate an
    // old read/write witness and could make unrelated saved formulas unreadable.
    if !f.is_retired_builtin()
        && !crate::curve::builtin_formulas()
            .ok()?
            .iter()
            .any(|b| b == f)
    {
        return None;
    }
    let mut alias = f.clone();
    alias.fractal.as_mut()?.kind = old_kind;
    Some(alias)
}

fn compatible_palette(value: &str) -> &str {
    match value {
        "Gold" | "Teal" | "Blue" | "Violet" | "Pink" | "Garland" | "Neon" | "Silver"
        | "Stardust" | "Neon Tube" | "Neon Arc" | "Gold Satin" | "Gold Mirror"
        | "Silver Mercury" | "Silver Chrome" | "Stardust Nebula" | "Stardust Trail" => value,
        "Lime" => "Neon",
        "Ice" => "Silver",
        "Lavender" => "Stardust",
        "Water Caustic" | "Water Current" | "Electric Lightning" | "Electric Corona"
        | "Electric Fork" | "18" | "Electric Gap" | "19" => "Blue",
        "Wind Zephyr" | "Wind Sirocco" => "Silver",
        _ => "Gold",
    }
}

fn compatible_effect(value: &str) -> &str {
    match value {
        "Comet" | "Christmas Star" | "Star" => value,
        "Spark" | "Spark Needle" | "Spark Flint" => "Star",
        _ => "Comet",
    }
}

fn compatible_projection(data: &LocalData) -> Result<LocalData, String> {
    let mut projection = data.clone();
    projection.curves.retain(legacy_formula);
    projection.match_particle_palette = false;
    projection.palette = data
        .palette
        .as_deref()
        .map(compatible_palette)
        .map(str::to_owned);
    projection.point_effect = data
        .point_effect
        .as_deref()
        .map(compatible_effect)
        .map(str::to_owned);
    if let Some(selected) = data.selected.as_ref().filter(|f| !legacy_formula(f)) {
        projection.selected = if selected.is_changing_attractor() {
            crate::curve::builtin_formulas()
                .ok()
                .and_then(|forms| forms.into_iter().find(|f| f.name == "Sin-Cos Map"))
        } else {
            spatial_builtin_alias(selected)
        }
        .or_else(|| {
            crate::curve::builtin_formulas()
                .ok()?
                .into_iter()
                .find(|f| f.name == "Trefoil")
        })
        .ok_or("Compatible built-in fallback is unavailable.")?
        .into();
    }
    Ok(projection)
}

fn needs_extension(data: &LocalData, projection: &LocalData) -> bool {
    let mut alias_only = data.clone();
    if let Some(alias) = data.selected.as_ref().and_then(spatial_builtin_alias) {
        if data.curves.contains(&alias) {
            return true;
        }
        alias_only.selected = Some(alias);
    }
    alias_only != *projection
}

// Old editors replace a compatible entry at its original index or append;
// they never reorder or delete. Interleave those replacements with the
// hidden new-only entries, rather than deleting either version silently.
fn reconcile_extension(full: &LocalData, disk: &LocalData) -> Result<LocalData, String> {
    let baseline = compatible_projection(full)?;
    if compatible_projection(disk)? != *disk || disk.curves.len() < baseline.curves.len() {
        return Err(
            "Conflicting profile edits; existing compatible and extended profiles kept.".into(),
        );
    }
    let mut result = disk.clone();
    let mut visible = disk.curves.iter().cloned();
    result.curves = full
        .curves
        .iter()
        .map(|f| {
            if legacy_formula(f) {
                visible.next().expect("compatible count checked")
            } else {
                f.clone()
            }
        })
        .collect();
    result.curves.extend(visible);
    if result.curves.len() > MAX_CURVES {
        return Err(
            "Combined profile exceeds the maximum number of curves; existing profiles kept.".into(),
        );
    }
    if disk.selected == baseline.selected {
        result.selected = full.selected.clone();
    }
    if disk.palette == baseline.palette {
        result.palette = full.palette.clone();
    }
    if disk.point_effect == baseline.point_effect {
        result.point_effect = full.point_effect.clone();
    }
    result.match_particle_palette = full.match_particle_palette;
    validate_extension_data(&result)?;
    Ok(result)
}

fn validate_extension_data(data: &LocalData) -> Result<(), String> {
    if data.curves.len() > MAX_CURVES
        || serde_json::to_vec_pretty(data)
            .map_err(|e| e.to_string())?
            .len() as u64
            > MAX_BYTES
        || data
            .curves
            .iter()
            .chain(data.selected.iter())
            .any(|f| compile(f).is_err())
    {
        return Err("Invalid extended profile; existing profiles kept.".into());
    }
    Ok(())
}

fn extension_exists(dir: &Path) -> bool {
    [EXTENSION_JOURNAL, EXTENSION_REQUIRED].iter().any(|name| {
        !matches!(fs::symlink_metadata(dir.join(name)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    })
}

fn unreadable_original_witness(dir: &Path) -> UnreadableOriginal {
    let path = dir.join("curves.json");
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_BYTES) {
        return UnreadableOriginal::Unverifiable;
    }
    let Ok(file) = fs::File::open(&path) else {
        return UnreadableOriginal::Unverifiable;
    };
    let mut bytes = Vec::new();
    if file.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_BYTES {
        return UnreadableOriginal::Unverifiable;
    }
    // Exact equality, not a non-cryptographic checksum. This witness remains
    // inside the private profile journal and is never included in an error.
    let mut hex = String::with_capacity(bytes.len() * 2);
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for b in bytes {
        hex.push(DIGITS[(b >> 4) as usize] as char);
        hex.push(DIGITS[(b & 15) as usize] as char);
    }
    UnreadableOriginal::ExactHex(hex)
}

fn recover_unreadable_pending<'a>(
    dir: &Path,
    journal: &'a ExtensionJournal,
) -> Option<&'a ExtensionRecord> {
    if journal.committed.is_some() {
        return None;
    }
    let pending = journal.pending.as_ref()?;
    let witness = pending.unreadable_before.as_ref()?;
    if !matches!(witness, UnreadableOriginal::ExactHex(_))
        || !matches!(fs::symlink_metadata(dir.join(&pending.generation)),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        || unreadable_original_witness(dir) != *witness
    {
        return None;
    }
    Some(pending)
}

fn read_extension(dir: &Path) -> Result<Option<ExtensionJournal>, String> {
    if !extension_exists(dir) {
        return Ok(None);
    }
    let path = dir.join(EXTENSION_JOURNAL);
    let error = || "Extended profile integrity error; existing profiles kept.".to_string();
    let meta = fs::symlink_metadata(&path).map_err(|_| error())?;
    if !meta.file_type().is_file() || meta.len() > MAX_EXTENSION_BYTES {
        return Err(error());
    }
    let file = fs::File::open(&path).map_err(|_| error())?;
    let mut bytes = Vec::new();
    file.take(MAX_EXTENSION_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error())?;
    if bytes.len() as u64 > MAX_EXTENSION_BYTES {
        return Err(error());
    }
    let journal: ExtensionJournal = serde_json::from_slice(&bytes).map_err(|_| error())?;
    if journal.committed.is_none() && journal.pending.is_none() {
        return Err(error());
    }
    let marker_required = journal.committed.is_some()
        || journal.pending.as_ref().is_some_and(|p| {
            generation_key(&p.generation).is_some() && dir.join(&p.generation).is_file()
        });
    if marker_required
        && !fs::symlink_metadata(dir.join(EXTENSION_REQUIRED))
            .is_ok_and(|m| m.file_type().is_file())
    {
        return Err(error());
    }
    for record in journal.committed.iter().chain(journal.pending.iter()) {
        if generation_key(&record.generation).is_none() {
            return Err(error());
        }
        validate_extension_data(&record.full)?;
        if record.before.is_some() && record.unreadable_before.is_some() {
            return Err(error());
        }
        if let Some(UnreadableOriginal::ExactHex(hex)) = &record.unreadable_before {
            if hex.len() as u64 > 2 * MAX_BYTES
                || hex.len() % 2 != 0
                || !hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            {
                return Err(error());
            }
        }
        if let Some(before) = &record.before {
            validate_extension_data(before)?;
        }
    }
    if journal
        .committed
        .as_ref()
        .is_some_and(|r| r.unreadable_before.is_some())
    {
        return Err(error());
    }
    Ok(Some(journal))
}

fn sync_profile_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

#[cfg(windows)]
fn replace_extension(temp: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let a: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
    let b: Vec<u16> = dest.as_os_str().encode_wide().chain(Some(0)).collect();
    // REPLACE_EXISTING | WRITE_THROUGH; never copy across volumes.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 1 | 8) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
#[cfg(not(windows))]
fn replace_extension(temp: &Path, dest: &Path) -> std::io::Result<()> {
    fs::rename(temp, dest)
}
fn write_extension(dir: &Path, journal: &ExtensionJournal) -> Result<(), SaveFailure> {
    let bytes = serde_json::to_vec(journal)
        .map_err(|_| SaveFailure::plain("Could not encode extended profile."))?;
    if bytes.len() as u64 > MAX_EXTENSION_BYTES {
        return Err(SaveFailure::plain(
            "Extended profile exceeds storage limit.",
        ));
    }
    let temp = dir.join(format!(".extension-{}-{}.tmp", std::process::id(), stamp()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|e| SaveFailure::io("Create extended profile", &e))?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result
        .and_then(|_| {
            retry_replace(
                || replace_extension(&temp, &dir.join(EXTENSION_JOURNAL)),
                cfg!(windows),
                |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
            )
        })
        .and_then(|_| sync_profile_dir(dir));
    let _ = fs::remove_file(temp);
    result.map_err(|e| {
        SaveFailure::plain(format!(
            "Extended profile publication failed: {e}; existing generations kept."
        ))
    })
}

// Returns (full data, committed record) or a staged transaction recoverable
// only if the legacy source is still exactly the one it was staged against.
// If an older writer changed it after a crash, never guess which version wins.
fn resolve_extension(
    dir: &Path,
    journal: &ExtensionJournal,
    disk: Option<&(LocalData, PathBuf)>,
) -> Result<(LocalData, Option<ExtensionRecord>), String> {
    let mut committed = journal.committed.clone();
    if let Some(pending) = &journal.pending {
        let path = dir.join(&pending.generation);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {
                if read_profile(&path, true)? != compatible_projection(&pending.full)? {
                    return Err(
                        "Incomplete compatibility generation differs; existing profiles kept."
                            .into(),
                    );
                }
                let mut record = pending.clone();
                record.before = None;
                record.unreadable_before = None;
                committed = Some(record);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if pending.unreadable_before.is_none()
                    && disk.map(|(data, _)| data) == pending.before.as_ref()
                {
                    return Ok((pending.full.clone(), committed));
                }
                return Err("Incomplete compatibility save conflicts with an older edit; existing profiles kept.".into());
            }
            _ => {
                return Err(
                    "Compatibility generation integrity error; existing profiles kept.".into(),
                )
            }
        }
    }
    let record = committed
        .as_ref()
        .ok_or("No committed extended profile; existing profiles kept.")?;
    let (disk, path) = disk.ok_or("Compatible profile is missing; existing profiles kept.")?;
    let disk_key = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(generation_key);
    if disk_key < generation_key(&record.generation) {
        return Err(
            "Compatible profile predates its extended generation; existing profiles kept.".into(),
        );
    }
    Ok((reconcile_extension(&record.full, disk)?, committed))
}

pub struct Store {
    dir: PathBuf,
    import_from: Option<PathBuf>,
    active_path: std::cell::RefCell<Option<PathBuf>>,
    /// Formulas as last read or written here; the starting point for merging.
    base: std::cell::RefCell<Vec<Formula>>,
}
impl Store {
    pub fn new(override_dir: Option<PathBuf>) -> Result<Self, String> {
        Self::with_stable_path(stable_profile_dir()?, override_dir)
    }
    fn with_stable_path(stable: PathBuf, override_dir: Option<PathBuf>) -> Result<Self, String> {
        ensure_local_profile_path(&stable)?;
        let (dir, import_from) = match override_dir {
            Some(dir) => {
                ensure_local_profile_path(&dir)?;
                if same_directory(&stable, &dir)? {
                    return Err("The 1.0 profile is read-only to this experimental build. Select a separate --profile directory.".into());
                }
                (dir, None)
            }
            None => {
                let dir = stable.join(EXPERIMENTAL_PROFILE);
                ensure_local_profile_path(&dir)?;
                if same_directory(&dir, &stable)? {
                    return Err("The experimental profile aliases the 1.0 directory. No profile was changed.".into());
                }
                // Refuse a redirected child, not just an alias of the old root.
                let expected = directory_identity(&stable)?.join(EXPERIMENTAL_PROFILE);
                if directory_identity(&dir)? != expected {
                    return Err(
                        "The experimental profile path was redirected. No profile was changed."
                            .into(),
                    );
                }
                (dir, Some(stable))
            }
        };
        Ok(Self {
            dir,
            import_from,
            active_path: std::cell::RefCell::new(None),
            base: Default::default(),
        })
    }
    pub fn load(&self) -> Result<LocalData, String> {
        let read = if extension_exists(&self.dir) {
            let _lock = self.lock().map_err(|e| e.to_string())?;
            self.read_newest()
        } else {
            let initial = self.read_newest();
            if extension_exists(&self.dir) {
                let _lock = self.lock().map_err(|e| e.to_string())?;
                self.read_newest()
            } else {
                initial
            }
        };
        if let Some((data, path)) = read? {
            *self.active_path.borrow_mut() = Some(path);
            *self.base.borrow_mut() = data.curves.clone();
            return Ok(data);
        }
        // Import only in memory when there is no experimental collection.
        // Never set the active write path to the stable source, not even after
        // importing a prior experimental profile accidentally stored there.
        if let Some(old) = &self.import_from {
            // Match the frozen 1.0 reader for the original curves.json:
            // only an invalid selected formula is cleared; invalid collections
            // or malformed JSON still fail closed. Recovery generations remain strict.
            if let Some((data, _)) = Self::read_newest_in(old, false)? {
                *self.base.borrow_mut() = data.curves.clone();
                return Ok(data);
            }
        }
        Ok(LocalData::default())
    }
    fn read_newest(&self) -> Result<Option<(LocalData, PathBuf)>, String> {
        let raw = Self::read_newest_in(&self.dir, self.import_from.is_some());
        if let Some(journal) = read_extension(&self.dir)? {
            let raw = match raw {
                Ok(raw) => raw,
                Err(_) => {
                    let pending = recover_unreadable_pending(&self.dir, &journal)
                        .ok_or("Incomplete recovery source changed or cannot be verified; existing profiles kept.")?;
                    return Ok(Some((
                        pending.full.clone(),
                        self.dir.join(EXTENSION_JOURNAL),
                    )));
                }
            };
            let (full, _) = resolve_extension(&self.dir, &journal, raw.as_ref())?;
            let path = raw
                .map(|(_, path)| path)
                .unwrap_or_else(|| self.dir.join(EXTENSION_JOURNAL));
            return Ok(Some((full, path)));
        }
        raw
    }
    fn read_newest_in(
        dir: &Path,
        strict_original: bool,
    ) -> Result<Option<(LocalData, PathBuf)>, String> {
        let versions = generations(dir);
        for (_, path) in &versions {
            if let Ok(data) = read_profile(path, true) {
                return Ok(Some((data, path.clone())));
            }
        }
        let original = dir.join("curves.json");
        match fs::symlink_metadata(&original) {
            Ok(_) => {
                let data = read_profile(&original, strict_original)?;
                Ok(Some((data, original)))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && versions.is_empty() => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err("No valid recovery profile; existing versions kept.".into())
            }
            Err(e) => Err(e.to_string()),
        }
    }
    /// Returns what was written: `data` plus formulas saved by another window.
    pub fn save(&self, data: &LocalData) -> Result<LocalData, SaveFailure> {
        self.save_merged(data, false)
    }
    // Called only from an explicit user recovery action after failed replacement.
    pub fn save_to_new_profile(&self, data: &LocalData) -> Result<LocalData, SaveFailure> {
        self.save_merged(data, true)
    }
    fn save_merged(&self, data: &LocalData, explicit_new: bool) -> Result<LocalData, SaveFailure> {
        fs::create_dir_all(&self.dir).map_err(|e| SaveFailure::io("Create profile folder", &e))?;
        // Held until the new file is in place; released by the system on a crash.
        let _lock = self.lock()?;
        let mut data = data.clone();
        let newest = match self.read_newest() {
            // Extension errors must not be bypassed by the ordinary recovery
            // action: the hidden collection could not be safely reconciled.
            Err(e) if extension_exists(&self.dir) => return Err(SaveFailure::plain(e)),
            // Another program may hold the file for a moment.
            Err(_) if !explicit_new => {
                let original = self.dir.join("curves.json");
                retry_replace(
                    || fs::File::open(&original).map(drop),
                    cfg!(windows),
                    |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
                )
                .map_err(|e| SaveFailure {
                    message: save_error("Read profile before saving", &e),
                    recoverable: cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)),
                })?;
                self.read_newest().map_err(SaveFailure::plain)?
            }
            // The user asked for a new file because the old one is not usable.
            newest => newest.unwrap_or(None),
        };
        if let Some((disk, _)) = newest {
            data.curves = merge_curves(
                &self.base.borrow(),
                &disk.curves,
                &data.curves,
                data.selected.as_ref(),
            );
        }
        let projection = compatible_projection(&data).map_err(SaveFailure::plain)?;
        let raw = Self::read_newest_in(&self.dir, self.import_from.is_some());
        // Repair a previously incompatible experimental generation without
        // replacing its canonical original or recovery files.
        let previously_incompatible = raw
            .as_ref()
            .ok()
            .and_then(|v| v.as_ref())
            .is_some_and(|(disk, _)| compatible_projection(disk).is_ok_and(|p| p != *disk));
        if extension_exists(&self.dir)
            || needs_extension(&data, &projection)
            || previously_incompatible
        {
            self.save_extended(&data, &projection, explicit_new)?;
        } else {
            self.save_impl(
                &projection,
                explicit_new,
                cfg!(windows),
                |a, b| fs::rename(a, b),
                |a, b| publish_new(a, b),
            )?;
        }
        *self.base.borrow_mut() = data.curves.clone();
        Ok(data)
    }
    fn save_extended(
        &self,
        data: &LocalData,
        projection: &LocalData,
        explicit_new: bool,
    ) -> Result<(), SaveFailure> {
        validate_extension_data(data).map_err(SaveFailure::plain)?;
        let journal = read_extension(&self.dir).map_err(SaveFailure::plain)?;
        let (raw, unreadable_before) =
            match Self::read_newest_in(&self.dir, self.import_from.is_some()) {
                Ok(raw) => (raw, None),
                // Same explicit recovery action as the historical writer.
                Err(_) if explicit_new && journal.is_none() && !extension_exists(&self.dir) => {
                    (None, Some(unreadable_original_witness(&self.dir)))
                }
                Err(e) => {
                    let pending = journal
                        .as_ref()
                        .and_then(|j| recover_unreadable_pending(&self.dir, j))
                        .ok_or_else(|| SaveFailure::plain(e))?;
                    (None, pending.unreadable_before.clone())
                }
            };
        let committed = match journal {
            Some(journal) if unreadable_before.is_none() => {
                resolve_extension(&self.dir, &journal, raw.as_ref())
                    .map_err(SaveFailure::plain)?
                    .1
            }
            Some(_) | None => None,
        };
        // Same valid-generation rule as the historical writer. Corrupt
        // recovery files (including a maximum counter) never reserve a new
        // counter or authorize replacing those files.
        let latest = generations(&self.dir)
            .iter()
            .find(|(_, path)| read_profile(path, true).is_ok())
            .map(|(key, _)| key.0)
            .unwrap_or(0);
        let epoch = stamp().max(
            latest
                .checked_add(1)
                .ok_or_else(|| SaveFailure::plain("Invalid profile generation counter"))?,
        );
        let generation = format!("curves-v1-{epoch:039}-{:010}-000.json", std::process::id());
        let pending = ExtensionRecord {
            generation: generation.clone(),
            full: data.clone(),
            before: raw.map(|(d, _)| d),
            unreadable_before,
        };
        let staged = ExtensionJournal {
            committed,
            pending: Some(pending.clone()),
        };
        write_extension(&self.dir, &staged)?;
        let marker = self.dir.join(EXTENSION_REQUIRED);
        match fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&marker)
        {
            Ok(file) => file
                .sync_all()
                .and_then(|_| sync_profile_dir(&self.dir))
                .map_err(|e| SaveFailure::io("Publish extension requirement", &e))?,
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&marker).is_ok_and(|m| m.file_type().is_file()) => {}
            Err(e) => return Err(SaveFailure::io("Publish extension requirement", &e)),
        }
        let bytes = serde_json::to_vec_pretty(projection)
            .map_err(|_| SaveFailure::plain("Could not encode compatible profile"))?;
        let temp = self.dir.join(format!(
            ".compatible-{}-{}.tmp",
            std::process::id(),
            stamp()
        ));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| SaveFailure::io("Create compatible profile", &e))?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let destination = self.dir.join(generation);
        let result = (|| {
            result.map_err(|e| SaveFailure::io("Write compatible profile", &e))?;
            if read_profile(&temp, true).map_err(SaveFailure::plain)? != *projection {
                return Err(SaveFailure::plain(
                    "Compatible profile did not validate; original kept.",
                ));
            }
            publish_new(&temp, &destination)
                .map_err(|e| SaveFailure::io("Publish compatible profile", &e))?;
            sync_profile_dir(&self.dir).map_err(|e|SaveFailure::plain(format!("Compatible generation published; directory sync failed: {e}. Extended snapshot kept.")))?;
            let mut committed = pending;
            committed.before = None;
            committed.unreadable_before = None;
            write_extension(
                &self.dir,
                &ExtensionJournal {
                    committed: Some(committed),
                    pending: None,
                },
            )?;
            self.cleanup_redundant(&destination, projection);
            *self.active_path.borrow_mut() = Some(destination);
            Ok(())
        })();
        let _ = fs::remove_file(temp);
        result
    }
    /// Keeps two windows from reading and replacing the profile at the same time.
    fn lock(&self) -> Result<fs::File, SaveFailure> {
        // A failed lock cannot authorize an unlocked read/merge/write:
        // another window may already be updating the same profile.
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join(".curves.lock"))
            .map_err(|e| SaveFailure::io("Open profile lock", &e))?;
        for _ in 0..25 {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                Err(fs::TryLockError::Error(e)) => {
                    return Err(SaveFailure::io("Acquire profile lock", &e));
                }
            }
        }
        Err(SaveFailure::plain(
            "Another MathSaver window is saving. No existing file was changed.",
        ))
    }
    fn save_impl(
        &self,
        data: &LocalData,
        explicit_new: bool,
        windows: bool,
        mut replace: impl FnMut(&Path, &Path) -> std::io::Result<()>,
        mut publish: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<(), SaveFailure> {
        if data.curves.len() > MAX_CURVES {
            return Err(SaveFailure::plain("Maximum local collection size reached."));
        }
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|_| SaveFailure::plain("Could not encode local collection"))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(SaveFailure::plain("Local collection is too large."));
        }
        fs::create_dir_all(&self.dir).map_err(|e| SaveFailure::io("Create profile folder", &e))?;
        let temp = self
            .dir
            .join(format!(".curves-{}-{}.tmp", std::process::id(), stamp()));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| SaveFailure::io("Create temporary profile", &e))?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result {
            let _ = fs::remove_file(&temp);
            return Err(SaveFailure::io("Write/sync temporary profile", &e));
        }
        let result = (|| {
            let versions = generations(&self.dir);
            // Only a previously validated recovery version indicates that the user
            // has chosen versioned storage. Corrupt names do not switch the mode.
            let versioned =
                explicit_new || versions.iter().any(|(_, p)| read_profile(p, true).is_ok());
            if !versioned {
                let dest = self.dir.join("curves.json");
                return retry_replace(||replace(&temp,&dest),windows,|ms|std::thread::sleep(std::time::Duration::from_millis(ms)))
                    .map(|()| { *self.active_path.borrow_mut()=Some(dest); })
                    .map_err(|e|SaveFailure {
                        message:save_error("Replace profile; check folder/file permissions or another running instance",&e),
                        recoverable: windows && matches!(e.raw_os_error(),Some(5|32|33)),
                    });
            }
            if read_profile(&temp, true).map_err(SaveFailure::plain)? != *data {
                return Err(SaveFailure::plain(
                    "Temporary recovery profile did not validate; original kept.",
                ));
            }
            let highest = versions
                .iter()
                .find(|(_, p)| read_profile(p, true).is_ok())
                .map(|(key, _)| key.0)
                .unwrap_or(0);
            let epoch = stamp().max(
                highest
                    .checked_add(1)
                    .ok_or_else(|| SaveFailure::plain("Invalid profile generation counter"))?,
            );
            for attempt in 0..100u16 {
                let dest = self.dir.join(format!(
                    "curves-v1-{epoch:039}-{:010}-{attempt:03}.json",
                    std::process::id()
                ));
                match publish(&temp,&dest) {
                    Ok(()) => {
                        if read_profile(&dest,true).map_err(SaveFailure::plain)? != *data {
                            return Err(SaveFailure::plain("Published recovery profile did not validate; original kept."));
                        }
                        // Never delete the canonical original; retain the newest eight
                        // versions and any older snapshot with distinct user formulas.
                        self.cleanup_redundant(&dest,data);
                        *self.active_path.borrow_mut()=Some(dest);
                        return Ok(());
                    }
                    Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists || (windows && matches!(e.raw_os_error(),Some(80|183))) => continue,
                    Err(e) => return Err(SaveFailure::plain(format!("Publish new profile (profile/curves-v1-*.json): {:?}, OS error {:?}. No existing file was changed.",e.kind(),e.raw_os_error()))),
                }
            }
            Err(SaveFailure::plain(
                "Could not reserve unique recovery profile. No existing file was changed.",
            ))
        })();
        // Windows move consumed temp; Unix publication links it; failed temp is ignored by load.
        let _ = fs::remove_file(&temp);
        result
    }
    fn cleanup_redundant(&self, published: &Path, data: &LocalData) {
        let versions = generations(&self.dir);
        // Only prune when this exact verified file is still the newest candidate;
        // never remove snapshots produced by a parallel writer after publication.
        if versions.first().map(|(_, p)| p.as_path()) != Some(published) {
            return;
        }
        for (_, path) in versions.iter().skip(8).take(32) {
            if let Ok(old) = read_profile(path, true) {
                if old.curves == data.curves
                    && old.selected == data.selected
                    && compatible_projection(&old).is_ok_and(|p| p == old)
                {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
    pub fn profile_path(&self) -> PathBuf {
        self.active_path
            .borrow()
            .clone()
            .unwrap_or_else(|| self.dir.join("curves.json"))
    }
    /// Kept outside curves.json: builds without the tour reject unknown fields
    /// there, and going back to one must not lose access to the profile.
    /// Separate preference so older/frozen builds with strict curves.json
    /// schemas still open the same collection without losing formulas.
    pub fn auto_interval(&self) -> Result<u32, String> {
        let path = self.dir.join(AUTO_INTERVAL_FILE);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(crate::camera::DEFAULT_AUTO_INTERVAL)
            }
            Err(e) => return Err(format!("Read auto camera interval: {:?}", e.kind())),
        };
        if !meta.file_type().is_file() {
            return Err("Auto camera preference is not a regular file.".into());
        }
        let mut text = String::new();
        fs::File::open(path)
            .and_then(|f| f.take(33).read_to_string(&mut text))
            .map_err(|e| format!("Read auto camera interval: {:?}", e.kind()))?;
        if text.len() > 32 {
            return Err("Auto camera preference is invalid; default used.".into());
        }
        let value = text
            .trim()
            .parse::<u32>()
            .map_err(|_| "Auto camera preference is invalid; default used.")?;
        Ok(crate::camera::normalize_auto_interval(value))
    }
    pub fn set_auto_interval(&self, seconds: u32) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("Create auto camera preference folder: {:?}", e.kind()))?;
        let _lock = self.lock().map_err(|e| e.to_string())?;
        let path = self.dir.join(AUTO_INTERVAL_FILE);
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_file() => {
                return Err(
                    "Auto camera preference is not a regular file; existing file kept.".into(),
                )
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => {
                return Err(format!(
                    "Check auto camera preference: {:?}; existing file kept.",
                    e.kind()
                ))
            }
        }
        let temp = self.dir.join(format!(
            ".auto-camera-{}-{}.tmp",
            std::process::id(),
            stamp()
        ));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| format!("Create temporary auto camera preference: {:?}", e.kind()))?;
        let result = write!(
            file,
            "{}\n",
            crate::camera::normalize_auto_interval(seconds)
        )
        .and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| {
            retry_replace(
                || fs::rename(&temp, &path),
                cfg!(windows),
                |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
            )
        });
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result.map_err(|e| {
            format!(
                "Save auto camera interval: {:?}; existing preference kept.",
                e.kind()
            )
        })
    }
    /// Optional per-material preference outside the strict compatible collection.
    pub fn clock_preferences(&self) -> Result<ClockPreferences, String> {
        let path = self.dir.join(CLOCK_FILE);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ClockPreferences::new())
            }
            Err(e) => return Err(format!("Read clock preference: {:?}", e.kind())),
        };
        if !meta.file_type().is_file() || meta.len() > 4096 {
            return Err("Invalid clock preference; existing file kept.".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(&path)
            .and_then(|f| f.take(4097).read_to_end(&mut bytes))
            .map_err(|e| format!("Read clock preference: {:?}", e.kind()))?;
        if bytes.len() > 4096 {
            return Err("Invalid clock preference; existing file kept.".into());
        }
        let values: ClockPreferences = serde_json::from_slice(&bytes)
            .map_err(|_| "Invalid clock preference; existing file kept.")?;
        if values.len() > 64
            || values
                .keys()
                .any(|k| k.is_empty() || k.len() > 64 || k.chars().any(char::is_control))
        {
            return Err("Invalid clock preference; existing file kept.".into());
        }
        Ok(values)
    }
    pub fn set_clock_preference(
        &self,
        palette: &str,
        visible: bool,
    ) -> Result<ClockPreferences, String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("Create clock preference folder: {:?}", e.kind()))?;
        let _lock = self.lock().map_err(|e| e.to_string())?;
        let mut values = self.clock_preferences()?;
        values.insert(palette.into(), visible);
        if values.len() > 64
            || palette.is_empty()
            || palette.len() > 64
            || palette.chars().any(char::is_control)
        {
            return Err("Invalid clock preference; existing file kept.".into());
        }
        let data = serde_json::to_vec(&values).map_err(|_| "Could not encode clock preference.")?;
        if data.len() > 4096 {
            return Err("Clock preference too large; existing file kept.".into());
        }
        let path = self.dir.join(CLOCK_FILE);
        let temp = self.dir.join(format!(
            ".tree-clock-{}-{}.tmp",
            std::process::id(),
            stamp()
        ));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| format!("Create temporary clock preference: {:?}", e.kind()))?;
        let result = file.write_all(&data).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| {
            retry_replace(
                || replace_extension(&temp, &path),
                cfg!(windows),
                |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
            )
        });
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result.map_err(|e| {
            format!(
                "Save clock preference: {:?}; existing preference kept.",
                e.kind()
            )
        })?;
        sync_profile_dir(&self.dir).map_err(|e| {
            format!(
                "Clock preference published; directory sync failed: {:?}",
                e.kind()
            )
        })?;
        Ok(values)
    }
    pub fn tour_seen(&self) -> bool {
        self.dir.join(TOUR_FILE).is_file()
    }
    pub fn set_tour_seen(&self, seen: bool) -> std::io::Result<()> {
        let file = self.dir.join(TOUR_FILE);
        if seen {
            fs::create_dir_all(&self.dir)?;
            return fs::write(file, b"");
        }
        match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
    pub fn write_diagnostics(&self, sanitized: &str) -> Result<(), String> {
        if sanitized.len() > 8192 {
            return Err("Diagnostic log exceeds limit".into());
        }
        fs::create_dir_all(&self.dir).map_err(|e| {
            format!(
                "Create diagnostics folder (profile/diagnostics.log): {:?}, OS error {:?}",
                e.kind(),
                e.raw_os_error()
            )
        })?;
        fs::write(self.dir.join("diagnostics.log"), sanitized).map_err(|e| {
            format!(
                "Write profile/diagnostics.log: {:?}, OS error {:?}",
                e.kind(),
                e.raw_os_error()
            )
        })
    }
    pub fn write_error(&self, message: &str) {
        if fs::create_dir_all(&self.dir).is_ok() {
            let category = if message.contains("graphics adapter") {
                "Graphics adapter unavailable"
            } else if message.contains("profile") {
                "Local profile unavailable"
            } else if message.contains("preview") || message.contains("Preview") {
                "Preview host unavailable"
            } else {
                "Startup or rendering failure"
            };
            let _ = fs::write(self.dir.join("last-error.txt"), category.as_bytes());
        }
    }
    pub fn export(&self, formula: &Formula) -> Result<PathBuf, String> {
        compile(formula)?;
        let bytes = serde_json::to_vec_pretty(formula).map_err(|e| e.to_string())?;
        let dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(Path::to_owned))
            .unwrap_or_else(|| self.dir.join("exports"));
        export_to(&dir, formula, &bytes)
    }
}
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
fn safe_filename(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(42)
        .collect();
    if s.trim_matches('_').is_empty() {
        "curve".into()
    } else {
        s
    }
}
fn export_to(dir: &Path, formula: &Formula, bytes: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for n in 0..100u32 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let p = dir.join(format!(
            "MathSaver-{}{}.json",
            safe_filename(&formula.name),
            suffix
        ));
        match fs::OpenOptions::new().create_new(true).write(true).open(&p) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
                    drop(file);
                    let _ = fs::remove_file(&p);
                    return Err(e.to_string());
                }
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many existing exports with that name.".into())
}
pub fn validate_donation(s: &str) -> Option<String> {
    let url = s.trim();
    if url == APPROVED_DONATION {
        Some(url.into())
    } else {
        None
    }
}
#[derive(Clone, Copy)]
enum ApprovedLink<'a> {
    PayPal,
    GitHub,
    CollectionIssue(&'a CollectionProposal),
}
impl<'a> ApprovedLink<'a> {
    fn url(self) -> &'a str {
        match self {
            Self::PayPal => APPROVED_DONATION,
            Self::GitHub => PROJECT_URL,
            Self::CollectionIssue(p) => &p.url,
        }
    }
}
#[cfg(any(windows, test))]
fn shell_result(result: isize) -> Result<(), String> {
    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows could not open the approved link (ShellExecuteW code {result})."
        ))
    }
}
#[cfg(windows)]
fn open_approved(link: ApprovedLink<'_>) -> Result<(), String> {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let operation: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    let url: Vec<u16> = link.url().encode_utf16().chain(Some(0)).collect();
    // Only owner-approved HTTPS destinations reach this native API. Issue form
    // query data is encoded from the validated proposal; no arbitrary URL input.
    // No command interpreter, parameters, hidden launch, elevation, or retry.
    let result = unsafe {
        ShellExecuteW(
            0,
            operation.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    shell_result(result)
}
#[cfg(not(windows))]
fn open_approved(link: ApprovedLink<'_>) -> Result<(), String> {
    open::that(link.url()).map_err(|_| "Could not open approved link".into())
}
pub fn open_project() -> Result<(), String> {
    open_approved(ApprovedLink::GitHub)
}
pub fn open_donation(url: &str) -> Result<(), String> {
    validate_donation(url)
        .ok_or("PayPal link is not configured or is not the owner-approved HTTPS link.")?;
    open_approved(ApprovedLink::PayPal)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::builtin_formulas;
    fn compat_root() -> (PathBuf, Store) {
        let root = std::env::temp_dir().join(format!(
            "mathsaver-compat-{}-{}",
            std::process::id(),
            stamp()
        ));
        let store = Store::with_stable_path(root.join("stable"), Some(root.join("copy"))).unwrap();
        (root, store)
    }
    #[test]
    fn clock_preferences_are_atomic_bounded_and_do_not_change_compatible_profile() {
        let (root, store) = compat_root();
        let data = compat_fixture();
        store.save(&data).unwrap();
        let before = fs::read(store.profile_path()).unwrap();
        assert!(store.clock_preferences().unwrap().is_empty());
        store.set_clock_preference("Garland", false).unwrap();
        store.set_clock_preference("Neon Tube", true).unwrap();
        assert_eq!(fs::read(store.profile_path()).unwrap(), before);
        let reopened =
            Store::with_stable_path(root.join("stable"), Some(root.join("copy"))).unwrap();
        let values = reopened.clock_preferences().unwrap();
        assert_eq!(values.get("Garland"), Some(&false));
        assert_eq!(values.get("Neon Tube"), Some(&true));
        let disk = reopened.load().unwrap();
        reopened.save(&disk).unwrap();
        assert_eq!(reopened.clock_preferences().unwrap(), values);
        let bad = reopened.dir.join(CLOCK_FILE);
        fs::write(&bad, b"{incomplete").unwrap();
        assert!(reopened.set_clock_preference("Garland", true).is_err());
        assert_eq!(fs::read(&bad).unwrap(), b"{incomplete");
        fs::remove_dir_all(root).unwrap();
    }
    fn compat_fixture() -> LocalData {
        let forms = builtin_formulas().unwrap();
        let mut custom = forms.iter().find(|f| f.name == "Trefoil").unwrap().clone();
        custom.name = "Synthetic custom".into();
        let mut hidden = forms
            .iter()
            .find(|f| f.name == "Recursive Nebula")
            .unwrap()
            .clone();
        hidden.name = "Synthetic recursive".into();
        LocalData {
            curves: vec![custom, hidden],
            selected: forms.into_iter().find(|f| f.name == "Three-body orbit"),
            palette: Some("Water Caustic".into()),
            point_effect: Some("Spark Flint".into()),
            match_particle_palette: true,
            speed: Some(0.7),
            display: Some("id:example".into()),
            ..Default::default()
        }
    }
    fn old_write(store: &Store, data: &LocalData) {
        // Historical writer publishes only the old schema and does not read
        // or modify extension journal. Exercise the same immutable generations.
        store
            .save_impl(
                data,
                false,
                cfg!(windows),
                |a, b| fs::rename(a, b),
                |a, b| publish_new(a, b),
            )
            .unwrap();
    }
    #[test]
    fn changing_attractor_preserves_exact_selection_through_old_profile_edits() {
        let (root, store) = compat_root();
        let full = LocalData {
            selected: builtin_formulas()
                .unwrap()
                .into_iter()
                .find(Formula::is_changing_attractor),
            palette: Some("Gold".into()),
            point_effect: Some("Comet".into()),
            ..Default::default()
        };
        assert!(full.selected.as_ref().unwrap().is_changing_attractor());
        assert_eq!(store.save(&full).unwrap(), full);
        let mut old = Store::read_newest_in(&store.dir, true).unwrap().unwrap().0;
        assert_eq!(old.selected.as_ref().unwrap().name, "Sin-Cos Map");
        assert!(old.selected.as_ref().is_some_and(legacy_formula));
        assert!(extension_exists(&store.dir));
        old.speed = Some(0.9);
        old_write(&store, &old);
        let reopened =
            Store::with_stable_path(root.join("stable"), Some(store.dir.clone())).unwrap();
        let restored = reopened.load().unwrap();
        assert_eq!(restored.selected, full.selected);
        assert_eq!(restored.speed, Some(0.9));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn extended_profile_projection_preserves_hidden_formulas_and_older_edits() {
        let (root, store) = compat_root();
        let full = compat_fixture();
        assert_eq!(store.save(&full).unwrap(), full);
        let mut old = Store::read_newest_in(&store.dir, true).unwrap().unwrap().0;
        assert_eq!(old.curves.len(), 1);
        assert!(old.curves.iter().all(legacy_formula));
        assert_eq!(old.selected.as_ref().unwrap().name, "Trefoil");
        assert_eq!(old.palette.as_deref(), Some("Blue"));
        assert_eq!(old.point_effect.as_deref(), Some("Star"));
        assert!(!old.match_particle_palette);
        let raw = fs::read(store.profile_path()).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("match_particle_palette"));
        assert_eq!(store.load().unwrap(), full);
        old.curves[0].name = "Edited by older build".into();
        let mut appended = old.curves[0].clone();
        appended.name = "Appended by older build".into();
        old.curves.push(appended.clone());
        old.speed = Some(0.9);
        old_write(&store, &old);
        let reopened =
            Store::with_stable_path(root.join("stable"), Some(store.dir.clone())).unwrap();
        let restored = reopened.load().unwrap();
        assert_eq!(
            restored.curves,
            vec![old.curves[0].clone(), full.curves[1].clone(), appended]
        );
        assert_eq!(restored.selected, full.selected);
        assert_eq!(restored.palette, full.palette);
        assert_eq!(restored.point_effect, full.point_effect);
        assert!(restored.match_particle_palette);
        assert_eq!(restored.speed, Some(0.9));
        old.selected = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Christmas tree");
        old.palette = Some("Teal".into());
        old.point_effect = Some("Comet".into());
        old_write(&store, &old);
        let changed = reopened.load().unwrap();
        assert_eq!(changed.selected, old.selected);
        assert_eq!(changed.palette, old.palette);
        assert_eq!(changed.point_effect, old.point_effect);
        assert!(changed.match_particle_palette);
        assert_eq!(changed.curves, restored.curves);
        // Current save after downgrade must not resurrect stale choice.
        reopened.save(&changed).unwrap();
        assert_eq!(reopened.load().unwrap(), changed);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn extended_profile_and_auto_interval_survive_older_schema_save_together() {
        let (root, store) = compat_root();
        let full = compat_fixture();
        assert_eq!(store.auto_interval().unwrap(), 10);
        assert_eq!(store.save(&full).unwrap(), full);
        let canonical = fs::read(store.profile_path()).unwrap();
        store.set_auto_interval(35).unwrap();
        assert_eq!(fs::read(store.profile_path()).unwrap(), canonical);
        let interval = fs::read(store.dir.join(AUTO_INTERVAL_FILE)).unwrap();

        // Simulate the independently verified historical writer: only its
        // projected old schema is changed, never either newer sidecar.
        let mut old = Store::read_newest_in(&store.dir, true).unwrap().unwrap().0;
        assert!(old.curves.iter().all(legacy_formula));
        assert_eq!(old.palette.as_deref(), Some("Blue"));
        assert_eq!(old.point_effect.as_deref(), Some("Star"));
        assert!(!old.match_particle_palette);
        old.speed = Some(0.9);
        old.curves[0].name = "Edited by older build".into();
        old_write(&store, &old);
        assert_eq!(
            fs::read(store.dir.join(AUTO_INTERVAL_FILE)).unwrap(),
            interval
        );

        let reopened =
            Store::with_stable_path(root.join("stable"), Some(store.dir.clone())).unwrap();
        assert_eq!(reopened.auto_interval().unwrap(), 35);
        let restored = reopened.load().unwrap();
        assert_eq!(restored.selected, full.selected);
        assert_eq!(restored.palette, full.palette);
        assert_eq!(restored.point_effect, full.point_effect);
        assert!(restored.match_particle_palette);
        assert_eq!(restored.speed, Some(0.9));
        assert_eq!(restored.curves[0], old.curves[0]);
        assert_eq!(restored.curves[1], full.curves[1]);
        reopened.save(&restored).unwrap();
        assert_eq!(reopened.load().unwrap(), restored);
        assert_eq!(reopened.auto_interval().unwrap(), 35);
        assert_eq!(
            fs::read(store.dir.join(AUTO_INTERVAL_FILE)).unwrap(),
            interval
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retired_numeric_electric_palette_ids_remain_readable() {
        for (id, name) in [(18, "Electric Fork"), (19, "Electric Gap")] {
            let data: LocalData = serde_json::from_str(&format!(r#"{{"palette":{id}}}"#)).unwrap();
            assert_eq!(data.palette.as_deref(), Some(name));
        }
    }

    #[test]
    fn newly_appended_electric_palettes_project_to_blue_for_old_readers() {
        for palette in ["Electric Fork", "18", "Electric Gap", "19"] {
            let (root, store) = compat_root();
            let full = LocalData {
                palette: Some(palette.into()),
                ..Default::default()
            };
            store.save(&full).unwrap();
            let old = Store::read_newest_in(&store.dir, true).unwrap().unwrap().0;
            assert_eq!(old.palette.as_deref(), Some("Blue"));
            assert_eq!(store.load().unwrap().palette.as_deref(), Some(palette));
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn canonical_spatial_builtin_alias_does_not_require_extension() {
        let (root, store) = compat_root();
        let dragon = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Heighway dragon")
            .unwrap();
        for formula in [crate::curve::retired_formula_fixtures()[1].clone(), dragon] {
            let full = LocalData {
                selected: Some(formula),
                palette: Some("Gold".into()),
                point_effect: Some("Comet".into()),
                ..Default::default()
            };
            assert_eq!(store.save(&full).unwrap(), full);
            let projected = store.load().unwrap();
            assert_eq!(
                projected.selected,
                full.selected.as_ref().and_then(spatial_builtin_alias)
            );
            assert!(!extension_exists(&store.dir));
            assert!(projected.selected.as_ref().is_some_and(legacy_formula));
        }
        // A local planar formula with the exact alias would make the simple
        // selection ambiguous in App; keep the exact spatial choice in journal.
        let mut full = LocalData {
            selected: Some(crate::curve::retired_formula_fixtures()[1].clone()),
            palette: Some("Gold".into()),
            ..Default::default()
        };
        full.curves
            .push(spatial_builtin_alias(full.selected.as_ref().unwrap()).unwrap());
        store.save(&full).unwrap();
        assert!(extension_exists(&store.dir));
        assert_eq!(store.load().unwrap(), full);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn migrate_existing_incompatible_original_without_replacing_it() {
        let (root, store) = compat_root();
        let full = compat_fixture();
        fs::create_dir_all(&store.dir).unwrap();
        let original = serde_json::to_vec_pretty(&full).unwrap();
        let path = store.dir.join("curves.json");
        fs::write(&path, &original).unwrap();
        assert_eq!(store.load().unwrap(), full);
        store.save(&full).unwrap();
        assert_eq!(fs::read(path).unwrap(), original);
        assert_eq!(store.load().unwrap(), full);
        assert_eq!(
            Store::read_newest_in(&store.dir, true).unwrap().unwrap().0,
            compatible_projection(&full).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn explicit_new_extended_recovery_keeps_corrupted_pre_extension_original() {
        let (root, store) = compat_root();
        fs::create_dir_all(&store.dir).unwrap();
        let original = store.dir.join("curves.json");
        let bytes = b"{broken pre-extension collection";
        fs::write(&original, bytes).unwrap();
        let full = compat_fixture();
        assert!(store.load().is_err());
        assert!(store.save(&full).is_err());
        assert!(!extension_exists(&store.dir));
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(store.save_to_new_profile(&full).unwrap(), full);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(
            Store::read_newest_in(&store.dir, true).unwrap().unwrap().0,
            compatible_projection(&full).unwrap()
        );
        assert_eq!(store.load().unwrap(), full);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn interrupted_explicit_recovery_from_corrupt_original_resumes_safely() {
        let (root, store) = compat_root();
        fs::create_dir_all(&store.dir).unwrap();
        let original = store.dir.join("curves.json");
        let bytes = b"{broken recovery source";
        fs::write(&original, bytes).unwrap();
        let full = compat_fixture();
        let generation = format!(
            "curves-v1-{:039}-{:010}-000.json",
            stamp(),
            std::process::id()
        );
        write_extension(
            &store.dir,
            &ExtensionJournal {
                committed: None,
                pending: Some(ExtensionRecord {
                    generation,
                    full: full.clone(),
                    before: None,
                    unreadable_before: Some(unreadable_original_witness(&store.dir)),
                }),
            },
        )
        .unwrap();
        assert_eq!(store.load().unwrap(), full);
        store.save(&full).unwrap();
        assert_eq!(store.load().unwrap(), full);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(generations(&store.dir).len(), 1);
        let journal = read_extension(&store.dir).unwrap().unwrap();
        assert!(journal.pending.is_none());
        assert!(journal.committed.unwrap().unreadable_before.is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn interrupted_unreadable_recovery_conflict_or_unverifiable_source_fails_closed() {
        for case in 0..4 {
            let (root, store) = compat_root();
            fs::create_dir_all(&store.dir).unwrap();
            let original = store.dir.join("curves.json");
            match case {
                2 => fs::write(&original, vec![b'x'; MAX_BYTES as usize + 1]).unwrap(),
                3 => fs::create_dir(&original).unwrap(),
                _ => fs::write(&original, b"{broken recovery source").unwrap(),
            }
            let full = compat_fixture();
            let generation = format!(
                "curves-v1-{:039}-{:010}-000.json",
                stamp(),
                std::process::id()
            );
            let witness = unreadable_original_witness(&store.dir);
            if case >= 2 {
                assert_eq!(witness, UnreadableOriginal::Unverifiable);
            }
            write_extension(
                &store.dir,
                &ExtensionJournal {
                    committed: None,
                    pending: Some(ExtensionRecord {
                        generation,
                        full: full.clone(),
                        before: None,
                        unreadable_before: Some(witness),
                    }),
                },
            )
            .unwrap();
            if case == 0 {
                fs::write(&original, b"{different broken source").unwrap();
            }
            if case == 1 {
                fs::write(
                    &original,
                    serde_json::to_vec_pretty(&LocalData::default()).unwrap(),
                )
                .unwrap();
            }
            let journal_path = store.dir.join(EXTENSION_JOURNAL);
            let staged = fs::read(&journal_path).unwrap();
            let before = fs::read(&original).ok();
            assert!(store.load().is_err());
            assert!(store.save(&full).is_err());
            assert!(store.save_to_new_profile(&full).is_err());
            assert_eq!(fs::read(&journal_path).unwrap(), staged);
            assert_eq!(fs::read(&original).ok(), before);
            assert!(generations(&store.dir).is_empty());
            fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn invalid_maximum_generation_name_does_not_block_extension() {
        let (root, store) = compat_root();
        store.save(&LocalData::default()).unwrap();
        let invalid = store.dir.join(format!(
            "curves-v1-{:039}-{:010}-000.json",
            u128::MAX,
            std::process::id()
        ));
        fs::write(&invalid, b"{broken highest generation").unwrap();
        let full = compat_fixture();
        store.save(&full).unwrap();
        assert_eq!(store.load().unwrap(), full);
        assert_eq!(fs::read(&invalid).unwrap(), b"{broken highest generation");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn staged_extension_recovers_or_fails_closed_after_older_conflict() {
        let (root, store) = compat_root();
        let before = LocalData {
            palette: Some("Gold".into()),
            ..Default::default()
        };
        store.save(&before).unwrap();
        let full = compat_fixture();
        let generation = format!(
            "curves-v1-{:039}-{:010}-000.json",
            stamp(),
            std::process::id()
        );
        let staged = ExtensionJournal {
            committed: None,
            pending: Some(ExtensionRecord {
                generation: generation.clone(),
                full: full.clone(),
                before: Some(before.clone()),
                unreadable_before: None,
            }),
        };
        write_extension(&store.dir, &staged).unwrap();
        assert_eq!(
            store.load().unwrap(),
            full,
            "pending full data recoverable; no projection yet"
        );
        assert_eq!(
            Store::read_newest_in(&store.dir, true).unwrap().unwrap().0,
            before
        );
        let journal = fs::read(store.dir.join(EXTENSION_JOURNAL)).unwrap();
        let other = LocalData {
            palette: Some("Teal".into()),
            ..before
        };
        old_write(&store, &other);
        assert!(store.load().is_err());
        assert!(store.save(&full).is_err());
        assert!(store.save_to_new_profile(&full).is_err());
        assert_eq!(
            fs::read(store.dir.join(EXTENSION_JOURNAL)).unwrap(),
            journal
        );
        assert_eq!(
            Store::read_newest_in(&store.dir, true).unwrap().unwrap().0,
            other
        );
        // Simulate crash AFTER compatible generation publication, before the
        // final journal rename. The exact paired generation resolves pending.
        fs::write(store.dir.join(EXTENSION_REQUIRED), b"").unwrap();
        fs::write(
            store.dir.join(generation),
            serde_json::to_vec_pretty(&compatible_projection(&full).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(store.load().unwrap(), full);
        store.save(&full).unwrap();
        assert!(read_extension(&store.dir)
            .unwrap()
            .unwrap()
            .pending
            .is_none());
        assert_eq!(store.load().unwrap(), full);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn missing_or_corrupt_extension_cannot_be_overwritten_by_recovery() {
        let (root, store) = compat_root();
        let full = compat_fixture();
        store.save(&full).unwrap();
        let legacy = fs::read(store.profile_path()).unwrap();
        let journal = store.dir.join(EXTENSION_JOURNAL);
        let original = fs::read(&journal).unwrap();
        fs::write(&journal, b"{broken").unwrap();
        assert!(store.load().is_err());
        assert!(store.save_to_new_profile(&full).is_err());
        assert_eq!(fs::read(&journal).unwrap(), b"{broken");
        fs::remove_file(&journal).unwrap();
        assert!(store.load().is_err());
        assert!(store.save(&full).is_err());
        assert!(!journal.exists());
        assert_eq!(fs::read(store.profile_path()).unwrap(), legacy);
        fs::write(&journal, original).unwrap();
        assert_eq!(store.load().unwrap(), full);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn recursive_line_preset_profile_has_old_readable_selection_and_custom_data() {
        for f in builtin_formulas()
            .unwrap()
            .into_iter()
            .filter(|f| f.trajectory_preset().is_some())
            .chain([crate::curve::retired_formula_fixtures()[2].clone()])
        {
            let (root, store) = compat_root();
            let mut custom = builtin_formulas().unwrap()[0].clone();
            custom.name = "Unrelated formula".into();
            let full = LocalData {
                curves: vec![custom.clone(), f.clone()],
                selected: Some(f.clone()),
                palette: Some("Teal".into()),
                ..Default::default()
            };
            store.save(&full).unwrap();
            let projected = compatible_projection(&full).unwrap();
            assert_eq!(projected.selected, Some(f.clone()));
            assert_eq!(projected.curves, vec![custom, f]);
            let raw = fs::read(store.profile_path()).unwrap();
            assert_eq!(
                serde_json::from_slice::<LocalData>(&raw).unwrap(),
                projected
            );
            let mut old = projected;
            old.speed = Some(0.8);
            old_write(&store, &old);
            let restored = store.load().unwrap();
            assert_eq!(restored.selected, full.selected);
            assert_eq!(restored.curves, full.curves);
            assert_eq!(restored.speed, Some(0.8));
            fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn older_generation_pruning_does_not_drop_committed_extension() {
        let (root, store) = compat_root();
        let full = compat_fixture();
        store.save(&full).unwrap();
        let original = store.profile_path();
        let mut old = compatible_projection(&full).unwrap();
        for i in 0..12 {
            old.speed = Some(0.8 + i as f32 * 0.01);
            old_write(&store, &old);
        }
        assert!(!original.exists());
        let restored = store.load().unwrap();
        assert_eq!(restored.selected, full.selected);
        assert_eq!(restored.curves, full.curves);
        assert_eq!(restored.speed, old.speed);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn experimental_profile_import_is_read_only_and_persists_separately() {
        let root = std::env::temp_dir().join(format!(
            "mathsaver-profile-isolation-{}-{}",
            std::process::id(),
            stamp()
        ));
        let stable = root.join("stable");
        fs::create_dir_all(&stable).unwrap();
        let mut forms = builtin_formulas().unwrap();
        let mut a = forms.remove(0);
        a.name = "Stable custom A".into();
        let mut b = forms.remove(0);
        b.name = "Stable custom B".into();
        let fractal = forms.into_iter().find(|f| f.fractal.is_some()).unwrap();
        let data = LocalData {
            curves: vec![a.clone(), b],
            selected: Some(a),
            palette: Some("Teal".into()),
            point_effect: Some("Star".into()),
            speed: Some(0.75),
            display: Some("id:display-1".into()),
            ..Default::default()
        };
        let original = serde_json::to_vec_pretty(&data).unwrap();
        let path = stable.join("curves.json");
        fs::write(&path, &original).unwrap();
        fs::write(stable.join(TOUR_FILE), b"").unwrap();
        let store = Store::with_stable_path(stable.clone(), None).unwrap();
        assert_eq!(store.load().unwrap(), data);
        assert!(
            !stable.join(EXPERIMENTAL_PROFILE).exists(),
            "read-only import"
        );
        assert_eq!(
            store.profile_path(),
            stable.join(EXPERIMENTAL_PROFILE).join("curves.json")
        );
        let mut changed = data.clone();
        changed.curves.push(fractal.clone());
        changed.selected = Some(fractal);
        assert_eq!(store.save(&changed).unwrap(), changed);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(!stable.join(".curves.lock").exists());
        assert_eq!(fs::read(stable.join(TOUR_FILE)).unwrap(), b"");
        let later = Store::with_stable_path(stable.clone(), None).unwrap();
        assert_eq!(later.load().unwrap(), changed);
        assert_eq!(later.load().unwrap(), changed);
        // Existing corrupt experimental collection must not silently import stable or overwrite.
        let experimental = stable.join(EXPERIMENTAL_PROFILE).join("curves.json");
        fs::write(&experimental, b"{broken").unwrap();
        let corrupted = Store::with_stable_path(stable.clone(), None).unwrap();
        // A verified, newer compatibility generation outranks a damaged
        // original just as explicit recovery versions did previously.
        assert_eq!(corrupted.load().unwrap(), changed);
        let active = corrupted.profile_path();
        assert_ne!(active, experimental);
        fs::write(&active, b"{broken generation").unwrap();
        let corrupted = Store::with_stable_path(stable.clone(), None).unwrap();
        assert!(corrupted.load().is_err());
        assert!(corrupted.save(&data).is_err());
        assert_eq!(fs::read(&experimental).unwrap(), b"{broken");
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(Store::with_stable_path(stable.clone(), Some(stable.clone())).is_err());
        assert!(Store::with_stable_path(
            stable.clone(),
            Some(stable.join(".").join("..").join("stable"))
        )
        .is_err());
        #[cfg(unix)]
        {
            let alias = root.join("alias");
            std::os::unix::fs::symlink(&stable, &alias).unwrap();
            assert!(Store::with_stable_path(stable.clone(), Some(alias)).is_err());
        }
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn windows_unc_and_device_paths_are_rejected_without_opening_them() {
        let local = std::env::temp_dir().join(format!(
            "mathsaver-windows-profile-prefix-{}-{}",
            std::process::id(),
            stamp()
        ));
        ensure_local_profile_path(&local).unwrap();
        for raw in [
            r"\\localhost\C$\Users\someone\profile",
            r"\\127.0.0.1\C$\Users\someone\profile",
            r"\\?\UNC\localhost\C$\Users\someone\profile",
            r"\\.\C:\Users\someone\profile",
            r"\\?\Volume{00000000-0000-0000-0000-000000000000}\profile",
        ] {
            let path = Path::new(raw);
            assert!(!windows_local_path_prefix(path, false), "{raw}");
            assert!(ensure_local_profile_path(path)
                .unwrap_err()
                .contains("Network and device"));
            assert!(Store::with_stable_path(local.clone(), Some(path.to_owned())).is_err());
        }
        assert!(!local.exists());
        for raw in [r"C:\Users\someone\profile", r"\\?\C:\Users\someone\profile"] {
            assert!(windows_local_path_prefix(Path::new(raw), true), "{raw}");
        }
        assert!(windows_local_path_prefix(
            Path::new("relative-profile"),
            false
        ));
        assert!(!windows_local_path_prefix(
            Path::new("relative-profile"),
            true
        ));
    }

    #[test]
    fn stable_original_invalid_selection_imports_like_frozen_reader_without_writes() {
        let root = std::env::temp_dir().join(format!(
            "mathsaver-profile-tolerant-import-{}-{}",
            std::process::id(),
            stamp()
        ));
        let stable = root.join("stable");
        fs::create_dir_all(&stable).unwrap();
        let f = builtin_formulas().unwrap().remove(0);
        let mut bad = f.clone();
        bad.fractal = None;
        bad.recurrence = None;
        bad.x = "system(1)".into();
        assert!(compile(&bad).is_err());
        let data = LocalData {
            curves: vec![f.clone()],
            selected: Some(bad),
            palette: Some("Gold".into()),
            speed: Some(0.75),
            ..Default::default()
        };
        let original = stable.join("curves.json");
        let bytes = serde_json::to_vec_pretty(&data).unwrap();
        fs::write(&original, &bytes).unwrap();
        let expected = read_profile(&original, false).unwrap();
        assert!(read_profile(&original, true).is_err());
        let store = Store::with_stable_path(stable.clone(), None).unwrap();
        assert_eq!(store.load().unwrap(), expected);
        assert!(expected.selected.is_none());
        assert_eq!(expected.curves, vec![f]);
        assert_eq!(expected.palette.as_deref(), Some("Gold"));
        assert!(!stable.join(EXPERIMENTAL_PROFILE).exists());
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(store.save(&expected).unwrap(), expected);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert!(!stable.join(".curves.lock").exists());
        assert_eq!(
            Store::with_stable_path(stable.clone(), None)
                .unwrap()
                .load()
                .unwrap(),
            expected
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn poisoned_old_profile_can_be_imported_and_exported_without_touching_original() {
        let root = std::env::temp_dir().join(format!(
            "mathsaver-recovery-{}-{}",
            std::process::id(),
            stamp()
        ));
        let stable = root.join("stable");
        let export = root.join("offline-export");
        fs::create_dir_all(&stable).unwrap();
        fs::create_dir_all(&export).unwrap();
        let mut forms = builtin_formulas().unwrap();
        let mut old = forms.remove(0);
        old.name = "Prior custom".into();
        let fractal = forms.into_iter().find(|f| f.fractal.is_some()).unwrap();
        let data = LocalData {
            curves: vec![old.clone(), fractal.clone()],
            selected: Some(fractal),
            palette: Some("Gold".into()),
            speed: Some(0.8),
            ..Default::default()
        };
        let original = serde_json::to_vec_pretty(&data).unwrap();
        let src = stable.join("curves.json");
        fs::write(&src, &original).unwrap();
        let store = Store::with_stable_path(stable.clone(), None).unwrap();
        assert_eq!(store.load().unwrap(), data);
        store.save(&data).unwrap();
        assert_eq!(
            Store::with_stable_path(stable.clone(), None)
                .unwrap()
                .load()
                .unwrap(),
            data
        );
        let dest = export.join("compatible.json");
        export_stable_compatible_profile(&src, &dest).unwrap();
        let compatible = read_profile(&dest, true).unwrap();
        assert_eq!(compatible.curves, vec![old]);
        assert!(compatible.selected.is_none());
        assert_eq!(compatible.palette, data.palette);
        assert_eq!(compatible.speed, data.speed);
        assert!(!std::str::from_utf8(&fs::read(&dest).unwrap())
            .unwrap()
            .contains("\"fractal\""));
        let saved = fs::read(&dest).unwrap();
        assert!(export_stable_compatible_profile(&src, &dest).is_err());
        assert!(export_stable_compatible_profile(&src, &stable.join("no-write.json")).is_err());
        assert_eq!(fs::read(&src).unwrap(), original);
        assert_eq!(fs::read(&dest).unwrap(), saved);
        // Corrupt stable import must fail closed when no isolated profile yet exists.
        let other = root.join("corrupt");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("curves.json"), b"not-json").unwrap();
        let store = Store::with_stable_path(other.clone(), None).unwrap();
        assert!(store.load().is_err());
        assert!(!other.join(EXPERIMENTAL_PROFILE).exists());
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn proposal_encodes_only_reviewed_formula_as_utf8_query() {
        let mut formula = builtin_formulas().unwrap().remove(0);
        formula.name = "Форма & #?% @someone ~~~\nmore".into();
        formula.x = "sin(t)+cos(t)".into();
        let p = CollectionProposal::from_formula(&formula).unwrap();
        assert!(p.can_prefill());
        assert_eq!(serde_json::from_str::<Formula>(p.json()).unwrap(), formula);
        let mut seen = 0;
        p.open_form_with(|link| {
            seen += 1;
            let url = link.url();
            assert!(url.starts_with(&format!("{ISSUE_FORM}?title=")));
            let query = url.split_once('?').unwrap().1;
            let params: Vec<_> = query.split('&').collect();
            assert_eq!(params.len(), 2);
            let decode = |value: &str| {
                let mut bytes = vec![];
                let mut rest = value.as_bytes();
                while let Some((&head, tail)) = rest.split_first() {
                    if head == b'%' {
                        let hex = std::str::from_utf8(&tail[..2]).unwrap();
                        bytes.push(u8::from_str_radix(hex, 16).unwrap());
                        rest = &tail[2..];
                    } else {
                        bytes.push(head);
                        rest = tail;
                    }
                }
                String::from_utf8(bytes).unwrap()
            };
            assert_eq!(decode(params[0].strip_prefix("title=").unwrap()), p.title());
            assert_eq!(decode(params[1].strip_prefix("body=").unwrap()), p.body());
            // Only the two wrapper Markdown fences start a line.
            assert_eq!(
                p.body()
                    .lines()
                    .filter(|line| line.starts_with("~~~"))
                    .count(),
                2
            );
            assert_eq!(query_encode("π +&%#?=\n"), "%CF%80%20%2B%26%25%23%3F%3D%0A");
            assert!(url.contains("%D0%A4") && url.contains("%26") && url.contains("%23"));
            assert!(url.contains("%25") && url.contains("%2B") && url.contains("%0A"));
            assert!(!url.contains(' ') && !url.contains('#') && !url.contains('@'));
            assert!(!p.title().contains("@someone"));
            assert!(p.body().contains(&format!("~~~json\n{}\n~~~", p.json())));
            assert!(!p.body().contains("palette") && !p.body().contains("profile"));
            Ok(())
        })
        .unwrap();
        assert_eq!(seen, 1);
        assert!(p.open_form_with(|_| Err("browser failed".into())).is_err());
    }
    #[test]
    fn proposal_limits_url_without_truncating_formula_or_sending_unreviewed_data() {
        let mut formula = builtin_formulas().unwrap().remove(0);
        formula.name = "形".repeat(42);
        for field in [
            &mut formula.x,
            &mut formula.y,
            &mut formula.z,
            &mut formula.from,
            &mut formula.to,
        ] {
            field.push_str(&" ".repeat(120 - field.chars().count()));
        }
        let p = CollectionProposal::from_formula(&formula).unwrap();
        assert!(!p.can_prefill());
        assert_eq!(serde_json::from_str::<Formula>(p.json()).unwrap(), formula);
        assert!(p.body().contains(p.json()));
        p.open_form_with(|link| {
            let url = link.url();
            assert_eq!(
                url,
                format!("{ISSUE_FORM}?title={}", query_encode(p.title()))
            );
            assert!(url.len() <= ISSUE_URL_MAX_BYTES);
            assert!(!url.contains("&body="));
            Ok(())
        })
        .unwrap();
        formula.x = "system(1)".into();
        assert!(CollectionProposal::from_formula(&formula).is_err());
    }
    #[test]
    fn recurrence_proposal_keeps_exact_parameter_data() {
        let formula = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.recurrence.is_some())
            .unwrap();
        let p = CollectionProposal::from_formula(&formula).unwrap();
        assert!(p.can_prefill());
        assert_eq!(serde_json::from_str::<Formula>(p.json()).unwrap(), formula);
        assert!(p.body().contains("sin-cos-map"));
    }
    #[test]
    fn speed_point_one_round_trips_and_invalid_values_are_rejected() {
        use super::{LocalData, Store};
        let path = std::env::temp_dir().join(format!("mathsaver-speed-min-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let store = Store::new(Some(path.clone())).unwrap();
        let mut d = LocalData::default();
        d.speed = Some(0.1);
        store.save(&d).unwrap();
        assert_eq!(store.load().unwrap().speed, Some(0.1));
        for (raw, expected) in [
            ("0.1", Some(0.1)),
            ("0.09", None),
            ("2.01", None),
            ("2.0", Some(2.0)),
        ] {
            let text = format!(r#"{{"curves":[],"speed":{raw}}}"#);
            let d: LocalData = serde_json::from_str(&text).unwrap();
            assert_eq!(d.speed, expected);
        }
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn recurrence_export_keeps_typed_equations_and_parameters() {
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-map-export-{}-{}",
            std::process::id(),
            stamp()
        ));
        let formula = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Sin-Cos Map")
            .unwrap();
        let data = serde_json::to_vec_pretty(&formula).unwrap();
        let first = export_to(&dir, &formula, &data).unwrap();
        let second = export_to(&dir, &formula, &data).unwrap();
        assert_ne!(first, second);
        for path in [first, second] {
            let output: serde_json::Value =
                serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert!(output.get("x").is_none());
            assert_eq!(output["recurrence"]["kind"], "sin-cos-map");
            let restored: Formula = serde_json::from_value(output).unwrap();
            assert_eq!(restored, formula);
            assert_eq!(compile(&restored).unwrap().points.len(), 385);
        }
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn local_save_reload_and_export_no_overwrite() {
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-storage-test-{}-{}",
            std::process::id(),
            stamp()
        ));
        let store = Store::new(Some(dir.clone())).unwrap();
        let f = builtin_formulas().unwrap().remove(0);
        let mut local = LocalData {
            curves: vec![f.clone()],
            selected: Some(f.clone()),
            palette: Some("Garland".into()),
            point_effect: Some("Star".into()),
            speed: Some(0.75),
            display: Some("id:monitor-b".into()),
            match_particle_palette: false,
            old_tour_seen: Default::default(),
        };
        store.save(&local).unwrap();
        assert_eq!(store.load().unwrap().curves, vec![f.clone()]);
        local.curves.clear();
        store.save(&local).unwrap();
        assert!(store.load().unwrap().curves.is_empty());
        assert_eq!(store.load().unwrap().selected, Some(f.clone()));
        assert_eq!(store.load().unwrap().palette.as_deref(), Some("Garland"));
        assert_eq!(store.load().unwrap().point_effect.as_deref(), Some("Star"));
        assert_eq!(store.load().unwrap().speed, Some(0.75));
        assert_eq!(
            store.load().unwrap().display.as_deref(),
            Some("id:monitor-b")
        );
        let bytes = serde_json::to_vec_pretty(&f).unwrap();
        let a = export_to(&dir, &f, &bytes).unwrap();
        let b = export_to(&dir, &f, &bytes).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), bytes);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn tour_choice_never_enters_the_shared_profile() {
        let dir = std::env::temp_dir().join(format!("mathsaver-tour-file-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(Some(dir.clone())).unwrap();
        assert!(!store.tour_seen());
        store.set_tour_seen(true).unwrap();
        assert!(store.tour_seen());
        // A profile from an early test build still opens and loses the field.
        fs::write(dir.join("curves.json"), br#"{"tour_seen":true}"#).unwrap();
        let data = store.load().unwrap();
        store.save(&data).unwrap();
        let saved = fs::read_to_string(dir.join("curves.json")).unwrap();
        assert!(!saved.contains("tour"));
        store.set_tour_seen(false).unwrap();
        store.set_tour_seen(false).unwrap();
        assert!(!store.tour_seen());
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn auto_interval_sidecar_preserves_old_profile_and_clamps_invalid_values() {
        let dir = std::env::temp_dir().join(
            format!(
                "mathsaver-auto-interval-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(Some(dir.clone())).unwrap();
        assert_eq!(store.auto_interval().unwrap(), 10);
        store.save(&LocalData::default()).unwrap();
        let original = fs::read(dir.join("curves.json")).unwrap();
        for (requested, expected) in [(0, 5), (12, 10), (33, 35), (999, 60), (20, 20)] {
            store.set_auto_interval(requested).unwrap();
            assert_eq!(
                Store::new(Some(dir.clone()))
                    .unwrap()
                    .auto_interval()
                    .unwrap(),
                expected
            );
            assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        }
        fs::write(dir.join(AUTO_INTERVAL_FILE), "invalid").unwrap();
        assert!(store.auto_interval().is_err());
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        fs::remove_file(dir.join(AUTO_INTERVAL_FILE)).unwrap();
        fs::create_dir(dir.join(AUTO_INTERVAL_FILE)).unwrap();
        assert!(store.set_auto_interval(35).is_err());
        assert!(dir.join(AUTO_INTERVAL_FILE).is_dir());
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        let separate = dir.join("separate-test-profile");
        let other = Store::new(Some(separate.clone())).unwrap();
        assert_eq!(other.auto_interval().unwrap(), 10);
        other.set_auto_interval(45).unwrap();
        assert_eq!(other.auto_interval().unwrap(), 45);
        assert!(store.auto_interval().is_err());
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn merge_applies_only_the_changes_made_in_this_window() {
        let f = |name: &str| Formula {
            name: name.into(),
            ..crate::curve::builtin_formulas().unwrap().remove(0)
        };
        let names = |base: &[&str], disk: &[&str], ours: &[&str], selected: &str| {
            let all = |n: &[&str]| n.iter().map(|n| f(n)).collect::<Vec<_>>();
            merge_curves(&all(base), &all(disk), &all(ours), Some(&f(selected)))
                .iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
        };
        // Nothing changed elsewhere, or only elsewhere.
        assert_eq!(names(&["a"], &["a"], &["a", "b"], "b"), ["a", "b"]);
        assert_eq!(names(&["a"], &["a", "x"], &["a"], ""), ["a", "x"]);
        // New here and elsewhere; edited here; edited elsewhere; edited in both.
        assert_eq!(
            names(&["a"], &["a", "x"], &["a", "b"], "b"),
            ["a", "x", "b"]
        );
        assert_eq!(names(&["a"], &["a", "x"], &["a2"], "a2"), ["a2", "x"]);
        assert_eq!(names(&["a"], &["a2"], &["a"], ""), ["a2"]);
        assert_eq!(names(&["a"], &["a2"], &["a"], "a"), ["a2", "a"]);
        assert_eq!(names(&["a"], &["a3"], &["a2"], "a2"), ["a3", "a2"]);
        // A concurrent edit of one duplicate must not replace the other duplicate.
        assert_eq!(
            names(&["a", "a"], &["b", "a"], &["c", "a"], "c"),
            ["b", "a", "c"]
        );
        // The same formula saved in both windows is not doubled.
        assert_eq!(names(&[], &["b"], &["b"], "b"), ["b"]);
    }
    #[test]
    fn save_waits_for_another_window_and_never_replaces_an_unreadable_profile() {
        let dir = std::env::temp_dir().join(format!("mathsaver-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(Some(dir.clone())).unwrap();
        store.save(&LocalData::default()).unwrap();
        let held = store.lock().unwrap();
        let error = store.save(&LocalData::default()).unwrap_err();
        assert!(error.to_string().contains("Another MathSaver window"));
        drop(held);
        store.save(&LocalData::default()).unwrap();
        // For example, written by a newer version while this one was running.
        let newer = br#"{"curves":[],"future":1}"#;
        fs::write(dir.join("curves.json"), newer).unwrap();
        assert!(store.save(&LocalData::default()).is_err());
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), newer);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn unavailable_profile_lock_never_authorizes_an_unlocked_save() {
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-lock-failure-{}-{}",
            std::process::id(),
            stamp()
        ));
        let store = Store::new(Some(dir.clone())).unwrap();
        store.save(&LocalData::default()).unwrap();
        let original = fs::read(dir.join("curves.json")).unwrap();
        fs::remove_file(dir.join(".curves.lock")).unwrap();
        fs::create_dir(dir.join(".curves.lock")).unwrap();
        let data = LocalData {
            palette: Some("Blue".into()),
            ..Default::default()
        };
        for error in [
            store.save(&data).unwrap_err(),
            store.save_to_new_profile(&data).unwrap_err(),
        ] {
            assert!(error.to_string().contains("profile lock"));
            assert!(!error.can_recover());
        }
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        assert!(generations(&dir).is_empty());
        fs::remove_dir(dir.join(".curves.lock")).unwrap();
        store.save(&data).unwrap();
        assert_eq!(store.load().unwrap().palette.as_deref(), Some("Blue"));
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn windows_replace_retry_is_bounded_and_preserves_old_data_on_failure() {
        let mut attempts = 0;
        let mut waits = vec![];
        retry_replace(
            || {
                attempts += 1;
                if attempts < 3 {
                    Err(std::io::Error::from_raw_os_error(32))
                } else {
                    Ok(())
                }
            },
            true,
            |ms| waits.push(ms),
        )
        .unwrap();
        assert_eq!(attempts, 3);
        assert_eq!(waits, [15, 30]);
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-replace-test-{}-{}",
            std::process::id(),
            stamp()
        ));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("curves.json");
        fs::write(&old, b"original").unwrap();
        attempts = 0;
        let err = retry_replace(
            || {
                attempts += 1;
                Err(std::io::Error::from_raw_os_error(5))
            },
            true,
            |_| {},
        )
        .unwrap_err();
        assert_eq!(attempts, 1);
        assert_eq!(fs::read(&old).unwrap(), b"original");
        assert!(save_error("Replace profile", &err).contains("OS error 5"));
        attempts = 0;
        assert!(retry_replace(
            || {
                attempts += 1;
                Err(std::io::Error::from_raw_os_error(5))
            },
            false,
            |_| panic!("Unexpected retry")
        )
        .is_err());
        assert_eq!(attempts, 1);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn denied_replace_needs_explicit_recovery_and_versions_reload_without_touching_original() {
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-generation-test-{}-{}",
            std::process::id(),
            stamp()
        ));
        let store = Store::new(Some(dir.clone())).unwrap();
        let f = builtin_formulas().unwrap().remove(0);
        let mut data = LocalData {
            curves: vec![f.clone()],
            selected: Some(f.clone()),
            palette: Some("Gold".into()),
            point_effect: Some("Star".into()),
            speed: Some(0.75),
            display: Some("id:monitor-b".into()),
            match_particle_palette: false,
            old_tour_seen: Default::default(),
        };
        store.save(&data).unwrap();
        let original = fs::read(dir.join("curves.json")).unwrap();
        data.palette = Some("Blue".into());
        let err = store
            .save_impl(
                &data,
                false,
                true,
                |_, _| Err(std::io::Error::from_raw_os_error(5)),
                |_, _| panic!("Must not silently publish recovery"),
            )
            .unwrap_err();
        assert!(err.can_recover());
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        assert!(generations(&dir).is_empty());
        let err = store
            .save_impl(
                &data,
                true,
                true,
                |_, _| panic!("Explicit recovery must not replace original"),
                |_, _| Err(std::io::Error::from_raw_os_error(5)),
            )
            .unwrap_err();
        assert!(!err.can_recover());
        assert!(generations(&dir).is_empty());
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        store.save_to_new_profile(&data).unwrap();
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        let reopened = Store::new(Some(dir.clone())).unwrap();
        assert_eq!(reopened.load().unwrap(), data);
        assert_ne!(reopened.profile_path(), dir.join("curves.json"));
        // Later settings persist through versioning without attempting the protected path.
        data.speed = Some(1.4);
        data.point_effect = Some("Comet".into());
        reopened
            .save_impl(
                &data,
                false,
                true,
                |_, _| panic!("Versioned mode must not replace original"),
                |a, b| publish_new(a, b),
            )
            .unwrap();
        assert_eq!(reopened.load().unwrap(), data);
        // Unknown naming scheme and syntactically corrupt or unknown-field generation are ignored.
        fs::write(dir.join("curves-v2-invalid.json"), b"{}").unwrap();
        fs::write(
            dir.join(format!("curves-v1-{:039}-0000000000-000.json", u128::MAX)),
            b"{\"curves\":[42]}",
        )
        .unwrap();
        fs::write(
            dir.join(format!("curves-v1-{:039}-0000000000-001.json", u128::MAX)),
            b"{\"unknown\":true}",
        )
        .unwrap();
        fs::write(dir.join(".curves-torn.tmp"), b"{}").unwrap();
        assert_eq!(Store::new(Some(dir.clone())).unwrap().load().unwrap(), data);
        // A corrupt newer candidate must not block new valid save or force original replacement.
        data.palette = Some("Pink".into());
        reopened.save(&data).unwrap();
        assert_eq!(reopened.load().unwrap(), data);
        for (_, path) in generations(&dir) {
            fs::remove_file(path).unwrap();
        }
        assert_eq!(
            Store::new(Some(dir.clone()))
                .unwrap()
                .load()
                .unwrap()
                .palette
                .as_deref(),
            Some("Gold")
        );
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn verified_generation_cleanup_keeps_distinct_formula_history_and_original() {
        let dir = std::env::temp_dir().join(format!(
            "mathsaver-generation-cleanup-{}-{}",
            std::process::id(),
            stamp()
        ));
        let store = Store::new(Some(dir.clone())).unwrap();
        let f = builtin_formulas().unwrap().remove(0);
        let data = LocalData {
            curves: vec![f.clone()],
            selected: Some(f),
            ..Default::default()
        };
        store.save(&data).unwrap();
        let original = fs::read(dir.join("curves.json")).unwrap();
        store.save_to_new_profile(&LocalData::default()).unwrap(); // distinct older history
        for n in 0..15 {
            let mut d = data.clone();
            d.speed = Some(0.25 + n as f32 * 0.05);
            store.save(&d).unwrap();
        }
        let versions = generations(&dir);
        assert_eq!(versions.len(), 9);
        assert_eq!(
            read_profile(&versions.last().unwrap().1, true).unwrap(),
            LocalData::default()
        );
        assert_eq!(fs::read(dir.join("curves.json")).unwrap(), original);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn native_shell_result_and_static_url_allowlist() {
        assert!(shell_result(33).is_ok());
        assert!(shell_result(32).is_err());
        assert!(shell_result(5).is_err());
        assert_eq!(ApprovedLink::GitHub.url(), PROJECT_URL);
        assert_eq!(ApprovedLink::PayPal.url(), APPROVED_DONATION);
    }
    #[test]
    fn donation_is_exact_allowlisted_url() {
        assert_eq!(
            validate_donation(APPROVED_DONATION).as_deref(),
            Some(APPROVED_DONATION)
        );
        for s in [
            "",
            "http://www.paypal.com/qrcodes/p2pqrc/9BAKNHYAQLM94",
            "https://evil.example/",
            "https://www.paypal.com/qrcodes/p2pqrc/anything",
        ] {
            assert!(validate_donation(s).is_none());
        }
    }
}
