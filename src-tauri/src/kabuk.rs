//! Uygulama durumu (Tauri `State`): servis tutamaci, ayar onbellegi, pencere ve cikis.

use crate::metin::{self, Dil};
use crate::simge::{self, Renk};
use crate::tepsi;
use crate::windows_olaylar::{self, MutexTutamaci};
use cekirdek::ayarlar::{Ayarlar, YuklemeHatasi, yukle_dene};
use cekirdek::profil::ad_dogrula;
use cekirdek::servis::{Bildirim, DurumOzeti, Istek, ServisTutamaci};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{broadcast, mpsc, watch};

/// Ana pencerenin etiketi.
pub const PENCERE: &str = "ana";
/// Cikista servisin bitmesi icin en fazla bekleme.
const CIKIS_BEKLE: Duration = Duration::from_secs(10);
/// Oturum sonunda en fazla bekleme: Windows yaklasik 5 sn sonra sureci oldurur.
const OTURUM_SONU_BEKLE: Duration = Duration::from_secs(3);

type Imza = Option<(SystemTime, u64)>;

fn dosya_imzasi(yol: &Path) -> Imza {
    let m = std::fs::metadata(yol).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Ayar dosyasinin bellekteki kopyasi.
struct Onbellek {
    yol: PathBuf,
    ayarlar: Ayarlar,
    imza: Imza,
    /// Dosya var ama okunamiyor: bellektekiler onun icerigi degil, ustune yazilmaz.
    okunamadi: bool,
}

/// Arayuz bu metni taniyip cevirir (`HATALAR`).
const OKUNAMAYAN_DOSYA: &str = "Ayarlar kaydedilemedi: Ayar dosyası okunamıyor";

impl Onbellek {
    /// Servis dosyayi az once okudu (1.1'i tasimis, bozuksa yedeklemis olabilir); burada ayni
    /// sonuc yan etkisiz okunur.
    fn yeni(yol: PathBuf) -> Self {
        let imza = dosya_imzasi(&yol);
        let sonuc = yukle_dene(&yol);
        let okunamadi = matches!(sonuc, Err(YuklemeHatasi::Okunamadi(_)));
        Onbellek { ayarlar: sonuc.unwrap_or_default(), imza, okunamadi, yol }
    }

    /// Dosya disaridan degistiyse (ya da daha once okunamadiysa) yeniden okur; servis de ayni
    /// seyi 5 sn'de bir yapar. Okunamaz ya da bozuksa bellekteki ayarlar korunur.
    fn tazele(&mut self) {
        let imza = dosya_imzasi(&self.yol);
        if !self.okunamadi && (imza.is_none() || imza == self.imza) {
            return;
        }
        self.imza = imza;
        match yukle_dene(&self.yol) {
            Ok(a) => {
                log::info!("ayar dosyasi yeniden okundu");
                self.okunamadi = false;
                self.ayarlar = a;
            }
            Err(YuklemeHatasi::Okunamadi(e)) => {
                if !std::mem::replace(&mut self.okunamadi, true) {
                    log::warn!("ayar dosyasi okunamadi ({e}); okunana kadar kayit yapilmayacak");
                }
            }
            Err(e) => {
                self.okunamadi = false;
                log::warn!("disaridan degisen ayarlar yuklenemedi ({e}); bellekteki ayarlar korunuyor");
            }
        }
    }

    /// Degisiklikten once tazeler. Dosya o ana kadar okunamiyorduysa bu degisiklik varsayilan
    /// ayarlara bakilarak yapilmis olabilir: dosya simdi okunsa bile bir kez reddedilir.
    fn degisiklige_hazirla(&mut self) -> Result<(), String> {
        let okunamiyordu = self.okunamadi;
        self.tazele();
        if okunamiyordu {
            log::error!("ayarlar kaydedilmedi: ayar dosyasi bu ana kadar okunamiyordu");
            return Err(OKUNAMAYAN_DOSYA.into());
        }
        Ok(())
    }

    /// Atomik kaydeder. Okunamayan dosyanin ustune yazilmaz: icindeki profiller kaybolurdu.
    fn kaydet(&mut self, yeni: Ayarlar) -> Result<(), String> {
        if self.okunamadi {
            log::error!("ayarlar kaydedilmedi: mevcut ayar dosyasi okunamiyor");
            return Err(OKUNAMAYAN_DOSYA.into());
        }
        yeni.kaydet(&self.yol).map_err(|e| {
            log::error!("ayarlar kaydedilemedi: {e}");
            format!("Ayarlar kaydedilemedi: {e}")
        })?;
        self.imza = dosya_imzasi(&self.yol);
        self.ayarlar = yeni;
        Ok(())
    }
}

pub struct Kabuk {
    pub istek: mpsc::Sender<Istek>,
    pub durum: watch::Receiver<DurumOzeti>,
    onbellek: Mutex<Onbellek>,
    bitti: Mutex<Option<tokio::task::JoinHandle<()>>>,
    cikiyor: AtomicBool,
    /// Her yeni pencerede artar; eski pencerenin durum yayini kendini bitirir.
    pencere_kusagi: AtomicU64,
    /// Tepsi menusunun en son hangi ayarlarla kuruldugu (gereksiz yeniden kurmayi onler).
    pub menu_anahtari: Mutex<String>,
    pub ipucu: Mutex<String>,
    /// Tepsi simgesinin en son boyandigi renk.
    pub simge_rengi: Mutex<Option<Renk>>,
    _tek_kopya: MutexTutamaci,
}

fn kilitle<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|z| z.into_inner())
}

