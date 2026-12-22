//! Masaustu, Baslat menusu ve gorev cubugu simgesi: Windows ucunde de kisayolun simgesini
//! gosterir. Tema degisince o renkte bir .ico yazilir ve bu exe'yi gosteren kisayollar ona
//! yonlendirilir; Klasik yesilinde kisayol yine exe'nin kendi simgesini kullanir.
//!
//! Sadece `KISAYOL` adindaki ve hedefi bu exe olan kisayollara dokunulur. Kisayol yoksa (or.
//! tasinabilir surum, gelistirme derlemesi) hicbir dosya yazilmaz. .ico'lar exe'nin yanindadir;
//! kaldirma onlari siler (`kurulum_kancalari.nsh`).

use crate::kabuk::{self, Kabuk, PENCERE};
use crate::simge::{self, Renk};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_UserPinned, IShellLinkW, ITaskbarList, KF_FLAG_DEFAULT, SHCNE_UPDATEITEM,
    SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath, ShellLink, TaskbarList,
};
use windows::core::{GUID, Interface, PCWSTR};

type Sonuc<T> = Result<T, Box<dyn std::error::Error>>;

/// Kurulumun olusturdugu kisayolun adi (PRODUCTNAME).
const KISAYOL: &str = "CoreXV2Fan.lnk";
const ICO_ONEKI: &str = "simge_";
/// Tema duzenlenirken her ara renk icin dosya yazilmasin.
pub const DEGISINCE: Duration = Duration::from_millis(800);
/// Acilista: kurulumun son sayfasi masaustu kisayolunu uygulama acilirken de yaziyor olabilir.
pub const ACILISTA: Duration = Duration::from_secs(5);

fn genis(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn metin(tampon: &[u16]) -> OsString {
    OsString::from_wide(&tampon[..tampon.iter().position(|c| *c == 0).unwrap_or(tampon.len())])
}

/// Is parcacigi boyunca COM; dustugunde kapatir.
struct Com;
impl Com {
    fn ac() -> windows::core::Result<Com> {
        // SAFETY: CoUninitialize sadece basarili acilistan sonra, ayni is parcaciginda (Drop).
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Com)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: `ac` basarili oldugu icin eslesen bir CoInitializeEx var.
        unsafe { CoUninitialize() };
    }
}

fn klasor(kimlik: &GUID) -> Option<PathBuf> {
    // SAFETY: donen dize kopyalandiktan sonra CoTaskMemFree ile birakilir.
    unsafe {
        let p = SHGetKnownFolderPath(kimlik, KF_FLAG_DEFAULT, None).ok()?;
        let yol = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0 as *const _));
        Some(yol)
    }
}

fn klasorler() -> Vec<PathBuf> {
    let sabit = klasor(&FOLDERID_UserPinned).map(|k| k.join("TaskBar"));
    [klasor(&FOLDERID_Desktop), klasor(&FOLDERID_Programs), sabit].into_iter().flatten().collect()
}

struct Baglanti {
    link: IShellLinkW,
    dosya: IPersistFile,
    yol: PathBuf,
}

impl Baglanti {
    fn ac(yol: &Path) -> Sonuc<Baglanti> {
        // SAFETY: COM bu is parcaciginda acik (cagiranlar `Com` tutar); dize cagri boyunca yasar.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let dosya: IPersistFile = link.cast()?;
            dosya.Load(PCWSTR(genis(yol).as_ptr()), STGM_READWRITE)?;
            Ok(Baglanti { link, dosya, yol: yol.to_owned() })
        }
    }

    fn hedefi_mi(&self, exe: &Path) -> bool {
        let mut t = [0u16; 1024];
        // SAFETY: tampon uzunluguyla verilir; bulma verisi istenmez.
        let tamam = unsafe { self.link.GetPath(&mut t, std::ptr::null_mut(), 0) }.is_ok();
        tamam && metin(&t).to_string_lossy().to_lowercase() == exe.to_string_lossy().to_lowercase()
    }

    fn simge(&self) -> Sonuc<OsString> {
        let mut t = [0u16; 1024];
        let mut sira = 0;
        // SAFETY: tampon uzunluguyla verilir.
        unsafe { self.link.GetIconLocation(&mut t, &mut sira)? };
        Ok(metin(&t))
    }

    /// Bos yol: hedefin (exe'nin) kendi simgesi.
    fn simge_koy(&self, ico: &Path) -> Sonuc<()> {
        let yol = genis(&self.yol);
        // SAFETY: dizeler cagrilar boyunca yasar; SHCNF_PATHW sifirla biten genis dize bekler.
        unsafe {
            self.link.SetIconLocation(PCWSTR(genis(ico).as_ptr()), 0)?;
            self.dosya.Save(PCWSTR::null(), true)?;
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW | SHCNF_FLUSH, Some(yol.as_ptr().cast()), None);
        }
        Ok(())
    }
}

