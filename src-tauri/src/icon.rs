//! Window and tray icon: the logo is painted in the accent color of the active theme.
//!
//! The exe's icon (`icons/icon.ico`) is fixed at build time and stays Classic green. The desktop and
//! the taskbar show the shortcut's icon; `shortcut.rs` changes that one.
//! `icons/theme_<size>.png`: the enclosure on the left, the logo mask on the right (made by `tools/make_icons.py`).

use crate::shell::{Shell, WINDOW};
use serde_json::Value;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, SM_CXSMICON, SendMessageW, WM_SETICON,
};

pub type Color = [u8; 3];

/// Accent colors of the built-in themes; the first is the default (same as `ui/themes.js`, compared by a test).
const ACCENTS: [(&str, Color); 4] = [
    ("klasik", [0x4f, 0xd1, 0x5a]),
    ("buz", [0x6c, 0xc3, 0xff]),
    ("ametist", [0xb6, 0x9c, 0xff]),
    ("kagit", [0x0f, 0x76, 0x6e]),
];

/// Color of the Classic theme: the exe's own icon.
pub const DEFAULT: Color = ACCENTS[0].1;

const SOURCES: [(u32, &[u8]); 11] = [
    (16, include_bytes!("../icons/theme_16.png")),
    (20, include_bytes!("../icons/theme_20.png")),
    (24, include_bytes!("../icons/theme_24.png")),
    (32, include_bytes!("../icons/theme_32.png")),
    (40, include_bytes!("../icons/theme_40.png")),
    (48, include_bytes!("../icons/theme_48.png")),
    (64, include_bytes!("../icons/theme_64.png")),
    (72, include_bytes!("../icons/theme_72.png")),
    (96, include_bytes!("../icons/theme_96.png")),
    (128, include_bytes!("../icons/theme_128.png")),
    (256, include_bytes!("../icons/theme_256.png")),
];

/// `#rrggbb`; other forms are invalid in the UI too.
fn parse_color(s: &str) -> Option<Color> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Accent color of `Settings.appearance` (same rules as `resolveTheme` in `themes.js`).
fn accent(appearance: &Value) -> Color {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let preset = text(&appearance["hazir"]);
    let base = ACCENTS.iter().find(|(id, _)| Some(*id) == preset.as_deref()).unwrap_or(&ACCENTS[0]).1;
    if appearance["mod"].as_str() != Some("ozel") {
        return base;
    }
    text(&appearance["renkler"]["vurgu"]).and_then(|s| parse_color(&s)).unwrap_or(base)
}

/// Dark accents (e.g. Paper) are lightened so they can be seen on the dark enclosure.
fn brighten(mut r: Color) -> Color {
    let light = |r: Color| (u32::from(r[0]) * 30 + u32::from(r[1]) * 59 + u32::from(r[2]) * 11) / 100;
    while light(r) < 135 {
        r = r.map(|b| (u32::from(b) * 108 / 100 + 3).min(255) as u8);
    }
    r
}

/// Icon color of the theme in the settings.
pub fn color(appearance: &Value) -> Color {
    brighten(accent(appearance))
}

/// Icon of at least the `wanted` size (or the largest one); RGBA.
fn paint(r: Color, wanted: u32) -> tauri::Result<Image<'static>> {
    let (side, png) = SOURCES.iter().find(|(b, _)| *b >= wanted).unwrap_or(&SOURCES[SOURCES.len() - 1]);
    let strip = Image::from_bytes(png)?;
    let n = *side as usize;
    let mut exit = Vec::with_capacity(n * n * 4);
    for line in strip.rgba().chunks_exact(n * 8) {
        let (enclosure, overlay) = line.split_at(n * 4);
        for (k, o) in enclosure.as_chunks::<4>().0.iter().zip(overlay.as_chunks::<4>().0) {
            let o = u32::from(o[0]);
            for i in 0..3 {
                exit.push(((u32::from(k[i]) * (255 - o) + u32::from(r[i]) * o + 127) / 255) as u8);
            }
            exit.push(k[3]);
        }
    }
    Ok(Image::new_owned(exit, *side, *side))
}

