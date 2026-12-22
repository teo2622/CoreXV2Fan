//! Logo isigi ayarlari ve komut uretimi.
//!
//! Uretilen komutlar sadece efekt, LED acik ve parlaklik komutlaridir; LED kapatma komutu yoktur.

use crate::cerceve::{Efekt, Komut};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IsikAyari {
    pub acik: bool,
    /// 0-100
    pub parlaklik: u8,
    pub efekt: Efekt,
    pub ekran_kapaninca_sondur: bool,
}

impl Default for IsikAyari {
    fn default() -> Self {
        Self {
            acik: true,
            parlaklik: 60,
            efekt: Efekt::Sabit,
            ekran_kapaninca_sondur: true,
        }
    }
}

pub fn isik_komutlari(a: &IsikAyari, ekran_kapali: bool) -> Vec<Komut> {
    let sondur = !a.acik || (ekran_kapali && a.ekran_kapaninca_sondur);
    let bayt = if sondur {
        0
    } else {
        let p = a.parlaklik.min(100) as u16;
        ((p * 255 + 50) / 100) as u8
    };
    vec![Komut::IsikEfekt(a.efekt), Komut::LedAc, Komut::IsikParlaklik(bayt)]
}

#[cfg(test)]
mod testler {
    use super::*;

    fn son(a: &IsikAyari, ekran_kapali: bool) -> Komut {
        *isik_komutlari(a, ekran_kapali).last().unwrap()
    }

    #[test]
    fn parlaklik_50_0x80() {
        let a = IsikAyari { parlaklik: 50, ..Default::default() };
        assert_eq!(son(&a, false), Komut::IsikParlaklik(0x80));
        let a = IsikAyari { parlaklik: 100, ..Default::default() };
        assert_eq!(son(&a, false), Komut::IsikParlaklik(0xFF));
        let a = IsikAyari { parlaklik: 0, ..Default::default() };
        assert_eq!(son(&a, false), Komut::IsikParlaklik(0x00));
    }

    #[test]
    fn parlaklik_100den_buyuk_100_sayilir() {
        let a = IsikAyari { parlaklik: 250, ..Default::default() };
        assert_eq!(son(&a, false), Komut::IsikParlaklik(0xFF));
    }

    #[test]
    fn sira_efekt_ledac_parlaklik() {
        let a = IsikAyari { efekt: Efekt::Nefes, ..Default::default() };
        let k = isik_komutlari(&a, false);
        assert_eq!(k.len(), 3);
        assert_eq!(k[0], Komut::IsikEfekt(Efekt::Nefes));
        assert_eq!(k[1], Komut::LedAc);
    }

    #[test]
    fn ekran_kapali_sondurur() {
        let a = IsikAyari::default();
        assert_eq!(son(&a, true), Komut::IsikParlaklik(0));
        let b = IsikAyari { ekran_kapaninca_sondur: false, ..Default::default() };
        assert_eq!(son(&b, true), Komut::IsikParlaklik(0x99));
    }

    #[test]
    fn kapali_isik_0_gonderir_parlaklik_korunur() {
        let a = IsikAyari { acik: false, parlaklik: 70, ..Default::default() };
        assert_eq!(son(&a, false), Komut::IsikParlaklik(0));
        assert_eq!(a.parlaklik, 70);
    }

    #[test]
    fn parlaklik_0_led_kapatma_komutu_yok() {
        let a = IsikAyari { parlaklik: 0, acik: false, ..Default::default() };
        let k = isik_komutlari(&a, true);
        let led: Vec<_> = k.iter().filter(|c| c.sinif_komut() == (0x03, 0x00)).collect();
        assert_eq!(led.len(), 1);
        assert_eq!(led[0].argumanlar(), vec![0x00, 0x04, 0x01]);
        for c in &k {
            assert!(matches!(
                c,
                Komut::LedAc | Komut::IsikEfekt(_) | Komut::IsikParlaklik(_)
            ));
        }
    }

    #[test]
    fn varsayilanlar() {
        let a = IsikAyari::default();
        assert!(a.acik && a.ekran_kapaninca_sondur);
        assert_eq!(a.parlaklik, 60);
        assert_eq!(a.efekt, Efekt::Sabit);
    }
}
