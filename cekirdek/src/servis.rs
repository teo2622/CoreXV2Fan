//! Servis dongusu: cihaz, egri, kontrolcu, cakisma izleyici, isik ve GPU'yu baglar.
//!
//! # Mimari
//!
//! Butun mantik senkron `Servis` yapisindadir. Zaman her zaman disaridan
//! (`simdi: Instant`) gelir; `Servis::adim` bir istek grubunu isler ve istenirse bir
//! 1 sn'lik tur calistirir. Ince bir async dongu (`dongu`) bunu suruyor: `select!` ile
//! ya bir sonraki turun zamanini ya da gelen istegi bekler, `Servis`'i
//! `tokio::task::spawn_blocking` icine tasiyip `adim`'i orada calistirir (HID ve GPU
//! cagrilari bloklar: `gonder` 10-20 ms uyur, olay bekleme ~800 ms), sonra
//! `DurumOzeti`'ni `watch` ile, bildirimleri `broadcast` ile yayinlar. Boylece tokio
//! calisma zamani hic bloklanmaz ve `start_paused` testlerde zaman tamamen
//! belirlenimcidir (spawn_blocking surerken sanal saat ilerlemez).
//!
//! # Tur (saniyede bir)
//!
//! Ayar dosyasi kontrolu (5 sn'de bir), Synapse zamanlayicisi, GPU okuma, gerekiyorsa
//! baglanma (geri cekilme 1, 2, 5, 10, 10... sn), kasa olaylari (~800 ms) ve okumasi
//! (30 sn'de bir), yazmalar (Manuel, hedef devir `Kontrolcu` ile, isik), fan okuma,
//! `CakismaIzleyici`, bildirimler.
//!
//! # Hata turleri
//!
//! - Tasima hatasi: kutuya ulasilamiyor. Tutamac birakilir, kutu yeniden acilir (`koptu`).
//! - Ret (durum 0x03-0x05): kutu bagli ama yazmayi kabul etmiyor. Once kontrol modu
//!   onarilir (`kontrol_modunu_onar`), olmazsa 1-2-5-10-10... sn araliklarla sonsuza dek
//!   denenir; okumalar surer (`fan_yaz`). Isigin kendi araligi vardir (`isik_yaz`).
//! - Cakisma: Synapse calisirken fan hedefinden kalici sapiyor. Fan Auto'ya birakilir
//!   (`birak`); yalniz "Tekrar dene" ya da Synapse'in kapanmasi yonetimi geri alir.
//!
//! Fani birakan her yol `birakmayi_dene`den gecer.
//!
//! Istekler aninda islenir (bir tur surerken gelenler tur bitince, en fazla ~1 sn).
//! Servis ayar dosyasini hic kaydetmez; kaydetmek arayuz katmaninin isidir.

use crate::ayarlar::{Ayarlar, CikisDavranisi, YuklemeHatasi, yukle_dene, yukle_ilk};
use crate::cakisma::{CakismaIzleyici, CakismaKarari};
use crate::cerceve::{FanModu, Komut};
use crate::cihaz::{Cihaz, CihazHata, HidTasima, uyu};
use crate::geri_cekilme::GeriCekilme;
use crate::gpu::{GpuOkuyucu, GpuOlcum};
use crate::isik::{IsikAyari, isik_komutlari};
use crate::kontrol::{Kontrolcu, Sicakliklar, hedef_hesapla};
use crate::profil::GpuSensor;
use serde::Serialize;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::{broadcast, mpsc, watch};

/// Tur araligi.
const TUR: Duration = Duration::from_secs(1);
/// Bir turda kasa olaylarini dinleme suresi.
const OLAY_BEKLE: Duration = Duration::from_millis(800);
/// Bir turda okunan en fazla olay (sahte kutu hic bloklamaz; sonsuz donguyu onler).
const OLAY_EN_COK: usize = 16;
/// Yeniden baglanma ve reddedilen fan yazmasi araliklari (sn); son deger tekrarlanir.
const GERI_CEKILME: &[u64] = &[1, 2, 5, 10];
/// Reddedilen isik yazmasi araliklari (sn).
const ISIK_GERI_CEKILME: &[u64] = &[1, 2, 5, 10, 30, 60];
/// Yazmalar bu kadar sure kabul edilmezse kullaniciya soylenir.
const RET_BANDI: Duration = Duration::from_secs(10);
/// Kasa sicakligi bu aralikla sorulur.
const KASA_OKUMA: Duration = Duration::from_secs(30);
/// Bundan uzun kopmadan sonra eski kasa sicakligi kullanilmaz.
const KASA_SAKLA: Duration = Duration::from_secs(300);
/// Fani birakma: en fazla deneme, denemeler arasi ve yeni denemeye baslama siniri.
const BIRAK_DENEME: usize = 3;
const BIRAK_ARASI: Duration = Duration::from_millis(50);
const BIRAK_BUTCE: Duration = Duration::from_millis(400);
/// Ayar dosyasinin degisme zamani bu aralikla kontrol edilir.
const AYAR_KONTROL: Duration = Duration::from_secs(5);
/// Synapse acilinca Manuel, hedef ve isik bu kadar sonra yeniden gonderilir (Synapse
/// acilirken kendi ayarlarini yazar).
const SYNAPSE_TEKRAR: Duration = Duration::from_secs(10);
/// Her bildirim turu en fazla bu aralikla.
const BILDIRIM_ARASI: Duration = Duration::from_secs(300);
/// Hedef > 0 iken fan bu kadar 0 rpm okunursa "fan durdu".
const FAN_DURDU_SURESI: Duration = Duration::from_secs(10);
/// `GucAskiya`dan sonra `GucDevam` gelmezse bu sureden sonra yeniden baglanmaya baslanir.
/// Sadece kesintisiz calisilan sure sayilir (bkz. `donma_kontrol`).
const ASKIDA_EN_COK: Duration = Duration::from_secs(60);
/// Uyanistan sonra kutu bu kadar sonra acilir.
const UYANIS_BEKLE: Duration = Duration::from_secs(5);
/// Iki tur arasi bundan uzunsa surec durdurulmus demektir.
const DONMA: Duration = Duration::from_secs(5);
/// Uzun suren bir durum gunluge en fazla bu aralikla yazilir.
const GUNLUK_ARASI: Duration = Duration::from_secs(600);
/// Cevap carpismasindan sonra turun kaymasi: saniyede bir konusan iki program ayni anda kalmasin.
const FAZ_KAYMASI: Duration = Duration::from_millis(230);
/// Kontrolcu: yavaslama gecikmesi ve yeniden gonderim araligi.
const YAVASLAMA: Duration = Duration::from_secs(20);
const YENIDEN_GONDER: Duration = Duration::from_secs(30);

/// Kutuyu acan islev (gercek: hidapi, test: sahte kutu).
pub type Acici = Box<dyn Fn() -> Result<Box<dyn HidTasima>, CihazHata> + Send>;