/// Icerige bagli ad: Windows simgeyi yola gore onbellekte tuttugu icin ayni yola baska resim yazilmaz.
fn ico_adi(r: Renk, veri: &[u8]) -> String {
    let ozet = veri.iter().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    format!("{ICO_ONEKI}{:02x}{:02x}{:02x}_{ozet:08x}.ico", r[0], r[1], r[2])
}

fn ico_hazirla(dizin: &Path, r: Renk) -> Sonuc<PathBuf> {
    let veri = simge::ico(r)?;
    let yol = dizin.join(ico_adi(r, &veri));
    if std::fs::metadata(&yol).is_ok_and(|m| m.len() == veri.len() as u64) {
        return Ok(yol);
    }
    let gecici = yol.with_extension("tmp");
    std::fs::write(&gecici, veri)?;
    std::fs::rename(&gecici, &yol)?;
    Ok(yol)
}

/// Kisayollari `r` rengine getirir; degisen kisayol sayisini doner.
fn guncelle(exe: &Path, klasorler: &[PathBuf], r: Renk) -> Sonuc<usize> {
    let bagli: Vec<Baglanti> = klasorler
        .iter()
        .map(|k| k.join(KISAYOL))
        .filter(|y| y.is_file())
        .filter_map(|y| Baglanti::ac(&y).inspect_err(|e| log::warn!("kisayol okunamadi ({}): {e}", y.display())).ok())
        .filter(|b| b.hedefi_mi(exe))
        .collect();
    if bagli.is_empty() {
        return Ok(0);
    }
    let dizin = exe.parent().ok_or("exe klasoru yok")?;
    let ico = if r == simge::VARSAYILAN { PathBuf::new() } else { ico_hazirla(dizin, r)? };
    let mut degisen = 0;
    let mut hata = false;
    for b in &bagli {
        if b.simge().is_ok_and(|s| s == ico.as_os_str()) {
            continue;
        }
        match b.simge_koy(&ico) {
            Ok(()) => degisen += 1,
            Err(e) => {
                hata = true;
                log::warn!("kisayol simgesi degistirilemedi ({}): {e}", b.yol.display());
            }
        }
    }
    // Eski renklerin dosyalari; degistirilemeyen kisayol hala birini gosteriyor olabilir.
    if !hata {
        for d in std::fs::read_dir(dizin)?.flatten() {
            let ad = d.file_name().to_string_lossy().into_owned();
            if ad.starts_with(ICO_ONEKI) && ad.ends_with(".ico") && d.path() != ico {
                let _ = std::fs::remove_file(d.path());
            }
        }
    }
    Ok(degisen)
}

/// Gorev cubugu acik pencerenin simgesini kendiliginden yenilemez: dugmesi yeniden olusturulur.
fn dugmeyi_tazele(pencere: isize) -> windows::core::Result<()> {
    let h = HWND(pencere as *mut _);
    // SAFETY: COM acik; pencere bu arada kapandiysa cagrilar etkisizdir.
    unsafe {
        let t: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        t.HrInit()?;
        t.DeleteTab(h)?;
        std::thread::sleep(Duration::from_millis(300));
        t.AddTab(h)
    }
}

fn uygula(app: &AppHandle) -> Sonuc<()> {
    let Some(k) = app.try_state::<Kabuk>() else { return Ok(()) };
    let r = simge::renk(&k.ayarlar().gorunum);
    let _com = Com::ac()?;
    let n = guncelle(&std::env::current_exe()?, &klasorler(), r)?;
    if n == 0 {
        return Ok(());
    }
    log::info!("{n} kisayolun simgesi temaya gore degisti");
    if let Some(w) = app.get_webview_window(PENCERE).filter(|w| w.is_visible().unwrap_or(false)) {
        // Explorer yeni kisayolu okuyana kadar dugme eski simgeyle gelir.
        std::thread::sleep(Duration::from_secs(1));
        dugmeyi_tazele(w.hwnd()?.0 as isize)?;
    }
    Ok(())
}