/// .ico file with all sizes (32-bit BMP entries; no PNG encoder needed).
pub fn ico(r: Color) -> tauri::Result<Vec<u8>> {
    let mut records = Vec::new();
    for (side, _) in SOURCES {
        let image = paint(r, side)?;
        let mask = (side as usize).div_ceil(32) * 4 * side as usize; // 1 bit, rows are padded to 4 bytes
        let mut b = Vec::with_capacity(40 + image.rgba().len() + mask);
        // BITMAPINFOHEADER; the height is doubled for pixels + mask
        for v in [40, side, 2 * side, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for line in image.rgba().chunks_exact(side as usize * 4).rev() {
            b.extend(line.as_chunks::<4>().0.iter().flat_map(|&[r, g, m, a]| [m, g, r, a]));
        }
        b.resize(b.len() + mask, 0); // the alpha channel decides transparency
        records.push((side, b));
    }
    let mut exit = vec![0, 0, 1, 0, records.len() as u8, 0];
    let mut offset = 6 + 16 * records.len();
    for (side, b) in &records {
        let edge = *side as u8; // 256 is written as 0 in the file
        exit.extend_from_slice(&[edge, edge, 0, 0, 1, 0, 32, 0]);
        exit.extend_from_slice(&(b.len() as u32).to_le_bytes());
        exit.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += b.len();
    }
    exit.extend(records.into_iter().flat_map(|(_, b)| b));
    Ok(exit)
}

/// For the tray, in Windows' small icon size.
pub fn tray_icon(r: Color) -> tauri::Result<Image<'static>> {
    // SAFETY: system query without pointers.
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) };
    paint(r, u32::try_from(side).unwrap_or(16))
}

/// The window's large icon (ICON_BIG, e.g. Alt+Tab). Windows does not own the handle: windows opened in
/// the same color share it, and the old one is destroyed when the color or size changes.
struct BigIcon {
    color: Color,
    side: u32,
    handle: isize,
}
static BIG: Mutex<Option<BigIcon>> = Mutex::new(None);

fn hicon(image: &Image<'_>) -> windows::core::Result<HICON> {
    let mask = vec![0u8; image.rgba().len() / 4]; // the pixels' alpha decides transparency
    let bgra: Vec<u8> = image.rgba().as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
    // SAFETY: the buffers live through the call; the 32-bit pixel data is w*h*4 bytes, and `mask`, at
    // w*h bytes, is larger than a 1-bit mask needs.
    unsafe { CreateIcon(None, image.width() as i32, image.height() as i32, 1, 32, mask.as_ptr(), bgra.as_ptr()) }
}

/// Called on the main thread (the window lives there).
fn set_window_icon(w: &WebviewWindow, r: Color) -> Result<(), Box<dyn std::error::Error>> {
    let scale = w.scale_factor()?;
    w.set_icon(paint(r, (16.0 * scale).round() as u32)?)?;

    let side = (32.0 * scale).round() as u32;
    let window = HWND(w.hwnd()?.0);
    let mut b = BIG.lock().unwrap_or_else(|z| z.into_inner());
    let old = match b.as_ref() {
        Some(s) if s.color == r && s.side == side => None,
        _ => b.replace(BigIcon { color: r, side, handle: hicon(&paint(r, side)?)?.0 as isize }),
    };
    if let Some(s) = b.as_ref() {
        // SAFETY: the handle was created above and is valid as long as it stays in BIG.
        unsafe { SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(s.handle))) };
    }
    if let Some(e) = old {
        // SAFETY: the window already uses the new icon; the old one was created only by us.
        let _ = unsafe { DestroyIcon(HICON(e.handle as *mut _)) };
    }
    Ok(())
}

