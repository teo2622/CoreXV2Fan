//! Hedef devir hesabi ve gonderim zamanlamasi (kontrolcu).

use crate::gpu::GpuOlcum;
use crate::profil::{GpuSensor, Kaynak, Profil};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sicakliklar {
    pub kasa: Option<f32>,
    pub cekirdek: Option<f32>,
    pub hotspot: Option<f32>,
    pub bellek: Option<f32>,
}

impl Sicakliklar {
    /// Kasa sicakligi ile GPU olcumunu birlestirir; olcum yoksa GPU alanlari `None`.
    pub fn gpu_ile(kasa: Option<f32>, g: Option<&GpuOlcum>) -> Self {
        Sicakliklar {
            kasa,
            cekirdek: g.and_then(|g| g.cekirdek_c),
            hotspot: g.and_then(|g| g.hotspot_c),
            bellek: g.and_then(|g| g.bellek_c),
        }
    }
}

fn gecerli(v: Option<f32>) -> Option<f32> {
    v.filter(|x| x.is_finite())
}

/// Profilin GPU sensorune gore GPU sicakligi; okuma yoksa Cekirdek, sonra HotSpot denenir.
fn gpu_sicakligi(p: &Profil, s: &Sicakliklar) -> Option<f32> {
    let (cekirdek, hotspot, bellek) = (gecerli(s.cekirdek), gecerli(s.hotspot), gecerli(s.bellek));
    match p.gpu_sensor {
        GpuSensor::Cekirdek => cekirdek.or(hotspot),
        GpuSensor::HotSpot => hotspot.or(cekirdek),
        GpuSensor::Bellek => bellek.or(cekirdek).or(hotspot),
    }
}

/// Hedef devir: egriden okunur, en yakin 10'a yuvarlanir, sinirlara kirpilir.
pub fn hedef_hesapla(p: &Profil, s: &Sicakliklar, sinir: (u16, u16), yedek: u16) -> u16 {
    let kasa = gecerli(s.kasa).map(|c| p.kasa.rpm(c));
    let gpu = gpu_sicakligi(p, s).map(|c| p.gpu.rpm(c));
    let bellek = gecerli(s.bellek).map(|c| p.bellek.rpm(c));
    let ham = match p.kaynak {
        Kaynak::Kasa => kasa.or(gpu),
        Kaynak::Gpu => gpu.or(kasa),
        Kaynak::YuksekOlan => [kasa, gpu, bellek].into_iter().flatten().reduce(f32::max),
    };
    let ham = ham.unwrap_or(yedek as f32);
    let yuvarlak = (ham / 10.0).round() * 10.0;
    let (alt, ust) = (sinir.0, sinir.1.max(sinir.0));
    (yuvarlak.clamp(alt as f32, ust as f32) as u16).clamp(alt, ust)
}

/// Gonderim zamanlamasi: yukselis hemen, dusus `gecikme` sonra, degismese de `yeniden` aralikla.
pub struct Kontrolcu {
    gecikme: Duration,
    yeniden: Duration,
    son_gonderilen: Option<u16>,
    son_gonderim: Option<Instant>,
    dusus_basi: Option<Instant>,
}

impl Kontrolcu {
    pub fn yeni(gecikme: Duration, yeniden: Duration) -> Self {
        Kontrolcu { gecikme, yeniden, son_gonderilen: None, son_gonderim: None, dusus_basi: None }
    }

    /// Gonderilecek devir varsa dondurur; cagiran gonderimi basarili sayarsa durum ilerlemis olur.
    pub fn tur(&mut self, istenen: u16, simdi: Instant) -> Option<u16> {
        let Some(son) = self.son_gonderilen else {
            return self.gonder(istenen, simdi);
        };
        if istenen > son {
            return self.gonder(istenen, simdi);
        }
        if istenen < son {
            let basi = *self.dusus_basi.get_or_insert(simdi);
            if simdi.saturating_duration_since(basi) >= self.gecikme {
                return self.gonder(istenen, simdi);
            }
        } else {
            self.dusus_basi = None;
        }
        let gecen = self.son_gonderim.map(|t| simdi.saturating_duration_since(t));
        if gecen.is_none_or(|g| g >= self.yeniden) {
            // Yeniden gonderim, dusus beklerken bile eski degeri bilerek gonderir; dusus sayacina dokunmaz.
            self.son_gonderim = Some(simdi);
            return Some(son);
        }
        None
    }

    fn gonder(&mut self, devir: u16, simdi: Instant) -> Option<u16> {
        self.son_gonderilen = Some(devir);
        self.son_gonderim = Some(simdi);
        self.dusus_basi = None;
        Some(devir)
    }

