//! GPU olcumleri: AMD (ADL) ve NVIDIA (NVML) kaynaklari tek bir okuyucuda birlesir.
//! Acilamayan kaynak (surucu yok ya da henuz yuklenmedi) ara sira yeniden denenir.

pub mod amd;
pub mod nvidia;

use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct GpuOlcum {
    pub ad: String,
    pub cekirdek_c: Option<f32>,
    pub hotspot_c: Option<f32>,
    pub bellek_c: Option<f32>,
    pub guc_w: Option<f32>,
    pub voltaj_v: Option<f32>,
    pub saat_mhz: Option<f32>,
    pub yuk_yuzde: Option<f32>,
}

pub trait GpuOkuyucu: Send {
    /// Secili GPU'nun anlik olcumu; okunamazsa `None`.
    fn oku(&mut self) -> Option<GpuOlcum>;
    /// Fiziksel GPU basina bir ad.
    fn adlar(&self) -> Vec<String>;
    /// Ada gore GPU secer. Ad hatirlanir: o kart yokken baska bir kartin sicakligi onun
    /// yerine verilmez (`oku` `None` doner), bulununca secilir. Bos ad: otomatik secim.
    fn sec(&mut self, ad: &str);
}

/// GPU bulunamadiginda kullanilan okuyucu.
pub struct GpuYok;

impl GpuOkuyucu for GpuYok {
    fn oku(&mut self) -> Option<GpuOlcum> {
        None
    }
    fn adlar(&self) -> Vec<String> {
        Vec::new()
    }
    fn sec(&mut self, _ad: &str) {}
}

/// Bir taramada bulunan fiziksel GPU.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Aday {
    pub ad: String,
    /// Harici (discrete) kart mi; NVIDIA kartlari hep harici sayilir.
    pub harici: bool,
}

/// Bir saticinin GPU kaynagi (AMD ya da NVIDIA).
pub(crate) trait Kaynak: Send {
    /// Fiziksel GPU'lari yeniden tarar; `oku`daki `sira` bu listenin sirasidir.
    fn tara(&mut self) -> Vec<Aday>;
    /// `sira`daki GPU'yu okur; `ad` alanini cagiran doldurur.
    fn oku(&mut self, sira: usize) -> Option<GpuOlcum>;
}

/// Taramalarda tekrar eden hatalari gunluge bir kez yazar.
#[derive(Default)]
pub(crate) struct HataGunlugu(Vec<String>);

impl HataGunlugu {
    /// Bir taramanin hatalari; oncekiyle ayniysa yazilmaz. Yazildiysa true.
    pub fn tarama(&mut self, hatalar: Vec<String>) -> bool {
        let yeni = hatalar != self.0;
        if yeni {
            hatalar.iter().for_each(|h| log::warn!("{h}"));
            self.0 = hatalar;
        }
        yeni
    }
}

type KaynakAcici = Box<dyn FnMut() -> Result<Box<dyn Kaynak>, String> + Send>;

/// Bir satici: acildiysa kaynagi, acilamadiysa yeniden deneme islevi.
struct Yuva {
    satici: &'static str,
    ac: KaynakAcici,
    kaynak: Option<Box<dyn Kaynak>>,
    hata_yazildi: bool,
}

impl Yuva {
    fn yeni(satici: &'static str, ac: KaynakAcici) -> Self {
        Yuva { satici, ac, kaynak: None, hata_yazildi: false }
    }

    /// Kaynak kapaliysa acmayi dener; yeni acildiysa true.
    fn dene(&mut self) -> bool {
        if self.kaynak.is_some() {
            return false;
        }
        match (self.ac)() {
            Ok(k) => self.kaynak = Some(k),
            Err(e) if !std::mem::replace(&mut self.hata_yazildi, true) => log::info!("{} yok: {e}", self.satici),
            Err(_) => {}
        }
        self.kaynak.is_some()
    }
}

/// Bu kadar ardisik okuma hatasindan sonra yeniden taranir.
const HATA_ESIGI: u32 = 5;
/// Iki tarama arasindaki en kisa sure.
const TARAMA_ARALIGI: Duration = Duration::from_secs(10);
/// Acilamayan kaynak (ADL, NVML) bu aralikla yeniden denenir.
const ACMA_ARALIGI: Duration = Duration::from_secs(30);