impl Kabuk {
    /// `servis_baslat`'tan sonra cagrilir (bkz. `Onbellek::yeni`).
    pub fn yeni(t: ServisTutamaci, ayar_yolu: PathBuf, tek_kopya: MutexTutamaci) -> Self {
        Kabuk {
            istek: t.istek,
            durum: t.durum,
            onbellek: Mutex::new(Onbellek::yeni(ayar_yolu)),
            bitti: Mutex::new(Some(t.bitti)),
            cikiyor: AtomicBool::new(false),
            pencere_kusagi: AtomicU64::new(0),
            menu_anahtari: Mutex::new(String::new()),
            ipucu: Mutex::new(String::new()),
            simge_rengi: Mutex::new(None),
            _tek_kopya: tek_kopya,
        }
    }

    pub fn ayarlar(&self) -> Ayarlar {
        let mut o = kilitle(&self.onbellek);
        o.tazele();
        let mut a = o.ayarlar.clone();
        baslatmayi_kayittan_al(&mut a, || windows_olaylar::baslangic_degeri().is_some());
        a
    }

    pub fn durum(&self) -> DurumOzeti {
        self.durum.borrow().clone()
    }

    pub fn gonder(&self, i: Istek) {
        if let Err(e) = self.istek.try_send(i) {
            log::warn!("servise istek gonderilemedi: {e}");
        }
    }

    /// Kullanici degisikligi: ayarlari degistirir, dogrular, atomik kaydeder, servise bildirir
    /// ve Windows ile baslatma kaydini esitler. Kabuk ayarlari sadece burada kaydeder.
    /// Ayarlar kaydedilip sadece baslatma kaydi yazilamazsa sonuc basaridir: `Ok(Some(neden))`.
    pub fn degistir(&self, f: impl FnOnce(&mut Ayarlar) -> Result<(), String>) -> Result<Option<String>, String> {
        let yeni = {
            let mut o = kilitle(&self.onbellek);
            o.degisiklige_hazirla()?;
            let mut yeni = o.ayarlar.clone();
            baslatmayi_kayittan_al(&mut yeni, || windows_olaylar::baslangic_degeri().is_some());
            f(&mut yeni)?;
            let yeni = ayar_hazirla(yeni)?;
            o.kaydet(yeni.clone())?;
            yeni
        };
        log::info!("ayarlar kaydedildi");
        // Kuyruk doluysa servis dosyayi en gec 5 sn icinde kendisi okur.
        self.gonder(Istek::AyarlarDegisti(yeni.clone()));
        let uyari = windows_olaylar::baslangic_esitle(yeni.windows_ile_baslat).err().map(|e| {
            log::error!("windows ile baslatma ayarlanamadi: {e}");
            e.to_string()
        });
        Ok(uyari)
    }
}

/// Sihirbazin 3. adimi cevaplanana kadar "Windows ile baslat"in degeri Run kaydindaki gercek
/// durumdur: sihirbazi atlamak ya da once tepsiden bir sey kaydetmek (varsayilan deger acik
/// oldugu halde) baslatmayi acmaz, 1.1'den kalan kayit da silinmez.
fn baslatmayi_kayittan_al(a: &mut Ayarlar, kayitli: impl FnOnce() -> bool) {
    if !a.sihirbaz_tamam {
        a.windows_ile_baslat = kayitli();
    }
}