pub enum Istek {
    /// Arayuz ayarlari kaydetti; servis bellekteki ayarlari degistirir (kaydetmez).
    AyarlarDegisti(Ayarlar),
    /// Isik ayarini ayarlari degistirmeden simdi gonder.
    IsikOnizle(IsikAyari),
    TekrarDene,
    GucAskiya,
    GucDevam,
    EkranKapali(bool),
    SynapseAcildi,
    SynapseKapandi,
    Cikis,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynapseDurumu {
    Kapali,
    AcikKarismiyor,
    Yonetiyor,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bant {
    SynapseBilgi,
    SynapseYonetiyor,
    KasaBekleniyor,
    GpuYok,
    KutuYok,
    /// Kutu bagli, okunuyor ama fan yazmalarini kabul etmiyor.
    KutuReddediyor,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub enum Bildirim {
    KasaEsik(u8),
    GpuEsik(u8),
    FanDurdu,
    BaglantiKoptu,
    SynapseYonetiyor,
}

impl Bildirim {
    fn tur(&self) -> usize {
        match self {
            Bildirim::KasaEsik(_) => 0,
            Bildirim::GpuEsik(_) => 1,
            Bildirim::FanDurdu => 2,
            Bildirim::BaglantiKoptu => 3,
            Bildirim::SynapseYonetiyor => 4,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DurumOzeti {
    pub bagli: bool,
    /// Bilgisayar uyuyor ya da yeni uyandi: kutu bilerek acilmiyor, hata degil.
    pub bekliyor: bool,
    /// Islenen `GucAskiya` sayisi: degisince kutu birakilmis (ya da denenmis) demektir.
    #[serde(skip)]
    pub askiya_sira: u32,
    pub synapse: SynapseDurumu,
    pub kasa_c: Option<f32>,
    pub gpu: Option<GpuOlcum>,
    pub gpu_adlari: Vec<String>,
    pub fan_rpm: Option<u16>,
    pub hedef_rpm: Option<u16>,
    pub aktif_profil: String,
    pub bantlar: Vec<Bant>,
}

pub struct ServisTutamaci {
    pub istek: mpsc::Sender<Istek>,
    pub durum: watch::Receiver<DurumOzeti>,
    pub bildirim: broadcast::Sender<Bildirim>,
    pub bitti: tokio::task::JoinHandle<()>,
}

/// Dosyanin degisme zamani ve boyu; dosya yoksa `None`.
fn dosya_imzasi(yol: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(yol).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn derece(c: f32) -> u8 {
    c.round().clamp(0.0, 255.0) as u8
}

/// Uygulama fani birakirken kutunun nasil kalacagi.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Birakma {
    /// Fani kutunun kendi yazilimi yonetir.
    Auto,
    /// Manuel, bu devirde.
    Sabit(u16),
}

/// Uzun suren bir durumda gunlugu doldurmayan satirlar (`Servis::seyrek`).
#[derive(Clone, Copy)]
enum Konu {
    Ret,
    Sapma,
    KontrolModu,
    Carpisma,
    DevirOkuma,
    KontrolHatasi,
}
const KONU_SAYISI: usize = 6;

struct Servis {
    ayar_yolu: PathBuf,
    ayar_imza: Option<(SystemTime, u64)>,
    /// Ayar dosyasi var ama okunamadi (kilitli, izin yok): okunana kadar denenir.
    ayar_okunamadi: bool,
    son_ayar_kontrol: Option<Instant>,
    ayarlar: Ayarlar,
    ac: Acici,
    gpu: Box<dyn GpuOkuyucu>,
    gpu_adlari: Vec<String>,
    gpu_olcum: Option<GpuOlcum>,

    // --- baglanti
    cihaz: Option<Cihaz>,
    /// Acma denemeleri. Sadece baglanti saglam cikinca sifirlanir.
    acma: GeriCekilme,
    /// Bu baglantida fan komutu kabul edildi (ya da ret yokken devir okundu).
    saglam: bool,
    /// `GucAskiya` zamani; doluyken baglanilmaz.
    askida: Option<Instant>,
    /// Islenen `GucAskiya` sayisi (kabuk bunu bekler).
    askiya_sira: u32,
    /// Uyanistan sonra bu zamana kadar baglanilmaz.
    uyanis: Option<Instant>,
    son_adim: Option<Instant>,

    // --- fan
    kontrolcu: Kontrolcu,
    cakisma: CakismaIzleyici,
    mod_gerekli: bool,
    manuel_gerekli: bool,
    /// Kabul edilmeyen fan yazmalari. Kutu bagli kalir, okumalar surer.
    ret: GeriCekilme,
    /// Sonraki yazma denemesinden once tutamac yenilenir (kutu durum hatasi verdi).
    tutamaci_yenile: bool,
    /// Ret `RET_BANDI`dan uzun suruyor: bant gosterilir, okumalar cakisma sayilmaz.
    reddediyor: bool,
    /// Cakisma `Birak` dedi: fan ve isik yazilmaz, okuma surer.
    birakildi: bool,
    /// Kutuyu Auto'ya biraktik ve sonra fana hic yazmadik. `birakildi && !auto_da` =
    /// Auto borcu: Synapse'e birakilan fan bizim Manuel devrimizde kilitli kalmis olabilir.
    auto_da: bool,
    fan_rpm: Option<u16>,
    okuma_hatasi: u32,
    hedef_rpm: Option<u16>,
    fan_sifir_basi: Option<Instant>,

    // --- isik
    isik_gerekli: bool,
    isik_ret: GeriCekilme,
    ekran_kapali: bool,

    // --- kasa sicakligi (bkz. `kasa`)
    kasa_c: Option<f32>,
    /// Son degerden sonraki ilk kopma.
    kasa_kopma: Option<Instant>,
    sonraki_kasa: Option<Instant>,
    kasa_okunamadi: bool,

    synapse_acik: bool,
    synapse_tekrar: Option<Instant>,
    /// Bir cevap baska programinkiyle carpisti: sonraki tur biraz kaydirilir.
    carpisma: bool,
    son_gunluk: [Option<Instant>; KONU_SAYISI],
    son_bildirim: [Option<Instant>; 5],
    bildirimler: Vec<Bildirim>,
    bitti: bool,
}

impl Servis {
    fn yeni(ayar_yolu: PathBuf, ac: Acici, mut gpu: Box<dyn GpuOkuyucu>) -> Self {
        let imza = dosya_imzasi(&ayar_yolu);
        let (ayarlar, ayar_imza, ayar_okunamadi) = match yukle_ilk(&ayar_yolu) {
            // 1.1'den tasinirken dosya yeniden yazilir: imza okumadan sonra alinir.
            Ok(a) => (a, dosya_imzasi(&ayar_yolu), false),
            Err(e) => {
                log::error!("{e}; simdilik varsayilan ayarlarla calisiliyor");
                (Ayarlar::default(), imza, true)
            }
        };
        if let Some(ad) = &ayarlar.gpu_adi {
            gpu.sec(ad);
        }
        let gpu_adlari = gpu.adlar();
        log::info!("servis basladi, profil {}", ayarlar.aktif().ad);
        Servis {
            ayar_yolu,
            ayar_imza,
            ayar_okunamadi,
            son_ayar_kontrol: None,
            ayarlar,
            ac,
            gpu,
            gpu_adlari,
            gpu_olcum: None,
            cihaz: None,
            acma: GeriCekilme::yeni(GERI_CEKILME),
            saglam: false,
            askida: None,
            askiya_sira: 0,
            uyanis: None,
            son_adim: None,
            kontrolcu: Kontrolcu::yeni(YAVASLAMA, YENIDEN_GONDER),
            cakisma: CakismaIzleyici::yeni(),
            mod_gerekli: false,
            manuel_gerekli: false,
            ret: GeriCekilme::yeni(GERI_CEKILME),
            tutamaci_yenile: false,
            reddediyor: false,
            birakildi: false,
            auto_da: false,
            fan_rpm: None,
            okuma_hatasi: 0,
            hedef_rpm: None,
            fan_sifir_basi: None,
            isik_gerekli: false,
            isik_ret: GeriCekilme::yeni(ISIK_GERI_CEKILME),
            ekran_kapali: false,
            kasa_c: None,
            kasa_kopma: None,
            sonraki_kasa: None,
            kasa_okunamadi: false,
            synapse_acik: false,
            synapse_tekrar: None,
            carpisma: false,
            son_gunluk: [None; KONU_SAYISI],
            son_bildirim: [None; 5],
            bildirimler: Vec::new(),
            bitti: false,
        }
    }

    /// Istekleri isler; `tur` ise bir tam tur calistirir. Uretilen bildirimleri doner.
    fn adim(&mut self, simdi: Instant, istekler: Vec<Istek>, tur: bool) -> Vec<Bildirim> {
        // Istekler de donmadan sonraki ilk is olabilir: turda degil, her adimda bakilir.
        self.donma_kontrol(simdi);
        // Ayni grupta birden cok isik onizlemesi varsa sadece sonuncusu gonderilir.
        let son_onizleme = istekler.iter().rposition(|i| matches!(i, Istek::IsikOnizle(_)));
        for (n, i) in istekler.into_iter().enumerate() {
            if self.bitti {
                break;
            }
            if matches!(i, Istek::IsikOnizle(_)) && Some(n) != son_onizleme {
                continue;
            }
            self.istek(i, simdi);
        }
        if !self.bitti {
            if tur {
                self.tur(simdi);
            } else {
                self.kontrol_adimi(simdi, false);
            }
        }
        std::mem::take(&mut self.bildirimler)
    }

    fn tur(&mut self, simdi: Instant) {
        self.ayar_kontrol(simdi);
        if self.synapse_tekrar.is_some_and(|t| simdi >= t) {
            self.synapse_tekrar = None;
            log::info!("Synapse acildiktan sonra Manuel, hedef ve isik yeniden gonderiliyor");
            self.fani_yeniden_gonder();
            self.isik_iste();
        }
        self.gpu_olcum = self.gpu.oku();
        self.gpu_adlari = self.gpu.adlar();
        self.kontrol_adimi(simdi, true);
        self.bildirim_kontrol(simdi);
    }

    /// Surec bir sure durdurulduysa (Modern Standby) uyku ve uyanis sureleri bastan sayilir:
    /// uykudaki kisa calisma dilimlerinde kutuya dokunulmaz.
    fn donma_kontrol(&mut self, simdi: Instant) {
        let onceki = self.son_adim.replace(simdi);
        if onceki.is_some_and(|t| simdi.saturating_duration_since(t) > DONMA) {
            if self.askida.is_some() {
                self.askida = Some(simdi);
            }
            if self.uyanis.is_some() {
                self.uyanis = Some(simdi + UYANIS_BEKLE);
            }
        }
    }

    /// Baglanma (zamani geldiyse), okumalar, yazmalar ve cakisma karari.
    fn kontrol_adimi(&mut self, simdi: Instant, tur: bool) {
        if self.cihaz.is_none() && self.baglanma_zamani(simdi) {
            self.baglan(simdi);
        }
        if tur {
            self.olaylari_oku(simdi);
        }
        if std::mem::take(&mut self.mod_gerekli) {
            self.kontrol_modunu_onar(simdi);
        }
        self.kasa_oku(simdi);
        let mut hiz = self.fan_yaz(simdi);
        self.isik_yaz(simdi);
        // Isik reddi kontrol modunu geri getirdiyse Manuel ve devir de yeniden gerekir.
        if self.manuel_gerekli {
            hiz = self.fan_yaz(simdi).or(hiz);
        }
        // Once okuma (fan yeni hedefe ~4 sn gecikmeyle tepki verir, okuma eski hizi gosterir),
        // sonra yazma: izleyicinin rampa beklemesi bu okumadan hesaplanir.
        let karar = if tur || hiz.is_some() { self.fan_oku(simdi) } else { CakismaKarari::Yok };
        if let Some(h) = hiz {
            self.cakisma.hedef_gonderildi(h, simdi);
        }
        self.karar_isle(karar, simdi);
        if !self.reddediyor && self.ret.suruyor() && self.ret.gecen(simdi) >= RET_BANDI {
            log::warn!("kutu {} sn'dir fan komutlarini kabul etmiyor; denemeye devam ediliyor", RET_BANDI.as_secs());
            self.reddediyor = true;
        }
        if self.cihaz.as_mut().is_some_and(Cihaz::carpisma_al) {
            self.carpisma = true;
            if self.seyrek(Konu::Carpisma, simdi) {
                log::debug!("cevap eslesmedi: baska bir program ayni anda kutuyla konusuyor; tur kaydiriliyor");
            }
        }
    }

    // ------------------------------------------------------------ baglanti

    fn baglanma_zamani(&mut self, simdi: Instant) -> bool {
        if let Some(t) = self.askida {
            if simdi.saturating_duration_since(t) < ASKIDA_EN_COK {
                return false;
            }
            log::warn!("askiya alma sonrasi devam bildirimi gelmedi; yeniden baglaniliyor");
            self.askida = None;
        }
        if self.uyanis.is_some_and(|t| simdi < t) {
            return false;
        }
        self.uyanis = None;
        self.acma.hazir(simdi)
    }

    fn baglan(&mut self, simdi: Instant) {
        match (self.ac)() {
            Ok(t) => {
                if self.acma.sayi() <= 1 {
                    log::info!("kutu baglandi");
                }
                self.cihaz = Some(Cihaz::yeni(t));
                self.saglam = false;
                self.cakisma.sifirla();
                self.sonraki_kasa = None;
                if self.kasa_kopma.is_some_and(|k| simdi.saturating_duration_since(k) >= KASA_SAKLA) {
                    self.kasa_unut();
                }
                if self.birakildi {
                    if self.acma.sayi() <= 1 {
                        log::info!("Synapse fani yonetiyor; yeni baglantida yonetim alinmiyor");
                    }
                } else {
                    self.mod_gerekli = true;
                    self.fani_yeniden_gonder();
                    self.isik_iste();
                }
            }
            Err(e) => {
                if self.acma.sayi() <= 1 {
                    log::info!("kutu acilamadi: {e}");
                }
                self.acma.basarisiz(simdi);
            }
        }
    }

    /// Kutuya artik ulasilamiyor (tasima hatasi): tutamaci birakir, yeniden acmayi planlar.
    fn koptu(&mut self, e: &CihazHata, ne: &str, simdi: Instant) {
        if self.saglam {
            log::warn!("{ne} basarisiz ({e}); kutu baglantisi koptu, yeniden acilacak");
            if self.ayarlar.bildirimler.baglanti {
                self.bildir(Bildirim::BaglantiKoptu, simdi);
            }
        } else if self.acma.sayi() <= 1 {
            log::warn!("{ne} basarisiz ({e}); kutu yeniden acilacak");
        }
        self.baglantiyi_kapat(simdi);
        self.acma.basarisiz(simdi);
    }

    /// Tutamaci ve bu baglantiya ait durumu birakir.
    fn baglantiyi_kapat(&mut self, simdi: Instant) {
        self.cihaz = None;
        self.saglam = false;
        self.ret.sifirla();
        self.reddediyor = false;
        self.fan_rpm = None;
        self.okuma_hatasi = 0;
        self.hedef_rpm = None;
        self.fan_sifir_basi = None;
        if self.kasa_c.is_some() {
            self.kasa_kopma.get_or_insert(simdi);
        }
    }

    /// Baglanti kesilmeden tutamaci yeniler; acilamazsa kopma sayilir (false).
    fn tutamaci_yenile(&mut self, simdi: Instant) -> bool {
        match (self.ac)() {
            Ok(t) => {
                self.cihaz = Some(Cihaz::yeni(t));
                true
            }
            Err(e) => {
                self.koptu(&e, "yeniden acma", simdi);
                false
            }
        }
    }

    fn saglam_isaretle(&mut self) {
        self.saglam = true;
        self.acma.sifirla();
    }

    // ------------------------------------------------------------ okuma

    fn olaylari_oku(&mut self, simdi: Instant) {
        let basla = Instant::now();
        for _ in 0..OLAY_EN_COK {
            let kalan = OLAY_BEKLE.saturating_sub(basla.elapsed());
            // Negatif ms gercek kutuda sonsuza dek bekler: en az 1.
            let ms = i32::try_from(kalan.as_millis()).unwrap_or(i32::MAX).max(1);
            let Some(c) = self.cihaz.as_mut() else { return };
            match c.kasa_olayi_bekle(ms) {
                Ok(Some(t)) => self.kasa_geldi(t),
                Ok(None) => break,
                Err(e) => return self.koptu(&e, "olay okuma", simdi),
            }
            if kalan.is_zero() {
                break;
            }
        }
    }

    /// Kasa sicakligini baglaninca ve `KASA_OKUMA`da bir sorar. Kutu cevap vermezse
    /// sadece olaylar kullanilir; baglanti ya da fan yonetimi etkilenmez.
    fn kasa_oku(&mut self, simdi: Instant) {
        if self.sonraki_kasa.is_some_and(|t| simdi < t) {
            return;
        }
        let Some(c) = self.cihaz.as_mut() else { return };
        self.sonraki_kasa = Some(simdi + KASA_OKUMA);
        let neden = match c.kasa_oku() {
            Ok(Some(t)) => {
                self.kasa_okunamadi = false;
                return self.kasa_geldi(t);
            }
            Ok(None) => "gecersiz cevap".to_string(),
            Err(e) if e.koptu() => return self.koptu(&e, "kasa sicakligi okuma", simdi),
            Err(e) => e.to_string(),
        };
        if !std::mem::replace(&mut self.kasa_okunamadi, true) {
            log::warn!("kasa sicakligi okunamadi ({neden}); degisim olaylari bekleniyor");
        }
    }

    fn kasa_geldi(&mut self, t: u8) {
        if self.kasa_c.is_none() {
            log::info!("kasa sicakligi geldi: {t} C");
        }
        self.kasa_c = Some(f32::from(t));
        self.kasa_kopma = None;
    }

    fn kasa_unut(&mut self) {
        self.kasa_c = None;
        self.kasa_kopma = None;
    }

    /// Gecerli kasa sicakligi. Son deger kisa kopmalarda saklanir ama baglanti yokken verilmez.
    fn kasa(&self) -> Option<f32> {
        self.cihaz.as_ref().and(self.kasa_c)
    }

    fn fan_oku(&mut self, simdi: Instant) -> CakismaKarari {
        let Some(c) = self.cihaz.as_mut() else { return CakismaKarari::Yok };
        match c.fan_oku() {
            Ok(rpm) => {
                self.okuma_hatasi = 0;
                self.fan_rpm = Some(rpm);
                // Okuma, yazmalar reddedilirken de calisir: tek basina saglamlik kaniti degil.
                if !self.ret.suruyor() {
                    self.saglam_isaretle();
                }
                if self.birakildi || self.reddediyor {
                    return CakismaKarari::Yok;
                }
                self.cakisma.okuma(rpm, simdi, self.synapse_acik)
            }
            Err(e) if e.koptu() => {
                self.koptu(&e, "fan okuma", simdi);
                CakismaKarari::Yok
            }
            Err(e) => {
                self.okuma_hatasi += 1;
                if self.seyrek(Konu::DevirOkuma, simdi) {
                    log::warn!("fan devri okunamadi: {e}");
                }
                if self.okuma_hatasi >= 3 {
                    self.fan_rpm = None;
                }
                // Ret surerken tutamaci zaten yazma denemeleri yeniler.
                if self.okuma_hatasi.is_multiple_of(10) && !self.ret.suruyor() {
                    self.tutamaci_yenile(simdi);
                }
                CakismaKarari::Yok
            }
        }
    }

    // ------------------------------------------------------------ yazma

    fn hedef(&self) -> u16 {
        let s = Sicakliklar::gpu_ile(self.kasa(), self.gpu_olcum.as_ref());
        hedef_hesapla(self.ayarlar.aktif(), &s, self.ayarlar.gonderim_sinirlari(), self.ayarlar.yedek_rpm)
    }

    /// Sonraki yazmada Manuel mod ve hedef devir mutlaka gonderilir.
    fn fani_yeniden_gonder(&mut self) {
        self.manuel_gerekli = true;
        self.kontrolcu.zorla();
    }

    /// Kutu kontrol modundan cikmissa (uyku) geri alir. Mod degistiyse true: kutu o sirada
    /// yazmalari reddettigi icin Manuel ve devir yeniden gonderilir.
    fn kontrol_modunu_onar(&mut self, simdi: Instant) -> bool {
        let Some(c) = self.cihaz.as_mut() else { return false };
        let sonuc = c.kontrol_modunu_sagla();
        let okunan = c.son_mod().map_or("okunamadi".into(), |m| format!("0x{m:02x}"));
        match sonuc {
            Ok(false) => false,
            Ok(true) => {
                if self.seyrek(Konu::KontrolModu, simdi) {
                    log::info!("kutu kontrol modunda degildi (mod {okunan}); kontrol moduna alindi");
                }
                self.fani_yeniden_gonder();
                true
            }
            Err(e) => {
                if self.seyrek(Konu::KontrolHatasi, simdi) {
                    log::warn!("kutu kontrol moduna alinamadi (mod {okunan}): {e}");
                }
                false
            }
        }
    }

    /// Bekleyen Manuel mod ve hedef devir; kabul edilen devri doner. Kutu reddederse once
    /// kontrol modu onarilir, olmazsa giderek seyrek ama sonsuza dek denenir.
    fn fan_yaz(&mut self, simdi: Instant) -> Option<u16> {
        if self.cihaz.is_none() || !self.ret.hazir(simdi) {
            return None;
        }
        if self.birakildi {
            if !self.auto_da {
                self.auto_borcunu_ode(simdi);
            }
            return None;
        }
        let mut onarildi = false;
        if std::mem::take(&mut self.tutamaci_yenile) {
            if !self.tutamaci_yenile(simdi) {
                return None;
            }
            self.kontrol_modunu_onar(simdi);
            onarildi = true;
        }
        let mut sonuc = self.fan_komutlari(simdi);
        if matches!(&sonuc, Err(e) if e.reddedildi()) && !onarildi && self.kontrol_modunu_onar(simdi) {
            sonuc = self.fan_komutlari(simdi);
        }
        match sonuc {
            Ok((yazildi, hiz)) => {
                if yazildi {
                    self.kabul_edildi(simdi);
                }
                hiz
            }
            Err(e) if e.koptu() => {
                self.koptu(&e, "fan komutu", simdi);
                None
            }
            Err(e) => {
                self.fani_yeniden_gonder();
                self.ret_say(&e, "fan komutu", simdi);
                None
            }
        }
    }

    /// Doner: (bir sey yazildi mi, gonderilen devir). Manuel reddedilse de devir denenir:
    /// kutu devri Auto modda da uyguluyor.
    fn fan_komutlari(&mut self, simdi: Instant) -> Result<(bool, Option<u16>), CihazHata> {
        let mut yazildi = false;
        let mut hata = None;
        if self.manuel_gerekli {
            self.auto_da = false;
            match self.gonder(Komut::FanModu(FanModu::Manuel)) {
                Ok(()) => {
                    self.manuel_gerekli = false;
                    yazildi = true;
                }
                Err(e) if e.koptu() => return Err(e),
                Err(e) => hata = Some(e),
            }
        }
        let hiz = self.kontrolcu.tur(self.hedef(), simdi);
        if let Some(h) = hiz {
            self.auto_da = false;
            match self.gonder(Komut::fan_hiz(h)) {
                Ok(()) => {
                    self.hedef_rpm = Some(h);
                    yazildi = true;
                }
                Err(e) => return Err(hata.unwrap_or(e)),
            }
        }
        hata.map_or(Ok((yazildi, hiz)), Err)
    }

    fn gonder(&mut self, k: Komut) -> Result<(), CihazHata> {
        self.cihaz.as_mut().ok_or(CihazHata::Bulunamadi)?.gonder(k).map(|_| ())
    }

    fn ret_say(&mut self, e: &CihazHata, ne: &str, simdi: Instant) {
        if self.seyrek(Konu::Ret, simdi) {
            log::warn!("{ne} kabul edilmedi ({e}); yeniden denenecek (deneme {})", self.ret.sayi() + 1);
        }
        self.tutamaci_yenile = e.reddedildi();
        self.ret.basarisiz(simdi);
    }

    fn kabul_edildi(&mut self, simdi: Instant) {
        if std::mem::take(&mut self.reddediyor) {
            log::info!("kutu {} sn sonra komutlari yeniden kabul etti", self.ret.gecen(simdi).as_secs());
            self.cakisma.yeniden_basla(self.fan_rpm, simdi);
        }
        self.ret.sifirla();
        self.saglam_isaretle();
    }

    /// Sonraki adimda isik gonderilir (onceki ret beklemesi iptal).
    fn isik_iste(&mut self) {
        self.isik_gerekli = true;
        self.isik_ret.sifirla();
    }

    /// Bekleyen isik ayari. Ret baglantiyi ya da fani etkilemez; ayri araliklarla denenir.
    fn isik_yaz(&mut self, simdi: Instant) {
        if !self.isik_gerekli || self.birakildi || self.cihaz.is_none() || !self.isik_ret.hazir(simdi) {
            return;
        }
        match self.isik_gonder(&isik_komutlari(&self.ayarlar.isik, self.ekran_kapali), simdi) {
            Ok(()) => {
                self.isik_gerekli = false;
                self.isik_ret.sifirla();
            }
            Err(e) if e.koptu() => self.koptu(&e, "isik komutu", simdi),
            Err(e) => {
                if !self.isik_ret.suruyor() {
                    log::warn!("isik komutu kabul edilmedi ({e}); ayrica yeniden denenecek");
                }
                self.isik_ret.basarisiz(simdi);
            }
        }
    }

    fn isik_gonder(&mut self, komutlar: &[Komut], simdi: Instant) -> Result<(), CihazHata> {
        let hepsi = |s: &mut Self| komutlar.iter().try_for_each(|k| s.gonder(*k));
        match hepsi(self) {
            Err(e) if e.reddedildi() && self.kontrol_modunu_onar(simdi) => hepsi(self),
            sonuc => sonuc,
        }
    }

    // ------------------------------------------------------------ cakisma

    fn karar_isle(&mut self, k: CakismaKarari, simdi: Instant) {
        match k {
            CakismaKarari::Yok => {}
            CakismaKarari::GeriAl => {
                if self.seyrek(Konu::Sapma, simdi) {
                    log::warn!(
                        "fan hedefinden uzak (okunan {:?}, hedef {:?}); Manuel ve hedef yeniden gonderiliyor",
                        self.fan_rpm,
                        self.hedef_rpm
                    );
                }
                self.fani_yeniden_gonder();
                if let Some(h) = self.fan_yaz(simdi) {
                    self.cakisma.hedef_gonderildi(h, simdi);
                }
            }
            CakismaKarari::Birak => self.birak(simdi),
        }
    }

    /// Synapse fani yonetiyor: kutuyu Auto'ya birak, yazmayi kes (okuma surer).
    fn birak(&mut self, simdi: Instant) {
        log::warn!("Synapse fani yonetiyor; yazma birakiliyor");
        self.birakildi = true;
        self.hedef_rpm = None;
        self.auto_borcunu_ode(simdi);
        if self.ayarlar.bildirimler.synapse {
            self.bildir(Bildirim::SynapseYonetiyor, simdi);
        }
    }

    /// Birakilan fan bizim Manuel devrimizde kalmasin: Auto bir kez kabul edilene kadar denenir.
    fn auto_borcunu_ode(&mut self, simdi: Instant) {
        match self.birakmayi_dene(Birakma::Auto) {
            Ok(()) => {
                log::info!("fan Synapse'e birakildi; kutu Auto modda");
                self.kabul_edildi(simdi);
            }
            Err(e) if self.cihaz.is_none() => self.koptu(&e, "Auto moda birakma", simdi),
            Err(e) => {
                self.ret_say(&e, "Auto moda birakma", simdi);
                // Birakma her denemede kontrol modunu kendisi onarir; ayrica yenilenmez.
                self.tutamaci_yenile = false;
            }
        }
    }

    /// `Birak`tan sonra yonetimi geri al: Manuel + devir + isik yeniden.
    fn yonetimi_geri_al(&mut self) {
        if !self.birakildi {
            return;
        }
        log::info!("fan yonetimi geri aliniyor");
        self.birakildi = false;
        self.cakisma.sifirla();
        self.ret.sifirla();
        self.reddediyor = false;
        self.mod_gerekli = true;
        self.fani_yeniden_gonder();
        self.isik_iste();
    }

    // ------------------------------------------------------------ fani birakma

    /// Fani birakmanin tek yolu (cikis, askiya alma, panik; cakismada `auto_borcunu_ode`).
    /// Sonucu gunluge yazar; birakilamadiysa false.
    fn kutuyu_birak(&mut self, nasil: Birakma, neden: &str) -> bool {
        if nasil == Birakma::Auto && self.auto_da {
            log::info!("{neden}: kutu zaten Auto modda");
            return true;
        }
        match self.birakmayi_dene(nasil) {
            Ok(()) => {
                log::info!("{neden}: fan birakildi ({nasil:?})");
                return true;
            }
            Err(e) => log::warn!("{neden}: fan BIRAKILAMADI ({nasil:?}): {e}"),
        }
        // Sabit devir kabul edilmediyse fan eski devrinde kilitli kalmasin.
        if nasil != Birakma::Auto && self.birak_bir_kez(Birakma::Auto).is_ok() {
            log::info!("{neden}: sabit devir yerine kutu Auto modda birakildi");
            return true;
        }
        false
    }

    /// En fazla `BIRAK_DENEME` kez, toplam `BIRAK_BUTCE` icinde (Windows uyku ve kapanista
    /// ancak kabugun bekledigi kadar bekler).
    fn birakmayi_dene(&mut self, nasil: Birakma) -> Result<(), CihazHata> {
        let basla = Instant::now();
        let mut sonuc = self.birak_bir_kez(nasil);
        for _ in 1..BIRAK_DENEME {
            if sonuc.is_ok() || basla.elapsed() >= BIRAK_BUTCE {
                break;
            }
            uyu(BIRAK_ARASI);
            sonuc = self.birak_bir_kez(nasil);
        }
        sonuc
    }

    /// Tutamac yoksa kutuyu acar. Kutu reddederse kontrol moduna alip bir kez daha gonderir.
    fn birak_bir_kez(&mut self, nasil: Birakma) -> Result<(), CihazHata> {
        let mut c = match self.cihaz.take() {
            Some(c) => c,
            None => Cihaz::yeni((self.ac)()?),
        };
        let gonder = |c: &mut Cihaz| match nasil {
            Birakma::Auto => c.gonder_tek(Komut::FanModu(FanModu::Auto)),
            Birakma::Sabit(rpm) => {
                c.gonder_tek(Komut::FanModu(FanModu::Manuel))?;
                c.gonder_tek(Komut::fan_hiz(rpm))
            }
        };
        self.auto_da = false;
        let mut sonuc = gonder(&mut c);
        if matches!(&sonuc, Err(e) if e.reddedildi()) && c.kontrol_modunu_sagla().unwrap_or(false) {
            sonuc = gonder(&mut c);
        }
        // Tasima hatasinda tutamac atilir: sonraki deneme kutuyu yeniden acar.
        if !matches!(&sonuc, Err(e) if e.koptu()) {
            self.cihaz = Some(c);
        }
        sonuc?;
        self.auto_da = nasil == Birakma::Auto;
        Ok(())
    }

    // ------------------------------------------------------------ istekler

    fn istek(&mut self, i: Istek, simdi: Instant) {
        match i {
            Istek::AyarlarDegisti(a) => {
                self.ayarlar_uygula(a);
                self.ayar_imza = dosya_imzasi(&self.ayar_yolu);
                self.ayar_okunamadi = false; // kabuk dosyayi okuyabildi ve kaydetti
            }
            Istek::IsikOnizle(isik) => {
                if self.cihaz.is_some()
                    && !self.birakildi
                    && let Err(e) = self.isik_gonder(&isik_komutlari(&isik, self.ekran_kapali), simdi)
                    && e.koptu()
                {
                    self.koptu(&e, "isik onizleme", simdi);
                }
            }
            Istek::TekrarDene => {
                self.yonetimi_geri_al();
                if self.cihaz.is_none() {
                    self.acma.sifirla();
                }
            }
            Istek::GucAskiya => {
                self.kutuyu_birak(Birakma::Auto, "askiya alma");
                self.baglantiyi_kapat(simdi);
                self.kasa_unut();
                self.askida = Some(simdi);
                self.uyanis = None;
                self.askiya_sira = self.askiya_sira.wrapping_add(1);
            }
            Istek::GucDevam => {
                log::info!("uyanis: kutu {} sn sonra yeniden acilacak", UYANIS_BEKLE.as_secs());
                // Tutamac bayatlamis olabilir. Kisa uyanislarda (Modern Standby) kutu Auto'da
                // kalsin diye hemen acilmaz.
                self.baglantiyi_kapat(simdi);
                self.kasa_unut();
                self.askida = None;
                self.uyanis = Some(simdi + UYANIS_BEKLE);
                self.acma.sifirla();
                self.son_gunluk = [None; KONU_SAYISI]; // her uyanis gunlukte gorunsun
            }
            Istek::EkranKapali(b) => {
                self.ekran_kapali = b;
                self.isik_iste();
            }
            Istek::SynapseAcildi => {
                log::info!("Synapse acildi");
                self.synapse_acik = true;
                self.synapse_tekrar = Some(simdi + SYNAPSE_TEKRAR);
            }
            Istek::SynapseKapandi => {
                log::info!("Synapse kapandi");
                self.synapse_acik = false;
                self.synapse_tekrar = None;
                self.yonetimi_geri_al();
            }
            Istek::Cikis => {
                let nasil = match self.ayarlar.cikis {
                    CikisDavranisi::Sabit { rpm } if !self.birakildi => {
                        let (alt, ust) = self.ayarlar.gonderim_sinirlari();
                        Birakma::Sabit(rpm.clamp(alt, ust))
                    }
                    _ => Birakma::Auto,
                };
                self.kutuyu_birak(nasil, "cikis");
                self.cihaz = None;
                self.bitti = true;
            }
        }
    }

    // ------------------------------------------------------------ ayarlar

    fn ayarlar_uygula(&mut self, yeni: Ayarlar) {
        let eski = std::mem::replace(&mut self.ayarlar, yeni);
        let a = &self.ayarlar;
        if a.gpu_adi != eski.gpu_adi {
            // None: otomatik secim (bos ad hatirlanan adi unutturur)
            self.gpu.sec(a.gpu_adi.as_deref().unwrap_or(""));
            self.gpu_adlari = self.gpu.adlar();
        }
        let isik_degisti = a.isik != eski.isik;
        if a.aktif() != eski.aktif()
            || a.gonderim_sinirlari() != eski.gonderim_sinirlari()
            || a.yedek_rpm != eski.yedek_rpm
        {
            log::info!("profil ya da fan sinirlari degisti (profil {})", a.aktif().ad);
            self.kontrolcu.zorla();
        }
        if isik_degisti {
            self.isik_iste();
        }
    }

    fn ayar_kontrol(&mut self, simdi: Instant) {
        if self.son_ayar_kontrol.is_some_and(|t| simdi.saturating_duration_since(t) < AYAR_KONTROL) {
            return;
        }
        self.son_ayar_kontrol = Some(simdi);
        let imza = dosya_imzasi(&self.ayar_yolu);
        if !self.ayar_okunamadi && (imza.is_none() || imza == self.ayar_imza) {
            return;
        }
        // Imza okumadan ONCE alinir: okuma sirasinda dosya yine degisirse sonraki kontrol yakalar.
        self.ayar_imza = imza;
        match yukle_dene(&self.ayar_yolu) {
            Ok(a) => {
                log::info!("ayar dosyasi yeniden yuklendi");
                self.ayar_okunamadi = false;
                self.ayarlar_uygula(a);
            }
            // Baska bir program dosyayi kilitlemis olabilir: okunana kadar 5 sn'de bir denenir.
            Err(e @ YuklemeHatasi::Okunamadi(_)) => {
                if !std::mem::replace(&mut self.ayar_okunamadi, true) {
                    log::warn!("{e}; mevcut ayarlar korunuyor, yeniden denenecek");
                }
            }
            // Yarim yazilmis, bozuk ya da silinmis dosya: bellekteki ayarlar korunur.
            Err(e) => {
                self.ayar_okunamadi = false;
                log::warn!("{e}; mevcut ayarlar korunuyor");
            }
        }
    }

    // ------------------------------------------------------------ bildirimler ve durum

    /// Profilin GPU sensoru; yoksa cekirdek.
    fn secili_gpu_c(&self) -> Option<f32> {
        let g = self.gpu_olcum.as_ref()?;
        let v = match self.ayarlar.aktif().gpu_sensor {
            GpuSensor::Cekirdek => g.cekirdek_c,
            GpuSensor::HotSpot => g.hotspot_c.or(g.cekirdek_c),
            GpuSensor::Bellek => g.bellek_c.or(g.cekirdek_c),
        };
        v.filter(|c| c.is_finite())
    }

    fn bildirim_kontrol(&mut self, simdi: Instant) {
        let b = self.ayarlar.bildirimler.clone();
        if let (Some(esik), Some(c)) = (b.kasa_esik, self.kasa())
            && c >= esik as f32
        {
            self.bildir(Bildirim::KasaEsik(derece(c)), simdi);
        }
        if let (Some(esik), Some(c)) = (b.gpu_esik, self.secili_gpu_c())
            && c >= esik as f32
        {
            self.bildir(Bildirim::GpuEsik(derece(c)), simdi);
        }
        // Kutu komutlari reddederken de: duran fan o zaman daha da onemli.
        let durdu = !self.birakildi && (self.hedef_rpm.is_some() || self.ret.suruyor()) && self.fan_rpm == Some(0);
        if durdu {
            let basi = *self.fan_sifir_basi.get_or_insert(simdi);
            if simdi.saturating_duration_since(basi) >= FAN_DURDU_SURESI && b.fan_durdu {
                self.bildir(Bildirim::FanDurdu, simdi);
            }
        } else {
            self.fan_sifir_basi = None;
        }
    }

    /// Ayni tur bildirim 5 dakikada en fazla bir kez. Gunluge gosterilirken kabuk yazar.
    fn bildir(&mut self, b: Bildirim, simdi: Instant) {
        let son = &mut self.son_bildirim[b.tur()];
        if son.is_some_and(|t| simdi.saturating_duration_since(t) < BILDIRIM_ARASI) {
            return;
        }
        *son = Some(simdi);
        self.bildirimler.push(b);
    }

    /// Bu konuda simdi gunluge yazilsin mi? (konu basina `GUNLUK_ARASI`nda bir)
    fn seyrek(&mut self, konu: Konu, simdi: Instant) -> bool {
        let son = &mut self.son_gunluk[konu as usize];
        let yaz = son.is_none_or(|t| simdi.saturating_duration_since(t) >= GUNLUK_ARASI);
        if yaz {
            *son = Some(simdi);
        }
        yaz
    }

    /// Son sorudan beri cevap carpismasi oldu mu?
    fn faz_al(&mut self) -> bool {
        std::mem::take(&mut self.carpisma)
    }

    /// `adim` panikledikten sonra: kutuyu mumkunse Auto'ya birak ve cihazi kapat.
    fn panik_sonrasi(&mut self) {
        let sonuc = std::panic::catch_unwind(AssertUnwindSafe(|| self.kutuyu_birak(Birakma::Auto, "panik")));
        if sonuc.is_err() {
            log::error!("panik: fan birakilirken yeniden panik");
        }
        self.cihaz = None;
        self.bitti = true;
    }

    fn ozet(&self) -> DurumOzeti {
        let bagli = self.cihaz.is_some();
        let bekliyor = self.askida.is_some() || self.uyanis.is_some();
        let synapse = if self.birakildi {
            SynapseDurumu::Yonetiyor
        } else if self.synapse_acik {
            SynapseDurumu::AcikKarismiyor
        } else {
            SynapseDurumu::Kapali
        };
        let mut bantlar = Vec::new();
        if !bagli && !bekliyor {
            bantlar.push(Bant::KutuYok);
        }
        if self.reddediyor {
            bantlar.push(Bant::KutuReddediyor);
        }
        match synapse {
            SynapseDurumu::Yonetiyor => bantlar.push(Bant::SynapseYonetiyor),
            SynapseDurumu::AcikKarismiyor => bantlar.push(Bant::SynapseBilgi),
            SynapseDurumu::Kapali => {}
        }
        if bagli && self.kasa_c.is_none() {
            bantlar.push(Bant::KasaBekleniyor);
        }
        if self.gpu_olcum.is_none() {
            bantlar.push(Bant::GpuYok);
        }
        DurumOzeti {
            bagli,
            bekliyor,
            askiya_sira: self.askiya_sira,
            synapse,
            kasa_c: self.kasa(),
            gpu: self.gpu_olcum.clone(),
            gpu_adlari: self.gpu_adlari.clone(),
            fan_rpm: self.fan_rpm,
            hedef_rpm: if self.birakildi || self.reddediyor { None } else { self.hedef_rpm },
            aktif_profil: self.ayarlar.aktif().ad.clone(),
            bantlar,
        }
    }
}

/// Servisi baslatir (bir tokio calisma zamani icinden cagrilmali).
///
/// Ayarlari `ayar_yolu`'ndan kendisi yukler ve 5 sn'de bir dosyanin degisip
/// degismedigine bakar; dosyayi hic yazmaz. `bitti` normal cikista `Ok(())`, servis
/// adimi paniklerse (kutu once Auto'ya alinir) panik `JoinError` ile biter.
pub fn servis_baslat(ayar_yolu: PathBuf, ac: Acici, gpu: Box<dyn GpuOkuyucu>) -> ServisTutamaci {
    let servis = Servis::yeni(ayar_yolu, ac, gpu);
    let (istek, istek_rx) = mpsc::channel(32);
    let (durum_tx, durum) = watch::channel(servis.ozet());
    let (bildirim, _) = broadcast::channel(16);
    let bitti = tokio::spawn(dongu(servis, istek_rx, durum_tx, bildirim.clone()));
    ServisTutamaci { istek, durum, bildirim, bitti }
}

async fn dongu(
    mut servis: Servis,
    mut rx: mpsc::Receiver<Istek>,
    durum: watch::Sender<DurumOzeti>,
    bildirim: broadcast::Sender<Bildirim>,
) {
    let mut sonraki_tur = tokio::time::Instant::now();
    loop {
        let mut istekler = Vec::new();
        let mut tur = false;
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(sonraki_tur) => tur = true,
            // Tum gondericiler kapandiysa uygulama gidiyor demektir: cikis gibi davran.
            i = rx.recv() => istekler.push(i.unwrap_or(Istek::Cikis)),
        }
        while let Ok(i) = rx.try_recv() {
            istekler.push(i);
        }
        let simdi = tokio::time::Instant::now().into_std();
        let sonuc = tokio::task::spawn_blocking(move || {
            let b = std::panic::catch_unwind(AssertUnwindSafe(|| servis.adim(simdi, istekler, tur)));
            if b.is_err() {
                servis.panik_sonrasi();
            }
            (servis, b)
        })
        .await;
        let (s, b) = match sonuc {
            Ok(x) => x,
            Err(e) => {
                // catch_unwind'a ragmen gorev kaybolduysa (iptal): servis yok.
                log::error!("servis adimi kayboldu: {e}");
                return;
            }
        };
        servis = s;
        let bildirimler = match b {
            Ok(b) => b,
            Err(panik) => {
                log::error!("servis adimi panikledi, servis durdu");
                let ozet = servis.ozet();
                durum.send_replace(ozet);
                std::panic::resume_unwind(panik);
            }
        };
        let ozet = servis.ozet();
        durum.send_if_modified(|d| {
            if *d == ozet {
                false
            } else {
                *d = ozet;
                true
            }
        });
        for b in bildirimler {
            let _ = bildirim.send(b);
        }
        if servis.bitti {
            log::info!("servis bitti");
            return;
        }
        if tur {
            sonraki_tur += TUR;
            if servis.faz_al() {
                sonraki_tur += FAZ_KAYMASI;
            }
            let su_an = tokio::time::Instant::now();
            if sonraki_tur < su_an {
                sonraki_tur = su_an;
            }
        }
    }
}

#[cfg(test)]
#[path = "servis_dayaniklilik.rs"]
mod dayaniklilik;

#[cfg(test)]
mod testler {
    use super::*;
    use crate::ayarlar::CikisDavranisi;
    use crate::cerceve::{FanModu, Komut};
    use crate::cihaz::sahte::SahteKutu;
    use crate::isik::isik_komutlari;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::time::Instant as TInstant;

    /// Ilk acilis sihirbazi bitmis varsayilan ayarlar (Noctua sinirlari gecerli).
    fn tamam() -> Ayarlar {
        Ayarlar { sihirbaz_tamam: true, ..Default::default() }
    }

    /// Okumalar haric gonderilen komutlar.
    fn yazmalar(k: &[Komut]) -> Vec<Komut> {
        k.iter().copied().filter(|k| k.sinif_komut().1 & 0x80 == 0).collect()
    }

    #[derive(Clone, Default)]
    struct SahteGpu(Arc<Mutex<Option<GpuOlcum>>>);

    impl GpuOkuyucu for SahteGpu {
        fn oku(&mut self) -> Option<GpuOlcum> {
            self.0.lock().unwrap().clone()
        }
        fn adlar(&self) -> Vec<String> {
            vec!["Sahte GPU".into()]
        }
        fn sec(&mut self, _ad: &str) {}
    }

    fn hotspot(c: f32) -> GpuOlcum {
        GpuOlcum { ad: "Sahte GPU".into(), hotspot_c: Some(c), ..Default::default() }
    }

    struct Duzen {
        tut: ServisTutamaci,
        takili: Arc<Mutex<Option<SahteKutu>>>,
        ac_zamanlari: Arc<Mutex<Vec<TInstant>>>,
        t0: TInstant,
        yol: PathBuf,
        _dizin: tempfile::TempDir,
    }

    impl Duzen {
        async fn bekle(&self, sn: f64) {
            tokio::time::sleep_until(self.t0 + Duration::from_secs_f64(sn)).await;
        }
        fn durum(&self) -> DurumOzeti {
            self.tut.durum.borrow().clone()
        }
        async fn gonder(&self, i: Istek) {
            assert!(self.tut.istek.send(i).await.is_ok(), "servis kapali");
        }
        /// `ac` cagri zamanlari, t0'dan saniye olarak.
        fn ac_sn(&self) -> Vec<f64> {
            self.ac_zamanlari.lock().unwrap().iter().map(|t| (*t - self.t0).as_secs_f64()).collect()
        }
    }

    fn kur(ayar: Ayarlar, kutu: Option<SahteKutu>, gpu: Option<GpuOlcum>) -> Duzen {
        kur_gpu(ayar, kutu, Box::new(SahteGpu(Arc::new(Mutex::new(gpu)))))
    }

    fn kur_gpu(ayar: Ayarlar, kutu: Option<SahteKutu>, gpu: Box<dyn GpuOkuyucu>) -> Duzen {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("ayarlar.json");
        ayar.kaydet(&yol).unwrap();
        let takili = Arc::new(Mutex::new(kutu));
        let ac_zamanlari = Arc::new(Mutex::new(Vec::new()));
        let (t2, z2) = (takili.clone(), ac_zamanlari.clone());
        let ac: Acici = Box::new(move || {
            z2.lock().unwrap().push(TInstant::now());
            match t2.lock().unwrap().clone() {
                Some(k) => Ok(Box::new(k) as Box<dyn HidTasima>),
                None => Err(CihazHata::Bulunamadi),
            }
        });
        let t0 = TInstant::now();
        let tut = servis_baslat(yol.clone(), ac, gpu);
        Duzen { tut, takili, ac_zamanlari, t0, yol, _dizin: dizin }
    }

    fn isik_mi(k: &Komut) -> bool {
        matches!(k, Komut::IsikEfekt(_) | Komut::LedAc | Komut::IsikParlaklik(_))
    }

    fn fan_yazma_mi(k: &Komut) -> bool {
        matches!(k, Komut::FanHizAyarla(_))
    }

    #[tokio::test(start_paused = true)]
    async fn baglaninca_once_manuel_sonra_hiz() {
        let kutu = SahteKutu::yeni();
        kutu.rpm_ayarla(1000);
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(0.5).await;
        assert_eq!(kutu.gonderilenler()[0], Komut::CihazModuOku, "once cihaz modu");
        let k = yazmalar(&kutu.gonderilenler());
        assert_eq!(k.len(), 5, "{k:?}");
        assert_eq!(k[0], Komut::FanModu(FanModu::Manuel));
        assert_eq!(k[1], Komut::fan_hiz(1000));
        assert_eq!(&k[2..5], &isik_komutlari(&IsikAyari::default(), false)[..]);
        assert_eq!(kutu.fan_modu(), Some(FanModu::Manuel));
        let s = d.durum();
        assert!(s.bagli);
        assert_eq!(s.hedef_rpm, Some(1000));
        assert_eq!(s.fan_rpm, Some(1000));
        assert_eq!(s.aktif_profil, "Dengeli");
        assert!(!s.bantlar.contains(&Bant::KutuYok));
        assert!(s.bantlar.contains(&Bant::KasaBekleniyor));
        assert!(s.bantlar.contains(&Bant::GpuYok));
    }

    #[tokio::test(start_paused = true)]
    async fn askiya_alininca_auto() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(2.5).await;
        d.gonder(Istek::GucAskiya).await;
        d.bekle(3.0).await;
        let k = kutu.gonderilenler();
        assert_eq!(k.last(), Some(&Komut::FanModu(FanModu::Auto)));
        assert_eq!(kutu.fan_modu(), Some(FanModu::Auto));
        assert!(!d.durum().bagli);
        // askidayken yeniden baglanmaz, komut gondermez
        let n = k.len();
        d.bekle(15.0).await;
        assert_eq!(kutu.gonderilenler().len(), n);
        assert_eq!(d.ac_sn(), vec![0.0]);
        // uyanis: 5 sn sonra yeniden acilir, Manuel + devir
        d.gonder(Istek::GucDevam).await;
        d.bekle(19.9).await;
        assert_eq!(d.ac_sn(), vec![0.0]);
        d.bekle(21.2).await;
        assert_eq!(d.ac_sn().len(), 2);
        let yeni = yazmalar(&kutu.gonderilenler()[n..]);
        assert_eq!(yeni[0], Komut::FanModu(FanModu::Manuel));
        assert!(fan_yazma_mi(&yeni[1]), "{yeni:?}");
        assert!(d.durum().bagli);
    }

    #[tokio::test(start_paused = true)]
    async fn cikis_kutuya_birak_auto() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), Some(hotspot(65.0)));
        d.bekle(2.5).await;
        d.gonder(Istek::Cikis).await;
        tokio::time::timeout(Duration::from_secs(5), d.tut.bitti).await.expect("servis bitmedi").unwrap();
        assert_eq!(kutu.gonderilenler().last(), Some(&Komut::FanModu(FanModu::Auto)));
        assert_eq!(kutu.fan_modu(), Some(FanModu::Auto));
    }

    #[tokio::test(start_paused = true)]
    async fn cikis_sabit_1000() {
        let kutu = SahteKutu::yeni();
        let ayar = Ayarlar { cikis: CikisDavranisi::Sabit { rpm: 1000 }, ..tamam() };
        let d = kur(ayar, Some(kutu.clone()), Some(hotspot(65.0)));
        d.bekle(2.5).await;
        assert_eq!(kutu.hedef_rpm(), Some(750));
        d.gonder(Istek::Cikis).await;
        tokio::time::timeout(Duration::from_secs(5), d.tut.bitti).await.expect("servis bitmedi").unwrap();
        let k = kutu.gonderilenler();
        assert_eq!(&k[k.len() - 2..], &[Komut::FanModu(FanModu::Manuel), Komut::fan_hiz(1000)]);
        assert_eq!(kutu.hedef_rpm(), Some(1000));
    }

    #[tokio::test(start_paused = true)]
    async fn kopunca_yeniden_baglanir() {
        let eski = SahteKutu::yeni();
        let d = kur(tamam(), Some(eski.clone()), None);
        let mut bildirim = d.tut.bildirim.subscribe();
        d.bekle(2.5).await;
        assert!(d.durum().bagli);
        // kutu cikarildi: tasima hatasi
        eski.kopar();
        *d.takili.lock().unwrap() = None;
        d.bekle(3.5).await;
        let s = d.durum();
        assert!(!s.bagli);
        assert!(s.bantlar.contains(&Bant::KutuYok));
        assert_eq!(s.hedef_rpm, None);
        assert_eq!(bildirim.try_recv().ok(), Some(Bildirim::BaglantiKoptu));
        d.bekle(11.5).await;
        // kopma t=3'te: denemeler 1, 3, 8 sn sonra
        assert_eq!(d.ac_sn(), vec![0.0, 4.0, 6.0, 11.0]);
        assert!(!d.durum().bagli);
        // tekrar takildi: sonraki deneme 10 sn sonra (t=21)
        let yeni = SahteKutu::yeni();
        *d.takili.lock().unwrap() = Some(yeni.clone());
        d.bekle(20.5).await;
        assert!(yeni.gonderilenler().is_empty());
        d.bekle(21.5).await;
        assert_eq!(d.ac_sn(), vec![0.0, 4.0, 6.0, 11.0, 21.0]);
        let k = yazmalar(&yeni.gonderilenler());
        assert_eq!(k[0], Komut::FanModu(FanModu::Manuel));
        assert!(fan_yazma_mi(&k[1]));
        assert_eq!(k.iter().filter(|k| isik_mi(k)).count(), 3);
        let s = d.durum();
        assert!(s.bagli);
        assert!(!s.bantlar.contains(&Bant::KutuYok));
    }

    #[tokio::test(start_paused = true)]
    async fn synapse_yonetiyor_birakir() {
        let kutu = SahteKutu::yeni();
        // baska yazilim fani 1500'de tutuyor; bizim hedefimiz 1000 (yedek)
        kutu.rpm_ayarla(1500);
        let d = kur(tamam(), Some(kutu.clone()), None);
        let mut bildirim = d.tut.bildirim.subscribe();
        d.gonder(Istek::SynapseAcildi).await;
        d.bekle(150.5).await;
        let s = d.durum();
        assert_eq!(s.synapse, SynapseDurumu::Yonetiyor);
        assert!(s.bantlar.contains(&Bant::SynapseYonetiyor));
        assert_eq!(s.hedef_rpm, None);
        let k = kutu.gonderilenler();
        assert_eq!(yazmalar(&k).last(), Some(&Komut::FanModu(FanModu::Auto)));
        // baglanti, Synapse acildiktan 10 sn sonra, bir kez geri alma; sonra birakildi
        let manuel = k.iter().filter(|k| **k == Komut::FanModu(FanModu::Manuel)).count();
        assert_eq!(manuel, 3, "{k:?}");
        assert_eq!(bildirim.try_recv().ok(), Some(Bildirim::SynapseYonetiyor));
        // sonraki 60 sn'de yazma yok, okuma surer
        let n = k.len();
        d.bekle(210.5).await;
        let sonra = &kutu.gonderilenler()[n..];
        assert_eq!(yazmalar(sonra), vec![]);
        assert!(sonra.len() >= 59);
        assert_eq!(d.durum().fan_rpm, Some(1500));
        // Tekrar dene: Manuel + devir
        d.gonder(Istek::TekrarDene).await;
        d.bekle(211.0).await;
        let yeni = yazmalar(&kutu.gonderilenler()[n + sonra.len()..]);
        assert_eq!(yeni[0], Komut::FanModu(FanModu::Manuel));
        assert_eq!(yeni[1], Komut::fan_hiz(1000));
        assert_ne!(d.durum().synapse, SynapseDurumu::Yonetiyor);
    }

    #[tokio::test(start_paused = true)]
    async fn synapse_kapaninca_yonetim_geri_alinir() {
        let kutu = SahteKutu::yeni();
        kutu.rpm_ayarla(1500);
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.gonder(Istek::SynapseAcildi).await;
        d.bekle(150.5).await;
        assert_eq!(d.durum().synapse, SynapseDurumu::Yonetiyor);
        let n = kutu.gonderilenler().len();
        d.gonder(Istek::SynapseKapandi).await;
        d.bekle(151.0).await;
        let yeni = yazmalar(&kutu.gonderilenler()[n..]);
        assert_eq!(yeni[0], Komut::FanModu(FanModu::Manuel));
        assert_eq!(yeni[1], Komut::fan_hiz(1000));
        assert_eq!(d.durum().synapse, SynapseDurumu::Kapali);
    }

    #[tokio::test(start_paused = true)]
    async fn synapse_acilinca_isik_10sn_sonra() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(2.5).await;
        let isik = || kutu.gonderilenler().iter().filter(|k| isik_mi(k)).count();
        assert_eq!(isik(), 3);
        d.gonder(Istek::SynapseAcildi).await;
        d.bekle(3.0).await;
        let s = d.durum();
        assert_eq!(s.synapse, SynapseDurumu::AcikKarismiyor);
        assert!(s.bantlar.contains(&Bant::SynapseBilgi));
        d.bekle(12.4).await;
        assert_eq!(isik(), 3);
        d.bekle(13.5).await;
        assert_eq!(isik(), 6);
        d.bekle(30.5).await;
        assert_eq!(isik(), 6);
        d.gonder(Istek::SynapseKapandi).await;
        d.bekle(31.0).await;
        assert_eq!(d.durum().synapse, SynapseDurumu::Kapali);
        assert!(!d.durum().bantlar.contains(&Bant::SynapseBilgi));
    }