/// Secim kurali: ad istendiyse sadece o (yoksa hicbiri: eGPU cikinca fan sessizce tumlesik
/// kartin sicakligiyla yonetilmesin); istenmediyse ilk harici kart, yoksa ilk GPU.
fn secim_yap(adlar: &[String], harici: &[bool], istenen: Option<&str>) -> Option<usize> {
    match istenen {
        Some(ad) => adlar.iter().position(|a| a == ad),
        None => harici.iter().position(|&h| h).or_else(|| (!adlar.is_empty()).then_some(0)),
    }
}

struct Kayit {
    kaynak: usize,
    sira: usize,
    harici: bool,
}

/// AMD ve NVIDIA kaynaklarini birlestirir, GPU secer ve gerekince yeniden tarar:
/// harici ya da istenen kart yokken (gec gelen eGPU) ya da `HATA_ESIGI` ardisik hatadan
/// sonra, en fazla `TARAMA_ARALIGI`nda bir.
pub struct BirlesikOkuyucu {
    yuvalar: Vec<Yuva>,
    kayitlar: Vec<Kayit>,
    adlar: Vec<String>,
    secili: Option<usize>,
    istenen: Option<String>,
    ardisik_hata: u32,
    son_tarama: Instant,
    son_acma: Instant,
    hata_bildirildi: bool,
}

impl BirlesikOkuyucu {
    fn yeni(yuvalar: Vec<Yuva>, simdi: Instant) -> Self {
        let mut b = BirlesikOkuyucu {
            yuvalar,
            kayitlar: Vec::new(),
            adlar: Vec::new(),
            secili: None,
            istenen: None,
            ardisik_hata: 0,
            son_tarama: simdi,
            son_acma: simdi,
            hata_bildirildi: false,
        };
        b.kaynaklari_ac(simdi);
        b.tara(simdi);
        b
    }

    /// Kapali kaynaklari acmayi dener; yeni acilan varsa true.
    fn kaynaklari_ac(&mut self, simdi: Instant) -> bool {
        self.son_acma = simdi;
        self.yuvalar.iter_mut().fold(false, |acildi, y| y.dene() | acildi)
    }

    fn sec_yeniden(&mut self) {
        let harici: Vec<bool> = self.kayitlar.iter().map(|k| k.harici).collect();
        let yeni = secim_yap(&self.adlar, &harici, self.istenen.as_deref());
        if yeni != self.secili {
            self.secili = yeni;
            self.ardisik_hata = 0;
            self.hata_bildirildi = false;
        }
    }

    fn tara(&mut self, simdi: Instant) {
        let onceki = self.secili.map(|i| self.adlar[i].clone());
        let mut adlar = Vec::new();
        self.kayitlar.clear();
        for (k, y) in self.yuvalar.iter_mut().enumerate() {
            let Some(kaynak) = y.kaynak.as_mut() else { continue };
            for (sira, a) in kaynak.tara().into_iter().enumerate() {
                self.kayitlar.push(Kayit { kaynak: k, sira, harici: a.harici });
                adlar.push(a.ad);
            }
        }
        self.adlar = benzersiz_adlar(adlar);
        self.sec_yeniden();
        let simdiki = self.secili.map(|i| self.adlar[i].clone());
        if simdiki != onceki {
            log::info!("GPU listesi: [{}], secili: {}", self.adlar.join(", "), simdiki.as_deref().unwrap_or("-"));
        }
        self.son_tarama = simdi;
        self.ardisik_hata = 0;
    }

