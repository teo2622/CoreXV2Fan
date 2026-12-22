//! Ayarlar (surum 2), yukleme/kaydetme ve Python 1.1'den tasima.

use crate::egri::Egri;
use crate::cihaz::uyu;
use crate::isik::IsikAyari;
use crate::profil::{FanTipi, GpuSensor, Kaynak, Profil, ad_dogrula, hazir_profiller};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// Takili fan bilinmiyorken en dusuk devir (stok fanin alt siniri).
const BILINMEYEN_FAN_ALT: u16 = 1000;
/// Acilista okunamayan dosya kac kez, hangi arayla denenir.
const OKUMA_DENEME: usize = 4;
const OKUMA_ARASI: Duration = Duration::from_millis(150);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(tag = "tur", rename_all = "snake_case")]
pub enum CikisDavranisi {
    #[default]
    KutuyaBirak,
    Sabit { rpm: u16 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Bildirimler {
    pub kasa_esik: Option<u8>,
    pub gpu_esik: Option<u8>,
    pub fan_durdu: bool,
    pub baglanti: bool,
    pub synapse: bool,
}

impl Default for Bildirimler {
    fn default() -> Self {
        Bildirimler { kasa_esik: Some(50), gpu_esik: Some(95), fan_durdu: true, baglanti: true, synapse: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Ayarlar {
    pub surum: u32,
    pub fan_tipi: FanTipi,
    pub yedek_rpm: u16,
    pub gpu_adi: Option<String>,
    pub aktif_profil: String,
    pub profiller: Vec<Profil>,
    pub isik: IsikAyari,
    pub cikis: CikisDavranisi,
    pub windows_ile_baslat: bool,
    pub tepside_baslat: bool,
    pub bildirimler: Bildirimler,
    pub dil: Option<String>,
    pub birim_f: bool,
    pub gorunum: Value,
    pub sihirbaz_tamam: bool,
    /// Ayarlar 1.1'den tasindi: fan sinirlarini kullanici orada zaten kullaniyordu.
    pub tasindi: bool,
}

impl Default for Ayarlar {
    fn default() -> Self {
        let fan_tipi = FanTipi::Noctua;
        Ayarlar {
            surum: 2,
            profiller: hazir_profiller(&fan_tipi),
            fan_tipi,
            yedek_rpm: 1000,
            gpu_adi: None,
            aktif_profil: "Dengeli".into(),
            isik: IsikAyari::default(),
            cikis: CikisDavranisi::default(),
            windows_ile_baslat: true,
            tepside_baslat: true,
            bildirimler: Bildirimler::default(),
            dil: None,
            birim_f: false,
            gorunum: Value::Object(Map::new()),
            sihirbaz_tamam: false,
            tasindi: false,
        }
    }
}

/// `%APPDATA%\CoreXV2Fan\ayarlar.json` (APPDATA yoksa gecerli dizin).
pub fn ayar_yolu() -> PathBuf {
    let taban = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    taban.join("CoreXV2Fan").join("ayarlar.json")
}

fn yan_dosya(yol: &Path, ad: &str) -> PathBuf {
    yol.with_file_name(ad)
}

/// "<ad> (2)", "<ad> (3)" ... kullanilmamis ilk adi bulur (en fazla 32 karakter).
pub fn benzersiz_ad(ad: &str, var: &dyn Fn(&str) -> bool) -> String {
    (2..)
        .map(|i| {
            let ek = format!(" ({i})");
            let taban: String = ad.chars().take(32 - ek.chars().count()).collect();
            format!("{taban}{ek}")
        })
        .find(|a| !var(a))
        .expect("sonsuz dizi")
}

impl Ayarlar {
    /// Hazir profilleri fan tipine gore yeniden uretir (kaynak ve sensor secimi kalir), adlari
    /// duzeltir, degerleri sinirlar.
    fn normallestir(&mut self) {
        self.surum = 2;
        let (alt, ust) = self.fan_tipi.sinirlar();
        self.yedek_rpm = self.yedek_rpm.clamp(alt, ust);
        let (eski_hazir, kullanici): (Vec<Profil>, Vec<Profil>) =
            std::mem::take(&mut self.profiller).into_iter().partition(|p| p.hazir);
        let kullanici: Vec<Profil> = kullanici
            .into_iter()
            .filter(|p| match ad_dogrula(&p.ad) {
                Ok(_) => true,
                Err(e) => {
                    log::warn!("profil atlandi ({}): {e}", p.ad);
                    false
                }
            })
            .collect();
        let mut sonuc = hazir_profiller(&self.fan_tipi);
        for h in &mut sonuc {
            // Egriler farkliysa profil baska fan tipinden kalmis ya da bozulmustur: varsayilana doner.
            let ayni = |e: &&Profil| e.ad == h.ad && e.kasa == h.kasa && e.gpu == h.gpu && e.bellek == h.bellek;
            if let Some((kaynak, sensor)) = eski_hazir.iter().find(ayni).map(|e| (e.kaynak, e.gpu_sensor)) {
                h.kaynak = kaynak;
                h.gpu_sensor = sensor;
            }
        }
        for mut p in kullanici {
            if sonuc.iter().any(|x| x.ad == p.ad) {
                p.ad = benzersiz_ad(&p.ad, &|a| sonuc.iter().any(|x| x.ad == a));
            }
            sonuc.push(p);
        }
        self.profiller = sonuc;
        if !self.profiller.iter().any(|p| p.ad == self.aktif_profil) {
            self.aktif_profil = "Dengeli".into();
        }
    }

    /// Dosyadan okunan ya da arayuzden gelen ayarlarin ortak yolu: dogrular, sonra hazir
    /// profilleri fan tipine gore yeniden uretir, adlari duzeltir ve degerleri sinirlar.
    /// Kaydedilen sonuc, ayni dosyanin yeniden okunmasiyla ayni olur.
    pub fn dogrula_ve_normallestir(mut self) -> Result<Ayarlar, String> {
        self.dogrula()?;
        self.normallestir();
        Ok(self)
    }

    /// v2 dosyasi icin dogrulama; hatada aciklama doner.
    fn dogrula(&self) -> Result<(), String> {
        if self.surum != 2 {
            return Err(format!("desteklenmeyen surum {}", self.surum));
        }
        if let FanTipi::Ozel { min, max } = self.fan_tipi {
            if min >= max {
                return Err("ozel fan min >= max".into());
            }
        }
        Ok(())
    }

    /// Atomik kayit: ayni dizinde .tmp yaz, sync, uzerine yeniden adlandir.
    pub fn kaydet(&self, yol: &Path) -> std::io::Result<()> {
        if let Some(dizin) = yol.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dizin)?;
        }
        let metin = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let ad = yol.file_name().map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| "ayarlar.json".into());
        let gecici = yan_dosya(yol, &format!("{ad}.tmp"));
        let sonuc = (|| {
            let mut f = std::fs::File::create(&gecici)?;
            f.write_all(metin.as_bytes())?;
            f.flush()?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&gecici, yol)
        })();
        if sonuc.is_err() {
            let _ = std::fs::remove_file(&gecici);
        }
        sonuc
    }

    /// Kutuya gonderilebilecek (en dusuk, en yuksek) devir. Kullanici hangi fanin takili
    /// oldugunu soyleyene kadar (sihirbaz) 1000 rpm'in altina inilmez: varsayilan fan tipi
    /// Noctua, ama kutuda stok fan olabilir. 1.1'den tasinan ayarlar haric.
    pub fn gonderim_sinirlari(&self) -> (u16, u16) {
        let (alt, ust) = self.fan_tipi.sinirlar();
        if self.sihirbaz_tamam || self.tasindi {
            (alt, ust)
        } else {
            (alt.max(BILINMEYEN_FAN_ALT), ust.max(BILINMEYEN_FAN_ALT))
        }
    }

    /// Etkin profil; bulunamazsa "Dengeli" hazir profili (panik yok).
    pub fn aktif(&self) -> &Profil {
        self.profiller
            .iter()
            .find(|p| p.ad == self.aktif_profil)
            .or_else(|| self.profiller.iter().find(|p| p.ad == "Dengeli"))
            .or_else(|| self.profiller.first())
            .unwrap_or_else(|| {
                static YEDEK: OnceLock<Profil> = OnceLock::new();
                YEDEK.get_or_init(|| {
                    hazir_profiller(&FanTipi::Noctua).into_iter().find(|p| p.ad == "Dengeli").expect("Dengeli hazir")
                })
            })
    }

    /// Hazir profilleri yeni fan tipine gore degistirir; kullanici profillerine dokunmaz.
    pub fn fan_tipi_degistir(&mut self, t: FanTipi) {
        self.fan_tipi = t;
        self.normallestir();
    }
}

fn v1_egri(p: &Value, anahtar: &str) -> Result<Egri, String> {
    let v = p.get(anahtar).ok_or_else(|| format!("'{anahtar}' eksik"))?;
    Egri::json_degerinden(v).map_err(|e| e.to_string())
}

fn v1_sayi(v: &Value, varsayilan: i64) -> i64 {
    v.as_f64().map(|f| f.round() as i64).unwrap_or(varsayilan)
}

/// Python 1.1 ayar belgesini surum 2'ye cevirir (dosya islemi yapmaz).
pub fn tasi_v1(v: Value) -> Ayarlar {
    let mut a = Ayarlar::default();
    let alt = v1_sayi(&v["min_rpm"], 400);
    let ust = v1_sayi(&v["max_rpm"], 1800);
    a.fan_tipi = if (alt, ust) == (400, 1800) {
        FanTipi::Noctua
    } else {
        let (alt, ust) = (alt.clamp(300, 2800) as u16, ust.clamp(300, 2800) as u16);
        if alt < ust { FanTipi::Ozel { min: alt, max: ust } } else { FanTipi::Noctua }
    };
    let (sn_alt, sn_ust) = a.fan_tipi.sinirlar();
    a.yedek_rpm = (v1_sayi(&v["yedek_rpm"], 1000).clamp(0, 3000) as u16).clamp(sn_alt, sn_ust);
    a.cikis = CikisDavranisi::KutuyaBirak;
    a.tasindi = true;

    let kaynak = match v["kaynak"].as_str() {
        Some("gpu") => Kaynak::Gpu,
        Some("kasa") => Kaynak::Kasa,
        _ => Kaynak::YuksekOlan,
    };
    let bellek = hazir_profiller(&a.fan_tipi).remove(0).bellek;
    let eski_hazir = hazir_profiller(&FanTipi::Noctua);
    let mut kullanici: Vec<Profil> = Vec::new();
    if let Some(sozluk) = v["profiller"].as_object() {
        for (ad, p) in sozluk {
            let yeni = (|| -> Result<Profil, String> {
                let ad = ad_dogrula(ad)?;
                let (kasa, gpu) = (v1_egri(p, "kasa_egrisi")?, v1_egri(p, "gpu_egrisi")?);
                Ok(Profil { ad, kaynak, gpu_sensor: GpuSensor::HotSpot, kasa, gpu, bellek: bellek.clone(), hazir: false })
            })();
            let mut p = match yeni {
                Ok(p) => p,
                Err(e) => {
                    log::warn!("1.1 profili atlandi ({ad}): {e}");
                    continue;
                }
            };
            if let Some(h) = eski_hazir.iter().find(|h| h.ad == p.ad) {
                if h.kasa == p.kasa && h.gpu == p.gpu {
                    continue; // degismemis hazir profil: yeniden uretilir
                }
                p.ad = format!("{} (1.1)", p.ad);
            }
            kullanici.push(p);
        }
    }
    a.profiller = kullanici;
    if let Some(ad) = v["aktif_profil"].as_str() {
        a.aktif_profil = ad.to_string();
        // tasinirken adi degisen hazir profil
        if a.profiller.iter().all(|p| p.ad != ad) && eski_hazir.iter().any(|h| h.ad == ad) {
            if let Some(p) = a.profiller.iter().find(|p| p.ad == format!("{ad} (1.1)")) {
                a.aktif_profil = p.ad.clone();
            }
        }
    }

    let u = &v["uyarilar"];
    let acik = u["acik"].as_bool().unwrap_or(true);
    let bool_al = |k: &str| u[k].as_bool().unwrap_or(true);
    a.bildirimler = if acik {
        Bildirimler {
            kasa_esik: Some(v1_sayi(&u["kasa_esik"], 50).clamp(30, 80) as u8),
            gpu_esik: Some(v1_sayi(&u["gpu_esik"], 95).clamp(50, 110) as u8),
            fan_durdu: bool_al("fan_durdu"),
            baglanti: bool_al("baglanti"),
            synapse: true,
        }
    } else {
        Bildirimler { kasa_esik: None, gpu_esik: None, fan_durdu: false, baglanti: false, synapse: false }
    };
    a.normallestir();
    a
}

fn bozuk_yedekle(yol: &Path, neden: &str) {
    let hedef = yan_dosya(yol, "ayarlar.bozuk.json");
    match std::fs::copy(yol, &hedef) {
        Ok(_) => log::warn!("ayar dosyasi bozuk ({neden}); {} olarak yedeklendi, varsayilanlar kullaniliyor", hedef.display()),
        Err(e) => log::warn!("ayar dosyasi bozuk ({neden}); yedeklenemedi: {e}"),
    }
}

/// Ayar dosyasi neden yuklenemedi. `Okunamadi` (kilitli, izin yok) dosyanin saglam
/// olabilecegi anlamina gelir: okunana kadar ustune yazilmamali.
#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum YuklemeHatasi {
    #[error("ayar dosyasi yok")]
    Yok,
    #[error("ayar dosyasi okunamadi: {0}")]
    Okunamadi(String),
    #[error("ayar dosyasi bozuk: {0}")]
    Bozuk(String),
}