    #[tokio::test(start_paused = true)]
    async fn kasa_olayi_gelmezse_bant() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), Some(hotspot(65.0)));
        d.bekle(5.5).await;
        let s = d.durum();
        assert!(s.bantlar.contains(&Bant::KasaBekleniyor));
        assert!(!s.bantlar.contains(&Bant::GpuYok));
        assert_eq!(s.kasa_c, None);
        // hedef GPU egrisinden (Dengeli, hot spot 65 C = 750), 1000 yedek degil
        assert_eq!(s.hedef_rpm, Some(750));
        assert_eq!(kutu.hedef_rpm(), Some(750));
        assert_eq!(s.gpu.as_ref().and_then(|g| g.hotspot_c), Some(65.0));
        kutu.olay_ekle(vec![0x05, 0x47, 0x28, 0, 0]);
        d.bekle(6.5).await;
        let s = d.durum();
        assert_eq!(s.kasa_c, Some(40.0));
        assert!(!s.bantlar.contains(&Bant::KasaBekleniyor));
    }

    #[tokio::test(start_paused = true)]
    async fn bildirim_bes_dakikada_bir() {
        // kutu yok; GPU hot spot esigin (95) ustunde
        let d = kur(tamam(), None, Some(hotspot(100.0)));
        let mut rx = d.tut.bildirim.subscribe();
        let mut topla = || {
            let mut v = Vec::new();
            while let Ok(b) = rx.try_recv() {
                v.push(b);
            }
            v
        };
        d.bekle(299.5).await;
        assert_eq!(topla(), vec![Bildirim::GpuEsik(100)]);
        d.bekle(300.5).await;
        assert_eq!(topla(), vec![Bildirim::GpuEsik(100)]);
        d.bekle(599.5).await;
        assert_eq!(topla(), vec![]);
        // esik kapatilirsa bildirim yok
        let mut a = tamam();
        a.bildirimler.gpu_esik = None;
        d.gonder(Istek::AyarlarDegisti(a)).await;
        d.bekle(900.5).await;
        assert_eq!(topla(), vec![]);
        assert!(d.durum().bantlar.contains(&Bant::KutuYok));
    }

    #[tokio::test(start_paused = true)]
    async fn fan_durunca_bildirim() {
        let kutu = SahteKutu::yeni();
        kutu.rpm_ayarla(0);
        let d = kur(tamam(), Some(kutu.clone()), None);
        let mut rx = d.tut.bildirim.subscribe();
        d.bekle(9.5).await;
        assert!(rx.try_recv().is_err());
        d.bekle(10.5).await;
        assert_eq!(rx.try_recv().ok(), Some(Bildirim::FanDurdu));
        d.bekle(60.5).await;
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn ekran_kapaninca_isik_soner_onizleme_ayari_degistirmez() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(1.5).await;
        d.gonder(Istek::EkranKapali(true)).await;
        d.bekle(1.6).await;
        assert_eq!(kutu.gonderilenler().last(), Some(&Komut::IsikParlaklik(0)));
        d.gonder(Istek::EkranKapali(false)).await;
        d.bekle(1.7).await;
        assert_eq!(kutu.gonderilenler().last(), Some(&Komut::IsikParlaklik(0x99)));
        let onizleme = IsikAyari { parlaklik: 100, ..Default::default() };
        d.gonder(Istek::IsikOnizle(onizleme)).await;
        d.bekle(1.8).await;
        assert_eq!(kutu.gonderilenler().last(), Some(&Komut::IsikParlaklik(0xFF)));
        assert_eq!(yukle_dene(&d.yol).unwrap().isik.parlaklik, 60);
    }

    #[tokio::test(start_paused = true)]
    async fn mesgul_hatasi_baglantiyi_dusurmez() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(1.5).await;
        // bir okuma "eslesmedi" verir: baglanti kalir
        for _ in 0..4 {
            kutu.yabanci_cevap_ekle(crate::cerceve::Cevap {
                durum: crate::cerceve::Durum::Basarili,
                tid: 0x1d,
                sinif: 0x0d,
                komut: 0x02,
                arg: vec![0, 6, 1],
            });
        }
        d.bekle(3.5).await;
        assert!(d.durum().bagli);
        assert_eq!(d.ac_sn(), vec![0.0]);
    }

    #[tokio::test(start_paused = true)]
    async fn ayarlar_degisince_hemen_uygulanir_dosyaya_yazilmaz() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), Some(hotspot(65.0)));
        d.bekle(2.5).await;
        assert_eq!(kutu.hedef_rpm(), Some(750));
        let once = std::fs::read(&d.yol).unwrap();
        let a = Ayarlar { aktif_profil: "Performans".into(), ..tamam() };
        let beklenen = hedef_hesapla(
            a.aktif(),
            &Sicakliklar::gpu_ile(None, Some(&hotspot(65.0))),
            a.fan_tipi.sinirlar(),
            a.yedek_rpm,
        );
        assert_ne!(beklenen, 750);
        d.gonder(Istek::AyarlarDegisti(a)).await;
        d.bekle(2.6).await;
        assert_eq!(kutu.hedef_rpm(), Some(beklenen));
        assert_eq!(d.durum().aktif_profil, "Performans");
        // servis dosyayi yazmaz ve kendi bellegini dosyadan geri yuklemez
        d.bekle(12.5).await;
        assert_eq!(std::fs::read(&d.yol).unwrap(), once);
        assert_eq!(d.durum().aktif_profil, "Performans");
    }

    #[tokio::test(start_paused = true)]
    async fn dis_degisiklik_yeniden_yuklenir() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(0.5).await;
        assert_eq!(d.durum().aktif_profil, "Dengeli");
        let mut a = yukle_dene(&d.yol).unwrap();
        a.aktif_profil = "Performans".into();
        a.kaydet(&d.yol).unwrap();
        d.bekle(6.5).await;
        assert_eq!(d.durum().aktif_profil, "Performans");
    }

    // --- duzeltme turu 1 ---

    /// Synapse'in 1500'de tuttugu fan: `Birak`.
    async fn birakilmis(kutu: &SahteKutu) -> Duzen {
        kutu.rpm_ayarla(1500);
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.gonder(Istek::SynapseAcildi).await;
        d.bekle(150.5).await;
        assert_eq!(d.durum().synapse, SynapseDurumu::Yonetiyor);
        d
    }

    #[tokio::test(start_paused = true)]
    async fn surekli_hata_geri_cekilmeyi_buyutur_birakmaz() {
        // 19-20 Aralik ariza bicimi: kutu aciliyor ama her komut 0x03 donuyor
        let kutu = SahteKutu::yeni();
        kutu.durum_zorla(0x03);
        let d = kur(tamam(), Some(kutu.clone()), None);
        let mut rx = d.tut.bildirim.subscribe();
        d.bekle(30.5).await;
        // 1 sn'de bir degil: 1, 2, 5, 10, 10
        assert_eq!(d.ac_sn(), vec![0.0, 1.0, 3.0, 8.0, 18.0, 28.0]);
        let k = kutu.gonderilenler();
        let manuel = k.iter().filter(|k| **k == Komut::FanModu(FanModu::Manuel)).count();
        assert_eq!(manuel, 6, "{k:?}");
        // ret cakisma sayilmaz: birakilmaz, bildirim yok, sadece bant
        let s = d.durum();
        assert_eq!(s.synapse, SynapseDurumu::Kapali);
        assert!(s.bagli && s.bantlar.contains(&Bant::KutuReddediyor));
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn birakildiyken_askiya_alma_auto_gondermez() {
        let kutu = SahteKutu::yeni();
        let d = birakilmis(&kutu).await;
        let n = kutu.gonderilenler().len();
        d.gonder(Istek::GucAskiya).await;
        d.bekle(151.0).await;
        assert_eq!(&kutu.gonderilenler()[n..], &[]);
        assert!(!d.durum().bagli);
    }

    #[tokio::test(start_paused = true)]
    async fn birakildiyken_cikis_komut_gondermez() {
        let kutu = SahteKutu::yeni();
        let d = birakilmis(&kutu).await;
        let n = kutu.gonderilenler().len();
        d.gonder(Istek::Cikis).await;
        tokio::time::timeout(Duration::from_secs(5), d.tut.bitti).await.expect("servis bitmedi").unwrap();
        assert_eq!(&kutu.gonderilenler()[n..], &[]);
    }

    #[tokio::test(start_paused = true)]
    async fn bagli_degilken_cikis_biter() {
        let d = kur(tamam(), None, None);
        d.bekle(2.5).await;
        d.gonder(Istek::Cikis).await;
        tokio::time::timeout(Duration::from_secs(5), d.tut.bitti).await.expect("servis bitmedi").unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn askida_60_sn_sonra_yeniden_baglanir() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(2.5).await;
        d.gonder(Istek::GucAskiya).await;
        d.bekle(62.5).await;
        assert_eq!(d.ac_sn(), vec![0.0]);
        d.bekle(63.5).await;
        assert_eq!(d.ac_sn(), vec![0.0, 63.0]);
        assert!(d.durum().bagli);
    }

    #[tokio::test(start_paused = true)]
    async fn bozuk_dis_degisiklik_ayarlari_korur() {
        let kutu = SahteKutu::yeni();
        let ayar = Ayarlar { aktif_profil: "Performans".into(), ..tamam() };
        let d = kur(ayar, Some(kutu.clone()), None);
        d.bekle(0.5).await;
        std::fs::write(&d.yol, b"{\"surum\": 2, \"aktif_pro").unwrap();
        d.bekle(6.5).await;
        assert_eq!(d.durum().aktif_profil, "Performans");
        assert!(!d.yol.with_file_name("ayarlar.bozuk.json").exists());
        // dosya tamamlaninca yeniden yuklenir
        let a = Ayarlar { aktif_profil: "Sessiz".into(), ..tamam() };
        a.kaydet(&d.yol).unwrap();
        d.bekle(11.5).await;
        assert_eq!(d.durum().aktif_profil, "Sessiz");
    }

    #[tokio::test(start_paused = true)]
    async fn isik_onizleme_birlestirilir() {
        let kutu = SahteKutu::yeni();
        let d = kur(tamam(), Some(kutu.clone()), None);
        d.bekle(1.5).await;
        let n = kutu.gonderilenler().len();
        for p in [10, 20, 100] {
            d.gonder(Istek::IsikOnizle(IsikAyari { parlaklik: p, ..Default::default() })).await;
        }
        d.bekle(1.6).await;
        let yeni = &kutu.gonderilenler()[n..];
        assert_eq!(yeni.len(), 3, "{yeni:?}");
        assert_eq!(yeni.last(), Some(&Komut::IsikParlaklik(0xFF)));
    }

    #[tokio::test(start_paused = true)]
    async fn durum_degismeyince_uyandirmaz() {
        let kutu = SahteKutu::yeni();
        kutu.rpm_ayarla(1000);
        let d = kur(tamam(), Some(kutu.clone()), None);
        let mut rx = d.tut.durum.clone();
        d.bekle(2.5).await;
        rx.borrow_and_update();
        d.bekle(6.5).await;
        assert!(!rx.has_changed().unwrap());
        kutu.rpm_ayarla(1100);
        d.bekle(7.5).await;
        assert!(rx.has_changed().unwrap());
    }

    struct KayitGpu(Arc<Mutex<Vec<String>>>);

    impl GpuOkuyucu for KayitGpu {
        fn oku(&mut self) -> Option<GpuOlcum> {
            None
        }
        fn adlar(&self) -> Vec<String> {
            Vec::new()
        }
        fn sec(&mut self, ad: &str) {
            self.0.lock().unwrap().push(ad.to_string());
        }
    }

    #[test]
    fn gpu_adi_silinince_otomatik_secim() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("ayarlar.json");
        let a = Ayarlar { gpu_adi: Some("Kart A".into()), ..tamam() };
        a.kaydet(&yol).unwrap();
        let secimler = Arc::new(Mutex::new(Vec::new()));
        let ac: Acici = Box::new(|| Err(CihazHata::Bulunamadi));
        let mut s = Servis::yeni(yol, ac, Box::new(KayitGpu(secimler.clone())));
        assert_eq!(*secimler.lock().unwrap(), ["Kart A"]);
        let t0 = Instant::now();
        s.adim(t0, vec![Istek::AyarlarDegisti(tamam())], false);
        assert_eq!(*secimler.lock().unwrap(), ["Kart A", ""], "None -> bos ad (otomatik)");
        s.adim(t0, vec![Istek::AyarlarDegisti(tamam())], false);
        assert_eq!(secimler.lock().unwrap().len(), 2, "degismeyen ad yeniden secilmez");
    }

    struct PanikGpu(Arc<std::sync::atomic::AtomicBool>);

    impl GpuOkuyucu for PanikGpu {
        fn oku(&mut self) -> Option<GpuOlcum> {
            assert!(!self.0.load(std::sync::atomic::Ordering::SeqCst), "deneme panigi");
            None
        }
        fn adlar(&self) -> Vec<String> {
            Vec::new()
        }
        fn sec(&mut self, _ad: &str) {}
    }

    #[tokio::test(start_paused = true)]
    async fn panik_olursa_auto_ve_bitti_hata() {
        let kutu = SahteKutu::yeni();
        let bayrak = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = kur_gpu(tamam(), Some(kutu.clone()), Box::new(PanikGpu(bayrak.clone())));
        d.bekle(2.5).await;
        bayrak.store(true, std::sync::atomic::Ordering::SeqCst);
        let sonuc = tokio::time::timeout(Duration::from_secs(5), d.tut.bitti).await.expect("servis bitmedi");
        assert!(sonuc.unwrap_err().is_panic());
        assert_eq!(kutu.gonderilenler().last(), Some(&Komut::FanModu(FanModu::Auto)));
    }
}
