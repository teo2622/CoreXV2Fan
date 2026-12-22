//! Kucuk gunluk yazicisi: `%APPDATA%\CoreXV2Fan\gunluk.txt`.
//!
//! Her satir `2026-12-20 14:03:11 UYARI mesaj` (yerel saat). Dosya 1 MB'i gecerse
//! `gunluk.1.txt`'ye kaydirilir (tek yedek, eskisi silinir).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Kaydirma siniri (bayt).
pub const SINIR: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zaman {
    pub yil: u16,
    pub ay: u16,
    pub gun: u16,
    pub saat: u16,
    pub dakika: u16,
    pub saniye: u16,
}

/// Yerel saat (Windows `GetLocalTime`).
pub fn simdi() -> Zaman {
    // SAFETY: GetLocalTime parametresizdir ve her zaman gecerli bir SYSTEMTIME doner.
    let s = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Zaman { yil: s.wYear, ay: s.wMonth, gun: s.wDay, saat: s.wHour, dakika: s.wMinute, saniye: s.wSecond }
}

pub fn seviye_adi(s: log::Level) -> &'static str {
    match s {
        log::Level::Error => "HATA",
        log::Level::Warn => "UYARI",
        log::Level::Info => "BILGI",
        log::Level::Debug => "AYRINTI",
        log::Level::Trace => "IZ",
    }
}

/// Tek gunluk satiri (sonunda CRLF). Mesajdaki satir sonlari bosluga cevrilir.
pub fn satir(z: Zaman, seviye: log::Level, mesaj: &str) -> String {
    let mesaj = mesaj.replace(['\r', '\n'], " ");
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {} {}\r\n",
        z.yil,
        z.ay,
        z.gun,
        z.saat,
        z.dakika,
        z.saniye,
        seviye_adi(seviye),
        mesaj
    )
}

struct Ic {
    dosya: Option<File>,
    boyut: u64,
    /// Kaydirma ve bastan yazma ikisi de basarisiz olunca, bu zamana kadar yeniden denenmez.
    kaydirma_yasak: Option<Instant>,
}

/// Kaydirma tamamen basarisiz olunca yeniden denemeden once beklenen sure.
const KAYDIRMA_ARASI: Duration = Duration::from_secs(60);

pub struct Gunluk {
    yol: PathBuf,
    yedek: PathBuf,
    sinir: u64,
    ic: Mutex<Ic>,
}

impl Gunluk {
    pub fn yeni(yol: PathBuf, sinir: u64) -> Self {
        let yedek = yedek_yolu(&yol);
        Gunluk { yol, yedek, sinir, ic: Mutex::new(Ic { dosya: None, boyut: 0, kaydirma_yasak: None }) }
    }

    fn ac(&self, ic: &mut Ic) -> std::io::Result<()> {
        if let Some(d) = self.yol.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = OpenOptions::new().create(true).append(true).open(&self.yol)?;
        ic.boyut = f.metadata()?.len();
        ic.dosya = Some(f);
        Ok(())
    }

    /// Bir satir yazar; dosya sinirini gececekse once kaydirir. Hatalar yutulur
    /// (gunluk yazilamiyor diye uygulama durmaz).
    pub fn yaz(&self, satir: &str) {
        let mut ic = self.ic.lock().unwrap_or_else(|z| z.into_inner());
        if ic.dosya.is_none() && self.ac(&mut ic).is_err() {
            return;
        }
        let ek = satir.len() as u64;
        let yasak = ic.kaydirma_yasak.is_some_and(|t| Instant::now() < t);
        if ic.boyut > 0 && ic.boyut + ek > self.sinir && !yasak {
            ic.dosya = None;
            if std::fs::rename(&self.yol, &self.yedek).is_ok() {
                if self.ac(&mut ic).is_err() {
                    return;
                }
            } else {
                // Yedek adi kullanilamiyor: her satirda yeniden denememek icin dosya bastan
                // yazilir; o da olmazsa bir sure sinir asilarak eklenir.
                match OpenOptions::new().create(true).write(true).truncate(true).open(&self.yol) {
                    Ok(f) => {
                        ic.dosya = Some(f);
                        ic.boyut = 0;
                        let not =
                            self::satir(simdi(), log::Level::Warn, "gunluk kaydirilamadi; dosya bastan yaziliyor");
                        if let Some(f) = ic.dosya.as_mut()
                            && f.write_all(not.as_bytes()).is_ok()
                        {
                            ic.boyut += not.len() as u64;
                        }
                    }
                    Err(_) => {
                        ic.kaydirma_yasak = Some(Instant::now() + KAYDIRMA_ARASI);
                        if self.ac(&mut ic).is_err() {
                            return;
                        }
                    }
                }
            }
        }
        if let Some(f) = ic.dosya.as_mut()
            && f.write_all(satir.as_bytes()).is_ok()
        {
            ic.boyut += ek;
        }
    }
}

/// `gunluk.txt` -> `gunluk.1.txt`.
fn yedek_yolu(yol: &Path) -> PathBuf {
    let govde = yol.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "gunluk".into());
    let uzanti = yol.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    yol.with_file_name(format!("{govde}.1{uzanti}"))
}