    fn oku_an(&mut self, simdi: Instant) -> Option<GpuOlcum> {
        let gecti = |t: Instant, aralik| simdi.saturating_duration_since(t) >= aralik;
        let kapali_var = self.yuvalar.iter().any(|y| y.kaynak.is_none());
        let acildi = kapali_var && gecti(self.son_acma, ACMA_ARALIGI) && self.kaynaklari_ac(simdi);
        let harici_yok = !self.kayitlar.iter().any(|k| k.harici);
        let gerekli = harici_yok || self.secili.is_none() || self.ardisik_hata >= HATA_ESIGI;
        // Baska bir harici kart takiliyken secili kart beklenir: NVML'i sik sik yeniden acma.
        let aralik = if !harici_yok && self.secili.is_none() { ACMA_ARALIGI } else { TARAMA_ARALIGI };
        if acildi || (gerekli && gecti(self.son_tarama, aralik)) {
            self.tara(simdi);
        }
        let i = self.secili?;
        let k = &self.kayitlar[i];
        match self.yuvalar[k.kaynak].kaynak.as_mut()?.oku(k.sira) {
            Some(mut o) => {
                o.ad = self.adlar[i].clone();
                self.ardisik_hata = 0;
                self.hata_bildirildi = false;
                Some(o)
            }
            None => {
                self.ardisik_hata = self.ardisik_hata.saturating_add(1);
                if !self.hata_bildirildi {
                    log::warn!("GPU okunamadi: {}", self.adlar[i]);
                    self.hata_bildirildi = true;
                }
                None
            }
        }
    }
}

impl GpuOkuyucu for BirlesikOkuyucu {
    fn oku(&mut self) -> Option<GpuOlcum> {
        self.oku_an(Instant::now())
    }

    fn adlar(&self) -> Vec<String> {
        self.adlar.clone()
    }

    fn sec(&mut self, ad: &str) {
        self.istenen = (!ad.is_empty()).then(|| ad.to_string());
        self.sec_yeniden();
        if self.istenen.is_some() && self.secili.is_none() {
            log::warn!("secili GPU su an yok; bulununca kullanilacak: {ad}");
        }
    }
}

/// AMD ve NVIDIA kaynaklarini yukler ve birlestirir. Yuklenemeyen kaynak sonra yeniden
/// denenir: Windows acilisinda surucu uygulamadan sonra hazir olabilir.
pub fn gpu_bul() -> Box<dyn GpuOkuyucu> {
    let yuvalar = vec![
        Yuva::yeni("AMD", Box::new(|| Ok(Box::new(amd::AmdKaynak::yeni()?)))),
        Yuva::yeni("NVIDIA", Box::new(|| Ok(Box::new(nvidia::NvidiaKaynak::yeni()?)))),
    ];
    let b = BirlesikOkuyucu::yeni(yuvalar, Instant::now());
    if b.adlar.is_empty() {
        log::warn!("GPU bulunamadi; yeniden aranacak");
    }
    Box::new(b)
}

impl GpuOlcum {
    /// Tek satirlik ozet: `<ad> cekirdek=..C hotspot=..C bellek=..C guc=..W voltaj=..V saat=..MHz yuk=..%`.
    pub fn ozet_satiri(&self) -> String {
        let ondalik = |v: Option<f32>| v.map_or("-".to_string(), |x| format!("{x:.1}"));
        let tam = |v: Option<f32>| v.map_or("-".to_string(), |x| format!("{x:.0}"));
        format!(
            "{} cekirdek={}C hotspot={}C bellek={}C guc={}W voltaj={}V saat={}MHz yuk={}%",
            self.ad,
            ondalik(self.cekirdek_c),
            ondalik(self.hotspot_c),
            ondalik(self.bellek_c),
            ondalik(self.guc_w),
            ondalik(self.voltaj_v),
            tam(self.saat_mhz),
            tam(self.yuk_yuzde),
        )
    }
}

