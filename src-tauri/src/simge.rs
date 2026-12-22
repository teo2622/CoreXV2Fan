//! Pencere ve tepsi simgesi: logo etkin temanin vurgu rengine boyanir.
//!
//! Exe'nin simgesi (`icons/icon.ico`) derlemede sabittir, Klasik yesilinde kalir. Masaustu ve gorev
//! cubugu kisayolun simgesini gosterir; onu `kisayol.rs` degistirir.
//! `icons/tema_<boy>.png`: solda kutu, sagda logonun ortusu (`araclar/simge_uret.py` uretir).

use crate::kabuk::{Kabuk, PENCERE};
use serde_json::Value;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, SM_CXSMICON, SendMessageW, WM_SETICON,
};

pub type Renk = [u8; 3];

/// Hazir temalarin vurgu renkleri; ilki varsayilan (`ui/temalar.js` ile ayni, test karsilastirir).
const VURGULAR: [(&str, Renk); 4] = [
    ("klasik", [0x4f, 0xd1, 0x5a]),
    ("buz", [0x6c, 0xc3, 0xff]),
    ("ametist", [0xb6, 0x9c, 0xff]),
    ("kagit", [0x0f, 0x76, 0x6e]),
];

/// Klasik temanin rengi: exe'nin kendi simgesi.
pub const VARSAYILAN: Renk = VURGULAR[0].1;

const KAYNAKLAR: [(u32, &[u8]); 11] = [
    (16, include_bytes!("../icons/tema_16.png")),
    (20, include_bytes!("../icons/tema_20.png")),
    (24, include_bytes!("../icons/tema_24.png")),
    (32, include_bytes!("../icons/tema_32.png")),
    (40, include_bytes!("../icons/tema_40.png")),
    (48, include_bytes!("../icons/tema_48.png")),
    (64, include_bytes!("../icons/tema_64.png")),
    (72, include_bytes!("../icons/tema_72.png")),
    (96, include_bytes!("../icons/tema_96.png")),
    (128, include_bytes!("../icons/tema_128.png")),
    (256, include_bytes!("../icons/tema_256.png")),
];

/// `#rrggbb`; baska bicimler arayuzde de gecersizdir.
fn renk_coz(s: &str) -> Option<Renk> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// `Ayarlar.gorunum`un vurgu rengi (`temalar.js`teki `temaCoz` ile ayni kurallar).
fn vurgu(gorunum: &Value) -> Renk {
    let metin = |v: &Value| v.as_str().map(str::to_owned);
    let hazir = metin(&gorunum["hazir"]);
    let taban = VURGULAR.iter().find(|(id, _)| Some(*id) == hazir.as_deref()).unwrap_or(&VURGULAR[0]).1;
    if gorunum["mod"].as_str() != Some("ozel") {
        return taban;
    }
    metin(&gorunum["renkler"]["vurgu"]).and_then(|s| renk_coz(&s)).unwrap_or(taban)
}

/// Koyu vurgular (or. Kagit) koyu kutuda okunsun diye acilir.
fn parlat(mut r: Renk) -> Renk {
    let isik = |r: Renk| (u32::from(r[0]) * 30 + u32::from(r[1]) * 59 + u32::from(r[2]) * 11) / 100;
    while isik(r) < 135 {
        r = r.map(|b| (u32::from(b) * 108 / 100 + 3).min(255) as u8);
    }
    r
}

/// Ayarlardaki temanin simge rengi.
pub fn renk(gorunum: &Value) -> Renk {
    parlat(vurgu(gorunum))
}

/// En az `istenen` boyda (yoksa en buyuk) simge; RGBA.
fn boya(r: Renk, istenen: u32) -> tauri::Result<Image<'static>> {
    let (boy, png) = KAYNAKLAR.iter().find(|(b, _)| *b >= istenen).unwrap_or(&KAYNAKLAR[KAYNAKLAR.len() - 1]);
    let serit = Image::from_bytes(png)?;
    let n = *boy as usize;
    let mut cikis = Vec::with_capacity(n * n * 4);
    for satir in serit.rgba().chunks_exact(n * 8) {
        let (kutu, ortu) = satir.split_at(n * 4);
        for (k, o) in kutu.as_chunks::<4>().0.iter().zip(ortu.as_chunks::<4>().0) {
            let o = u32::from(o[0]);
            for i in 0..3 {
                cikis.push(((u32::from(k[i]) * (255 - o) + u32::from(r[i]) * o + 127) / 255) as u8);
            }
            cikis.push(k[3]);
        }
    }
    Ok(Image::new_owned(cikis, *boy, *boy))
}

