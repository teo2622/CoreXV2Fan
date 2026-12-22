//! Windows'a ozgu parcalar: tek kopya mutex'i, guc/ekran olaylari, Run anahtari ve
//! Synapse sureci izleme.

use cekirdek::servis::{DurumOzeti, Istek};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WIN32_ERROR,
    WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MB_ICONWARNING, MB_OK, MSG, MessageBoxW, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE,
    RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST, WNDCLASSW,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Tek kopya mutex'inin adi (1.1 ile ayni: iki surum ayni anda calisamaz).
pub const MUTEX_ADI: &str = r"Local\CoreXV2Fan_TekKopya";
/// Acilista baslatma anahtari (HKCU altinda) ve deger adi.
pub const RUN_ANAHTARI: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_DEGERI: &str = "CoreXV2Fan";
/// Synapse'in arka plan sureci.
pub const SYNAPSE_SURECI: &str = "RazerAppEngine.exe";
/// Synapse sureci bu aralikla aranir.
const SYNAPSE_ARALIK: Duration = Duration::from_secs(5);
/// Askiya almada servisin kutuyu Auto'ya birakmasi icin en fazla bekleme.
const ASKIYA_BEKLE: Duration = Duration::from_millis(1500);

fn genis(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn win32_hata(e: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(e.0 as i32)
}

// ---------------------------------------------------------------- tek kopya

/// Tek kopya mutex'inin tutamaci; birakilinca kapatilir.
pub struct MutexTutamaci(HANDLE);

// SAFETY: HANDLE bir cekirdek nesnesi tutamacidir; herhangi bir is parcacigindan
// kullanilabilir ve kapatilabilir. Tutamac sadece `Drop`ta bir kez kapatilir.
unsafe impl Send for MutexTutamaci {}
// SAFETY: `&MutexTutamaci` uzerinden hicbir islem yapilmaz.
unsafe impl Sync for MutexTutamaci {}

impl Drop for MutexTutamaci {
    fn drop(&mut self) {
        // SAFETY: tutamac `CreateMutexW`'dan geldi ve baska yerde kapatilmadi.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// `Local\CoreXV2Fan_TekKopya` mutex'ini alir; baska bir kopya (1.1 ya da 2.0) tutuyorsa `None`.
pub fn mutex_al() -> Option<MutexTutamaci> {
    let ad = HSTRING::from(MUTEX_ADI);
    // SAFETY: `ad` cagri boyunca yasayan, sifirla biten bir UTF-16 dizgesi; guvenlik
    // ozniteligi verilmiyor. `GetLastError` hemen ardindan, arada baska API cagrisi olmadan okunur.
    let (sonuc, son_hata) = unsafe {
        let s = CreateMutexW(None, true, &ad);
        (s, GetLastError())
    };
    match sonuc {
        Ok(h) if son_hata == ERROR_ALREADY_EXISTS => {
            drop(MutexTutamaci(h));
            None
        }
        Ok(h) => Some(MutexTutamaci(h)),
        Err(e) => {
            log::warn!("tek kopya mutex'i olusturulamadi: {e}");
            None
        }
    }
}

/// Kullaniciya bir uyari kutusu gosterir (pencere yokken, acilista).
pub fn uyari_kutusu(baslik: &str, metin: &str) {
    let baslik = HSTRING::from(baslik);
    let metin = HSTRING::from(metin);
    // SAFETY: iki dizge de cagri boyunca yasiyor; sahip pencere yok.
    unsafe {
        MessageBoxW(None, &metin, &baslik, MB_OK | MB_ICONWARNING);
    }
}

// ---------------------------------------------------------------- Run anahtari

/// Run anahtarina yazilan komut satiri: `"<exe>" --tepsi`.
pub fn baslangic_komutu(exe: &Path) -> String {
    format!("\"{}\" --tepsi", exe.display())
}

/// Run anahtarindaki `CoreXV2Fan` degeri (yoksa ya da okunamazsa `None`).
pub fn baslangic_degeri() -> Option<String> {
    let anahtar = genis(RUN_ANAHTARI);
    let deger = genis(RUN_DEGERI);
    let mut bayt: u32 = 0;
    // SAFETY: dizgeler sifirla bitiyor ve cagri boyunca yasiyor; veri tamponu verilmiyor,
    // sadece gereken boyut `bayt`a yaziliyor.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(anahtar.as_ptr()),
            PCWSTR(deger.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bayt),
        )
    }
    .ok()
    .ok()?;
    let mut tampon = vec![0u16; (bayt as usize).div_ceil(2) + 1];
    let mut bayt = u32::try_from(tampon.len() * 2).ok()?;
    // SAFETY: `tampon` `bayt` bayt uzunlugunda yazilabilir bir tampon ve cagri boyunca
    // yasiyor; API en fazla `bayt` bayt yazar ve yazdigi boyu `bayt`a koyar.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(anahtar.as_ptr()),
            PCWSTR(deger.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(tampon.as_mut_ptr().cast()),
            Some(&mut bayt),
        )
    }
    .ok()
    .ok()?;
    let n = (bayt as usize / 2).min(tampon.len());
    Some(String::from_utf16_lossy(&tampon[..n]).trim_end_matches('\0').to_string())
}

