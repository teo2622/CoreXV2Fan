//! Settings (version 2): loading, saving and migration from Python 1.1.

use crate::curve::Curve;
use crate::device::pause;
use crate::light::LightSettings;
use crate::profile::{FanType, GpuSensor, Source, Profile, validate_name, preset_profiles};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// Lowest speed while the installed fan is unknown (the stock fan's lower limit).
const UNKNOWN_FAN_MIN: u16 = 1000;
/// How often, and how far apart, a file that can't be read at startup is retried.
const READ_ATTEMPTS: usize = 4;
const READ_PAUSE: Duration = Duration::from_millis(150);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(tag = "tur")]
pub enum ExitBehavior {
    #[default]
    #[serde(rename = "kutuya_birak")]
    HandBack,
    #[serde(rename = "sabit")]
    Fixed { rpm: u16 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Notifications {
    #[serde(rename = "kasa_esik")]
    pub case_threshold: Option<u8>,
    #[serde(rename = "gpu_esik")]
    pub gpu_threshold: Option<u8>,
    #[serde(rename = "fan_durdu")]
    pub fan_stopped: bool,
    #[serde(rename = "baglanti")]
    pub connection: bool,
    pub synapse: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications { case_threshold: Some(50), gpu_threshold: Some(95), fan_stopped: true, connection: true, synapse: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    #[serde(rename = "surum")]
    pub version: u32,
    #[serde(rename = "fan_tipi")]
    pub fan_type: FanType,
    #[serde(rename = "yedek_rpm")]
    pub fallback_rpm: u16,
    #[serde(rename = "gpu_adi")]
    pub gpu_name: Option<String>,
    #[serde(rename = "aktif_profil")]
    pub active_profile: String,
    #[serde(rename = "profiller")]
    pub profiles: Vec<Profile>,
    #[serde(rename = "isik")]
    pub light: LightSettings,
    #[serde(rename = "cikis")]
    pub exit: ExitBehavior,
    #[serde(rename = "windows_ile_baslat")]
    pub start_with_windows: bool,
    #[serde(rename = "tepside_baslat")]
    pub start_in_tray: bool,
    #[serde(rename = "bildirimler")]
    pub notifications: Notifications,
    #[serde(rename = "dil")]
    pub lang: Option<String>,
    #[serde(rename = "birim_f")]
    pub fahrenheit: bool,
    #[serde(rename = "gorunum")]
    pub appearance: Value,
    #[serde(rename = "sihirbaz_tamam")]
    pub wizard_done: bool,
    /// Settings were migrated from 1.1: the user was already using the fan limits there.
    #[serde(rename = "tasindi")]
    pub migrated: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let fan_type = FanType::Noctua;
        Settings {
            version: 2,
            profiles: preset_profiles(&fan_type),
            fan_type,
            fallback_rpm: 1000,
            gpu_name: None,
            active_profile: "Dengeli".into(),
            light: LightSettings::default(),
            exit: ExitBehavior::default(),
            start_with_windows: true,
            start_in_tray: true,
            notifications: Notifications::default(),
            lang: None,
            fahrenheit: false,
            appearance: Value::Object(Map::new()),
            wizard_done: false,
            migrated: false,
        }
    }
}

/// `%APPDATA%\CoreXV2Fan\ayarlar.json` (current directory if APPDATA is missing).
pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("CoreXV2Fan").join("ayarlar.json")
}

fn sibling_file(path: &Path, name: &str) -> PathBuf {
    path.with_file_name(name)
}

/// Finds the first unused name of "<name> (2)", "<name> (3)" ... (at most 32 characters).
pub fn unique_name(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    (2..)
        .map(|i| {
            let suffix = format!(" ({i})");
            let base: String = name.chars().take(32 - suffix.chars().count()).collect();
            format!("{base}{suffix}")
        })
        .find(|a| !taken(a))
        .expect("endless sequence")
}

impl Settings {
    /// Rebuilds the preset profiles for the fan type (source and sensor choices stay), fixes
    /// names and clamps values.
    fn normalize(&mut self) {
        self.version = 2;
        let (low, ust) = self.fan_type.limits();
        self.fallback_rpm = self.fallback_rpm.clamp(low, ust);
        let (old_preset, user): (Vec<Profile>, Vec<Profile>) =
            std::mem::take(&mut self.profiles).into_iter().partition(|p| p.preset);
        let user: Vec<Profile> = user
            .into_iter()
            .filter(|p| match validate_name(&p.name) {
                Ok(_) => true,
                Err(e) => {
                    log::warn!("profile skipped ({}): {e}", p.name);
                    false
                }
            })
            .collect();
        let mut result = preset_profiles(&self.fan_type);
        for h in &mut result {
            // Different curves mean the profile comes from another fan type or is damaged: back to the default.
            let same = |e: &&Profile| e.name == h.name && e.case == h.case && e.gpu == h.gpu && e.memory == h.memory;
            if let Some((source, sensor)) = old_preset.iter().find(same).map(|e| (e.source, e.gpu_sensor)) {
                h.source = source;
                h.gpu_sensor = sensor;
            }
        }
        for mut p in user {
            if result.iter().any(|x| x.name == p.name) {
                p.name = unique_name(&p.name, &|a| result.iter().any(|x| x.name == a));
            }
            result.push(p);
        }
        self.profiles = result;
        if !self.profiles.iter().any(|p| p.name == self.active_profile) {
            self.active_profile = "Dengeli".into();
        }
    }