impl log::Log for Gunluk {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || (m.level() == log::Level::Debug && bizim(m.target()))
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        // Baska kutuphanelerin (tauri, wry...) bilgi satirlari gunlugu sisirmesin.
        if r.level() > log::Level::Warn && !bizim(r.target()) {
            return;
        }
        let s = satir(simdi(), r.level(), &r.args().to_string());
        #[cfg(debug_assertions)]
        eprint!("{s}");
        self.yaz(&s);
    }

    fn flush(&self) {
        let mut ic = self.ic.lock().unwrap_or_else(|z| z.into_inner());
        if let Some(f) = ic.dosya.as_mut() {
            let _ = f.flush();
        }
    }
}

fn bizim(hedef: &str) -> bool {
    hedef.starts_with("cekirdek") || hedef.starts_with("CoreXV2Fan")
}

/// Kuresel gunlukcuyu kurar. Hata ayiklama derlemesinde satirlar ayrica stderr'e de yazilir.
/// Birden cok cagrilirsa ilki gecerlidir.
pub fn kur(yol: PathBuf) {
    static GUNLUK: OnceLock<Gunluk> = OnceLock::new();
    let g = GUNLUK.get_or_init(|| Gunluk::yeni(yol, SINIR));
    if log::set_logger(g).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    const Z: Zaman = Zaman { yil: 2026, ay: 12, gun: 20, saat: 14, dakika: 3, saniye: 11 };

    #[test]
    fn satir_bicimi() {
        assert_eq!(satir(Z, log::Level::Warn, "mesaj"), "2026-12-20 14:03:11 UYARI mesaj\r\n");
        assert_eq!(satir(Z, log::Level::Error, "a\nb"), "2026-12-20 14:03:11 HATA a b\r\n");
        let z = Zaman { yil: 2027, ay: 1, gun: 2, saat: 3, dakika: 4, saniye: 5 };
        assert_eq!(satir(z, log::Level::Info, "x"), "2027-01-02 03:04:05 BILGI x\r\n");
    }

    #[test]
    fn yedek_adi() {
        assert_eq!(yedek_yolu(Path::new(r"C:\a\gunluk.txt")), PathBuf::from(r"C:\a\gunluk.1.txt"));
    }

    #[test]
    fn sinirda_tek_yedege_kaydirir() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("alt").join("gunluk.txt");
        let yedek = dizin.path().join("alt").join("gunluk.1.txt");
        let g = Gunluk::yeni(yol.clone(), 100);
        let s = satir(Z, log::Level::Info, "01234567890123456789012345678901"); // 60 bayt
        assert_eq!(s.len(), 60);
        g.yaz(&s);
        assert!(yol.is_file(), "dizin ve dosya olusturulur");
        assert!(!yedek.exists());
        g.yaz(&s); // 120 > 100: once kaydirir
        assert_eq!(std::fs::read_to_string(&yedek).unwrap(), s);
        assert_eq!(std::fs::read_to_string(&yol).unwrap(), s);
        g.yaz(&s); // tekrar: eski yedek silinir, tek yedek kalir
        assert_eq!(std::fs::read_to_string(&yedek).unwrap(), s);
        assert_eq!(std::fs::read_to_string(&yol).unwrap(), s);
        let dosyalar = std::fs::read_dir(dizin.path().join("alt")).unwrap().count();
        assert_eq!(dosyalar, 2);
    }

    #[test]
    fn var_olan_dosyanin_boyunu_hesaba_katar() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("gunluk.txt");
        std::fs::write(&yol, "x".repeat(90)).unwrap();
        let g = Gunluk::yeni(yol.clone(), 100);
        g.yaz("0123456789AB");
        assert_eq!(std::fs::read_to_string(dizin.path().join("gunluk.1.txt")).unwrap().len(), 90);
        assert_eq!(std::fs::read_to_string(&yol).unwrap(), "0123456789AB");
    }

    #[test]
    fn kaydirilamazsa_bastan_yazar_ve_her_satirda_denemez() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("gunluk.txt");
        // Yedek adinda bir dizin: yeniden adlandirma basarisiz olur.
        std::fs::create_dir(dizin.path().join("gunluk.1.txt")).unwrap();
        let g = Gunluk::yeni(yol.clone(), 100);
        let s = satir(Z, log::Level::Info, "01234567890123456789012345678901"); // 60 bayt
        g.yaz(&s);
        g.yaz(&s);
        let icerik = std::fs::read_to_string(&yol).unwrap();
        assert!(icerik.contains("UYARI gunluk kaydirilamadi"), "{icerik}");
        assert!(icerik.ends_with(&s));
        assert!(icerik.len() < 100 + s.len(), "dosya buyumeye devam etmez");
        assert!(dizin.path().join("gunluk.1.txt").is_dir());
    }

    #[test]
    fn tek_satir_siniri_gecse_de_yazilir() {
        let dizin = tempfile::tempdir().unwrap();
        let yol = dizin.path().join("gunluk.txt");
        let g = Gunluk::yeni(yol.clone(), 10);
        g.yaz("bu satir sinirdan uzun");
        assert_eq!(std::fs::read_to_string(&yol).unwrap(), "bu satir sinirdan uzun");
    }
}