/// "Windows ile baslat" acik ama Run kaydi yok: kaldirma kaydi siler, ayar dosyasi kalir.
/// Baska bir yolu gosteren kayit eksik sayilmaz (o, ayar kaydedilince duzelir).
fn baslatma_kaydi_eksik(a: &Ayarlar, kayitli: Option<&str>) -> bool {
    a.sihirbaz_tamam && a.windows_ile_baslat && kayitli.is_none()
}

/// Acilista eksik baslatma kaydini geri yazar. Gelistirme derlemesi kendi yolunu yazmaz.
pub fn baslatma_kaydini_onar(a: &Ayarlar) {
    if cfg!(debug_assertions) || !baslatma_kaydi_eksik(a, windows_olaylar::baslangic_degeri().as_deref()) {
        return;
    }
    log::info!("windows ile baslatma kaydi yok; ayara gore yeniden yaziliyor");
    if let Err(e) = windows_olaylar::baslangic_ayarla(true) {
        log::error!("windows ile baslatma ayarlanamadi: {e}");
    }
}

/// Kaydetmeden once: dosyadan okumayla ayni dogrulama ve normallestirme
/// (`Ayarlar::dogrula_ve_normallestir`), boylece kaydedilen ve servise gonderilen ayarlar
/// dosyanin yeniden okunmasiyla ayni olur. Normallestirme gecersiz adli kullanici
/// profilini sessizce atar; arayuzden gelen degisiklikte bu veri kaybi olacagi icin
/// once reddedilir.
pub fn ayar_hazirla(a: Ayarlar) -> Result<Ayarlar, String> {
    for p in a.profiller.iter().filter(|p| !p.hazir) {
        ad_dogrula(&p.ad)?;
    }
    a.dogrula_ve_normallestir().map_err(|e| format!("Ayarlar geçersiz: {e}"))
}

/// Ayar degisikligi + tepsi menusunu yenileme (komutlar ve tepsi menusu bunu kullanir).
pub fn degistir(app: &AppHandle, f: impl FnOnce(&mut Ayarlar) -> Result<(), String>) -> Result<Option<String>, String> {
    let sonuc = app.state::<Kabuk>().degistir(f);
    tepsi::yenile(app);
    sonuc
}

/// Pencerenin gidebilecegi adresler: sadece uygulamanin kendi kaynagi. Windows'ta Tauri 2 gomulu
/// arayuzu `http://tauri.localhost`tan (`use_https_scheme` ile https) sunar; digerlerinde
/// `tauri://localhost`. `dev`: yapilandirildiysa gelistirme sunucusu (devUrl).
fn gezinme_izni(url: &Url, dev: Option<&Url>) -> bool {
    let kendi = match url.scheme() {
        "http" | "https" => url.host_str() == Some("tauri.localhost") && url.port().is_none(),
        "tauri" => url.host_str() == Some("localhost"),
        _ => false,
    };
    kendi || dev.is_some_and(|d| d.origin() == url.origin())
}

/// Pencere varsa one getirir, yoksa olusturur (pencere kapatilinca yok edilir).
pub fn pencere_ac(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(PENCERE) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Tek kopya eklentisi kurulumdan once cagirabilir: durum yoksa pencere acilmaz.
    if app.try_state::<Kabuk>().is_none_or(|k| k.cikiyor.load(Ordering::SeqCst)) {
        return;
    }
    // Windows'ta pencere olay isleyicisinden ya da es zamanli komuttan olusturulunca
    // kilitlenebilir; bu yuzden ayri bir gorevden olusturulur.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.get_webview_window(PENCERE).is_some() {
            return;
        }
        let dev = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
        let sonuc = WebviewWindowBuilder::new(&app, PENCERE, WebviewUrl::App("index.html".into()))
            .title(metin::UYGULAMA_ADI)
            .inner_size(760.0, 600.0)
            .min_inner_size(640.0, 480.0)
            .center()
            // Windows'ta Tauri'nin dosya birakma yakalayicisi HTML5 drop olayini engeller;
            // profil/tema .json birakma arayuzde (FileReader) islenir.
            .disable_drag_drop_handler()
            // Pencereye birakilan bir baglanti ya da baska bir gezinme uygulamadan cikamaz.
            .on_navigation(move |url| {
                let izin = gezinme_izni(url, dev.as_ref());
                if !izin {
                    log::warn!("pencerede gezinme engellendi: {}", url.scheme());
                }
                izin
            })
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .build();
        match sonuc {
            Ok(_) => {
                log::info!("pencere acildi");
                simge::pencereyi_boya(&app);
                durum_yayini(app);
            }
            Err(e) => log::error!("pencere acilamadi: {e}"),
        }
    });
}

