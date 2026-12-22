//! Core X V2 Fan: tepside calisan kabuk. Tek kopya, servis, tepsi, pencere, Windows olaylari.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gunluk;
mod kabuk;
mod kisayol;
mod komutlar;
mod metin;
mod simge;
mod tepsi;
mod windows_olaylar;

use cekirdek::ayarlar::ayar_yolu;
use cekirdek::servis::servis_baslat;
use tauri::{Manager, RunEvent};

/// Bu bayrakla acilinca pencere acilmaz (Windows ile baslatma).
const TEPSI_BAYRAGI: &str = "--tepsi";

fn tepsi_bayragi_var<S: AsRef<str>>(argumanlar: &[S]) -> bool {
    argumanlar.iter().skip(1).any(|a| a.as_ref() == TEPSI_BAYRAGI)
}

/// Acilista pencere acilsin mi? `--tepsi` ile (Windows acilisinda) baslatilinca pencere sadece
/// "tepside baslat" ayari aciksa gizli kalir.
fn pencere_acilsin(tepsi_bayragi: bool, tepside_baslat: bool) -> bool {
    !tepsi_bayragi || !tepside_baslat
}

fn main() {
    let argumanlar: Vec<String> = std::env::args().collect();
    let tepside = tepsi_bayragi_var(&argumanlar);
    let yol = ayar_yolu();
    let gunluk_yolu = yol.with_file_name("gunluk.txt");
    let kurulum_yolu = yol.clone();
    // Kurulum hatasinda (build Err) gunluk henuz kurulmamis olabilir.
    let hata_gunlugu = gunluk_yolu.clone();

    let uygulama = tauri::Builder::default()
        // Ilk eklenti olmali: ikinci 2.0 kopyasi burada yakalanir ve kapanir.
        .plugin(tauri_plugin_single_instance::init(|app, argumanlar, _dizin| {
            log::info!("ikinci acilis yakalandi");
            if !tepsi_bayragi_var(&argumanlar) {
                kabuk::pencere_ac(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        // Disa aktarma kayit penceresi Rust'tan acilir; arayuze dialog izni verilmez.
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            komutlar::durum_al,
            komutlar::ayarlar_al,
            komutlar::ayarlar_kaydet,
            komutlar::profil_sec,
            komutlar::profil_disa,
            komutlar::profil_ice,
            komutlar::profil_disa_kaydet,
            komutlar::tema_disa_kaydet,
            komutlar::isik_onizle,
            komutlar::tekrar_dene,
            komutlar::uygulamayi_kapat,
        ])
        .setup(move |app| {
            // Gunluk tek kopya eklentisi karar verdikten sonra baslar: kapanan ikinci kopya yazmaz.
            gunluk::kur(gunluk_yolu);
            log::info!("CoreXV2Fan {} basliyor{}", env!("CARGO_PKG_VERSION"), if tepside { " (tepside)" } else { "" });
            // Eklenti yakalamadigi halde mutex alinamiyorsa onu 1.1 tutuyor.
            let Some(tek_kopya) = windows_olaylar::mutex_al() else {
                log::warn!("tek kopya mutex'i baska bir surecte: 1.1 calisiyor, cikiliyor");
                windows_olaylar::uyari_kutusu(metin::UYGULAMA_ADI, metin::eski_surum(metin::Dil::sistem()));
                log::logger().flush();
                std::process::exit(1);
            };
            let gpu = cekirdek::gpu::gpu_bul();
            let servis_yolu = kurulum_yolu.clone();
            // servis_baslat tokio::spawn kullanir: Tauri'nin calisma zamaninin icinde cagrilir.
            let t = tauri::async_runtime::block_on(async move {
                servis_baslat(servis_yolu, Box::new(cekirdek::hid_gercek::kutuyu_ac), gpu)
            });
            windows_olaylar::olaylari_dinle(t.istek.clone(), t.durum.clone());
            windows_olaylar::synapse_izle(t.istek.clone());
            kabuk::bildirimleri_dinle(app.handle().clone(), t.bildirim.subscribe());
            app.manage(kabuk::Kabuk::yeni(t, kurulum_yolu, tek_kopya));
            if let Err(e) = tepsi::kur(app.handle()) {
                // Tepsi yoksa uygulama gorunmez ve kapatilamaz: kutuyu birakip temiz cik.
                log::error!("tepsi simgesi kurulamadi: {e}");
                kabuk::kurulumda_kapat(app.handle());
                log::logger().flush();
                std::process::exit(1);
            }
            let ayarlar = app.state::<kabuk::Kabuk>().ayarlar();
            kabuk::baslatma_kaydini_onar(&ayarlar);
            if pencere_acilsin(tepside, ayarlar.tepside_baslat) {
                kabuk::pencere_ac(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let uygulama = match uygulama {
        Ok(u) => u,
        Err(e) => {
            gunluk::kur(hata_gunlugu);
            log::error!("uygulama baslatilamadi: {e}");
            log::logger().flush();
            std::process::exit(1);
        }
    };
    uygulama.run(|app, olay| match olay {
        // Son pencere kapaninca uygulama tepside kalir; sadece `cikis_baslat` (kod 0) kapatir.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => {
            kabuk::son_birakma(app);
            log::logger().flush();
        }
        _ => {}
    });
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn tepsi_bayragi() {
        assert!(tepsi_bayragi_var(&["CoreXV2Fan.exe", "--tepsi"]));
        assert!(!tepsi_bayragi_var(&["CoreXV2Fan.exe"]));
        assert!(!tepsi_bayragi_var(&["--tepsi"]), "ilk arguman exe yoludur");
    }

    #[test]
    fn tepside_baslat_kapaliysa_pencere_acilir() {
        assert!(!pencere_acilsin(true, true));
        assert!(pencere_acilsin(true, false));
        assert!(pencere_acilsin(false, true), "kullanici elle acti");
        assert!(pencere_acilsin(false, false));
    }
}