fn coz(yol: &Path, baytlar: &[u8]) -> Result<Ayarlar, YuklemeHatasi> {
    let metin = String::from_utf8_lossy(baytlar);
    let metin = metin.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(metin).map_err(|e| YuklemeHatasi::Bozuk(e.to_string()))?;
    if !v.is_object() {
        return Err(YuklemeHatasi::Bozuk("kok nesne degil".into()));
    }
    match v.get("surum") {
        None => {
            let a = tasi_v1(v);
            let yedek = yan_dosya(yol, "ayarlar_v1.json");
            if !yedek.is_file()
                && let Err(e) = std::fs::copy(yol, &yedek)
            {
                log::warn!("1.1 yedegi yazilamadi ({e}); dosya korunuyor, tasinan ayarlar yalnizca bellekte");
                return Ok(a);
            }
            if let Err(e) = a.kaydet(yol) {
                log::warn!("tasinan ayarlar kaydedilemedi: {e}");
            }
            Ok(a)
        }
        Some(s) if s.as_u64() == Some(2) => {
            let a = serde_json::from_value::<Ayarlar>(v).map_err(|e| YuklemeHatasi::Bozuk(e.to_string()))?;
            a.dogrula_ve_normallestir().map_err(YuklemeHatasi::Bozuk)
        }
        Some(_) => Err(YuklemeHatasi::Bozuk("desteklenmeyen surum".into())),
    }
}