/// Pencere acikken saniyede bir "durum" olayi yayar; pencere yok olunca biter.
fn durum_yayini(app: AppHandle) {
    let Some(k) = app.try_state::<Kabuk>() else { return };
    let kusak = k.pencere_kusagi.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let mut aralik = tokio::time::interval(Duration::from_secs(1));
        aralik.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            aralik.tick().await;
            let k = app.state::<Kabuk>();
            if k.pencere_kusagi.load(Ordering::SeqCst) != kusak || app.get_webview_window(PENCERE).is_none() {
                break;
            }
            let _ = app.emit_to(PENCERE, "durum", k.durum());
        }
    });
}

/// Servisin bildirimlerini Windows bildirimi olarak gosterir (sadece bildirim gelince uyanir).
pub fn bildirimleri_dinle(app: AppHandle, mut rx: broadcast::Receiver<Bildirim>) {
    use tauri_plugin_notification::NotificationExt;
    tauri::async_runtime::spawn(async move {
        loop {
            let b = match rx.recv().await {
                Ok(b) => b,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            };
            let (birim_f, dil) = {
                let k = app.state::<Kabuk>();
                let a = k.ayarlar();
                (a.birim_f, Dil::ayardan(a.dil.as_deref()))
            };
            let govde = metin::bildirim(&b, birim_f, dil);
            log::info!("bildirim: {b:?}");
            if let Err(e) = app.notification().builder().title(metin::UYGULAMA_ADI).body(govde).show() {
                log::warn!("bildirim gosterilemedi: {e}");
            }
        }
    });
}

pub fn cikiyor(app: &AppHandle) -> bool {
    app.try_state::<Kabuk>().is_none_or(|k| k.cikiyor.load(Ordering::SeqCst))
}

/// Servise `Cikis` gonderir ve bitmesini en fazla `sure` bekler (gonderme dahil).
pub async fn servisi_bitir(tx: mpsc::Sender<Istek>, bitti: Option<tokio::task::JoinHandle<()>>, sure: Duration) {
    let bekle = async move {
        let _ = tx.send(Istek::Cikis).await;
        match bitti {
            Some(b) => b.await.map_err(|e| e.to_string()),
            None => Ok(()),
        }
    };
    match tokio::time::timeout(sure, bekle).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::error!("servis hatayla bitti: {e}"),
        Err(_) => log::warn!("servis {} sn icinde bitmedi", sure.as_secs()),
    }
}

/// Kurulum yarida kalinca: servis calisiyorsa kutuyu cikis ayarina birakir.
pub fn kurulumda_kapat(app: &AppHandle) {
    if let Some(k) = app.try_state::<Kabuk>() {
        k.cikiyor.store(true, Ordering::SeqCst);
        let tx = k.istek.clone();
        let bitti = kilitle(&k.bitti).take();
        tauri::async_runtime::block_on(servisi_bitir(tx, bitti, CIKIS_BEKLE));
    }
}

/// Servis hala calisiyorsa `Cikis` gonderir ve kanali kapanana (servis bitene) dek bekler.
/// `None`: servis zaten bitmisti; `Some(false)`: surede bitmedi.
async fn calisani_bitir(tx: &mpsc::Sender<Istek>, sure: Duration) -> Option<bool> {
    if tx.is_closed() {
        return None;
    }
    let bitir = async {
        let _ = tx.send(Istek::Cikis).await;
        tx.closed().await;
    };
    Some(tokio::time::timeout(sure, bitir).await.is_ok())
}

/// `RunEvent::Exit`: olay dongusunun son isi. Normal cikista servis coktan bitmistir. Windows
/// kapanirken ya da oturum kapanirken tao WM_ENDSESSION'da bu olaydan hemen sonra sureci
/// sonlandirir; baska bir pencereden dinlemek yetismez, kutu ancak burada birakilabilir.
pub fn son_birakma(app: &AppHandle) {
    let Some(k) = app.try_state::<Kabuk>() else { return };
    k.cikiyor.store(true, Ordering::SeqCst);
    match tauri::async_runtime::block_on(calisani_bitir(&k.istek, OTURUM_SONU_BEKLE)) {
        None => {}
        Some(true) => log::info!("oturum sonu: servis bitti"),
        Some(false) => log::warn!("oturum sonu: servis {} sn icinde bitmedi", OTURUM_SONU_BEKLE.as_secs()),
    }
}

