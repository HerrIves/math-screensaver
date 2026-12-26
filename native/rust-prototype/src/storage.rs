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
}
fn read_palette<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .map(str::to_owned))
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
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let temp = self
            .dir
            .join(format!(".curves-{}-{}.tmp", std::process::id(), stamp()));
        let dest = self.dir.join("curves.json");
        let result = (|| -> std::io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temp, dest)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.map_err(|e| e.to_string())
    }
    pub fn write_error(&self, message: &str) {
        if fs::create_dir_all(&self.dir).is_ok() {
            let _ = fs::write(self.dir.join("last-error.txt"), message.as_bytes());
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
pub fn configured_donation() -> Option<String> {
    let p = std::env::current_exe()
        .ok()?
        .parent()?
        .join("donation-url.txt");
    let file = fs::File::open(p).ok()?;
    let mut s = String::new();
    file.take(1025).read_to_string(&mut s).ok()?;
    validate_donation(&s)
}
pub fn validate_donation(s: &str) -> Option<String> {
    let url = s.trim();
    if url == APPROVED_DONATION {
        Some(url.into())
    } else {
        None
    }
}
pub fn open_donation(url: &str) -> Result<(), String> {
    let approved = validate_donation(url)
        .ok_or("PayPal link is not configured or is not the owner-approved HTTPS link.")?;
    open::that(approved).map_err(|e| e.to_string())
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
        };
        store.save(&local).unwrap();
        assert_eq!(store.load().unwrap().curves, vec![f.clone()]);
        local.curves.clear();
        store.save(&local).unwrap();
        assert!(store.load().unwrap().curves.is_empty());
        assert_eq!(store.load().unwrap().selected, Some(f.clone()));
        assert_eq!(store.load().unwrap().palette.as_deref(), Some("Garland"));
        assert_eq!(store.load().unwrap().point_effect.as_deref(), Some("Star"));
        let bytes = serde_json::to_vec_pretty(&f).unwrap();
        let a = export_to(&dir, &f, &bytes).unwrap();
        let b = export_to(&dir, &f, &bytes).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), bytes);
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