/// Paints the open window's icon for the theme in the settings; can be called from any thread.
pub fn paint_window(app: &AppHandle) {
    let a = app.clone();
    let result = app.run_on_main_thread(move || {
        let (Some(k), Some(w)) = (a.try_state::<Shell>(), a.get_webview_window(WINDOW)) else { return };
        if let Err(e) = set_window_icon(&w, color(&k.settings().appearance)) {
            log::warn!("could not change the window icon: {e}");
        }
    });
    if let Err(e) = result {
        log::warn!("could not change the window icon: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preset_accents_match_ui() {
        let js = include_str!("../../ui/themes.js");
        for (id, r) in ACCENTS {
            let block = js.split(&format!("id: \"{id}\"")).nth(1).expect(id);
            let color = block.split("accent: \"").nth(1).and_then(|s| s.split('"').next()).expect("accent");
            assert_eq!(parse_color(color), Some(r), "{id}");
        }
        assert_eq!(js.matches("{ id: \"").count(), ACCENTS.len(), "a new theme must be added to ACCENTS");
    }

    #[test]
    fn accent_comes_from_theme() {
        assert_eq!(accent(&json!({})), ACCENTS[0].1);
        assert_eq!(accent(&Value::Null), ACCENTS[0].1);
        assert_eq!(accent(&json!({"hazir": "buz"})), ACCENTS[1].1);
        assert_eq!(accent(&json!({"hazir": "yok"})), ACCENTS[0].1);
        // custom colors left over in preset mode are not used
        assert_eq!(accent(&json!({"mod": "hazir", "hazir": "buz", "renkler": {"vurgu": "#ff0000"}})), ACCENTS[1].1);
        assert_eq!(accent(&json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": "#FF8000"}})), [255, 128, 0]);
        for corrupt in [json!("kirmizi"), json!("#fff"), json!("#+12345"), json!(5), json!("#ığ12")] {
            assert_eq!(accent(&json!({"mod": "ozel", "hazir": "buz", "renkler": {"vurgu": corrupt}})), ACCENTS[1].1);
        }
        assert_eq!(accent(&json!({"mod": "ozel", "renkler": ["#000"]})), ACCENTS[0].1);
    }

    #[test]
    fn dark_color_is_lightened_and_bright_one_kept() {
        for (_, r) in &ACCENTS[..3] {
            assert_eq!(brighten(*r), *r);
        }
        assert_ne!(brighten(ACCENTS[3].1), ACCENTS[3].1);
        let black = brighten([0, 0, 0]);
        assert!(black.iter().all(|b| *b >= 130), "{black:?}");
    }

    #[test]
    fn classic_icon_matches_packaged_one() {
        let ours = paint(ACCENTS[0].1, 32).unwrap();
        let packaged = Image::from_bytes(include_bytes!("../icons/32x32.png")).unwrap();
        assert_eq!((ours.width(), ours.height()), (32, 32));
        for (i, (a, b)) in ours.rgba().iter().zip(packaged.rgba()).enumerate() {
            // the color of fully transparent pixels does not matter
            assert!(a.abs_diff(*b) <= 1 || packaged.rgba()[i / 4 * 4 + 3] == 0, "byte {i}: {a} / {b}");
        }
    }

    #[test]
    fn size_rounds_up() {
        for (wanted, side) in [(1, 16), (16, 16), (28, 32), (32, 32), (64, 64), (200, 256), (999, 256)] {
            let s = paint([1, 2, 3], wanted).unwrap();
            assert_eq!((s.width(), s.rgba().len()), (side, (side * side * 4) as usize), "{wanted}");
        }
    }

    #[test]
    fn ico_entries_point_to_right_place() {
        let v = ico([1, 2, 3]).unwrap();
        let u32_ = |i: usize| u32::from_le_bytes(v[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(v[..6], [0, 0, 1, 0, SOURCES.len() as u8, 0]);
        let mut expected = 6 + 16 * SOURCES.len();
        for (i, (side, _)) in SOURCES.iter().enumerate() {
            let k = 6 + 16 * i;
            assert_eq!(u32::from(v[k]), side % 256);
            assert_eq!(u32_(k + 12), expected);
            assert_eq!((u32_(expected), u32_(expected + 4)), (40, *side as usize));
            expected += u32_(k + 8);
        }
        assert_eq!(expected, v.len());
    }

    #[test]
    fn windows_icon_is_created() {
        let s = hicon(&paint([255, 0, 0], 48).unwrap()).unwrap();
        // SAFETY: it was just created and is not used elsewhere.
        unsafe { DestroyIcon(s) }.unwrap();
    }
}
