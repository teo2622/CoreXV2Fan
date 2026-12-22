//! Baska bir yazilimin (Synapse) fani ayni anda yonetip yonetmedigini anlar.
//!
//! Zaman her zaman cagirandan gelir (`Instant` parametreleri).
//!
//! Kural: rampa beklemesinden sonra okuma hedeften 120 rpm'den fazla uzak kalirsa ve bu
//! 30 sn kesintisiz surerse karar verilir. Synapse calismiyorsa karar her zaman `GeriAl`dir:
//! hedefine ulasamayan bir fan ya da kutunun kendi davranisi cakisma degildir. Synapse
//! calisirken ilk karar `GeriAl`dir ve izleyici "silahlanir"; silahliyken olusan her yeni
//! kosul `Birak`tir. Silah, fan hedefle (120 rpm icinde, rampa disinda) 60 sn kesintisiz
//! uyumlu kalinca, Synapse kapaninca ya da `sifirla()` ile cozulur.
//!
//! Basarisiz yazmalar cakisma kaniti DEGILDIR (kutu uykudan sonra yazmalari kendisi
//! reddediyor); onlari servis ayrica izler ve ret uzun surerse okumalari buraya vermez.
//!
//! Cagiran sozlesmesi: her basarili fan yazmasindan sonra (ayni ya da yeni hedef)
//! `hedef_gonderildi` cagrilir. Ayni hedefin periyodik yeniden gonderimi sayaclari ve rampa
//! beklemesini sifirlamaz. `GeriAl` donunce izleyici kendi rampa beklemesini baslatir (servis
//! Manuel modu ve ayni hedefi yeniden gonderir). `Birak`tan sonra cagiran yazmayi keser;
//! kullanici "Tekrar dene"ye basinca ya da Synapse kapaninca `sifirla()` cagrilir.

use std::time::{Duration, Instant};

const SAPMA_ESIGI: u16 = 120;
const SAPMA_SURESI: Duration = Duration::from_secs(30);
const UYUM_SURESI: Duration = Duration::from_secs(60);
const BEKLEME_TABAN_SN: f32 = 4.0;
const RAMPA_RPM_SN: f32 = 15.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CakismaKarari {
    Yok,
    GeriAl,
    Birak,
}

#[derive(Debug, Default)]
pub struct CakismaIzleyici {
    hedef: Option<u16>,
    son_okuma: Option<u16>,
    bekleme_bitis: Option<Instant>,
    sapma_basi: Option<Instant>,
    silahli: bool,
    uyum_basi: Option<Instant>,
}

impl CakismaIzleyici {
    pub fn yeni() -> Self {
        Self::default()
    }

    /// Hedef basariyla gonderildi. Yeni (farkli) hedefte rampa beklemesi baslar ve sapma/uyum sayaclari sifirlanir; ayni hedefte sayaclara dokunulmaz.
    pub fn hedef_gonderildi(&mut self, hedef: u16, simdi: Instant) {
        if self.hedef == Some(hedef) {
            return;
        }
        self.hedef = Some(hedef);
        self.rampa_baslat(simdi);
        self.sapma_basi = None;
        self.uyum_basi = None;
    }

    fn rampa_baslat(&mut self, simdi: Instant) {
        let Some(hedef) = self.hedef else { return };
        let fark = self
            .son_okuma
            .map(|o| (o as f32 - hedef as f32).abs())
            .unwrap_or(0.0);
        let sn = BEKLEME_TABAN_SN + fark / RAMPA_RPM_SN;
        self.bekleme_bitis = Some(simdi + Duration::from_secs_f32(sn));
    }

    /// Uzun bir aradan (kutu yazmalari reddetti) sonra: fan `rpm`den hedefe yeniden gidecek.
    /// Rampa beklemesi ve sayaclar bastan baslar, silah korunur.
    pub fn yeniden_basla(&mut self, rpm: Option<u16>, simdi: Instant) {
        self.son_okuma = rpm.or(self.son_okuma);
        self.sapma_basi = None;
        self.uyum_basi = None;
        self.rampa_baslat(simdi);
    }

