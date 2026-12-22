//! Profiller, hazir profiller ve profil dosyasi (disa/ice aktarma) bicimi.

use crate::egri::{Egri, Nokta};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kaynak {
    Gpu,
    Kasa,
    YuksekOlan,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GpuSensor {
    Cekirdek,
    #[serde(rename = "hotspot")]
    HotSpot,
    Bellek,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "tip", rename_all = "snake_case")]
pub enum FanTipi {
    Noctua,
    Stok,
    Ozel { min: u16, max: u16 },
}

impl FanTipi {
    /// (en dusuk, en yuksek) rpm. Ozel 300-2800'e kirpilir.
    pub fn sinirlar(&self) -> (u16, u16) {
        match *self {
            FanTipi::Noctua => (400, 1800),
            FanTipi::Stok => (1000, 2800),
            FanTipi::Ozel { min, max } => {
                let min = min.clamp(300, 2800);
                (min, max.clamp(min, 2800))
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profil {
    pub ad: String,
    pub kaynak: Kaynak,
    pub gpu_sensor: GpuSensor,
    #[serde(rename = "kasa_egrisi")]
    pub kasa: Egri,
    #[serde(rename = "gpu_egrisi")]
    pub gpu: Egri,
    #[serde(rename = "bellek_egrisi")]
    pub bellek: Egri,
    #[serde(default)]
    pub hazir: bool,
}

fn egri(v: &[(f32, u16)]) -> Egri {
    Egri::yeni(v.iter().map(|&(c, rpm)| Nokta { c, rpm }).collect()).expect("sabit egri gecerli")
}

pub fn hazir_profiller(t: &FanTipi) -> Vec<Profil> {
    type T = &'static [(f32, u16)];
    let stok = matches!(t, FanTipi::Stok);
    let (sensor, bellek): (GpuSensor, T) =
        if stok { (GpuSensor::Cekirdek, &[(70.0, 1000), (90.0, 2800)]) } else { (GpuSensor::HotSpot, &[(70.0, 400), (90.0, 1800)]) };
    let tablolar: [(&str, T, T); 3] = if stok {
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
    tablolar
        .iter()
        .map(|&(ad, kasa, gpu)| Profil {
            ad: ad.to_string(),
            kaynak: Kaynak::YuksekOlan,
            gpu_sensor: sensor,
            kasa: egri(kasa),
            gpu: egri(gpu),
            bellek: egri(bellek),
            hazir: true,
        })
        .collect()
}

const DOSYA_TIPI: &str = "CoreXV2Fan-profil";

/// Profil dosyasi icin ad dogrulamasi: kirpilmis, 1-32 karakter, kontrol karakteri yok.
pub fn ad_dogrula(ad: &str) -> Result<String, String> {
    let ad = ad.trim();
    let n = ad.chars().count();
    if !(1..=32).contains(&n) || ad.chars().any(|c| c.is_control()) {
        return Err("Profil adı 1-32 karakter olmalı".into());
    }
    Ok(ad.to_string())
}

pub fn profil_disa(p: &Profil) -> String {
    let v = json!({
        "tip": DOSYA_TIPI,
        "surum": 2,
        "ad": p.ad,
        "kaynak": p.kaynak,
        "gpu_sensor": p.gpu_sensor,
        "kasa_egrisi": p.kasa,
        "gpu_egrisi": p.gpu,
        "bellek_egrisi": p.bellek,
    });
    serde_json::to_string_pretty(&v).expect("profil JSON'a cevrilir")
}

pub fn profil_ice(json: &str) -> Result<Profil, String> {
    let degil = || "Bu dosya bir Core X V2 Fan profili değil".to_string();
    let v: Value = serde_json::from_str(json).map_err(|_| degil())?;
    let o = v.as_object().ok_or_else(degil)?;
    if o.get("tip").and_then(Value::as_str) != Some(DOSYA_TIPI) {
        return Err(degil());
    }
    let surum = o.get("surum").and_then(Value::as_u64);
    if !matches!(surum, Some(1) | Some(2)) {
        return Err("Bu profil dosyasının sürümü desteklenmiyor".into());
    }
    let ad = ad_dogrula(o.get("ad").and_then(Value::as_str).unwrap_or(""))?;
    let egri_al = |anahtar: &str| -> Result<Egri, String> {
        let v = o.get(anahtar).ok_or_else(|| format!("Profil dosyasında '{anahtar}' eksik"))?;
        Egri::json_degerinden(v).map_err(|e| e.to_string())
    };
    let kasa = egri_al("kasa_egrisi")?;
    let gpu = egri_al("gpu_egrisi")?;
    let (kaynak, gpu_sensor, bellek) = if surum == Some(1) {
        let b = hazir_profiller(&FanTipi::Noctua).remove(0).bellek;
        (Kaynak::YuksekOlan, GpuSensor::HotSpot, b)
    } else {
        let kaynak = serde_json::from_value(o.get("kaynak").cloned().unwrap_or(Value::Null))
            .map_err(|_| "Profil dosyasında 'kaynak' geçersiz".to_string())?;
        let sensor = serde_json::from_value(o.get("gpu_sensor").cloned().unwrap_or(Value::Null))
            .map_err(|_| "Profil dosyasında 'gpu_sensor' geçersiz".to_string())?;
        (kaynak, sensor, egri_al("bellek_egrisi")?)
    };
    Ok(Profil { ad, kaynak, gpu_sensor, kasa, gpu, bellek, hazir: false })
}

#[cfg(test)]
mod testler {
    use super::*;

    fn n(c: f32, rpm: u16) -> Nokta {
        Nokta { c, rpm }
    }
    fn bul(t: &FanTipi, ad: &str) -> Profil {
        hazir_profiller(t).into_iter().find(|p| p.ad == ad).unwrap()
    }

    #[test]
    fn noctua_hazirlari_1_1_ile_ayni() {
        let p = hazir_profiller(&FanTipi::Noctua);
        assert_eq!(p.iter().map(|p| p.ad.as_str()).collect::<Vec<_>>(), ["Sessiz", "Dengeli", "Performans"]);
        assert!(p.iter().all(|p| p.hazir && p.kaynak == Kaynak::YuksekOlan && p.gpu_sensor == GpuSensor::HotSpot));
        let s = &p[0];
        assert_eq!(
            s.kasa.noktalar(),
            [n(42.0, 500), n(45.0, 700), n(48.0, 1000), n(51.0, 1400), n(53.0, 1800)]
        );
        assert_eq!(s.gpu.noktalar()[0], n(60.0, 450));
        assert_eq!(s.bellek.noktalar(), [n(70.0, 400), n(90.0, 1800)]);
        assert_eq!(hazir_profiller(&FanTipi::Ozel { min: 600, max: 1200 })[1], p[1]);
    }

    #[test]
    fn stok_dengeli_gpu_synapse_ile_ayni() {
        let p = bul(&FanTipi::Stok, "Dengeli");
        assert_eq!(p.gpu_sensor, GpuSensor::Cekirdek);
        assert_eq!(
            p.gpu.noktalar(),
            [n(45.0, 1050), n(55.0, 1300), n(60.0, 1600), n(65.0, 1900), n(70.0, 2200), n(75.0, 2450), n(80.0, 2650), n(85.0, 2800)]
        );
        assert_eq!(p.bellek.noktalar(), [n(70.0, 1000), n(90.0, 2800)]);
        assert_eq!(bul(&FanTipi::Stok, "Performans").kasa.noktalar().len(), 9);
    }

    #[test]
    fn fan_sinirlari() {
        assert_eq!(FanTipi::Noctua.sinirlar(), (400, 1800));
        assert_eq!(FanTipi::Stok.sinirlar(), (1000, 2800));
        assert_eq!(FanTipi::Ozel { min: 100, max: 5000 }.sinirlar(), (300, 2800));
        assert_eq!(FanTipi::Ozel { min: 600, max: 1200 }.sinirlar(), (600, 1200));
    }

    #[test]
    fn profil_disa_ice_gidis_donus() {
        let mut p = bul(&FanTipi::Noctua, "Dengeli");
        p.ad = "Benim".into();
        p.kaynak = Kaynak::Gpu;
        p.gpu_sensor = GpuSensor::Bellek;
        let s = profil_disa(&p);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["tip"], "CoreXV2Fan-profil");
        assert_eq!(v["surum"], 2);
        assert_eq!(v["kaynak"], "gpu");
        assert_eq!(v["gpu_sensor"], "bellek");
        assert!(v.get("hazir").is_none());
        let g = profil_ice(&s).unwrap();
        assert_eq!(g, Profil { hazir: false, ..p });
    }

    #[test]
    fn profil_ice_surum1() {
        let s = r#"{"tip":"CoreXV2Fan-profil","surum":1,"ad":"  Eski ",
            "kasa_egrisi":[[40,600],[50,1800]],"gpu_egrisi":[[50,700],[80.5,1500]]}"#;
        let p = profil_ice(s).unwrap();
        assert_eq!(p.ad, "Eski");
        assert_eq!(p.kaynak, Kaynak::YuksekOlan);
        assert_eq!(p.gpu_sensor, GpuSensor::HotSpot);
        assert_eq!(p.bellek.noktalar(), [n(70.0, 400), n(90.0, 1800)]);
        assert!(!p.hazir);
        assert_eq!(p.gpu.noktalar()[1], n(80.5, 1500));
    }

    #[test]
    fn profil_ice_gecersizleri_reddeder() {
        let govde = |ad: &str, kasa: &str| {
            format!(r#"{{"tip":"CoreXV2Fan-profil","surum":1,"ad":"{ad}","kasa_egrisi":{kasa},"gpu_egrisi":[[50,700],[80,1500]]}}"#)
        };
        let gecerli = "[[40,600],[50,900]]";
        assert!(profil_ice(&govde("A", gecerli)).is_ok());
        let on_bir = format!("[{}]", (0..11).map(|i| format!("[{},600]", 30 + i)).collect::<Vec<_>>().join(","));
        let durumlar = [
            (govde("A", "[[40,600]]"), "2-10 nokta"),
            (govde("A", "[[40,600],[40,900]]"), "Aynı sıcaklıkta"),
            (govde("A", "[[40,600],[50,5000]]"), "aralığın dışında"),
            (govde("A", "[[40,600],[50,70000]]"), "aralığın dışında"),
            (govde("A", &on_bir), "2-10 nokta"),
            (govde(&"x".repeat(40), gecerli), "1-32 karakter"),
            (govde("", gecerli), "1-32 karakter"),
            (govde("a\\u0001b", gecerli), "1-32 karakter"),
            (r#"{"a":1}"#.to_string(), "profili değil"),
            ("bu json degil".to_string(), "profili değil"),
        ];
        for (girdi, parca) in durumlar {
            let e = profil_ice(&girdi).unwrap_err();
            assert!(e.contains(parca), "{girdi} -> {e}");
        }
        // 32 karakter (bayt degil karakter sayilir)
        assert!(profil_ice(&govde(&"ş".repeat(32), gecerli)).is_ok());
    }

    #[test]
    fn profil_serde_anahtarlari() {
        let p = bul(&FanTipi::Noctua, "Sessiz");
        let v = serde_json::to_value(&p).unwrap();
        for k in ["kasa_egrisi", "gpu_egrisi", "bellek_egrisi", "hazir"] {
            assert!(v.get(k).is_some(), "{k}");
        }
        assert_eq!(serde_json::from_value::<Profil>(v).unwrap(), p);
        assert_eq!(serde_json::to_string(&FanTipi::Ozel { min: 600, max: 1200 }).unwrap(), r#"{"tip":"ozel","min":600,"max":1200}"#);
        assert_eq!(serde_json::to_string(&FanTipi::Noctua).unwrap(), r#"{"tip":"noctua"}"#);
        assert_eq!(serde_json::to_string(&Kaynak::YuksekOlan).unwrap(), r#""yuksek_olan""#);
        assert_eq!(serde_json::to_string(&GpuSensor::HotSpot).unwrap(), r#""hotspot""#);
    }
}
