//! Profiles, preset profiles and the profile file format (export/import).

use crate::curve::{Curve, Point};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Gpu,
    #[serde(rename = "kasa")]
    Case,
    #[serde(rename = "yuksek_olan")]
    Highest,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GpuSensor {
    #[serde(rename = "cekirdek")]
    Core,
    #[serde(rename = "hotspot")]
    HotSpot,
    #[serde(rename = "bellek")]
    Memory,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "tip", rename_all = "snake_case")]
pub enum FanType {
    Noctua,
    #[serde(rename = "stok")]
    Stock,
    #[serde(rename = "ozel")]
    Custom { min: u16, max: u16 },
}

impl FanType {
    /// (lowest, highest) rpm. Custom is clamped to 300-2800.
    pub fn limits(&self) -> (u16, u16) {
        match *self {
            FanType::Noctua => (400, 1800),
            FanType::Stock => (1000, 2800),
            FanType::Custom { min, max } => {
                let min = min.clamp(300, 2800);
                (min, max.clamp(min, 2800))
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    #[serde(rename = "ad")]
    pub name: String,
    #[serde(rename = "kaynak")]
    pub source: Source,
    pub gpu_sensor: GpuSensor,
    #[serde(rename = "kasa_egrisi")]
    pub case: Curve,
    #[serde(rename = "gpu_egrisi")]
    pub gpu: Curve,
    #[serde(rename = "bellek_egrisi")]
    pub memory: Curve,
    #[serde(default)]
    #[serde(rename = "hazir")]
    pub preset: bool,
}

fn curve(v: &[(f32, u16)]) -> Curve {
    Curve::new(v.iter().map(|&(c, rpm)| Point { c, rpm }).collect()).expect("the built-in curve is valid")
}

pub fn preset_profiles(t: &FanType) -> Vec<Profile> {
    type T = &'static [(f32, u16)];
    let stock = matches!(t, FanType::Stock);
    let (sensor, memory): (GpuSensor, T) =
        if stock { (GpuSensor::Core, &[(70.0, 1000), (90.0, 2800)]) } else { (GpuSensor::HotSpot, &[(70.0, 400), (90.0, 1800)]) };
    let tables: [(&str, T, T); 3] = if stock {
        [
            (
                "Sessiz",
                &[(30.0, 1000), (35.0, 1150), (40.0, 1300), (45.0, 1500), (50.0, 1750), (55.0, 2000), (60.0, 2250)],
                &[(50.0, 1000), (60.0, 1200), (65.0, 1400), (70.0, 1650), (75.0, 1900), (80.0, 2200), (85.0, 2500)],
            ),
            (
                "Dengeli",
                &[(25.0, 1000), (30.0, 1150), (35.0, 1300), (40.0, 1550), (45.0, 1800), (50.0, 2050), (55.0, 2300), (60.0, 2550)],
                &[(45.0, 1050), (55.0, 1300), (60.0, 1600), (65.0, 1900), (70.0, 2200), (75.0, 2450), (80.0, 2650), (85.0, 2800)],
            ),
            (
                "Performans",
                &[(20.0, 1000), (25.0, 1150), (30.0, 1300), (35.0, 1550), (40.0, 1800), (45.0, 2050), (50.0, 2300), (55.0, 2550), (60.0, 2800)],
                &[(40.0, 1200), (50.0, 1600), (60.0, 2000), (65.0, 2300), (70.0, 2500), (75.0, 2650), (80.0, 2750), (85.0, 2800)],
            ),
        ]
    } else {
        [
            (
                "Sessiz",
                &[(42.0, 500), (45.0, 700), (48.0, 1000), (51.0, 1400), (53.0, 1800)],
                &[(60.0, 450), (70.0, 650), (78.0, 1000), (85.0, 1400), (92.0, 1800)],
            ),
            (
                "Dengeli",
                &[(40.0, 600), (43.0, 800), (46.0, 1100), (49.0, 1450), (52.0, 1800)],
                &[(55.0, 550), (65.0, 750), (72.0, 1100), (80.0, 1500), (88.0, 1800)],
            ),
            (
                "Performans",
                &[(38.0, 800), (41.0, 1000), (44.0, 1300), (47.0, 1600), (50.0, 1800)],
                &[(50.0, 700), (60.0, 1000), (68.0, 1300), (75.0, 1600), (82.0, 1800)],
            ),
        ]
    };
    tables
        .iter()
        .map(|&(name, case, gpu)| Profile {
            name: name.to_string(),
            source: Source::Highest,
            gpu_sensor: sensor,
            case: curve(case),
            gpu: curve(gpu),
            memory: curve(memory),
            preset: true,
        })
        .collect()
}

const FILE_KIND: &str = "CoreXV2Fan-profil";

/// Name validation for a profile file: trimmed, 1-32 characters, no control characters.
pub fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let n = name.chars().count();
    if !(1..=32).contains(&n) || name.chars().any(|c| c.is_control()) {
        return Err("A profile name must be 1-32 characters".into());
    }
    Ok(name.to_string())
}

pub fn export_profile(p: &Profile) -> String {
    let v = json!({
        "tip": FILE_KIND,
        "surum": 2,
        "ad": p.name,
        "kaynak": p.source,
        "gpu_sensor": p.gpu_sensor,
        "kasa_egrisi": p.case,
        "gpu_egrisi": p.gpu,
        "bellek_egrisi": p.memory,
    });
    serde_json::to_string_pretty(&v).expect("the profile converts to JSON")
}

pub fn import_profile(json: &str) -> Result<Profile, String> {
    let not = || "This file isn't a Core X V2 Fan profile".to_string();
    let v: Value = serde_json::from_str(json).map_err(|_| not())?;
    let o = v.as_object().ok_or_else(not)?;
    if o.get("tip").and_then(Value::as_str) != Some(FILE_KIND) {
        return Err(not());
    }
    let version = o.get("surum").and_then(Value::as_u64);
    if !matches!(version, Some(1) | Some(2)) {
        return Err("This profile file's version isn't supported".into());
    }
    let name = validate_name(o.get("ad").and_then(Value::as_str).unwrap_or(""))?;
    let get_curve = |key: &str| -> Result<Curve, String> {
        let v = o.get(key).ok_or_else(|| format!("'{key}' is missing from the profile file"))?;
        Curve::from_json_value(v).map_err(|e| e.to_string())
    };
    let case = get_curve("kasa_egrisi")?;
    let gpu = get_curve("gpu_egrisi")?;
    let (source, gpu_sensor, memory) = if version == Some(1) {
        let b = preset_profiles(&FanType::Noctua).remove(0).memory;
        (Source::Highest, GpuSensor::HotSpot, b)
    } else {
        let source = serde_json::from_value(o.get("kaynak").cloned().unwrap_or(Value::Null))
            .map_err(|_| "'kaynak' is invalid in the profile file".to_string())?;
        let sensor = serde_json::from_value(o.get("gpu_sensor").cloned().unwrap_or(Value::Null))
            .map_err(|_| "'gpu_sensor' is invalid in the profile file".to_string())?;
        (source, sensor, get_curve("bellek_egrisi")?)
    };
    Ok(Profile { name, source, gpu_sensor, case, gpu, memory, preset: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(c: f32, rpm: u16) -> Point {
        Point { c, rpm }
    }
    fn find(t: &FanType, name: &str) -> Profile {
        preset_profiles(t).into_iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn noctua_presets_match_1_1() {
        let p = preset_profiles(&FanType::Noctua);
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Sessiz", "Dengeli", "Performans"]);
        assert!(p.iter().all(|p| p.preset && p.source == Source::Highest && p.gpu_sensor == GpuSensor::HotSpot));
        let s = &p[0];
        assert_eq!(
            s.case.points(),
            [n(42.0, 500), n(45.0, 700), n(48.0, 1000), n(51.0, 1400), n(53.0, 1800)]
        );
        assert_eq!(s.gpu.points()[0], n(60.0, 450));
        assert_eq!(s.memory.points(), [n(70.0, 400), n(90.0, 1800)]);
        assert_eq!(preset_profiles(&FanType::Custom { min: 600, max: 1200 })[1], p[1]);
    }

    #[test]
    fn stock_balanced_gpu_matches_synapse() {
        let p = find(&FanType::Stock, "Dengeli");
        assert_eq!(p.gpu_sensor, GpuSensor::Core);
        assert_eq!(
            p.gpu.points(),
            [n(45.0, 1050), n(55.0, 1300), n(60.0, 1600), n(65.0, 1900), n(70.0, 2200), n(75.0, 2450), n(80.0, 2650), n(85.0, 2800)]
        );
        assert_eq!(p.memory.points(), [n(70.0, 1000), n(90.0, 2800)]);
        assert_eq!(find(&FanType::Stock, "Performans").case.points().len(), 9);
    }

    #[test]
    fn fan_limits() {
        assert_eq!(FanType::Noctua.limits(), (400, 1800));
        assert_eq!(FanType::Stock.limits(), (1000, 2800));
        assert_eq!(FanType::Custom { min: 100, max: 5000 }.limits(), (300, 2800));
        assert_eq!(FanType::Custom { min: 600, max: 1200 }.limits(), (600, 1200));
    }

    #[test]
    fn profile_export_import_round_trip() {
        let mut p = find(&FanType::Noctua, "Dengeli");
        p.name = "Benim".into();
        p.source = Source::Gpu;
        p.gpu_sensor = GpuSensor::Memory;
        let s = export_profile(&p);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["tip"], "CoreXV2Fan-profil");
        assert_eq!(v["surum"], 2);
        assert_eq!(v["kaynak"], "gpu");
        assert_eq!(v["gpu_sensor"], "bellek");
        assert!(v.get("hazir").is_none());
        let g = import_profile(&s).unwrap();
        assert_eq!(g, Profile { preset: false, ..p });
    }

    #[test]
    fn import_profile_version1() {
        let s = r#"{"tip":"CoreXV2Fan-profil","surum":1,"ad":"  Eski ",
            "kasa_egrisi":[[40,600],[50,1800]],"gpu_egrisi":[[50,700],[80.5,1500]]}"#;
        let p = import_profile(s).unwrap();
        assert_eq!(p.name, "Eski");
        assert_eq!(p.source, Source::Highest);
        assert_eq!(p.gpu_sensor, GpuSensor::HotSpot);
        assert_eq!(p.memory.points(), [n(70.0, 400), n(90.0, 1800)]);
        assert!(!p.preset);
        assert_eq!(p.gpu.points()[1], n(80.5, 1500));
    }

    #[test]
    fn import_profile_rejects_invalid() {
        let body = |name: &str, case: &str| {
            format!(r#"{{"tip":"CoreXV2Fan-profil","surum":1,"ad":"{name}","kasa_egrisi":{case},"gpu_egrisi":[[50,700],[80,1500]]}}"#)
        };
        let valid = "[[40,600],[50,900]]";
        assert!(import_profile(&body("A", valid)).is_ok());
        let eleven = format!("[{}]", (0..11).map(|i| format!("[{},600]", 30 + i)).collect::<Vec<_>>().join(","));
        let cases = [
            (body("A", "[[40,600]]"), "2-10 points"),
            (body("A", "[[40,600],[40,900]]"), "the same temperature"),
            (body("A", "[[40,600],[50,5000]]"), "outside the allowed range"),
            (body("A", "[[40,600],[50,70000]]"), "outside the allowed range"),
            (body("A", &eleven), "2-10 points"),
            (body(&"x".repeat(40), valid), "1-32 characters"),
            (body("", valid), "1-32 characters"),
            (body("a\\u0001b", valid), "1-32 characters"),
            (r#"{"a":1}"#.to_string(), "isn't a Core X V2 Fan profile"),
            ("this is not json".to_string(), "isn't a Core X V2 Fan profile"),
        ];
        for (input, part) in cases {
            let e = import_profile(&input).unwrap_err();
            assert!(e.contains(part), "{input} -> {e}");
        }
        // 32 characters (characters are counted, not bytes)
        assert!(import_profile(&body(&"ş".repeat(32), valid)).is_ok());
    }

    #[test]
    fn profile_serde_keys() {
        let p = find(&FanType::Noctua, "Sessiz");
        let v = serde_json::to_value(&p).unwrap();
        for k in ["kasa_egrisi", "gpu_egrisi", "bellek_egrisi", "hazir"] {
            assert!(v.get(k).is_some(), "{k}");
        }
        assert_eq!(serde_json::from_value::<Profile>(v).unwrap(), p);
        assert_eq!(serde_json::to_string(&FanType::Custom { min: 600, max: 1200 }).unwrap(), r#"{"tip":"ozel","min":600,"max":1200}"#);
        assert_eq!(serde_json::to_string(&FanType::Noctua).unwrap(), r#"{"tip":"noctua"}"#);
        assert_eq!(serde_json::to_string(&Source::Highest).unwrap(), r#""yuksek_olan""#);
        assert_eq!(serde_json::to_string(&GpuSensor::HotSpot).unwrap(), r#""hotspot""#);
    }
}