/// Bir sure sonra (araya yeni istek girmezse) kisayollari ayarlardaki temaya getirir.
pub fn zamanla(app: &AppHandle, gecikme: Duration) {
    static SIRA: AtomicU64 = AtomicU64::new(0);
    static IS: Mutex<()> = Mutex::new(());
    let benim = SIRA.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(gecikme);
        let _tek = IS.lock().unwrap_or_else(|z| z.into_inner());
        if SIRA.load(Ordering::SeqCst) != benim || kabuk::cikiyor(&app) {
            return;
        }
        if let Err(e) = uygula(&app) {
            log::warn!("kisayol simgeleri guncellenemedi: {e}");
        }
    });
}

#[cfg(test)]
mod testler {
    use super::*;

    const BUZ: Renk = [0x6c, 0xc3, 0xff];

    fn kisayol_yap(yol: &Path, hedef: &Path) {
        // SAFETY: testte COM acik, dizeler cagrilar boyunca yasar.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(PCWSTR(genis(hedef).as_ptr())).unwrap();
            let d: IPersistFile = link.cast().unwrap();
            d.Save(PCWSTR(genis(yol).as_ptr()), true).unwrap();
        }
    }

    fn icolar(d: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|u| u == "ico")).collect()
    }

    #[test]
    fn kisayol_temayi_izler() {
        let _com = Com::ac().unwrap();
        let t = tempfile::tempdir().unwrap();
        // Kisa (8.3) gecici yol, kisayolun dondurdugu uzun yola esit olmaz.
        let kok = PathBuf::from(std::fs::canonicalize(t.path()).unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
        let (kur, masa, baslat) = (kok.join("kurulum"), kok.join("masa"), kok.join("baslat"));
        for d in [&kur, &masa, &baslat] {
            std::fs::create_dir(d).unwrap();
        }
        let (exe, baska) = (kur.join("CoreXV2Fan.exe"), kur.join("baska.exe"));
        std::fs::write(&exe, b"").unwrap();
        std::fs::write(&baska, b"").unwrap();
        std::fs::write(kur.join("logo.ico"), b"").unwrap();
        kisayol_yap(&masa.join(KISAYOL), &exe);
        kisayol_yap(&baslat.join(KISAYOL), &baska);
        let yerler = [masa.clone(), baslat.clone(), kok.join("yok")];
        let simgesi = |d: &Path| PathBuf::from(Baglanti::ac(&d.join(KISAYOL)).unwrap().simge().unwrap());

        // varsayilan renkte dokunulmaz
        assert_eq!(guncelle(&exe, &yerler, simge::VARSAYILAN).unwrap(), 0);
        assert_eq!(icolar(&kur).len(), 1);

        assert_eq!(guncelle(&exe, &yerler, BUZ).unwrap(), 1);
        let mavi = simgesi(&masa);
        assert!(mavi.is_file() && mavi.starts_with(&kur), "{}", mavi.display());
        // Windows dosyayi kucuk ve buyuk boyda acabiliyor
        for n in [48, 256] {
            use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IMAGE_ICON, LR_LOADFROMFILE, LoadImageW};
            // SAFETY: yol cagri boyunca yasar; simge hemen yok edilir.
            unsafe {
                let h = LoadImageW(None, PCWSTR(genis(&mavi).as_ptr()), IMAGE_ICON, n, n, LR_LOADFROMFILE).unwrap();
                DestroyIcon(HICON(h.0)).unwrap();
            }
        }
        assert_eq!(simgesi(&baslat), PathBuf::new(), "baska programin kisayolu degismez");
        assert!(Baglanti::ac(&masa.join(KISAYOL)).unwrap().hedefi_mi(&exe));
        assert_eq!(guncelle(&exe, &yerler, BUZ).unwrap(), 0, "ayni renkte yeniden yazilmaz");

        assert_eq!(guncelle(&exe, &yerler, [255, 128, 0]).unwrap(), 1);
        assert_ne!(simgesi(&masa), mavi);
        assert!(!mavi.exists(), "eski rengin dosyasi silinir");

        assert_eq!(guncelle(&exe, &yerler, simge::VARSAYILAN).unwrap(), 1);
        assert_eq!(simgesi(&masa), PathBuf::new());
        assert_eq!(icolar(&kur), [kur.join("logo.ico")], "sadece kendi dosyalarimiz silinir");
    }

    #[test]
    fn kisayol_yoksa_dosya_yazilmaz() {
        let _com = Com::ac().unwrap();
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("CoreXV2Fan.exe");
        assert_eq!(guncelle(&exe, &[t.path().to_owned()], BUZ).unwrap(), 0);
        assert!(icolar(t.path()).is_empty());
    }
}