/// Run kaydinda yapilacak is: `Some(true)` yaz, `Some(false)` sil, `None` dokunma.
/// Acikken kayitli deger beklenen komuttan farkliysa (eski yol) duzeltilir.
pub fn baslangic_eylemi(acik: bool, kayitli: Option<&str>, beklenen: &str) -> Option<bool> {
    match (acik, kayitli) {
        (true, Some(v)) if v.eq_ignore_ascii_case(beklenen) => None,
        (true, _) => Some(true),
        (false, None) => None,
        (false, Some(_)) => Some(false),
    }
}

/// Run kaydini ayarla esitler (sadece gerekiyorsa yazar ya da siler).
pub fn baslangic_esitle(acik: bool) -> io::Result<()> {
    let beklenen = baslangic_komutu(&std::env::current_exe()?);
    match baslangic_eylemi(acik, baslangic_degeri().as_deref(), &beklenen) {
        Some(a) => baslangic_ayarla(a),
        None => Ok(()),
    }
}

/// Windows ile baslatmayi acar (`"<exe>" --tepsi` yazar) ya da kapatir (degeri siler).
pub fn baslangic_ayarla(acik: bool) -> io::Result<()> {
    let anahtar = genis(RUN_ANAHTARI);
    let deger = genis(RUN_DEGERI);
    if acik {
        let exe = std::env::current_exe()?;
        let veri = genis(&baslangic_komutu(&exe));
        let bayt = u32::try_from(veri.len() * 2).map_err(io::Error::other)?;
        // SAFETY: dizgeler sifirla bitiyor; `veri` sonundaki 0 dahil `bayt` uzunlugunda
        // gecerli bir REG_SZ tamponu ve cagri boyunca yasiyor.
        let sonuc = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(anahtar.as_ptr()),
                PCWSTR(deger.as_ptr()),
                REG_SZ.0,
                Some(veri.as_ptr().cast()),
                bayt,
            )
        };
        sonuc.ok().map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        log::info!("windows ile baslatma acildi");
    } else {
        // SAFETY: dizgeler sifirla bitiyor ve cagri boyunca yasiyor.
        let sonuc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(anahtar.as_ptr()), PCWSTR(deger.as_ptr())) };
        if sonuc != ERROR_FILE_NOT_FOUND && sonuc.0 != 0 {
            return Err(win32_hata(sonuc));
        }
        log::info!("windows ile baslatma kapatildi");
    }
    Ok(())
}

// ---------------------------------------------------------------- guc ve ekran olaylari

/// Pencere islevinin kullandigi baglam (olay penceresinin is parcacigina ozel).
struct OlayBaglami {
    tx: mpsc::Sender<Istek>,
    durum: watch::Receiver<DurumOzeti>,
    ekran_kapali: Option<bool>,
}

thread_local! {
    static BAGLAM: RefCell<Option<OlayBaglami>> = const { RefCell::new(None) };
}

fn gonder(tx: &mpsc::Sender<Istek>, i: Istek) {
    if tx.blocking_send(i).is_err() {
        log::warn!("olay gonderilemedi: servis kapali");
    }
}