/// Ayni adli GPU'lari ayirt eder: ikinciden itibaren ` #2`, ` #3`... eklenir.
fn benzersiz_adlar(adlar: Vec<String>) -> Vec<String> {
    let mut sonuc: Vec<String> = Vec::with_capacity(adlar.len());
    for (i, ad) in adlar.iter().enumerate() {
        let onceki = adlar[..i].iter().filter(|a| *a == ad).count();
        sonuc.push(if onceki == 0 { ad.clone() } else { format!("{ad} #{}", onceki + 1) });
    }
    sonuc
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::kontrol::Sicakliklar;
    use std::sync::{Arc, Mutex};

    #[test]
    fn gpu_yok_hep_none() {
        let mut g = GpuYok;
        assert_eq!(g.oku(), None);
        assert!(g.adlar().is_empty());
        g.sec("AMD Radeon RX 9070 XT");
        assert_eq!(g.oku(), None);
        assert!(g.adlar().is_empty());
    }

    #[test]
    fn sicakliklar_gpu_ile() {
        let g = GpuOlcum {
            ad: "Kart".into(),
            cekirdek_c: Some(45.0),
            hotspot_c: Some(60.5),
            bellek_c: Some(50.0),
            guc_w: Some(30.0),
            voltaj_v: Some(0.8),
            saat_mhz: Some(500.0),
            yuk_yuzde: Some(3.0),
        };
        let s = Sicakliklar::gpu_ile(Some(40.0), Some(&g));
        assert_eq!(
            s,
            Sicakliklar { kasa: Some(40.0), cekirdek: Some(45.0), hotspot: Some(60.5), bellek: Some(50.0) }
        );
        let s = Sicakliklar::gpu_ile(Some(41.0), None);
        assert_eq!(s, Sicakliklar { kasa: Some(41.0), ..Default::default() });
        let kismi = GpuOlcum { cekirdek_c: Some(45.0), ..Default::default() };
        let s = Sicakliklar::gpu_ile(None, Some(&kismi));
        assert_eq!(s, Sicakliklar { cekirdek: Some(45.0), ..Default::default() });
    }

    fn adlar(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn gpu_secim_kurali() {
        // (satici sirasi: AMD sonra NVIDIA) tumlesik AMD + harici NVIDIA: NVIDIA.
        let a = adlar(&["AMD Radeon(TM) 880M Graphics", "NVIDIA GeForce RTX 4090"]);
        assert_eq!(secim_yap(&a, &[false, true], None), Some(1));
        // Iki harici: listede ilk olan (AMD).
        let a = adlar(&["AMD Radeon(TM) 880M Graphics", "AMD Radeon RX 9070 XT", "NVIDIA GeForce RTX 4090"]);
        assert_eq!(secim_yap(&a, &[false, true, true], None), Some(1));
        // Istenen ad varsa tumlesik olsa da o.
        assert_eq!(secim_yap(&a, &[false, true, true], Some("AMD Radeon(TM) 880M Graphics")), Some(0));
        assert_eq!(secim_yap(&a, &[false, true, true], Some("NVIDIA GeForce RTX 4090")), Some(2));
        // Istenen kart yoksa hicbiri: baska kart onun yerine gecmez.
        assert_eq!(secim_yap(&a, &[false, true, true], Some("Yok")), None);
        // Harici yoksa ilk GPU; liste bossa secim yok.
        assert_eq!(secim_yap(&adlar(&["iGPU"]), &[false], None), Some(0));
        assert_eq!(secim_yap(&[], &[], Some("iGPU")), None);
    }

    #[test]
    fn gpu_adlari_benzersiz() {
        let a = benzersiz_adlar(vec!["RX".into(), "RX".into(), "iGPU".into(), "RX".into()]);
        assert_eq!(a, ["RX", "RX #2", "iGPU", "RX #3"]);
    }

    #[test]
    fn gpu_ozet_satiri() {
        let g = GpuOlcum {
            ad: "AMD Radeon RX 9070 XT".into(),
            cekirdek_c: Some(41.0),
            hotspot_c: Some(52.0),
            bellek_c: None,
            guc_w: Some(17.5),
            voltaj_v: Some(0.85),
            saat_mhz: Some(1234.4),
            yuk_yuzde: None,
        };
        assert_eq!(
            g.ozet_satiri(),
            "AMD Radeon RX 9070 XT cekirdek=41.0C hotspot=52.0C bellek=-C guc=17.5W voltaj=0.9V saat=1234MHz yuk=-%"
        );
    }

    /// Testten degistirilebilen sahte kaynak.
    #[derive(Default)]
    struct SahteDurum {
        adaylar: Vec<Aday>,
        okunur: bool,
        tarama: usize,
    }

    struct Sahte(Arc<Mutex<SahteDurum>>);

    impl Kaynak for Sahte {
        fn tara(&mut self) -> Vec<Aday> {
            let mut d = self.0.lock().unwrap();
            d.tarama += 1;
            d.adaylar.clone()
        }
        fn oku(&mut self, sira: usize) -> Option<GpuOlcum> {
            let d = self.0.lock().unwrap();
            (d.okunur && sira < d.adaylar.len()).then(|| GpuOlcum { cekirdek_c: Some(sira as f32), ..Default::default() })
        }
    }

    fn sahte(adaylar: &[(&str, bool)]) -> (Arc<Mutex<SahteDurum>>, Yuva) {
        let d = Arc::new(Mutex::new(SahteDurum {
            adaylar: adaylar.iter().map(|(a, h)| Aday { ad: a.to_string(), harici: *h }).collect(),
            okunur: true,
            tarama: 0,
        }));
        let d2 = d.clone();
        (d, Yuva::yeni("Sahte", Box::new(move || Ok(Box::new(Sahte(d2.clone()))))))
    }

    fn sn(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn gpu_saticilar_birlesir_harici_secilir() {
        let t0 = Instant::now();
        let (_, amd) = sahte(&[("AMD Radeon(TM) 880M Graphics", false)]);
        let (_, nv) = sahte(&[("NVIDIA GeForce RTX 4090", true)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd, nv], t0);
        assert_eq!(b.adlar(), ["AMD Radeon(TM) 880M Graphics", "NVIDIA GeForce RTX 4090"]);
        let o = b.oku_an(t0).unwrap();
        assert_eq!(o.ad, "NVIDIA GeForce RTX 4090");
        assert_eq!(o.cekirdek_c, Some(0.0)); // NVIDIA kaynaginin 0. sirasi
        b.sec("AMD Radeon(TM) 880M Graphics");
        assert_eq!(b.oku_an(t0).unwrap().ad, "AMD Radeon(TM) 880M Graphics");
    }

    #[test]
    fn gpu_bos_ad_otomatige_doner() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("AMD Radeon(TM) 880M Graphics", false), ("AMD Radeon RX 9070 XT", true)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        b.sec("AMD Radeon(TM) 880M Graphics");
        assert_eq!(b.oku_an(t0).unwrap().ad, "AMD Radeon(TM) 880M Graphics");
        b.sec("");
        assert_eq!(b.oku_an(t0).unwrap().ad, "AMD Radeon RX 9070 XT", "kural: ilk harici kart");
        // Istenen ad unutuldu: yeniden taramada da otomatik kural gecerli.
        d.lock().unwrap().adaylar.reverse();
        b.tara(sn(t0, 10));
        assert_eq!(b.oku_an(sn(t0, 10)).unwrap().ad, "AMD Radeon RX 9070 XT");
    }

    #[test]
    fn gpu_gec_gelen_egpu_secilir() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("AMD Radeon(TM) 880M Graphics", false)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        assert_eq!(b.oku_an(t0).unwrap().ad, "AMD Radeon(TM) 880M Graphics");
        // Kayitli kart henuz yok: tumlesik kart onun yerine okunmaz ("GPU yok" bandi).
        b.sec("AMD Radeon RX 9070 XT");
        assert_eq!(b.oku_an(sn(t0, 1)), None);
        assert_eq!(b.adlar(), ["AMD Radeon(TM) 880M Graphics"], "listede yine gorunur");
        // eGPU gelir (indeksler kayar: harici once listelenir).
        d.lock().unwrap().adaylar.insert(0, Aday { ad: "AMD Radeon RX 9070 XT".into(), harici: true });
        assert_eq!(b.oku_an(sn(t0, 9)), None, "10 sn dolmadan taranmaz");
        assert_eq!(d.lock().unwrap().tarama, 1);
        let o = b.oku_an(sn(t0, 10)).unwrap();
        assert_eq!(o.ad, "AMD Radeon RX 9070 XT");
        assert_eq!(o.cekirdek_c, Some(0.0));
        assert_eq!(d.lock().unwrap().tarama, 2);
        // Harici kart varken ve okuma basariliyken bir daha taranmaz.
        b.oku_an(sn(t0, 100));
        assert_eq!(d.lock().unwrap().tarama, 2);
    }

    #[test]
    fn gpu_istenen_kart_yokken_baska_harici_kart_kullanilmaz() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("RX A", true)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        b.sec("RX B");
        for s in 0..70 {
            assert_eq!(b.oku_an(sn(t0, s)), None);
        }
        assert_eq!(d.lock().unwrap().tarama, 3, "30 sn'de bir aranir");
        d.lock().unwrap().adaylar.push(Aday { ad: "RX B".into(), harici: true });
        assert_eq!(b.oku_an(sn(t0, 90)).unwrap().ad, "RX B");
        b.sec("");
        assert_eq!(b.oku_an(sn(t0, 91)).unwrap().ad, "RX A", "otomatik");
    }

    #[test]
    fn acilamayan_kaynak_30_sn_de_bir_denenir() {
        let t0 = Instant::now();
        let (_, amd) = sahte(&[("RX", true)]);
        let (d, _) = sahte(&[("RTX", true)]);
        let denemeler = Arc::new(Mutex::new(0));
        let sayac = denemeler.clone();
        let nv = Yuva::yeni(
            "NVIDIA",
            Box::new(move || {
                let mut n = sayac.lock().unwrap();
                *n += 1;
                if *n < 4 { Err("yok".into()) } else { Ok(Box::new(Sahte(d.clone()))) }
            }),
        );
        let mut b = BirlesikOkuyucu::yeni(vec![amd, nv], t0);
        for s in 0..89 {
            assert_eq!(b.oku_an(sn(t0, s)).unwrap().ad, "RX", "acik kaynak okunmaya devam eder");
        }
        assert_eq!(*denemeler.lock().unwrap(), 3);
        assert_eq!(b.adlar(), ["RX"]);
        b.oku_an(sn(t0, 90));
        assert_eq!(b.adlar(), ["RX", "RTX"], "acilinca hemen taranir");
        for s in 91..300 {
            b.oku_an(sn(t0, s));
        }
        assert_eq!(*denemeler.lock().unwrap(), 4, "acik kaynak yeniden acilmaz");
    }

    #[test]
    fn ayni_tarama_hatasi_bir_kez_yazilir() {
        let mut g = HataGunlugu::default();
        assert!(!g.tarama(vec![]));
        assert!(g.tarama(vec!["a".into(), "b".into()]));
        assert!(!g.tarama(vec!["a".into(), "b".into()]));
        assert!(g.tarama(vec![]), "duzeldi");
        assert!(g.tarama(vec!["a".into()]));
    }

    #[test]
    fn gpu_harici_yokken_10_sn_de_bir_tarar() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("iGPU", false)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        for s in [0, 3, 9, 10, 15, 19, 20, 21] {
            b.oku_an(sn(t0, s));
        }
        assert_eq!(d.lock().unwrap().tarama, 3); // baslangic, 10 sn, 20 sn
        // Harici kart gelmezse ilk GPU secili kalir.
        assert_eq!(b.oku_an(sn(t0, 22)).unwrap().ad, "iGPU");
    }

    #[test]
    fn gpu_bes_hatadan_sonra_yeniden_tarar() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("RX", true)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        d.lock().unwrap().okunur = false;
        // 4 hata: esik dolmadi; 10 sn gecse de taranmaz.
        for s in [11, 12, 13, 14] {
            assert_eq!(b.oku_an(sn(t0, s)), None);
        }
        assert_eq!(d.lock().unwrap().tarama, 1);
        assert_eq!(b.oku_an(sn(t0, 15)), None); // 5. hata
        assert_eq!(d.lock().unwrap().tarama, 1, "tarama bir sonraki okumada");
        // Kart geri takildi.
        d.lock().unwrap().okunur = true;
        assert_eq!(b.oku_an(sn(t0, 16)).unwrap().ad, "RX");
        assert_eq!(d.lock().unwrap().tarama, 2);
    }

    #[test]
    fn gpu_hata_taramasi_10_sn_ile_sinirli() {
        let t0 = Instant::now();
        let (d, amd) = sahte(&[("RX", true)]);
        let mut b = BirlesikOkuyucu::yeni(vec![amd], t0);
        d.lock().unwrap().okunur = false;
        for s in 0..30 {
            b.oku_an(sn(t0, s));
        }
        // 0..9 hatalari: ilk tarama 10. sn'de; sonra 5 hata + 10 sn: 20. sn'de.
        assert_eq!(d.lock().unwrap().tarama, 3);
    }
}