    /// `synapse`: Synapse su an calisiyor mu (yalniz o zaman `Birak` donebilir).
    pub fn okuma(&mut self, rpm: u16, simdi: Instant, synapse: bool) -> CakismaKarari {
        self.silahli &= synapse;
        self.son_okuma = Some(rpm);
        let Some(hedef) = self.hedef else {
            return CakismaKarari::Yok;
        };
        if self.bekleme_bitis.is_some_and(|b| simdi < b) {
            return CakismaKarari::Yok;
        }
        if rpm.abs_diff(hedef) <= SAPMA_ESIGI {
            self.sapma_basi = None;
            if self.silahli {
                let basi = *self.uyum_basi.get_or_insert(simdi);
                if simdi.saturating_duration_since(basi) >= UYUM_SURESI {
                    self.silahli = false;
                    self.uyum_basi = None;
                }
            }
            return CakismaKarari::Yok;
        }
        self.uyum_basi = None;
        let basi = *self.sapma_basi.get_or_insert(simdi);
        if simdi.saturating_duration_since(basi) >= SAPMA_SURESI {
            self.karar(simdi, synapse)
        } else {
            CakismaKarari::Yok
        }
    }

    pub fn sifirla(&mut self) {
        *self = Self::default();
    }

    fn karar(&mut self, simdi: Instant, synapse: bool) -> CakismaKarari {
        self.sapma_basi = None;
        self.uyum_basi = None;
        if self.silahli {
            CakismaKarari::Birak
        } else {
            self.silahli = synapse;
            self.rampa_baslat(simdi);
            CakismaKarari::GeriAl
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn sn(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn rampa_suresince_cakisma_yok() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.okuma(600, t0, true);
        c.hedef_gonderildi(1800, t0);
        for s in 1..=40 {
            assert_eq!(c.okuma(900, sn(t0, s), true), CakismaKarari::Yok);
        }
    }

    #[test]
    fn otuz_sn_sapma_geri_al() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.okuma(1100, t0, true);
        c.hedef_gonderildi(1100, t0);
        for s in 1..10 {
            assert_eq!(c.okuma(1100, sn(t0, s), true), CakismaKarari::Yok);
        }
        for s in 10..40 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok, "s={s}");
        }
        assert_eq!(c.okuma(1500, sn(t0, 40), true), CakismaKarari::GeriAl);
    }

    #[test]
    fn yakin_deger_sapma_sayilmaz() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.okuma(1100, t0, true);
        c.hedef_gonderildi(1100, t0);
        for s in 5..100 {
            assert_eq!(c.okuma(1220, sn(t0, s), true), CakismaKarari::Yok);
        }
    }

    #[test]
    fn araya_giren_normal_okuma_sapmayi_sifirlar() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.okuma(1100, t0, true);
        c.hedef_gonderildi(1100, t0);
        for s in 10..30 {
            c.okuma(1500, sn(t0, s), true);
        }
        c.okuma(1100, sn(t0, 30), true);
        for s in 31..60 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok);
        }
    }

    fn ilk_geri_al(t0: Instant) -> CakismaIzleyici {
        let mut c = CakismaIzleyici::yeni();
        c.okuma(600, t0, true);
        c.hedef_gonderildi(600, t0);
        for s in 1..10 {
            c.okuma(600, sn(t0, s), true);
        }
        for s in 10..40 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok);
        }
        assert_eq!(c.okuma(1500, sn(t0, 40), true), CakismaKarari::GeriAl);
        c
    }

    #[test]
    fn altmis_sn_icinde_tekrar_birak() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        // servis hedefi yeniden gonderir; rampa = 4 + 900/15 = 64 sn
        c.hedef_gonderildi(600, sn(t0, 40));
        for s in 41..134 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok, "s={s}");
        }
        assert_eq!(c.okuma(1500, sn(t0, 134), true), CakismaKarari::Birak);
    }

    #[test]
    fn uyum_60_sn_sonra_silah_coz() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        // GeriAl rampa beklemesini baslatti (64 sn, t+104'e kadar)
        for s in 41..=164 {
            assert_eq!(c.okuma(600, sn(t0, s), true), CakismaKarari::Yok);
        }
        for s in 165..195 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok);
        }
        assert_eq!(c.okuma(1500, sn(t0, 195), true), CakismaKarari::GeriAl);
    }

    #[test]
    fn kisa_uyum_silahi_cozmez() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        for s in 41..=160 {
            c.okuma(600, sn(t0, s), true);
        }
        for s in 161..191 {
            c.okuma(1500, sn(t0, s), true);
        }
        assert_eq!(c.okuma(1500, sn(t0, 191), true), CakismaKarari::Birak);
    }

    #[test]
    fn ayni_hedef_yeniden_gonderim_sayaci_sifirlamaz() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.okuma(600, t0, true);
        c.hedef_gonderildi(600, t0);
        for s in 1..10 {
            c.okuma(600, sn(t0, s), true);
        }
        let mut karar = CakismaKarari::Yok;
        let mut gec = Vec::new();
        for s in 10..=134 {
            if s % 30 == 0 {
                c.hedef_gonderildi(600, sn(t0, s));
            }
            let k = c.okuma(1500, sn(t0, s), true);
            if k != CakismaKarari::Yok {
                gec.push((s, k));
                karar = k;
            }
        }
        assert_eq!(karar, CakismaKarari::Birak);
        // GeriAl t+40, rampa 64 sn (t+104), sonra 30 sn => Birak t+134
        assert_eq!(gec, vec![(40, CakismaKarari::GeriAl), (134, CakismaKarari::Birak)]);
    }

    #[test]
    fn ayni_hedef_uyum_silah_cozer() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        let mut sonuc = Vec::new();
        for s in 41..=165 {
            if s % 30 == 0 {
                c.hedef_gonderildi(600, sn(t0, s));
            }
            c.okuma(600, sn(t0, s), true);
        }
        // silah cozuldu: yeni sapma GeriAl verir
        for s in 166..196 {
            sonuc.push(c.okuma(1500, sn(t0, s), true));
        }
        assert!(sonuc.iter().all(|k| *k == CakismaKarari::Yok));
        assert_eq!(c.okuma(1500, sn(t0, 196), true), CakismaKarari::GeriAl);
    }

    #[test]
    fn synapse_yokken_hep_geri_al() {
        let t0 = Instant::now();
        let mut c = CakismaIzleyici::yeni();
        c.hedef_gonderildi(1800, t0);
        let mut kararlar = Vec::new();
        for s in 0..600 {
            match c.okuma(1650, sn(t0, s), false) {
                CakismaKarari::Yok => {}
                k => kararlar.push((s, k)),
            }
        }
        // rampa 4 + 150/15 = 14 sn, sonra 30 sn: 44 sn'de bir
        assert!(kararlar.iter().all(|(_, k)| *k == CakismaKarari::GeriAl), "{kararlar:?}");
        assert!((10..=15).contains(&kararlar.len()), "{kararlar:?}");
    }

    #[test]
    fn synapse_kapaninca_silah_cozulur() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        c.okuma(1500, sn(t0, 41), false);
        for s in 42..200 {
            let k = c.okuma(1500, sn(t0, s), true);
            if k != CakismaKarari::Yok {
                assert_eq!(k, CakismaKarari::GeriAl);
                return;
            }
        }
        panic!("karar yok");
    }

    #[test]
    fn yeniden_baslayinca_rampa_beklenir_silah_kalir() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        c.yeniden_basla(Some(1500), sn(t0, 100)); // rampa 64 sn: t+164
        for s in 100..194 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok, "s={s}");
        }
        assert_eq!(c.okuma(1500, sn(t0, 194), true), CakismaKarari::Birak);
    }

    #[test]
    fn sifirla_her_seyi_temizler() {
        let t0 = Instant::now();
        let mut c = ilk_geri_al(t0);
        c.sifirla();
        assert_eq!(c.okuma(1500, sn(t0, 500), true), CakismaKarari::Yok);
        c.hedef_gonderildi(600, sn(t0, 500));
        for s in 564..594 {
            assert_eq!(c.okuma(1500, sn(t0, s), true), CakismaKarari::Yok);
        }
        assert_eq!(c.okuma(1500, sn(t0, 594), true), CakismaKarari::GeriAl, "silah da cozuldu");
    }
}
