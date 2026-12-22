//! Arayuzun Tauri IPC komutlari.
//!
//! Kabuk ayarlari sadece kullanici bir sey degistirince kaydeder (`ayarlar_kaydet`,
//! `profil_sec`, `profil_ice`); servis hic kaydetmez.

use crate::kabuk::{self, Kabuk};
use cekirdek::ayarlar::{Ayarlar, benzersiz_ad};
use cekirdek::isik::IsikAyari;
use cekirdek::servis::{DurumOzeti, Istek};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn durum_al(k: State<'_, Kabuk>) -> DurumOzeti {
    k.durum()
}

#[tauri::command]
pub fn ayarlar_al(k: State<'_, Kabuk>) -> Ayarlar {
    k.ayarlar()
}

/// `Ok(Some(neden))`: ayarlar kaydedildi, sadece Windows ile baslatma kaydi yazilamadi.
#[tauri::command]
pub async fn ayarlar_kaydet(app: AppHandle, ayarlar: Ayarlar) -> Result<Option<String>, String> {
    kabuk::degistir(&app, move |a| {
        *a = ayarlar;
        Ok(())
    })
}

/// Sonuc `ayarlar_kaydet` ile ayni.
#[tauri::command]
pub async fn profil_sec(app: AppHandle, ad: String) -> Result<Option<String>, String> {
    kabuk::degistir(&app, move |a| {
        if !a.profiller.iter().any(|p| p.ad == ad) {
            return Err(format!("Profil bulunamadı: {ad}"));
        }
        a.aktif_profil = ad;
        Ok(())
    })
}

#[tauri::command]
pub fn profil_disa(k: State<'_, Kabuk>, ad: String) -> Result<String, String> {
    let a = k.ayarlar();
    let p = a.profiller.iter().find(|p| p.ad == ad).ok_or_else(|| format!("Profil bulunamadı: {ad}"))?;
    Ok(cekirdek::profil::profil_disa(p))
}

/// Profil dosyasini ice aktarir; ad doluysa "(2)" eklenir. Yeni profilin adini doner.
/// Baslatma kaydi yazilamazsa (`degistir` gunluge yazar) ice aktarma yine basarilidir.
#[tauri::command]
pub async fn profil_ice(app: AppHandle, json: String) -> Result<String, String> {
    let mut p = cekirdek::profil::profil_ice(&json)?;
    let mut yeni_ad = String::new();
    kabuk::degistir(&app, |a| {
        let var = |x: &str| a.profiller.iter().any(|q| q.ad == x);
        if var(&p.ad) {
            p.ad = benzersiz_ad(&p.ad, &var);
        }
        p.hazir = false;
        yeni_ad = p.ad.clone();
        a.profiller.push(p);
        Ok(())
    })?;
    log::info!("profil ice aktarildi: {yeni_ad}");
    Ok(yeni_ad)
}

/// Disa aktarilan bir dosyanin en buyuk boyutu (tema, gomulu 2 MB resimle birlikte).
const DISA_SINIR: usize = 3 * 1024 * 1024;

/// Profil/tema adindan Windows'ta gecerli bir dosya adi koku.
fn dosya_adi(ad: &str) -> String {
    let s: String = ad
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let s = s.trim().trim_end_matches('.').trim();
    if s.is_empty() { "profil".into() } else { s.into() }
}

/// Kayit penceresini acar (Rust'tan; arayuzun dialog/fs izni yok) ve secilen yere yazar.
/// Kullanici vazgecerse `Ok(false)`.
async fn dosyaya_kaydet(app: &AppHandle, oneri: &str, icerik: &str) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut d = app.dialog().file().set_file_name(oneri).add_filter("JSON", &["json"]);
    if let Some(w) = app.get_webview_window(kabuk::PENCERE) {
        d = d.set_parent(&w);
    }
    d.save_file(move |yol| {
        let _ = tx.send(yol);
    });
    let Some(yol) = rx.await.ok().flatten() else { return Ok(false) };
    let yol = yol.into_path().map_err(|e| format!("Dosya yazılamadı: {e}"))?;
    std::fs::write(&yol, icerik).map_err(|e| {
        log::warn!("disa aktarma yazilamadi ({}): {e}", yol.display());
        format!("Dosya yazılamadı: {e}")
    })?;
    log::info!("disa aktarildi: {}", yol.display());
    Ok(true)
}

/// Profili kayit penceresiyle `<profil>.corexv2fan.json` olarak disa aktarir.
#[tauri::command]
pub async fn profil_disa_kaydet(app: AppHandle, ad: String) -> Result<bool, String> {
    let json = {
        let a = app.state::<Kabuk>().ayarlar();
        let p = a.profiller.iter().find(|p| p.ad == ad).ok_or_else(|| format!("Profil bulunamadı: {ad}"))?;
        cekirdek::profil::profil_disa(p)
    };
    dosyaya_kaydet(&app, &format!("{}.corexv2fan.json", dosya_adi(&ad)), &json).await
}

/// Arayuzun urettigi tema dosyasini (`{"tip":"CoreXV2Fan-tema",...}`) kayit penceresiyle yazar.
#[tauri::command]
pub async fn tema_disa_kaydet(app: AppHandle, json: String) -> Result<bool, String> {
    let gecerli = json.len() <= DISA_SINIR
        && serde_json::from_str::<serde_json::Value>(&json)
            .is_ok_and(|v| v.get("tip").and_then(|t| t.as_str()) == Some("CoreXV2Fan-tema"));
    if !gecerli {
        return Err("Bu bir Core X V2 Fan teması değil".into());
    }
    dosyaya_kaydet(&app, "tema.corexv2fan-tema.json", &json).await
}

#[tauri::command]
pub async fn isik_onizle(k: State<'_, Kabuk>, isik: IsikAyari) -> Result<(), String> {
    k.istek.send(Istek::IsikOnizle(isik)).await.map_err(|_| "Servis çalışmıyor".to_string())
}

#[tauri::command]
pub async fn tekrar_dene(k: State<'_, Kabuk>) -> Result<(), String> {
    k.istek.send(Istek::TekrarDene).await.map_err(|_| "Servis çalışmıyor".to_string())
}

#[tauri::command]
pub async fn uygulamayi_kapat(app: AppHandle) {
    kabuk::cikis_baslat(&app);
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn dosya_adi_windows_icin_temizlenir() {
        assert_eq!(dosya_adi("Dengeli (özel)"), "Dengeli (özel)");
        assert_eq!(dosya_adi("a/b:c*?"), "a_b_c__");
        assert_eq!(dosya_adi(" Gece. "), "Gece");
        assert_eq!(dosya_adi("..."), "profil");
    }
}