/// Tek cikis yolu (tepside "Çıkış" ve `uygulamayi_kapat`): servise `Cikis` gonderir,
/// bitmesini bekler (kutu Auto'ya ya da sabit devre birakilir), sonra uygulamayi kapatir.
pub fn cikis_baslat(app: &AppHandle) {
    let Some(k) = app.try_state::<Kabuk>() else { return };
    if k.cikiyor.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("cikis istendi");
    if let Some(w) = app.get_webview_window(PENCERE) {
        let _ = w.destroy();
    }
    let tx = k.istek.clone();
    let bitti = kilitle(&k.bitti).take();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        servisi_bitir(tx, bitti, CIKIS_BEKLE).await;
        log::info!("uygulama kapaniyor");
        log::logger().flush();
        app.exit(0);
    });
}

#[cfg(test)]
mod testler {
    use super::*;

    use cekirdek::egri::{Egri, Nokta};
    use cekirdek::profil::{FanTipi, Kaynak, hazir_profiller};

    #[tokio::test]
    async fn oturum_sonu_calisan_servisi_bitirir() {
        let sure = Duration::from_secs(5);
        let (tx, mut rx) = mpsc::channel(4);
        let servis = tokio::spawn(async move { matches!(rx.recv().await, Some(Istek::Cikis)) });
        assert_eq!(calisani_bitir(&tx, sure).await, Some(true));
        assert!(servis.await.unwrap(), "servise Cikis gitmeli");
        assert_eq!(calisani_bitir(&tx, sure).await, None, "normal cikista servis zaten bitmis");

        let (tx, _rx) = mpsc::channel(4);
        assert_eq!(calisani_bitir(&tx, Duration::from_millis(50)).await, Some(false), "takilan servis bekletmez");
    }