/// Acilista yukleme. Dosya yoksa ya da bozuksa (`ayarlar.bozuk.json`e kopyalanir) varsayilan
/// ayarlar doner. Dosya var ama okunamiyorsa kisa araliklarla birkac kez denenir; yine
/// olmazsa hata doner: cagiran varsayilanlarla calisabilir ama dosyanin ustune yazmamalidir.
pub fn yukle_ilk(yol: &Path) -> Result<Ayarlar, YuklemeHatasi> {
    let mut sonuc = yukle_dene(yol);
    for _ in 1..OKUMA_DENEME {
        if !matches!(sonuc, Err(YuklemeHatasi::Okunamadi(_))) {
            break;
        }
        uyu(OKUMA_ARASI);
        sonuc = yukle_dene(yol);
    }
    match sonuc {
        Err(YuklemeHatasi::Yok) => Ok(Ayarlar::default()),
        Err(YuklemeHatasi::Bozuk(neden)) => {
            bozuk_yedekle(yol, &neden);
            Ok(Ayarlar::default())
        }
        s => s,
    }
}

/// Ayar dosyasini okur ve cozer. Varsayilana dusmez, bozuk dosyaya dokunmaz; sadece 1.1
/// dosyasi tasinirken (yedek + kayit) dosya islemi yapar.
pub fn yukle_dene(yol: &Path) -> Result<Ayarlar, YuklemeHatasi> {
    let baytlar = std::fs::read(yol).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => YuklemeHatasi::Yok,
        _ => YuklemeHatasi::Okunamadi(e.to_string()),
    })?;
    coz(yol, &baytlar)
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Testlerde dosya hep okunabilir.
    fn yukle(yol: &Path) -> Ayarlar {
        yukle_ilk(yol).unwrap()
    }

    #[test]
    fn okunamayan_dosya_varsayilana_dusmez() {
        use std::os::windows::fs::OpenOptionsExt;
        let (d, y) = dizin();
        Ayarlar { aktif_profil: "Performans".into(), ..Default::default() }.kaydet(&y).unwrap();
        let kilit = std::fs::OpenOptions::new().read(true).share_mode(0).open(&y).unwrap();
        assert!(matches!(yukle_ilk(&y), Err(YuklemeHatasi::Okunamadi(_))));
        assert!(!d.path().join("ayarlar.bozuk.json").exists());
        drop(kilit);
        assert_eq!(yukle(&y).aktif_profil, "Performans");
    }

    #[test]
    fn gonderim_sinirlari_fan_bilinmeden_1000() {
        let a = Ayarlar::default();
        assert_eq!(a.gonderim_sinirlari(), (1000, 1800));
        assert_eq!(Ayarlar { sihirbaz_tamam: true, ..a.clone() }.gonderim_sinirlari(), (400, 1800));
        assert_eq!(Ayarlar { tasindi: true, ..a.clone() }.gonderim_sinirlari(), (400, 1800));
        let dar = Ayarlar { fan_tipi: FanTipi::Ozel { min: 300, max: 900 }, ..a };
        assert_eq!(dar.gonderim_sinirlari(), (1000, 1000));
    }

    #[test]
    fn yukle_dene_bozukta_hata_doner_yedeklemez() {
        let d = tempfile::tempdir().unwrap();
        let yol = d.path().join("ayarlar.json");
        assert!(yukle_dene(&yol).is_err());
        std::fs::write(&yol, b"{\"surum\": 2, \"aktif_pro").unwrap();
        assert!(yukle_dene(&yol).unwrap_err().to_string().contains("bozuk"));
        assert!(!d.path().join("ayarlar.bozuk.json").exists());
        let a = Ayarlar { aktif_profil: "Performans".into(), ..Default::default() };
        a.kaydet(&yol).unwrap();
        assert_eq!(yukle_dene(&yol).unwrap().aktif_profil, "Performans");
    }
    use crate::egri::Nokta;
    use crate::profil::GpuSensor;

    const V11: &str = include_str!("../tests/fixtures/ayarlar_v11.json");

    fn dizin() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let y = d.path().join("ayarlar.json");
        (d, y)
    }
    fn n(c: f32, rpm: u16) -> Nokta {
        Nokta { c, rpm }
    }
    fn gece() -> Profil {
        let mut p = hazir_profiller(&FanTipi::Noctua).remove(1);
        p.ad = "Gece".into();
        p.hazir = false;
        p.kasa = Egri::yeni(vec![n(40.0, 400), n(50.0, 900)]).unwrap();
        p
    }

    /// Kayitli dosyalarin bicimi (alan ve deger adlari) hicbir surumde degismemeli: yoksa
    /// kullanicilarin ayarlari ve disa aktardigi profiller okunamaz.
    #[test]
    fn dosya_bicimi_degismez() {
        let mut a = Ayarlar { fan_tipi: FanTipi::Ozel { min: 500, max: 1700 }, ..Default::default() }.dogrula_ve_normallestir().unwrap();
        let mut g = gece();
        g.kaynak = Kaynak::Kasa;
        g.gpu_sensor = GpuSensor::Bellek;
        a.profiller.push(g);
        a.profiller[0].kaynak = Kaynak::Gpu;
        a.profiller[0].gpu_sensor = GpuSensor::Cekirdek;
        a.aktif_profil = "Gece".into();
        a.yedek_rpm = 900;
        a.gpu_adi = Some("RX 9070 XT".into());
        a.isik = IsikAyari { acik: false, parlaklik: 42, efekt: crate::cerceve::Efekt::Nefes, ekran_kapaninca_sondur: true };
        a.cikis = CikisDavranisi::Sabit { rpm: 900 };
        a.windows_ile_baslat = false;
        a.tepside_baslat = false;
        a.bildirimler = Bildirimler { kasa_esik: None, gpu_esik: Some(88), fan_durdu: false, baglanti: false, synapse: false };
        a.dil = Some("en".into());
        a.birim_f = true;
        a.gorunum = serde_json::json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": "#FF8000"}});
        a.sihirbaz_tamam = true;
        a.tasindi = true;
        let (_d, y) = dizin();
        a.kaydet(&y).unwrap();
        let yazilan = std::fs::read_to_string(&y).unwrap();
        assert_eq!(yazilan, include_str!("../tests/fixtures/settings_v2.json"));
        assert_eq!(yukle(&y), a);

        let tasinan = serde_json::to_string_pretty(&tasi_v1(serde_json::from_str(V11).unwrap())).unwrap();
        assert_eq!(tasinan, include_str!("../tests/fixtures/settings_v2_from_v1.json"));
        let profil = crate::profil::profil_disa(a.aktif());
        assert_eq!(profil, include_str!("../tests/fixtures/profile_export.json"));
    }

    #[test]
    fn dosya_yoksa_varsayilan() {
        let (d, y) = dizin();
        let a = yukle(&y);
        assert_eq!(a, Ayarlar::default());
        assert_eq!(a.aktif().ad, "Dengeli");
        assert!(!y.exists());
        // dizin yoksa da olusturmaz
        let yok = d.path().join("yok").join("ayarlar.json");
        assert_eq!(yukle(&yok), Ayarlar::default());
        assert!(!d.path().join("yok").exists());
    }

    #[test]
    fn varsayilan_degerler_ve_serde() {
        let a = Ayarlar::default();
        assert_eq!((a.surum, a.yedek_rpm, a.cikis, a.windows_ile_baslat, a.tepside_baslat), (2, 1000, CikisDavranisi::KutuyaBirak, true, true));
        assert_eq!(a.gorunum, serde_json::json!({}));
        assert_eq!(serde_json::to_string(&CikisDavranisi::KutuyaBirak).unwrap(), r#"{"tur":"kutuya_birak"}"#);
        assert_eq!(serde_json::to_string(&CikisDavranisi::Sabit { rpm: 1000 }).unwrap(), r#"{"tur":"sabit","rpm":1000}"#);
        assert_eq!(a.bildirimler, Bildirimler { kasa_esik: Some(50), gpu_esik: Some(95), fan_durdu: true, baglanti: true, synapse: true });
    }

    #[test]
    fn kaydet_yukle_ayni() {
        let (d, y) = dizin();
        let mut a = Ayarlar::default();
        a.profiller.push(gece());
        a.aktif_profil = "Gece".into();
        a.cikis = CikisDavranisi::Sabit { rpm: 900 };
        a.dil = Some("tr".into());
        a.birim_f = true;
        a.gpu_adi = Some("RX 9070 XT".into());
        a.gorunum = serde_json::json!({"onayar": "buz", "renkler": ["#000"]});
        // alt dizin yoksa kaydet olusturur
        let y2 = d.path().join("alt").join("ayarlar.json");
        a.kaydet(&y2).unwrap();
        assert_eq!(yukle(&y2), a);
        a.kaydet(&y).unwrap();
        assert_eq!(yukle(&y), a);
        let ham = std::fs::read(&y).unwrap();
        assert_ne!(&ham[..3], &[0xEF, 0xBB, 0xBF]);
        assert!(String::from_utf8(ham).unwrap().contains("\n  "));
    }

    #[test]
    fn eksik_alanlar_varsayilana_duser() {
        let (_d, y) = dizin();
        std::fs::write(&y, r#"{"surum":2,"birim_f":true}"#).unwrap();
        let a = yukle(&y);
        assert_eq!(a, Ayarlar { birim_f: true, ..Ayarlar::default() });
    }

    #[test]
    fn v11_tasinir() {
        let (d, y) = dizin();
        std::fs::write(&y, V11).unwrap();
        let a = yukle(&y);
        assert_eq!(a.fan_tipi, FanTipi::Noctua);
        assert!(a.tasindi && !a.sihirbaz_tamam);
        assert_eq!(a.bildirimler.gpu_esik, Some(95));
        assert_eq!(a.bildirimler.kasa_esik, Some(50));
        assert_eq!(a.yedek_rpm, 1000);
        assert_eq!(a.cikis, CikisDavranisi::KutuyaBirak);
        assert_eq!(a.aktif_profil, "Gece");
        let adlar: Vec<_> = a.profiller.iter().map(|p| p.ad.as_str()).collect();
        assert_eq!(adlar, ["Sessiz", "Dengeli", "Performans", "Gece"]);
        let g = a.aktif();
        assert!(!g.hazir);
        assert_eq!((g.kaynak, g.gpu_sensor), (Kaynak::YuksekOlan, GpuSensor::HotSpot));
        assert_eq!(g.kasa.noktalar(), [n(40.0, 400), n(50.0, 900), n(55.0, 1500)]);
        // yedek, orijinal icerikle
        assert_eq!(std::fs::read_to_string(d.path().join("ayarlar_v1.json")).unwrap(), V11);
        // yeni dosya v2 olarak kaydedildi, ikinci yukleme ayni
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&y).unwrap()).unwrap();
        assert_eq!(v["surum"], 2);
        assert_eq!(yukle(&y), a);
    }

    #[test]
    fn v11_ozellikleri() {
        let mut v: Value = serde_json::from_str(V11).unwrap();
        v["kaynak"] = "gpu".into();
        v["min_rpm"] = 600.into();
        v["max_rpm"] = 1200.into();
        v["yedek_rpm"] = 1500.into();
        v["uyarilar"]["acik"] = false.into();
        v["aktif_profil"] = "Yok".into();
        v["profiller"]["Bozuk"] = serde_json::json!({"kasa_egrisi": [[40, 600]], "gpu_egrisi": [[50, 700], [60, 800]]});
        v["profiller"]["Sessiz"]["kasa_egrisi"] = serde_json::json!([[40, 500], [50, 900]]);
        let a = tasi_v1(v);
        assert_eq!(a.fan_tipi, FanTipi::Ozel { min: 600, max: 1200 });
        assert_eq!(a.yedek_rpm, 1200);
        assert_eq!(a.aktif_profil, "Dengeli");
        assert_eq!(a.bildirimler, Bildirimler { kasa_esik: None, gpu_esik: None, fan_durdu: false, baglanti: false, synapse: false });
        let adlar: Vec<_> = a.profiller.iter().map(|p| p.ad.as_str()).collect();
        assert_eq!(adlar, ["Sessiz", "Dengeli", "Performans", "Gece", "Sessiz (1.1)"]);
        assert!(a.profiller.iter().skip(3).all(|p| p.kaynak == Kaynak::Gpu && !p.hazir));
    }

    #[test]
    fn v1_yedegi_ezilmez() {
        let (d, y) = dizin();
        std::fs::write(d.path().join("ayarlar_v1.json"), "eski yedek").unwrap();
        std::fs::write(&y, V11).unwrap();
        yukle(&y);
        assert_eq!(std::fs::read_to_string(d.path().join("ayarlar_v1.json")).unwrap(), "eski yedek");
    }

    #[test]
    fn yedek_alinamazsa_v1_dosyasi_korunur() {
        let (d, y) = dizin();
        std::fs::create_dir(d.path().join("ayarlar_v1.json")).unwrap(); // kopya basarisiz olur
        std::fs::write(&y, V11).unwrap();
        let a = yukle(&y);
        assert_eq!(std::fs::read_to_string(&y).unwrap(), V11);
        assert_eq!(a.aktif_profil, "Gece");
        assert!(a.profiller.iter().any(|p| p.ad == "Gece"));
    }

    #[test]
    fn gecersiz_kullanici_profili_atlanir() {
        let (_d, y) = dizin();
        let mut a = Ayarlar::default();
        let mut uzun = gece();
        uzun.ad = "x".repeat(40);
        a.profiller.push(uzun);
        a.profiller.push(gece());
        a.kaydet(&y).unwrap();
        let b = yukle(&y);
        let adlar: Vec<_> = b.profiller.iter().map(|p| p.ad.as_str()).collect();
        assert_eq!(adlar, ["Sessiz", "Dengeli", "Performans", "Gece"]);
        assert!(!d_bozuk(&y).exists());
    }

    fn d_bozuk(y: &Path) -> PathBuf {
        y.with_file_name("ayarlar.bozuk.json")
    }

    #[test]
    fn uzun_ad_cakisinca_kirpilir() {
        let (_d, y) = dizin();
        let mut a = Ayarlar::default();
        for _ in 0..2 {
            let mut p = gece();
            p.ad = "y".repeat(32);
            a.profiller.push(p);
        }
        let mut h = gece();
        h.ad = "Sessiz".into();
        a.profiller.push(h);
        a.kaydet(&y).unwrap();
        let b = yukle(&y);
        let adlar: Vec<_> = b.profiller.iter().skip(3).map(|p| p.ad.clone()).collect();
        assert_eq!(adlar, ["y".repeat(32), format!("{} (2)", "y".repeat(28)), "Sessiz (2)".to_string()]);
        assert!(b.profiller.iter().all(|p| ad_dogrula(&p.ad).is_ok()));
    }

    #[test]
    fn bozuk_dosya_yedeklenir() {
        let (d, y) = dizin();
        let b = d.path().join("ayarlar.bozuk.json");
        std::fs::write(&b, "eski bozuk").unwrap();
        std::fs::write(&y, r#"{"surum":2,"fan_tipi":{"tip":"noct"#).unwrap();
        assert_eq!(yukle(&y), Ayarlar::default());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), r#"{"surum":2,"fan_tipi":{"tip":"noct"#);
        assert!(y.exists(), "orijinal kaydet'e kadar durur");
        // gecerli JSON ama v2 dogrulamasindan gecmeyen
        std::fs::write(&y, r#"{"surum":2,"yedek_rpm":"x"}"#).unwrap();
        assert_eq!(yukle(&y), Ayarlar::default());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), r#"{"surum":2,"yedek_rpm":"x"}"#);
        std::fs::write(&y, "[1,2]").unwrap();
        assert_eq!(yukle(&y), Ayarlar::default());
        std::fs::write(&y, r#"{"surum":3}"#).unwrap();
        assert_eq!(yukle(&y), Ayarlar::default());
    }

    #[test]
    fn kaydet_atomik() {
        let (d, y) = dizin();
        Ayarlar::default().kaydet(&y).unwrap();
        Ayarlar::default().kaydet(&y).unwrap();
        assert!(y.exists());
        assert!(!d.path().join("ayarlar.json.tmp").exists());
        let dosyalar: Vec<_> = std::fs::read_dir(d.path()).unwrap().collect();
        assert_eq!(dosyalar.len(), 1);
    }

    #[test]
    fn hazirlar_yeniden_uretilir_ve_cakisma() {
        let (_d, y) = dizin();
        let mut a = Ayarlar::default();
        a.profiller[1].kasa = Egri::yeni(vec![n(10.0, 400), n(20.0, 500)]).unwrap(); // hazir bozulmus
        let mut c = gece();
        c.ad = "Dengeli".into();
        a.profiller.push(c);
        a.profiller.push(gece());
        a.kaydet(&y).unwrap();
        let b = yukle(&y);
        let adlar: Vec<_> = b.profiller.iter().map(|p| p.ad.as_str()).collect();
        assert_eq!(adlar, ["Sessiz", "Dengeli", "Performans", "Dengeli (2)", "Gece"]);
        assert_eq!(b.profiller[..3], hazir_profiller(&FanTipi::Noctua)[..]);
    }

    #[test]
    fn dogrula_ve_normallestir_fan_tipi_degisince_hazirlar_yenilenir() {
        let mut a = Ayarlar::default();
        a.profiller.push(gece());
        a.fan_tipi = FanTipi::Stok;
        let a = a.dogrula_ve_normallestir().unwrap();
        let hazir_stok = hazir_profiller(&FanTipi::Stok);
        assert_eq!(&a.profiller[..hazir_stok.len()], &hazir_stok[..]);
        assert!(a.profiller.iter().any(|p| p.ad == "Gece" && !p.hazir), "kullanici profili korunur");
        let geri = a.clone().dogrula_ve_normallestir().unwrap();
        assert_eq!(geri, a, "ikinci normallestirme bir sey degistirmez");
    }

    #[test]
    fn dogrula_ve_normallestir_hazir_profil_duzenlemesi_atilir() {
        let mut a = Ayarlar::default();
        let i = a.profiller.iter().position(|p| p.ad == "Dengeli").unwrap();
        a.profiller[i].kaynak = Kaynak::Kasa;
        a.profiller[i].kasa = Egri::yeni(vec![n(20.0, 1500), n(60.0, 1800)]).unwrap();
        let a = a.dogrula_ve_normallestir().unwrap();
        assert_eq!(a.profiller, Ayarlar::default().profiller);
    }

    /// Kaynak ve sensor secimi egri duzenlemesi degildir: hazir profilde kalir, kopya gerekmez.
    #[test]
    fn hazir_profilin_kaynagi_ve_sensoru_korunur() {
        let (_d, y) = dizin();
        let mut a = Ayarlar::default();
        a.profiller[1].kaynak = Kaynak::Gpu;
        a.profiller[1].gpu_sensor = GpuSensor::Cekirdek;
        let a = a.dogrula_ve_normallestir().unwrap();
        assert_eq!((a.profiller.len(), a.aktif().ad.as_str(), a.aktif().hazir), (3, "Dengeli", true));
        assert_eq!((a.aktif().kaynak, a.aktif().gpu_sensor), (Kaynak::Gpu, GpuSensor::Cekirdek));
        assert_eq!(a.profiller[0], Ayarlar::default().profiller[0], "diger hazir profiller etkilenmez");
        a.kaydet(&y).unwrap();
        assert_eq!(yukle(&y), a, "dosyadan okununca da kalir");
        // fan tipi degisince egriler de sensor de o fanin varsayilanina doner
        let mut s = a.clone();
        s.fan_tipi = FanTipi::Stok;
        assert_eq!(s.dogrula_ve_normallestir().unwrap().profiller, hazir_profiller(&FanTipi::Stok));
    }

    #[test]
    fn dogrula_ve_normallestir_degerleri_sinirlar() {
        let a = Ayarlar { yedek_rpm: 5000, aktif_profil: "Yok".into(), ..Default::default() };
        let a = a.dogrula_ve_normallestir().unwrap();
        assert_eq!(a.yedek_rpm, 1800);
        assert_eq!(a.aktif_profil, "Dengeli");
        let a = Ayarlar { yedek_rpm: 100, ..Default::default() }.dogrula_ve_normallestir().unwrap();
        assert_eq!(a.yedek_rpm, 400);
    }

    #[test]
    fn dogrula_ve_normallestir_gecersizi_reddeder() {
        let a = Ayarlar { fan_tipi: FanTipi::Ozel { min: 1200, max: 600 }, ..Default::default() };
        assert!(a.dogrula_ve_normallestir().is_err());
        let a = Ayarlar { surum: 3, ..Default::default() };
        assert!(a.dogrula_ve_normallestir().is_err());
    }

    #[test]
    fn benzersiz_ad_kirpar() {
        let var = ["Dengeli (2)"];
        assert_eq!(benzersiz_ad("Dengeli", &|a| var.contains(&a)), "Dengeli (3)");
        let uzun = "a".repeat(32);
        let sonuc = benzersiz_ad(&uzun, &|_| false);
        assert_eq!(sonuc.chars().count(), 32);
        assert!(sonuc.ends_with(" (2)"));
    }

    #[test]
    fn aktif_panik_etmez() {
        let mut a = Ayarlar::default();
        a.aktif_profil = "Olmayan".into();
        assert_eq!(a.aktif().ad, "Dengeli");
        a.profiller.clear();
        assert_eq!(a.aktif().ad, "Dengeli");
    }

    #[test]
    fn sinir_degisince_noktalar_korunur() {
        let (_d, y) = dizin();
        let mut a = Ayarlar::default();
        let mut p = gece();
        p.kasa = Egri::yeni(vec![n(40.0, 400), n(55.0, 1800)]).unwrap();
        a.profiller.push(p);
        a.aktif_profil = "Gece".into();
        a.fan_tipi_degistir(FanTipi::Ozel { min: 600, max: 1200 });
        assert_eq!(a.yedek_rpm, 1000);
        a.kaydet(&y).unwrap();
        let b = yukle(&y);
        assert_eq!(b.fan_tipi, FanTipi::Ozel { min: 600, max: 1200 });
        assert_eq!(b.aktif_profil, "Gece");
        assert_eq!(b.aktif().kasa.noktalar()[1], n(55.0, 1800));
        let mut s = b.clone();
        s.fan_tipi_degistir(FanTipi::Stok);
        assert_eq!(s.profiller[..3], hazir_profiller(&FanTipi::Stok)[..]);
        assert_eq!(s.yedek_rpm, 1000);
        s.aktif_profil = "Gece".into();
        s.profiller.retain(|p| p.ad != "Gece");
        s.fan_tipi_degistir(FanTipi::Noctua);
        assert_eq!(s.aktif_profil, "Dengeli");
    }
}