/// Butun boylariyla .ico dosyasi (32 bit BMP kayitlari; PNG kodlayici gerekmez).
pub fn ico(r: Renk) -> tauri::Result<Vec<u8>> {
    let mut kayitlar = Vec::new();
    for (boy, _) in KAYNAKLAR {
        let resim = boya(r, boy)?;
        let maske = (boy as usize).div_ceil(32) * 4 * boy as usize; // 1 bit, satirlar 4 bayta tamamlanir
        let mut b = Vec::with_capacity(40 + resim.rgba().len() + maske);
        // BITMAPINFOHEADER; yukseklik piksel + maske icin iki kat
        for v in [40, boy, 2 * boy, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for satir in resim.rgba().chunks_exact(boy as usize * 4).rev() {
            b.extend(satir.as_chunks::<4>().0.iter().flat_map(|&[r, g, m, a]| [m, g, r, a]));
        }
        b.resize(b.len() + maske, 0); // saydamligi alfa belirler
        kayitlar.push((boy, b));
    }
    let mut cikis = vec![0, 0, 1, 0, kayitlar.len() as u8, 0];
    let mut yer = 6 + 16 * kayitlar.len();
    for (boy, b) in &kayitlar {
        let kenar = *boy as u8; // 256 dosyada 0 yazilir
        cikis.extend_from_slice(&[kenar, kenar, 0, 0, 1, 0, 32, 0]);
        cikis.extend_from_slice(&(b.len() as u32).to_le_bytes());
        cikis.extend_from_slice(&(yer as u32).to_le_bytes());
        yer += b.len();
    }
    cikis.extend(kayitlar.into_iter().flat_map(|(_, b)| b));
    Ok(cikis)
}

/// Tepsi icin, Windows'un kucuk simge boyunda.
pub fn tepsi_simgesi(r: Renk) -> tauri::Result<Image<'static>> {
    // SAFETY: parametresiz sistem sorgusu.
    let boy = unsafe { GetSystemMetrics(SM_CXSMICON) };
    boya(r, u32::try_from(boy).unwrap_or(16))
}

/// Pencerenin buyuk simgesi (ICON_BIG, or. Alt+Tab). Windows tutamaci sahiplenmez: ayni renkte acilan
/// pencereler ayni tutamaci kullanir, renk ya da boy degisince eskisi yok edilir.
struct BuyukSimge {
    renk: Renk,
    boy: u32,
    tutamac: isize,
}
static BUYUK: Mutex<Option<BuyukSimge>> = Mutex::new(None);

fn hicon(resim: &Image<'_>) -> windows::core::Result<HICON> {
    let maske = vec![0u8; resim.rgba().len() / 4]; // saydamligi piksellerin alfasi belirler
    let bgra: Vec<u8> = resim.rgba().as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
    // SAFETY: tamponlar cagri boyunca yasar; 32 bit piksel verisi w*h*4 bayt, 1 bitlik maskenin
    // gerektirdiginden buyuk olan `maske` w*h bayttir.
    unsafe { CreateIcon(None, resim.width() as i32, resim.height() as i32, 1, 32, maske.as_ptr(), bgra.as_ptr()) }
}

/// Ana is parcaciginda cagrilir (pencere orada yasar).
fn pencereye_koy(w: &WebviewWindow, r: Renk) -> Result<(), Box<dyn std::error::Error>> {
    let olcek = w.scale_factor()?;
    w.set_icon(boya(r, (16.0 * olcek).round() as u32)?)?;

    let boy = (32.0 * olcek).round() as u32;
    let pencere = HWND(w.hwnd()?.0);
    let mut b = BUYUK.lock().unwrap_or_else(|z| z.into_inner());
    let eski = match b.as_ref() {
        Some(s) if s.renk == r && s.boy == boy => None,
        _ => b.replace(BuyukSimge { renk: r, boy, tutamac: hicon(&boya(r, boy)?)?.0 as isize }),
    };
    if let Some(s) = b.as_ref() {
        // SAFETY: tutamac yukarida olusturuldu ve BUYUK'te durdugu surece gecerli.
        unsafe { SendMessageW(pencere, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(s.tutamac))) };
    }
    if let Some(e) = eski {
        // SAFETY: pencere artik yeni simgeyi kullaniyor; eskisini sadece biz olusturduk.
        let _ = unsafe { DestroyIcon(HICON(e.tutamac as *mut _)) };
    }
    Ok(())
}