    #[test]
    fn hazirlama_dosyadan_okumayla_ayni() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("ayarlar.json");
        let mut a = Ayarlar { fan_tipi: FanTipi::Stok, yedek_rpm: 300, ..Default::default() };
        a.profiller[1].kaynak = Kaynak::Kasa; // hazir profil duzenlemesi
        let h = ayar_hazirla(a).unwrap();
        assert_eq!(h.profiller, hazir_profiller(&FanTipi::Stok), "hazirlar fan tipine gore yeniden uretilir");
        assert_eq!(h.yedek_rpm, 1000, "stok fan sinirina kirpilir");
        h.kaydet(&yol).unwrap();
        assert_eq!(yukle_dene(&yol).unwrap(), h);
    }

    #[test]
    fn okunamayan_dosyanin_ustune_yazilmaz() {
        use std::os::windows::fs::OpenOptionsExt;
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("ayarlar.json");
        let a = Ayarlar { aktif_profil: "Performans".into(), sihirbaz_tamam: true, ..Default::default() };
        a.kaydet(&yol).unwrap();
        let once = std::fs::read(&yol).unwrap();
        // kilitliyken acilis: varsayilanlar gorunur ama kaydedilemez
        let kilit = std::fs::OpenOptions::new().read(true).share_mode(0).open(&yol).unwrap();
        let mut o = Onbellek::yeni(yol.clone());
        o.tazele();
        assert_eq!(o.kaydet(Ayarlar::default()).unwrap_err(), OKUNAMAYAN_DOSYA);
        drop(kilit);
        assert_eq!(std::fs::read(&yol).unwrap(), once);
        // acilinca gercek ayarlar gelir ve kayit yine calisir
        o.tazele();
        assert_eq!(o.ayarlar, a);
        o.kaydet(Ayarlar { yedek_rpm: 900, ..a.clone() }).unwrap();
        assert_eq!(yukle_dene(&yol).unwrap().yedek_rpm, 900);
        // calisirken: degisen dosya okunamiyorsa eski bellek ustune yazilmaz
        Ayarlar { yedek_rpm: 1100, ..a }.kaydet(&yol).unwrap();
        let kilit = std::fs::OpenOptions::new().read(true).share_mode(0).open(&yol).unwrap();
        o.imza = None;
        o.tazele();
        assert!(o.kaydet(Ayarlar::default()).is_err());
        drop(kilit);
        // dosya acildi ama degisiklik eski goruntuye bakilarak yapildi: bir kez reddedilir
        assert_eq!(o.degisiklige_hazirla().unwrap_err(), OKUNAMAYAN_DOSYA);
        assert_eq!(o.ayarlar.yedek_rpm, 1100);
        assert!(o.degisiklige_hazirla().is_ok());
    }

    #[test]
    fn hazirlama_kullanici_profilini_korur_ya_da_reddeder() {
        let mut a = Ayarlar::default();
        let mut p = a.profiller[0].clone();
        p.hazir = false;
        p.ad = "Gece".into();
        p.kasa = Egri::yeni(vec![Nokta { c: 30.0, rpm: 500 }, Nokta { c: 50.0, rpm: 900 }]).unwrap();
        a.profiller.push(p.clone());
        a.aktif_profil = "Gece".into();
        let h = ayar_hazirla(a.clone()).unwrap();
        assert_eq!(h.aktif().ad, "Gece");
        assert_eq!(h.profiller.last(), Some(&p));
        a.profiller.last_mut().unwrap().ad = " ".into();
        assert!(ayar_hazirla(a).is_err(), "gecersiz ad sessizce atilmaz, reddedilir");
        let a = Ayarlar { fan_tipi: FanTipi::Ozel { min: 1200, max: 600 }, ..Default::default() };
        assert!(ayar_hazirla(a).is_err());
    }

    #[test]
    fn gezinme_sadece_kendi_adresine() {
        let izin = |u: &str, dev: Option<&str>| {
            gezinme_izni(&u.parse().unwrap(), dev.map(|d| d.parse().unwrap()).as_ref())
        };
        for u in ["http://tauri.localhost/", "http://tauri.localhost/index.html#a", "https://tauri.localhost/index.html", "tauri://localhost/index.html"] {
            assert!(izin(u, None), "{u}");
        }
        for u in [
            "https://example.com/",
            "http://localhost:8765/index.html",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost@example.com/",
            "http://tauri.localhost:8080/",
            "ftp://tauri.localhost/",
            "tauri://example.com/",
            "file:///C:/profil.json",
            "data:text/html,<p>a</p>",
            "javascript:alert(1)",
            "about:blank",
        ] {
            assert!(!izin(u, None), "{u}");
        }
        let dev = Some("http://localhost:1420");
        assert!(izin("http://localhost:1420/index.html", dev));
        assert!(!izin("http://localhost:1421/index.html", dev));
        assert!(!izin("https://example.com/", dev));
    }

    /// Sihirbaz bitene kadar "Windows ile baslat" kayittaki durumdur: varsayilan (acik) deger
    /// sihirbaz atlaninca ya da tepsiden bir sey kaydedilince baslatmayi acmaz.
    #[test]
    fn cevaplanmamis_baslatma_kayittan_gelir() {
        let mut a = Ayarlar::default();
        assert!(!a.sihirbaz_tamam);
        baslatmayi_kayittan_al(&mut a, || false);
        assert!(!a.windows_ile_baslat, "kayit yoksa atlamak baslatmayi acmaz");
        baslatmayi_kayittan_al(&mut a, || true);
        assert!(a.windows_ile_baslat, "1.1'den kalan kayit korunur");
        // cevaplandi: ayar gecerlidir, kayda bakilmaz
        for deger in [true, false] {
            let mut a = Ayarlar { sihirbaz_tamam: true, windows_ile_baslat: deger, ..Default::default() };
            baslatmayi_kayittan_al(&mut a, || panic!("kayit okunmamali"));
            assert_eq!(a.windows_ile_baslat, deger);
        }
    }

    /// Kaldirma Run kaydini siler ama ayar dosyasi kalir: yeniden kurunca ayar "acik" derken
    /// uygulama Windows ile baslamiyordu.
    #[test]
    fn silinen_baslatma_kaydi_acilista_geri_yazilir() {
        let a = |sihirbaz_tamam, windows_ile_baslat| Ayarlar { sihirbaz_tamam, windows_ile_baslat, ..Default::default() };
        assert!(baslatma_kaydi_eksik(&a(true, true), None));
        assert!(!baslatma_kaydi_eksik(&a(true, true), Some("\"D:\\baska\\CoreXV2Fan.exe\" --tepsi")), "var olan kayda dokunulmaz");
        assert!(!baslatma_kaydi_eksik(&a(true, false), None), "ayar kapali");
        assert!(!baslatma_kaydi_eksik(&a(false, true), None), "sihirbaz cevaplanmadi");
    }
}