    /// Sonraki `tur` mutlaka gonderir (yeniden baglanma, uykudan donus).
    pub fn zorla(&mut self) {
        self.son_gonderilen = None;
        self.son_gonderim = None;
        self.dusus_basi = None;
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::profil::{FanTipi, hazir_profiller};

    fn profil(t: &FanTipi, ad: &str) -> Profil {
        hazir_profiller(t).into_iter().find(|p| p.ad == ad).unwrap()
    }
    fn noctua(ad: &str) -> Profil {
        profil(&FanTipi::Noctua, ad)
    }
    const SINIR: (u16, u16) = (400, 1800);

    #[test]
    fn yuksek_olan_en_buyugu_alir() {
        let s = Sicakliklar { kasa: Some(46.0), hotspot: Some(80.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &s, SINIR, 1000), 1500);
        let s = Sicakliklar { kasa: Some(46.0), hotspot: Some(65.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &s, SINIR, 1000), 1100);
    }

    #[test]
    fn kasa_yokken_gpu_egrisi() {
        let mut p = noctua("Dengeli");
        p.kaynak = Kaynak::Kasa;
        let s = Sicakliklar { kasa: None, hotspot: Some(65.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&p, &s, SINIR, 1000), 750);
    }

    #[test]
    fn gpu_kaynagi_gpu_yokken_kasaya_duser() {
        let mut p = noctua("Dengeli");
        p.kaynak = Kaynak::Gpu;
        let s = Sicakliklar { kasa: Some(46.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&p, &s, SINIR, 1000), 1100);
    }

    #[test]
    fn hicbiri_yoksa_yedek() {
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &Sicakliklar::default(), SINIR, 1000), 1000);
        // NaN ve sonsuz yok sayilir
        let s = Sicakliklar { kasa: Some(f32::NAN), hotspot: Some(f32::INFINITY), ..Default::default() };
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &s, SINIR, 1000), 1000);
    }

    #[test]
    fn hotspot_yoksa_cekirdege_duser() {
        let mut p = noctua("Dengeli");
        p.kaynak = Kaynak::Gpu;
        let s = Sicakliklar { cekirdek: Some(65.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&p, &s, SINIR, 1000), 750);
    }

    #[test]
    fn bellek_egrisi_katilir() {
        let s = Sicakliklar { bellek: Some(90.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &s, SINIR, 1000), 1800);
    }

    #[test]
    fn bellek_sensoru_gpu_egrisine_girer() {
        let mut p = noctua("Dengeli");
        p.kaynak = Kaynak::Gpu;
        p.gpu_sensor = GpuSensor::Bellek;
        let s = Sicakliklar { bellek: Some(65.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&p, &s, SINIR, 1000), 750);
    }

    #[test]
    fn sinirlar_kirpar() {
        let t = FanTipi::Ozel { min: 600, max: 1200 };
        let sinir = t.sinirlar();
        let s = Sicakliklar { kasa: Some(52.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&profil(&t, "Dengeli"), &s, sinir, 1000), 1200);
        let s = Sicakliklar { kasa: Some(30.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&profil(&t, "Sessiz"), &s, sinir, 1000), 600);
        // 10'un kati olmayan sinir aynen korunur
        let s = Sicakliklar { kasa: Some(52.0), ..Default::default() };
        assert_eq!(hedef_hesapla(&noctua("Dengeli"), &s, (400, 1795), 1000), 1795);
    }

    fn kontrolcu() -> Kontrolcu {
        Kontrolcu::yeni(Duration::from_secs(20), Duration::from_secs(30))
    }

    #[test]
    fn yukselis_hemen_dusus_20sn() {
        let t0 = Instant::now();
        let sn = |n| t0 + Duration::from_secs(n);
        let mut k = kontrolcu();
        assert_eq!(k.tur(800, t0), Some(800));
        assert_eq!(k.tur(1200, sn(1)), Some(1200));
        assert_eq!(k.tur(900, sn(2)), None);
        assert_eq!(k.tur(900, sn(21)), None);
        assert_eq!(k.tur(900, sn(22)), Some(900));
    }

    #[test]
    fn dusus_sayaci_yukselinceyle_sifirlanir_ve_guncel_deger_gider() {
        let t0 = Instant::now();
        let sn = |n| t0 + Duration::from_secs(n);
        let mut k = kontrolcu();
        assert_eq!(k.tur(1200, t0), Some(1200));
        assert_eq!(k.tur(900, sn(1)), None); // sayac 1'de basladi
        assert_eq!(k.tur(1300, sn(10)), Some(1300)); // yukselis sayaci iptal eder
        assert_eq!(k.tur(900, sn(11)), None); // yeni sayac 11'de
        assert_eq!(k.tur(800, sn(25)), None); // deger degisti, sayac surer
        assert_eq!(k.tur(800, sn(31)), Some(800)); // sonunda GUNCEL deger
    }

    #[test]
    fn otuz_saniyede_yeniden_gonderir() {
        let t0 = Instant::now();
        let sn = |n| t0 + Duration::from_secs(n);
        let mut k = kontrolcu();
        assert_eq!(k.tur(1000, t0), Some(1000));
        assert_eq!(k.tur(1000, sn(29)), None);
        assert_eq!(k.tur(1000, sn(30)), Some(1000));
        assert_eq!(k.tur(1000, sn(59)), None);
        assert_eq!(k.tur(1000, sn(60)), Some(1000));
    }

    #[test]
    fn otuz_sn_yeniden_gonderim_dususu_ertelemez() {
        let t0 = Instant::now();
        let sn = |n| t0 + Duration::from_secs(n);
        let mut k = kontrolcu();
        assert_eq!(k.tur(1200, t0), Some(1200));
        assert_eq!(k.tur(900, sn(11)), None);
        assert_eq!(k.tur(900, sn(30)), Some(1200));
        assert_eq!(k.tur(900, sn(31)), Some(900));
    }

    #[test]
    fn zorla_hemen_gonderir() {
        let t0 = Instant::now();
        let mut k = kontrolcu();
        assert_eq!(k.tur(1000, t0), Some(1000));
        assert_eq!(k.tur(1000, t0 + Duration::from_secs(1)), None);
        k.zorla();
        assert_eq!(k.tur(700, t0 + Duration::from_secs(2)), Some(700));
    }
}