/// `GucAskiya` gonderir ve servis onu isleyene dek en fazla `ASKIYA_BEKLE` bekler. Windows bu
/// mesaj islenmeden uyumaz; boylece Auto bilgisayar durmadan once gider. Kutu o an bagli
/// degilse de beklenir: servis birakmak icin kutuyu acmayi dener. Sonucu servis gunluge yazar.
fn askiya_al(b: &OlayBaglami) {
    let onceki = b.durum.borrow().askiya_sira;
    gonder(&b.tx, Istek::GucAskiya);
    if !islenmesini_bekle(&b.durum, onceki, ASKIYA_BEKLE) {
        log::warn!("askiya alma: servis {} ms icinde istegi bitirmedi", ASKIYA_BEKLE.as_millis());
    }
}

/// Islenen askiya alma sayisi degisene ya da servis bitene dek bekler.
fn islenmesini_bekle(durum: &watch::Receiver<DurumOzeti>, onceki: u32, en_cok: Duration) -> bool {
    let son = Instant::now() + en_cok;
    loop {
        // Kanal servis bitince kapanir.
        if durum.has_changed().is_err() || durum.borrow().askiya_sira != onceki {
            return true;
        }
        if Instant::now() >= son {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// `GUID_CONSOLE_DISPLAY_STATE` verisi: 0 kapali, 1 acik, 2 kisik.
fn ekran_kapali_mi(durum: u32) -> bool {
    durum == 0
}

extern "system" fn olay_penceresi(hwnd: HWND, mesaj: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if mesaj == WM_POWERBROADCAST {
        let olay = wparam.0 as u32;
        BAGLAM.with_borrow_mut(|b| {
            let Some(b) = b.as_mut() else { return };
            match olay {
                PBT_APMSUSPEND => {
                    log::info!("guc: askiya aliniyor");
                    askiya_al(b);
                }
                PBT_APMRESUMEAUTOMATIC => {
                    log::info!("guc: uyanildi");
                    gonder(&b.tx, Istek::GucDevam);
                }
                PBT_POWERSETTINGCHANGE if lparam.0 != 0 => {
                    // SAFETY: PBT_POWERSETTINGCHANGE'de lparam, mesaj suresince gecerli bir
                    // POWERBROADCAST_SETTING'i gosterir; once baslik okunur, veri sadece
                    // DataLength yeterliyse okunur (Data dizisi basligin hemen ardindan gelir).
                    let (guid, kapali) = unsafe {
                        let p = lparam.0 as *const POWERBROADCAST_SETTING;
                        let guid = (*p).PowerSetting;
                        let uzunluk = (*p).DataLength as usize;
                        let veri = std::ptr::addr_of!((*p).Data) as *const u8;
                        let deger = if uzunluk >= 4 {
                            Some(std::ptr::read_unaligned(veri as *const u32))
                        } else if uzunluk >= 1 {
                            Some(u32::from(*veri))
                        } else {
                            None
                        };
                        (guid, deger.map(ekran_kapali_mi))
                    };
                    if guid == GUID_CONSOLE_DISPLAY_STATE
                        && let Some(k) = kapali
                        && b.ekran_kapali != Some(k)
                    {
                        log::info!("ekran {}", if k { "kapandi" } else { "acik" });
                        b.ekran_kapali = Some(k);
                        gonder(&b.tx, Istek::EkranKapali(k));
                    }
                }
                _ => {}
            }
        });
        return LRESULT(1);
    }
    // SAFETY: islenmeyen mesajlar degistirilmeden varsayilan isleve verilir.
    unsafe { DefWindowProcW(hwnd, mesaj, wparam, lparam) }
}

fn olay_dongusu(baglam: OlayBaglami) -> windows::core::Result<()> {
    BAGLAM.with_borrow_mut(|b| *b = Some(baglam));
    // SAFETY: NULL ad = bu surecin modulu.
    let ornek = unsafe { GetModuleHandleW(None)? };
    let sinif = w!("CoreXV2FanOlayPenceresi");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(olay_penceresi),
        hInstance: ornek.into(),
        lpszClassName: sinif,
        ..Default::default()
    };
    // SAFETY: `wc` gecerli bir pencere sinifi tanimi; sinif adi statik.
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: sinif yukarida kaydedildi; HWND_MESSAGE ebeveyni ile gorunmez, sadece mesaj
    // alan bir pencere olusur. Pencere bu is parcacigina aittir.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            sinif,
            w!("CoreXV2Fan olaylar"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(ornek.into()),
            None,
        )?
    };
    // Sadece mesaj alan pencereler yayin (broadcast) mesajlarini almaz: askiya alma/uyanma
    // ve ekran durumu bu pencereye ozel olarak kaydedilir. Kayitlar surec boyunca kalir.
    // SAFETY: hwnd bu is parcacigindaki gecerli pencere; HANDLE olarak verilmesi
    // DEVICE_NOTIFY_WINDOW_HANDLE ile belgelenmis kullanim.
    unsafe {
        RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE)?;
        RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE)?;
    }
    log::info!("guc ve ekran olaylari dinleniyor");
    let mut msg = MSG::default();
    // SAFETY: `msg` gecerli bir MSG; bu is parcacigindaki pencerelerin mesajlari islenir.
    // GetMessageW hata (-1) ya da WM_QUIT (0) donerse dongu biter.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Gizli bir mesaj penceresiyle guc ve ekran olaylarini dinler (kendi is parcaciginda).
