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
pub const PROJECT_URL: &str = "https://github.com/HerrIves/math-screensaver";
pub const APPROVED_DONATION: &str = "https://www.paypal.com/qrcodes/p2pqrc/9BAKNHYAQLM94";
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LocalData {
    #[serde(default)]
    pub curves: Vec<Formula>,
    #[serde(default)]
    pub selected: Option<Formula>,
    #[serde(
        default,
        deserialize_with = "read_palette",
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
        deserialize_with = "read_speed",
        skip_serializing_if = "Option::is_none"
    )]
    pub speed: Option<f32>,
}
fn read_palette<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .map(str::to_owned))
}
fn read_speed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_f64()
        .filter(|v| v.is_finite() && (0.25..=2.0).contains(v))
        .map(|v| v as f32))
}
fn save_error(stage: &str, e: &std::io::Error) -> String {
    format!(
        "{stage} (profile/curves.json): {:?}, OS error {}. Original profile kept.",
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
            Err(e) if windows && delay != 0 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                wait(delay)
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
pub struct Store {
    dir: PathBuf,
}
impl Store {
    pub fn new(override_dir: Option<PathBuf>) -> Result<Self, String> {
        let dir = override_dir
            .or_else(|| {
                ProjectDirs::from("io", "HerrIves", "MathSaver")
                    .map(|p| p.data_local_dir().to_owned())
            })
            .ok_or("No local profile directory")?;
        Ok(Self { dir })
    }
    pub fn load(&self) -> Result<LocalData, String> {
        let p = self.dir.join("curves.json");
        let file = match fs::File::open(&p) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LocalData::default()),
            Err(e) => return Err(e.to_string()),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Local collection is too large; original file was not changed.".into());
        }
        let mut data: LocalData = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid local collection: {e}; original file kept."))?;
        if data.curves.len() > MAX_CURVES {
            return Err("Local collection exceeds the maximum number of curves.".into());
        }
        if data.curves.iter().any(|f| compile(f).is_err()) {
            return Err("Local collection contains an invalid formula; original file kept.".into());
        }
        if data.selected.as_ref().is_some_and(|f| compile(f).is_err()) {
            data.selected = None;
        }
        Ok(data)
    }
    pub fn save(&self, data: &LocalData) -> Result<(), String> {
        if data.curves.len() > MAX_CURVES {
            return Err("Maximum local collection size reached.".into());
        }
        let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Local collection is too large.".into());
        }
        fs::create_dir_all(&self.dir).map_err(|e| save_error("Create profile folder", &e))?;
        let temp = self
            .dir
            .join(format!(".curves-{}-{}.tmp", std::process::id(), stamp()));
        let dest = self.dir.join("curves.json");
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| save_error("Create temporary profile", &e))?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result {
            let _ = fs::remove_file(&temp);
            return Err(save_error("Write/sync temporary profile", &e));
        }
        // Never delete the previous file to work around Windows sharing errors.
        // Retry only transient Windows access/sharing/lock violations, then report.
        let result = retry_replace(
            || fs::rename(&temp, &dest),
            cfg!(windows),
            |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
        );
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.map_err(|e| {
            save_error(
                "Replace profile; check folder/file permissions or another running instance",
                &e,
            )
        })
    }
    pub fn profile_path(&self) -> PathBuf {
        self.dir.join("curves.json")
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
pub fn open_project() -> Result<(), String> {
    open::that(PROJECT_URL).map_err(|_| "Could not open GitHub".into())
}
pub fn open_donation(url: &str) -> Result<(), String> {
    let approved = validate_donation(url)
        .ok_or("PayPal link is not configured or is not the owner-approved HTTPS link.")?;
    open::that(approved).map_err(|_| "Could not open PayPal".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::builtin_formulas;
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
        let bytes = serde_json::to_vec_pretty(&f).unwrap();
        let a = export_to(&dir, &f, &bytes).unwrap();
        let b = export_to(&dir, &f, &bytes).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), bytes);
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
        assert_eq!(attempts, 5);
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