/// Acik pencerenin simgesini ayarlardaki temaya gore boyar; her is parcacigindan cagrilabilir.
pub fn pencereyi_boya(app: &AppHandle) {
    let a = app.clone();
    let sonuc = app.run_on_main_thread(move || {
        let (Some(k), Some(w)) = (a.try_state::<Kabuk>(), a.get_webview_window(PENCERE)) else { return };
        if let Err(e) = pencereye_koy(&w, renk(&k.ayarlar().gorunum)) {
            log::warn!("pencere simgesi degistirilemedi: {e}");
        }
    });
    if let Err(e) = sonuc {
        log::warn!("pencere simgesi degistirilemedi: {e}");
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use serde_json::json;

    #[test]
    fn hazir_vurgular_arayuzle_ayni() {
        let js = include_str!("../../ui/temalar.js");
        for (id, r) in VURGULAR {
            let blok = js.split(&format!("id: \"{id}\"")).nth(1).expect(id);
            let renk = blok.split("vurgu: \"").nth(1).and_then(|s| s.split('"').next()).expect("vurgu");
            assert_eq!(renk_coz(renk), Some(r), "{id}");
        }
        assert_eq!(js.matches("{ id: \"").count(), VURGULAR.len(), "yeni tema VURGULAR'a eklenmeli");
    }

    #[test]
    fn vurgu_temadan_gelir() {
        assert_eq!(vurgu(&json!({})), VURGULAR[0].1);
        assert_eq!(vurgu(&Value::Null), VURGULAR[0].1);
        assert_eq!(vurgu(&json!({"hazir": "buz"})), VURGULAR[1].1);
        assert_eq!(vurgu(&json!({"hazir": "yok"})), VURGULAR[0].1);
        // hazir modda kalan ozel renkler kullanilmaz
        assert_eq!(vurgu(&json!({"mod": "hazir", "hazir": "buz", "renkler": {"vurgu": "#ff0000"}})), VURGULAR[1].1);
        assert_eq!(vurgu(&json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": "#FF8000"}})), [255, 128, 0]);
        for bozuk in [json!("kirmizi"), json!("#fff"), json!("#+12345"), json!(5), json!("#ığ12")] {
            assert_eq!(vurgu(&json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": bozuk}})), VURGULAR[1].1);
        }
        assert_eq!(vurgu(&json!({"mod": "ozel", "renkler": ["#000"]})), VURGULAR[0].1);
    }

    #[test]
    fn koyu_renk_acilir_parlak_renk_degismez() {
        for (_, r) in &VURGULAR[..3] {
            assert_eq!(parlat(*r), *r);
        }
        assert_ne!(parlat(VURGULAR[3].1), VURGULAR[3].1);
        let siyah = parlat([0, 0, 0]);
        assert!(siyah.iter().all(|b| *b >= 130), "{siyah:?}");
    }

    #[test]
    fn klasik_simge_paketteki_ile_ayni() {
        let bizim = boya(VURGULAR[0].1, 32).unwrap();
        let paket = Image::from_bytes(include_bytes!("../icons/32x32.png")).unwrap();
        assert_eq!((bizim.width(), bizim.height()), (32, 32));
        for (i, (a, b)) in bizim.rgba().iter().zip(paket.rgba()).enumerate() {
            // tam saydam piksellerin rengi onemsiz
            assert!(a.abs_diff(*b) <= 1 || paket.rgba()[i / 4 * 4 + 3] == 0, "bayt {i}: {a} / {b}");
        }
    }

    #[test]
    fn boy_yukari_yuvarlanir() {
        for (istenen, boy) in [(1, 16), (16, 16), (28, 32), (32, 32), (64, 64), (200, 256), (999, 256)] {
            let s = boya([1, 2, 3], istenen).unwrap();
            assert_eq!((s.width(), s.rgba().len()), (boy, (boy * boy * 4) as usize), "{istenen}");
        }
    }

    #[test]
    fn ico_kayitlari_dogru_yeri_gosterir() {
        let v = ico([1, 2, 3]).unwrap();
        let u32_ = |i: usize| u32::from_le_bytes(v[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(v[..6], [0, 0, 1, 0, KAYNAKLAR.len() as u8, 0]);
        let mut beklenen = 6 + 16 * KAYNAKLAR.len();
        for (i, (boy, _)) in KAYNAKLAR.iter().enumerate() {
            let k = 6 + 16 * i;
            assert_eq!(u32::from(v[k]), boy % 256);
            assert_eq!(u32_(k + 12), beklenen);
            assert_eq!((u32_(beklenen), u32_(beklenen + 4)), (40, *boy as usize));
            beklenen += u32_(k + 8);
        }
        assert_eq!(beklenen, v.len());
    }

    #[test]
    fn windows_simgesi_olusur() {
        let s = hicon(&boya([255, 0, 0], 48).unwrap()).unwrap();
        // SAFETY: az once olusturuldu, baska yerde kullanilmiyor.
        unsafe { DestroyIcon(s) }.unwrap();
    }
}