    /// Common path for settings read from the file or sent by the UI: validates them, then
    /// rebuilds the presets for the fan type, fixes names and clamps values.
    /// The saved result is the same as reading that file again.
    pub fn validate_and_normalize(mut self) -> Result<Settings, String> {
        self.validate()?;
        self.normalize();
        Ok(self)
    }

    /// Validation for a v2 file; returns an explanation on error.
    fn validate(&self) -> Result<(), String> {
        if self.version != 2 {
            return Err(format!("unsupported version {}", self.version));
        }
        if let FanType::Custom { min, max } = self.fan_type {
            if min >= max {
                return Err("custom fan min >= max".into());
            }
        }
        Ok(())
    }

    /// Atomic save: write a .tmp in the same directory, sync, then rename over the target.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let name = path.file_name().map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| "ayarlar.json".into());
        let temporary = sibling_file(path, &format!("{name}.tmp"));
        let result = (|| {
            let mut f = std::fs::File::create(&temporary)?;
            f.write_all(text.as_bytes())?;
            f.flush()?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&temporary, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    /// (lowest, highest) speed that may be sent to the enclosure. Until the user says which fan
    /// is installed (wizard), it never goes below 1000 rpm: the default fan type is Noctua, but
    /// the enclosure may have the stock fan. Settings migrated from 1.1 are an exception.
    pub fn send_limits(&self) -> (u16, u16) {
        let (low, ust) = self.fan_type.limits();
        if self.wizard_done || self.migrated {
            (low, ust)
        } else {
            (low.max(UNKNOWN_FAN_MIN), ust.max(UNKNOWN_FAN_MIN))
        }
    }

    /// The active profile; if it can't be found, the "Dengeli" (Balanced) preset (no panic).
    pub fn active(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.name == self.active_profile)
            .or_else(|| self.profiles.iter().find(|p| p.name == "Dengeli"))
            .or_else(|| self.profiles.first())
            .unwrap_or_else(|| {
                static BACKUP: OnceLock<Profile> = OnceLock::new();
                BACKUP.get_or_init(|| {
                    preset_profiles(&FanType::Noctua).into_iter().find(|p| p.name == "Dengeli").expect("Balanced preset")
                })
            })
    }

    /// Changes the presets to the new fan type; leaves user profiles alone.
    pub fn change_fan_type(&mut self, t: FanType) {
        self.fan_type = t;
        self.normalize();
    }
}

fn v1_curve(p: &Value, key: &str) -> Result<Curve, String> {
    let v = p.get(key).ok_or_else(|| format!("'{key}' is missing"))?;
    Curve::from_json_value(v).map_err(|e| e.to_string())
}

fn v1_number(v: &Value, default_value: i64) -> i64 {
    v.as_f64().map(|f| f.round() as i64).unwrap_or(default_value)
}

/// Converts a Python 1.1 settings document to version 2 (no file access).
pub fn migrate_v1(v: Value) -> Settings {
    let mut a = Settings::default();
    let low = v1_number(&v["min_rpm"], 400);
    let ust = v1_number(&v["max_rpm"], 1800);
    a.fan_type = if (low, ust) == (400, 1800) {
        FanType::Noctua
    } else {
        let (low, ust) = (low.clamp(300, 2800) as u16, ust.clamp(300, 2800) as u16);
        if low < ust { FanType::Custom { min: low, max: ust } } else { FanType::Noctua }
    };
    let (low_word, high_word) = a.fan_type.limits();
    a.fallback_rpm = (v1_number(&v["yedek_rpm"], 1000).clamp(0, 3000) as u16).clamp(low_word, high_word);
    a.exit = ExitBehavior::HandBack;
    a.migrated = true;

    let source = match v["kaynak"].as_str() {
        Some("gpu") => Source::Gpu,
        Some("kasa") => Source::Case,
        _ => Source::Highest,
    };
    let memory = preset_profiles(&a.fan_type).remove(0).memory;
    let old_preset = preset_profiles(&FanType::Noctua);
    let mut user: Vec<Profile> = Vec::new();
    if let Some(dictionary) = v["profiller"].as_object() {
        for (name, p) in dictionary {
            let new = (|| -> Result<Profile, String> {
                let name = validate_name(name)?;
                let (case, gpu) = (v1_curve(p, "kasa_egrisi")?, v1_curve(p, "gpu_egrisi")?);
                Ok(Profile { name, source, gpu_sensor: GpuSensor::HotSpot, case, gpu, memory: memory.clone(), preset: false })
            })();
            let mut p = match new {
                Ok(p) => p,
                Err(e) => {
                    log::warn!("1.1 profile skipped ({name}): {e}");
                    continue;
                }
            };
            if let Some(h) = old_preset.iter().find(|h| h.name == p.name) {
                if h.case == p.case && h.gpu == p.gpu {
                    continue; // unchanged preset: it is rebuilt
                }
                p.name = format!("{} (1.1)", p.name);
            }
            user.push(p);
        }
    }
    a.profiles = user;
    if let Some(name) = v["aktif_profil"].as_str() {
        a.active_profile = name.to_string();
        // preset whose name changed during migration
        if a.profiles.iter().all(|p| p.name != name) && old_preset.iter().any(|h| h.name == name) {
            if let Some(p) = a.profiles.iter().find(|p| p.name == format!("{name} (1.1)")) {
                a.active_profile = p.name.clone();
            }
        }
    }

    let u = &v["uyarilar"];
    let on = u["acik"].as_bool().unwrap_or(true);
    let get_bool = |k: &str| u[k].as_bool().unwrap_or(true);
    a.notifications = if on {
        Notifications {
            case_threshold: Some(v1_number(&u["kasa_esik"], 50).clamp(30, 80) as u8),
            gpu_threshold: Some(v1_number(&u["gpu_esik"], 95).clamp(50, 110) as u8),
            fan_stopped: get_bool("fan_durdu"),
            connection: get_bool("baglanti"),
            synapse: true,
        }
    } else {
        Notifications { case_threshold: None, gpu_threshold: None, fan_stopped: false, connection: false, synapse: false }
    };
    a.normalize();
    a
}

fn back_up_corrupt(path: &Path, reason: &str) {
    let target = sibling_file(path, "ayarlar.bozuk.json");
    match std::fs::copy(path, &target) {
        Ok(_) => log::warn!("settings file is corrupt ({reason}); backed up as {}, using defaults", target.display()),
        Err(e) => log::warn!("settings file is corrupt ({reason}); could not back it up: {e}"),
    }
}

/// Why the settings file could not be loaded. `Unreadable` (locked, no permission) means the
/// file may be fine: it must not be overwritten until it has been read.
#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum LoadError {
    #[error("no settings file")]
    Missing,
    #[error("could not read the settings file: {0}")]
    Unreadable(String),
    #[error("settings file is corrupt: {0}")]
    Corrupt(String),
}

fn coz(path: &Path, bytes: &[u8]) -> Result<Settings, LoadError> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    if !v.is_object() {
        return Err(LoadError::Corrupt("the root is not an object".into()));
    }
    match v.get("surum") {
        None => {
            let a = migrate_v1(v);
            let backup = sibling_file(path, "ayarlar_v1.json");
            if !backup.is_file()
                && let Err(e) = std::fs::copy(path, &backup)
            {
                log::warn!("could not write the 1.1 backup ({e}); the file is kept, migrated settings are only in memory");
                return Ok(a);
            }
            if let Err(e) = a.save(path) {
                log::warn!("could not save the migrated settings: {e}");
            }
            Ok(a)
        }
        Some(s) if s.as_u64() == Some(2) => {
            let a = serde_json::from_value::<Settings>(v).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            a.validate_and_normalize().map_err(LoadError::Corrupt)
        }
        Some(_) => Err(LoadError::Corrupt("unsupported version".into())),
    }
}