///
/// Askiya alma -> `GucAskiya` (servis isleyene kadar en fazla 1,5 sn beklenir), uyanis -> `GucDevam`, ekran kapandi/acildi -> `EkranKapali` (sadece degisince).
/// Oturum sonu burada degil: `kabuk::son_birakma`.
pub fn olaylari_dinle(tx: mpsc::Sender<Istek>, durum: watch::Receiver<DurumOzeti>) {
    let baglam = OlayBaglami { tx, durum, ekran_kapali: None };
    let sonuc = std::thread::Builder::new().name("windows-olaylar".into()).spawn(move || {
        if let Err(e) = olay_dongusu(baglam) {
            log::error!("guc olaylari dinlenemiyor: {e}");
        }
    });
    if let Err(e) = sonuc {
        log::error!("olay is parcacigi baslatilamadi: {e}");
    }
}

// ---------------------------------------------------------------- Synapse sureci

/// Surec adlari arasinda Synapse var mi (buyuk/kucuk harf duyarsiz).
pub fn synapse_var_mi<'a>(adlar: impl IntoIterator<Item = &'a OsStr>) -> bool {
    adlar.into_iter().any(|a| a.to_str().is_some_and(|s| s.eq_ignore_ascii_case(SYNAPSE_SURECI)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynapseKenari {
    Acildi,
    Kapandi,
}

/// Synapse'in acik/kapali durumundaki degisimleri bulur; ayni durum tekrar bildirilmez.
/// Baslangic durumu "kapali"dir (servis de oyle baslar): acilista Synapse aciksa `Acildi` gelir.
#[derive(Debug, Default)]
pub struct SynapseIzleyici {
    acik: bool,
}

impl SynapseIzleyici {
    pub fn guncelle(&mut self, acik: bool) -> Option<SynapseKenari> {
        if acik == self.acik {
            return None;
        }
        self.acik = acik;
        Some(if acik { SynapseKenari::Acildi } else { SynapseKenari::Kapandi })
    }
}

/// 5 sn'de bir surec listesine bakar (sadece adlar; islemci/bellek okunmaz) ve Synapse
/// acilip kapandiginda servise bildirir. Servis kapaninca is parcacigi biter.
pub fn synapse_izle(tx: mpsc::Sender<Istek>) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let sonuc = std::thread::Builder::new().name("synapse-izle".into()).spawn(move || {
        let mut sistem = System::new();
        let mut izleyici = SynapseIzleyici::default();
        while !tx.is_closed() {
            sistem.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
            let acik = synapse_var_mi(sistem.processes().values().map(|p| p.name()));
            if let Some(k) = izleyici.guncelle(acik) {
                let istek = match k {
                    SynapseKenari::Acildi => Istek::SynapseAcildi,
                    SynapseKenari::Kapandi => Istek::SynapseKapandi,
                };
                if tx.blocking_send(istek).is_err() {
                    break;
                }
            }
            std::thread::sleep(SYNAPSE_ARALIK);
        }
    });
    if let Err(e) = sonuc {
        log::error!("synapse izleme baslatilamadi: {e}");
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn mutex_adi_1_1_ile_ayni() {
        assert_eq!(MUTEX_ADI, "Local\\CoreXV2Fan_TekKopya");
    }

    #[test]
    fn run_komutu_tirnakli_ve_tepsi_bayrakli() {
        let exe = PathBuf::from(r"C:\Users\a b\AppData\Local\Programs\CoreXV2Fan\CoreXV2Fan.exe");
        assert_eq!(
            baslangic_komutu(&exe),
            r#""C:\Users\a b\AppData\Local\Programs\CoreXV2Fan\CoreXV2Fan.exe" --tepsi"#
        );
        assert_eq!(RUN_ANAHTARI, r"Software\Microsoft\Windows\CurrentVersion\Run");
        assert_eq!(RUN_DEGERI, "CoreXV2Fan");
    }

    #[test]
    fn run_kaydi_sadece_gerekince_degisir() {
        let b = r#""C:\Programs\CoreXV2Fan\CoreXV2Fan.exe" --tepsi"#;
        assert_eq!(baslangic_eylemi(true, Some(b), b), None);
        assert_eq!(baslangic_eylemi(true, Some(&b.to_lowercase()), b), None, "yol buyuk/kucuk harf duyarsiz");
        assert_eq!(
            baslangic_eylemi(true, Some(r#""D:\eski\CoreXV2Fan.exe" --tepsi"#), b),
            Some(true),
            "eski yol duzeltilir"
        );
        assert_eq!(baslangic_eylemi(true, None, b), Some(true));
        assert_eq!(baslangic_eylemi(false, Some(b), b), Some(false));
        assert_eq!(baslangic_eylemi(false, None, b), None);
    }

    #[test]
    fn synapse_adi_buyuk_kucuk_harf_duyarsiz() {
        let adlar = ["explorer.exe", "razerappengine.EXE"].map(OsStr::new);
        assert!(synapse_var_mi(adlar));
        let adlar = ["explorer.exe", "RazerAppEngine.exe.bak", "Razer Synapse.exe"].map(OsStr::new);
        assert!(!synapse_var_mi(adlar));
        assert!(!synapse_var_mi(std::iter::empty()));
    }

    #[test]
    fn synapse_sadece_kenarlarda_bildirilir() {
        let mut iz = SynapseIzleyici::default();
        let listeler: [&[&str]; 6] = [
            &["explorer.exe"],
            &["explorer.exe", "RazerAppEngine.exe"],
            &["RazerAppEngine.exe", "RazerAppEngine.exe"],
            &["RazerAppEngine.exe"],
            &["explorer.exe"],
            &[],
        ];
        let kenarlar: Vec<_> = listeler.iter().map(|l| iz.guncelle(synapse_var_mi(l.iter().map(OsStr::new)))).collect();
        assert_eq!(kenarlar, vec![None, Some(SynapseKenari::Acildi), None, None, Some(SynapseKenari::Kapandi), None]);
    }

    #[test]
    fn acilista_synapse_aciksa_acildi_gelir() {
        let mut iz = SynapseIzleyici::default();
        assert_eq!(iz.guncelle(true), Some(SynapseKenari::Acildi));
        assert_eq!(iz.guncelle(true), None);
    }

    #[test]
    fn askiya_ve_cikis_servisi_bekler() {
        let ozet = |bagli, askiya_sira| DurumOzeti {
            bagli,
            bekliyor: false,
            askiya_sira,
            synapse: cekirdek::servis::SynapseDurumu::Kapali,
            kasa_c: None,
            gpu: None,
            gpu_adlari: vec![],
            fan_rpm: None,
            hedef_rpm: None,
            aktif_profil: String::new(),
            bantlar: vec![],
        };
        let kisa = Duration::from_millis(60);
        let (tx, rx) = watch::channel(ozet(false, 3));
        assert!(!islenmesini_bekle(&rx, 3, kisa), "bagli degilken de beklenir");
        let is = std::thread::spawn(move || {
            std::thread::sleep(kisa);
            tx.send(ozet(false, 4)).unwrap();
            std::thread::sleep(kisa);
        });
        assert!(islenmesini_bekle(&rx, 3, Duration::from_secs(5)));
        assert!(islenmesini_bekle(&rx, 4, Duration::from_secs(5)));
        is.join().unwrap();
    }

    #[test]
    fn ekran_durumu() {
        assert!(ekran_kapali_mi(0));
        assert!(!ekran_kapali_mi(1));
        assert!(!ekran_kapali_mi(2), "kisik ekran kapali sayilmaz");
    }
}
