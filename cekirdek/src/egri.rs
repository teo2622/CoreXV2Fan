//! Fan egrisi: sicaklik (C) -> hedef devir (rpm). Kurallar Python 1.1 `egri_dogrula` ile ayni.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeTuple, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Egri noktasi. JSON'da `[c, rpm]` dizisi.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Nokta {
    pub c: f32,
    pub rpm: u16,
}

impl Serialize for Nokta {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut t = s.serialize_tuple(2)?;
        t.serialize_element(&self.c)?;
        t.serialize_element(&self.rpm)?;
        t.end()
    }
}

impl<'de> Deserialize<'de> for Nokta {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (c, r): (f64, f64) = Deserialize::deserialize(d)?;
        if !r.is_finite() || !(0.0..=u16::MAX as f64).contains(&r.round()) {
            return Err(de::Error::custom(EgriHata::Aralik));
        }
        Ok(Nokta { c: c as f32, rpm: r.round() as u16 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EgriHata {
    #[error("Bir eğri 2-10 noktadan oluşmalı")]
    Sayi,
    #[error("Eğri noktası izin verilen aralığın dışında")]
    Aralik,
    #[error("Aynı sıcaklıkta iki nokta olamaz")]
    Cift,
    #[error("Eğri noktası [sıcaklık, rpm] olmalı")]
    Bicim,
}

/// Dogrulanmis egri: 2-10 nokta, sicakliga gore sirali, ayni sicaklik yok.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Nokta>", into = "Vec<Nokta>")]
pub struct Egri(Vec<Nokta>);

impl TryFrom<Vec<Nokta>> for Egri {
    type Error = EgriHata;
    fn try_from(n: Vec<Nokta>) -> Result<Self, EgriHata> {
        Egri::yeni(n)
    }
}

impl From<Egri> for Vec<Nokta> {
    fn from(e: Egri) -> Vec<Nokta> {
        e.0
    }
}

impl Egri {
    pub fn yeni(mut n: Vec<Nokta>) -> Result<Egri, EgriHata> {
        if !(2..=10).contains(&n.len()) {
            return Err(EgriHata::Sayi);
        }
        for p in &mut n {
            if !p.c.is_finite() || !(0.0..=110.0).contains(&p.c) || p.rpm > 3000 {
                return Err(EgriHata::Aralik);
            }
            p.c = (p.c * 10.0).round() / 10.0; // 1.1 gibi 0.1 C'ye yuvarla
        }
        n.sort_by(|a, b| a.c.total_cmp(&b.c));
        if n.windows(2).any(|w| w[0].c == w[1].c) {
            return Err(EgriHata::Cift);
        }
        Ok(Egri(n))
    }

    pub fn noktalar(&self) -> &[Nokta] {
        &self.0
    }

    /// Ilk noktadan once ilk devir, sondan sonra son devir, arada dogrusal.
    pub fn rpm(&self, c: f32) -> f32 {
        let n = &self.0;
        if c <= n[0].c {
            return n[0].rpm as f32;
        }
        for w in n.windows(2) {
            if c <= w[1].c {
                let (a, b) = (w[0], w[1]);
                return a.rpm as f32 + (b.rpm as f32 - a.rpm as f32) * (c - a.c) / (b.c - a.c);
            }
        }
        n[n.len() - 1].rpm as f32
    }

    /// Ham JSON degerinden (`[[c, rpm], ...]`) Turkce hatayla okur.
    pub fn json_degerinden(v: &Value) -> Result<Egri, EgriHata> {
        let dizi = v.as_array().ok_or(EgriHata::Sayi)?;
        if !(2..=10).contains(&dizi.len()) {
            return Err(EgriHata::Sayi);
        }
        let mut noktalar = Vec::with_capacity(dizi.len());
        for p in dizi {
            let cift = p.as_array().filter(|a| a.len() == 2).ok_or(EgriHata::Bicim)?;
            let c = cift[0].as_f64().ok_or(EgriHata::Bicim)?;
            let r = cift[1].as_f64().ok_or(EgriHata::Bicim)?;
            if !(0.0..=3000.0).contains(&r.round()) {
                return Err(EgriHata::Aralik);
            }
            noktalar.push(Nokta { c: c as f32, rpm: r.round() as u16 });
        }
        Egri::yeni(noktalar)
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn n(c: f32, rpm: u16) -> Nokta {
        Nokta { c, rpm }
    }
    fn dengeli_kasa() -> Egri {
        Egri::yeni(vec![n(40.0, 600), n(43.0, 800), n(46.0, 1100), n(49.0, 1450), n(52.0, 1800)]).unwrap()
    }

    #[test]
    fn dengeli_kasa_egrisi() {
        let e = dengeli_kasa();
        assert_eq!(e.rpm(30.0), 600.0);
        assert!((e.rpm(41.5) - 700.0).abs() < 0.01);
        assert_eq!(e.rpm(60.0), 1800.0);
    }

    #[test]
    fn egri_kurallari() {
        let hata = |v: Vec<Nokta>| Egri::yeni(v).unwrap_err().to_string();
        assert_eq!(hata(vec![n(40.0, 600)]), "Bir eğri 2-10 noktadan oluşmalı");
        let on_bir: Vec<Nokta> = (0..11).map(|i| n(30.0 + i as f32, 600)).collect();
        assert_eq!(hata(on_bir), "Bir eğri 2-10 noktadan oluşmalı");
        assert_eq!(hata(vec![n(40.0, 600), n(50.0, 5000)]), "Eğri noktası izin verilen aralığın dışında");
        assert_eq!(hata(vec![n(40.0, 600), n(120.0, 900)]), "Eğri noktası izin verilen aralığın dışında");
        assert_eq!(hata(vec![n(40.0, 600), n(40.0, 900)]), "Aynı sıcaklıkta iki nokta olamaz");
        // sirasiz girilen noktalar siralanir
        let e = Egri::yeni(vec![n(50.0, 900), n(40.0, 600)]).unwrap();
        assert_eq!(e.noktalar()[0].c, 40.0);
    }

    #[test]
    fn nokta_json_dizisi() {
        let e = dengeli_kasa();
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(s, "[[40.0,600],[43.0,800],[46.0,1100],[49.0,1450],[52.0,1800]]");
        let g: Egri = serde_json::from_str("[[40,600],[40.5,700]]").unwrap();
        assert_eq!(g.noktalar()[1], n(40.5, 700));
        assert!(serde_json::from_str::<Egri>("[[40,600],[41,70000]]").is_err());
        assert!(serde_json::from_str::<Egri>("[[40,600],[41,5000]]").is_err());
        assert!(serde_json::from_str::<Egri>("[[40,600]]").is_err());
    }
}