/// Loading at startup. If the file is missing or corrupt (copied to `ayarlar.bozuk.json`), the
/// defaults are returned. If it exists but can't be read, it is retried a few times shortly;
/// if that fails too, an error is returned: the caller may run on defaults but must not overwrite it.
pub fn load_first(path: &Path) -> Result<Settings, LoadError> {
    let mut result = try_load(path);
    for _ in 1..READ_ATTEMPTS {
        if !matches!(result, Err(LoadError::Unreadable(_))) {
            break;
        }
        pause(READ_PAUSE);
        result = try_load(path);
    }
    match result {
        Err(LoadError::Missing) => Ok(Settings::default()),
        Err(LoadError::Corrupt(reason)) => {
            back_up_corrupt(path, &reason);
            Ok(Settings::default())
        }
        s => s,
    }
}

/// Reads and parses the settings file. Never falls back to defaults or touches a corrupt file;
/// it only writes when a 1.1 file is migrated (backup + save).
pub fn try_load(path: &Path) -> Result<Settings, LoadError> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => LoadError::Missing,
        _ => LoadError::Unreadable(e.to_string()),
    })?;
    coz(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In tests the file is always readable.
    fn load(path: &Path) -> Settings {
        load_first(path).unwrap()
    }

    #[test]
    fn unreadable_file_does_not_become_defaults() {
        use std::os::windows::fs::OpenOptionsExt;
        let (d, y) = dir();
        Settings { active_profile: "Performans".into(), ..Default::default() }.save(&y).unwrap();
        let locked = std::fs::OpenOptions::new().read(true).share_mode(0).open(&y).unwrap();
        assert!(matches!(load_first(&y), Err(LoadError::Unreadable(_))));
        assert!(!d.path().join("ayarlar.bozuk.json").exists());
        drop(locked);
        assert_eq!(load(&y).active_profile, "Performans");
    }

    #[test]
    fn send_limits_start_at_1000_until_fan_is_known() {
        let a = Settings::default();
        assert_eq!(a.send_limits(), (1000, 1800));
        assert_eq!(Settings { wizard_done: true, ..a.clone() }.send_limits(), (400, 1800));
        assert_eq!(Settings { migrated: true, ..a.clone() }.send_limits(), (400, 1800));
        let narrow = Settings { fan_type: FanType::Custom { min: 300, max: 900 }, ..a };
        assert_eq!(narrow.send_limits(), (1000, 1000));
    }

    #[test]
    fn try_load_returns_error_on_corrupt_without_backup() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("ayarlar.json");
        assert!(try_load(&path).is_err());
        std::fs::write(&path, b"{\"surum\": 2, \"aktif_pro").unwrap();
        assert!(try_load(&path).unwrap_err().to_string().contains("corrupt"));
        assert!(!d.path().join("ayarlar.bozuk.json").exists());
        let a = Settings { active_profile: "Performans".into(), ..Default::default() };
        a.save(&path).unwrap();
        assert_eq!(try_load(&path).unwrap().active_profile, "Performans");
    }
    use crate::curve::Point;
    use crate::profile::GpuSensor;

    const V11: &str = include_str!("../tests/fixtures/settings_v11.json");

    fn dir() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let y = d.path().join("ayarlar.json");
        (d, y)
    }
    fn n(c: f32, rpm: u16) -> Point {
        Point { c, rpm }
    }
    fn night() -> Profile {
        let mut p = preset_profiles(&FanType::Noctua).remove(1);
        p.name = "Gece".into();
        p.preset = false;
        p.case = Curve::new(vec![n(40.0, 400), n(50.0, 900)]).unwrap();
        p
    }

    /// The format of saved files (field and value names) must not change in any version: otherwise
    /// users' settings and exported profiles can't be read.
    #[test]
    fn file_format_never_changes() {
        let mut a = Settings { fan_type: FanType::Custom { min: 500, max: 1700 }, ..Default::default() }.validate_and_normalize().unwrap();
        let mut g = night();
        g.source = Source::Case;
        g.gpu_sensor = GpuSensor::Memory;
        a.profiles.push(g);
        a.profiles[0].source = Source::Gpu;
        a.profiles[0].gpu_sensor = GpuSensor::Core;
        a.active_profile = "Gece".into();
        a.fallback_rpm = 900;
        a.gpu_name = Some("RX 9070 XT".into());
        a.light = LightSettings { on: false, brightness: 42, effect: crate::frame::Effect::Breathing, off_with_display: true };
        a.exit = ExitBehavior::Fixed { rpm: 900 };
        a.start_with_windows = false;
        a.start_in_tray = false;
        a.notifications = Notifications { case_threshold: None, gpu_threshold: Some(88), fan_stopped: false, connection: false, synapse: false };
        a.lang = Some("en".into());
        a.fahrenheit = true;
        a.appearance = serde_json::json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": "#FF8000"}});
        a.wizard_done = true;
        a.migrated = true;
        let (_d, y) = dir();
        a.save(&y).unwrap();
        let saved_json = std::fs::read_to_string(&y).unwrap();
        assert_eq!(saved_json, include_str!("../tests/fixtures/settings_v2.json"));
        assert_eq!(load(&y), a);

        let migrated_json = serde_json::to_string_pretty(&migrate_v1(serde_json::from_str(V11).unwrap())).unwrap();
        assert_eq!(migrated_json, include_str!("../tests/fixtures/settings_v2_from_v1.json"));
        let profile = crate::profile::export_profile(a.active());
        assert_eq!(profile, include_str!("../tests/fixtures/profile_export.json"));
    }

    #[test]
    fn missing_file_gives_defaults() {
        let (d, y) = dir();
        let a = load(&y);
        assert_eq!(a, Settings::default());
        assert_eq!(a.active().name, "Dengeli");
        assert!(!y.exists());
        // does not create the directory either
        let absent = d.path().join("yok").join("ayarlar.json");
        assert_eq!(load(&absent), Settings::default());
        assert!(!d.path().join("yok").exists());
    }

    #[test]
    fn default_values_and_serde() {
        let a = Settings::default();
        assert_eq!((a.version, a.fallback_rpm, a.exit, a.start_with_windows, a.start_in_tray), (2, 1000, ExitBehavior::HandBack, true, true));
        assert_eq!(a.appearance, serde_json::json!({}));
        assert_eq!(serde_json::to_string(&ExitBehavior::HandBack).unwrap(), r#"{"tur":"kutuya_birak"}"#);
        assert_eq!(serde_json::to_string(&ExitBehavior::Fixed { rpm: 1000 }).unwrap(), r#"{"tur":"sabit","rpm":1000}"#);
        assert_eq!(a.notifications, Notifications { case_threshold: Some(50), gpu_threshold: Some(95), fan_stopped: true, connection: true, synapse: true });
    }

    #[test]
    fn save_then_load_is_same() {
        let (d, y) = dir();
        let mut a = Settings::default();
        a.profiles.push(night());
        a.active_profile = "Gece".into();
        a.exit = ExitBehavior::Fixed { rpm: 900 };
        a.lang = Some("tr".into());
        a.fahrenheit = true;
        a.gpu_name = Some("RX 9070 XT".into());
        a.appearance = serde_json::json!({"onayar": "buz", "renkler": ["#000"]});
        // save creates a missing subdirectory
        let y2 = d.path().join("alt").join("ayarlar.json");
        a.save(&y2).unwrap();
        assert_eq!(load(&y2), a);
        a.save(&y).unwrap();
        assert_eq!(load(&y), a);
        let raw = std::fs::read(&y).unwrap();
        assert_ne!(&raw[..3], &[0xEF, 0xBB, 0xBF]);
        assert!(String::from_utf8(raw).unwrap().contains("\n  "));
    }

    #[test]
    fn missing_fields_use_defaults() {
        let (_d, y) = dir();
        std::fs::write(&y, r#"{"surum":2,"birim_f":true}"#).unwrap();
        let a = load(&y);
        assert_eq!(a, Settings { fahrenheit: true, ..Settings::default() });
    }

    #[test]
    fn v11_is_migrated() {
        let (d, y) = dir();
        std::fs::write(&y, V11).unwrap();
        let a = load(&y);
        assert_eq!(a.fan_type, FanType::Noctua);
        assert!(a.migrated && !a.wizard_done);
        assert_eq!(a.notifications.gpu_threshold, Some(95));
        assert_eq!(a.notifications.case_threshold, Some(50));
        assert_eq!(a.fallback_rpm, 1000);
        assert_eq!(a.exit, ExitBehavior::HandBack);
        assert_eq!(a.active_profile, "Gece");
        let names: Vec<_> = a.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sessiz", "Dengeli", "Performans", "Gece"]);
        let g = a.active();
        assert!(!g.preset);
        assert_eq!((g.source, g.gpu_sensor), (Source::Highest, GpuSensor::HotSpot));
        assert_eq!(g.case.points(), [n(40.0, 400), n(50.0, 900), n(55.0, 1500)]);
        // backup with the original content
        assert_eq!(std::fs::read_to_string(d.path().join("ayarlar_v1.json")).unwrap(), V11);
        // the new file was saved as v2, a second load gives the same
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&y).unwrap()).unwrap();
        assert_eq!(v["surum"], 2);
        assert_eq!(load(&y), a);
    }

    #[test]
    fn v11_features() {
        let mut v: Value = serde_json::from_str(V11).unwrap();
        v["kaynak"] = "gpu".into();
        v["min_rpm"] = 600.into();
        v["max_rpm"] = 1200.into();
        v["yedek_rpm"] = 1500.into();
        v["uyarilar"]["acik"] = false.into();
        v["aktif_profil"] = "Yok".into();
        v["profiller"]["Bozuk"] = serde_json::json!({"kasa_egrisi": [[40, 600]], "gpu_egrisi": [[50, 700], [60, 800]]});
        v["profiller"]["Sessiz"]["kasa_egrisi"] = serde_json::json!([[40, 500], [50, 900]]);
        let a = migrate_v1(v);
        assert_eq!(a.fan_type, FanType::Custom { min: 600, max: 1200 });
        assert_eq!(a.fallback_rpm, 1200);
        assert_eq!(a.active_profile, "Dengeli");
        assert_eq!(a.notifications, Notifications { case_threshold: None, gpu_threshold: None, fan_stopped: false, connection: false, synapse: false });
        let names: Vec<_> = a.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sessiz", "Dengeli", "Performans", "Gece", "Sessiz (1.1)"]);
        assert!(a.profiles.iter().skip(3).all(|p| p.source == Source::Gpu && !p.preset));
    }

    #[test]
    fn v1_backup_is_not_overwritten() {
        let (d, y) = dir();
        std::fs::write(d.path().join("ayarlar_v1.json"), "old backup").unwrap();
        std::fs::write(&y, V11).unwrap();
        load(&y);
        assert_eq!(std::fs::read_to_string(d.path().join("ayarlar_v1.json")).unwrap(), "old backup");
    }

    #[test]
    fn v1_file_is_kept_when_backup_fails() {
        let (d, y) = dir();
        std::fs::create_dir(d.path().join("ayarlar_v1.json")).unwrap(); // the copy fails
        std::fs::write(&y, V11).unwrap();
        let a = load(&y);
        assert_eq!(std::fs::read_to_string(&y).unwrap(), V11);
        assert_eq!(a.active_profile, "Gece");
        assert!(a.profiles.iter().any(|p| p.name == "Gece"));
    }

    #[test]
    fn invalid_user_profile_is_skipped() {
        let (_d, y) = dir();
        let mut a = Settings::default();
        let mut long = night();
        long.name = "x".repeat(40);
        a.profiles.push(long);
        a.profiles.push(night());
        a.save(&y).unwrap();
        let b = load(&y);
        let names: Vec<_> = b.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sessiz", "Dengeli", "Performans", "Gece"]);
        assert!(!d_corrupt(&y).exists());
    }

    fn d_corrupt(y: &Path) -> PathBuf {
        y.with_file_name("ayarlar.bozuk.json")
    }

    #[test]
    fn long_name_is_truncated_on_clash() {
        let (_d, y) = dir();
        let mut a = Settings::default();
        for _ in 0..2 {
            let mut p = night();
            p.name = "y".repeat(32);
            a.profiles.push(p);
        }
        let mut h = night();
        h.name = "Sessiz".into();
        a.profiles.push(h);
        a.save(&y).unwrap();
        let b = load(&y);
        let names: Vec<_> = b.profiles.iter().skip(3).map(|p| p.name.clone()).collect();
        assert_eq!(names, ["y".repeat(32), format!("{} (2)", "y".repeat(28)), "Sessiz (2)".to_string()]);
        assert!(b.profiles.iter().all(|p| validate_name(&p.name).is_ok()));
    }

    #[test]
    fn corrupt_file_is_backed_up() {
        let (d, y) = dir();
        let b = d.path().join("ayarlar.bozuk.json");
        std::fs::write(&b, "old corrupt").unwrap();
        std::fs::write(&y, r#"{"surum":2,"fan_tipi":{"tip":"noct"#).unwrap();
        assert_eq!(load(&y), Settings::default());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), r#"{"surum":2,"fan_tipi":{"tip":"noct"#);
        assert!(y.exists(), "the original stays until save");
        // valid JSON that does not pass v2 validation
        std::fs::write(&y, r#"{"surum":2,"yedek_rpm":"x"}"#).unwrap();
        assert_eq!(load(&y), Settings::default());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), r#"{"surum":2,"yedek_rpm":"x"}"#);
        std::fs::write(&y, "[1,2]").unwrap();
        assert_eq!(load(&y), Settings::default());
        std::fs::write(&y, r#"{"surum":3}"#).unwrap();
        assert_eq!(load(&y), Settings::default());
    }

    #[test]
    fn save_atomic() {
        let (d, y) = dir();
        Settings::default().save(&y).unwrap();
        Settings::default().save(&y).unwrap();
        assert!(y.exists());
        assert!(!d.path().join("ayarlar.json.tmp").exists());
        let files: Vec<_> = std::fs::read_dir(d.path()).unwrap().collect();
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn presets_are_rebuilt_and_name_clash() {
        let (_d, y) = dir();
        let mut a = Settings::default();
        a.profiles[1].case = Curve::new(vec![n(10.0, 400), n(20.0, 500)]).unwrap(); // damaged preset
        let mut c = night();
        c.name = "Dengeli".into();
        a.profiles.push(c);
        a.profiles.push(night());
        a.save(&y).unwrap();
        let b = load(&y);
        let names: Vec<_> = b.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sessiz", "Dengeli", "Performans", "Dengeli (2)", "Gece"]);
        assert_eq!(b.profiles[..3], preset_profiles(&FanType::Noctua)[..]);
    }

    #[test]
    fn validate_and_normalize_rebuilds_presets_when_fan_type_changes() {
        let mut a = Settings::default();
        a.profiles.push(night());
        a.fan_type = FanType::Stock;
        let a = a.validate_and_normalize().unwrap();
        let stock_preset = preset_profiles(&FanType::Stock);
        assert_eq!(&a.profiles[..stock_preset.len()], &stock_preset[..]);
        assert!(a.profiles.iter().any(|p| p.name == "Gece" && !p.preset), "the user profile is kept");
        let back = a.clone().validate_and_normalize().unwrap();
        assert_eq!(back, a, "normalizing twice changes nothing");
    }

    #[test]
    fn validate_and_normalize_drops_preset_edits() {
        let mut a = Settings::default();
        let i = a.profiles.iter().position(|p| p.name == "Dengeli").unwrap();
        a.profiles[i].source = Source::Case;
        a.profiles[i].case = Curve::new(vec![n(20.0, 1500), n(60.0, 1800)]).unwrap();
        let a = a.validate_and_normalize().unwrap();
        assert_eq!(a.profiles, Settings::default().profiles);
    }

    /// Choosing the source and sensor is not a curve edit: it stays in the preset, no copy needed.
    #[test]
    fn preset_source_and_sensor_are_kept() {
        let (_d, y) = dir();
        let mut a = Settings::default();
        a.profiles[1].source = Source::Gpu;
        a.profiles[1].gpu_sensor = GpuSensor::Core;
        let a = a.validate_and_normalize().unwrap();
        assert_eq!((a.profiles.len(), a.active().name.as_str(), a.active().preset), (3, "Dengeli", true));
        assert_eq!((a.active().source, a.active().gpu_sensor), (Source::Gpu, GpuSensor::Core));
        assert_eq!(a.profiles[0], Settings::default().profiles[0], "other presets are not affected");
        a.save(&y).unwrap();
        assert_eq!(load(&y), a, "it also survives reading from the file");
        // when the fan type changes, curves and sensor return to that fan's defaults
        let mut s = a.clone();
        s.fan_type = FanType::Stock;
        assert_eq!(s.validate_and_normalize().unwrap().profiles, preset_profiles(&FanType::Stock));
    }

    #[test]
    fn validate_and_normalize_clamps_values() {
        let a = Settings { fallback_rpm: 5000, active_profile: "Yok".into(), ..Default::default() };
        let a = a.validate_and_normalize().unwrap();
        assert_eq!(a.fallback_rpm, 1800);
        assert_eq!(a.active_profile, "Dengeli");
        let a = Settings { fallback_rpm: 100, ..Default::default() }.validate_and_normalize().unwrap();
        assert_eq!(a.fallback_rpm, 400);
    }

    #[test]
    fn validate_and_normalize_rejects_invalid() {
        let a = Settings { fan_type: FanType::Custom { min: 1200, max: 600 }, ..Default::default() };
        assert!(a.validate_and_normalize().is_err());
        let a = Settings { version: 3, ..Default::default() };
        assert!(a.validate_and_normalize().is_err());
    }

    #[test]
    fn unique_name_truncates() {
        let taken = ["Dengeli (2)"];
        assert_eq!(unique_name("Dengeli", &|a| taken.contains(&a)), "Dengeli (3)");
        let long = "a".repeat(32);
        let result = unique_name(&long, &|_| false);
        assert_eq!(result.chars().count(), 32);
        assert!(result.ends_with(" (2)"));
    }

    #[test]
    fn active_does_not_panic() {
        let mut a = Settings::default();
        a.active_profile = "Olmayan".into();
        assert_eq!(a.active().name, "Dengeli");
        a.profiles.clear();
        assert_eq!(a.active().name, "Dengeli");
    }

    #[test]
    fn points_are_kept_when_limits_change() {
        let (_d, y) = dir();
        let mut a = Settings::default();
        let mut p = night();
        p.case = Curve::new(vec![n(40.0, 400), n(55.0, 1800)]).unwrap();
        a.profiles.push(p);
        a.active_profile = "Gece".into();
        a.change_fan_type(FanType::Custom { min: 600, max: 1200 });
        assert_eq!(a.fallback_rpm, 1000);
        a.save(&y).unwrap();
        let b = load(&y);
        assert_eq!(b.fan_type, FanType::Custom { min: 600, max: 1200 });
        assert_eq!(b.active_profile, "Gece");
        assert_eq!(b.active().case.points()[1], n(55.0, 1800));
        let mut s = b.clone();
        s.change_fan_type(FanType::Stock);
        assert_eq!(s.profiles[..3], preset_profiles(&FanType::Stock)[..]);
        assert_eq!(s.fallback_rpm, 1000);
        s.active_profile = "Gece".into();
        s.profiles.retain(|p| p.name != "Gece");
        s.change_fan_type(FanType::Noctua);
        assert_eq!(s.active_profile, "Dengeli");
    }
}
