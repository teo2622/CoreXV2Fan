//! Tepsi simgesi, ipucu ve menu (Aç, Profil ▸, Işık aç/kapa, Çıkış).
//!
//! Pencere kapaliyken kabuk saniyelik is yapmaz: ipucu ve menu, fare simgenin ustune
//! geldiginde (ve ayarlar kabuktan degisince) guncellenir.

use crate::kabuk::{self, Kabuk};
use crate::kisayol;
use crate::metin::{self, Dil};
use crate::simge;
use cekirdek::ayarlar::Ayarlar;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TEPSI: &str = "tepsi";
const PROFIL_ONEKI: &str = "profil:";

/// Menuyu yeniden kurmak gereken her sey (dil, profiller, etkin profil, isik).
pub fn menu_anahtari(a: &Ayarlar, d: Dil) -> String {
    let adlar: Vec<&str> = a.profiller.iter().map(|p| p.ad.as_str()).collect();
    format!("{d:?}|{}|{}|{}", adlar.join("\u{1f}"), a.aktif().ad, a.isik.acik)
}

fn menu_kur(app: &AppHandle, a: &Ayarlar, d: Dil) -> tauri::Result<Menu<Wry>> {
    let m = metin::menu(d);
    let ac = MenuItem::with_id(app, "ac", m.ac, true, None::<&str>)?;
    let aktif = a.aktif().ad.as_str();
    let profiller = a
        .profiller
        .iter()
        .map(|p| {
            let ad = metin::profil_adi(p, d);
            CheckMenuItem::with_id(app, format!("{PROFIL_ONEKI}{}", p.ad), ad, true, p.ad == aktif, None::<&str>)
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let ogeler: Vec<&dyn IsMenuItem<Wry>> = profiller.iter().map(|p| p as &dyn IsMenuItem<Wry>).collect();
    let profil = Submenu::with_id_and_items(app, "profil", m.profil, true, &ogeler)?;
    let isik = CheckMenuItem::with_id(app, "isik", m.isik, true, a.isik.acik, None::<&str>)?;
    let ayrac = PredefinedMenuItem::separator(app)?;
    let cikis = MenuItem::with_id(app, "cikis", m.cikis, true, None::<&str>)?;
    Menu::with_items(app, &[&ac, &profil, &isik, &ayrac, &cikis])
}

pub fn kur(app: &AppHandle) -> tauri::Result<()> {
    let k = app.state::<Kabuk>();
    let a = k.ayarlar();
    let d = Dil::ayardan(a.dil.as_deref());
    let menu = menu_kur(app, &a, d)?;
    *kilitle(&k.menu_anahtari) = menu_anahtari(&a, d);
    let renk = simge::renk(&a.gorunum);
    *kilitle(&k.simge_rengi) = Some(renk);
    TrayIconBuilder::with_id(TEPSI)
        .icon(simge::tepsi_simgesi(renk)?)
        .tooltip(metin::UYGULAMA_ADI)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(menu_olayi)
        .on_tray_icon_event(simge_olayi)
        .build(app)?;
    // Uygulama kapaliyken kurulum kisayollari yenilemis olabilir.
    kisayol::zamanla(app, kisayol::ACILISTA);
    Ok(())
}

fn kilitle<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|z| z.into_inner())
}

/// Ayarlar degistiyse simgeyi boyar ve menuyu yeniden kurar (her is parcacigindan cagrilabilir).
pub fn yenile(app: &AppHandle) {
    ana_is_parcaciginda_yenile(app, false);
}

/// Menu islemleri ana is parcaciginda yapilir: baska bir is parcacigindan Tauri menu
/// cagrilari ana is parcacigini bekler, bu yuzden ikisi de ayni yoldan gecer ve hicbir
/// kilit bir Tauri cagrisi boyunca tutulmaz.
fn ana_is_parcaciginda_yenile(app: &AppHandle, zorla: bool) {
    let a = app.clone();
    if let Err(e) = app.run_on_main_thread(move || menuyu_yenile(&a, zorla)) {
        log::warn!("tepsi menusu yenilenemedi: {e}");
    }
}

fn menuyu_yenile(app: &AppHandle, zorla: bool) {
    let Some(tepsi) = app.tray_by_id(TEPSI) else { return };
    let Some(k) = app.try_state::<Kabuk>() else { return };
    let a = k.ayarlar();
    simgeyi_yenile(app, &tepsi, &k, &a);
    let d = Dil::ayardan(a.dil.as_deref());
    let anahtar = menu_anahtari(&a, d);
    let ayni = *kilitle(&k.menu_anahtari) == anahtar;
    if ayni && !zorla {
        return;
    }
    match menu_kur(app, &a, d) {
        Ok(m) => match tepsi.set_menu(Some(m)) {
            Ok(()) => *kilitle(&k.menu_anahtari) = anahtar,
            Err(e) => log::warn!("tepsi menusu degistirilemedi: {e}"),
        },
        Err(e) => log::warn!("tepsi menusu kurulamadi: {e}"),
    }
}

/// Tema rengi degistiyse tepsi, pencere ve kisayol simgelerini yeniden boyar.
fn simgeyi_yenile(app: &AppHandle, tepsi: &TrayIcon, k: &Kabuk, a: &Ayarlar) {
    let renk = simge::renk(&a.gorunum);
    if kilitle(&k.simge_rengi).replace(renk) == Some(renk) {
        return;
    }
    if let Err(e) = simge::tepsi_simgesi(renk).and_then(|s| tepsi.set_icon(Some(s))) {
        log::warn!("tepsi simgesi degistirilemedi: {e}");
    }
    simge::pencereyi_boya(app);
    kisayol::zamanla(app, kisayol::DEGISINCE);
}

/// Sadece tepsi olayindan (ana is parcacigi) cagrilir; kilit Tauri cagrisi sirasinda tutulmaz.
fn ipucu_guncelle(app: &AppHandle, tepsi: &TrayIcon) {
    let Some(k) = app.try_state::<Kabuk>() else { return };
    let a = k.ayarlar();
    let metin = metin::ipucu(&k.durum(), a.aktif().gpu_sensor, a.birim_f, Dil::ayardan(a.dil.as_deref()));
    let ayni = *kilitle(&k.ipucu) == metin;
    if !ayni && tepsi.set_tooltip(Some(&metin)).is_ok() {
        *kilitle(&k.ipucu) = metin;
    }
}

fn simge_olayi(tepsi: &TrayIcon, olay: TrayIconEvent) {
    let app = tepsi.app_handle();
    if kabuk::cikiyor(app) {
        return;
    }
    match olay {
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            kabuk::pencere_ac(app);
        }
        // Fare simgeye gelince: Windows ipucunu gostermeden once guncel degerler yazilir;
        // menu de sag tiktan once guncellenir.
        TrayIconEvent::Enter { .. } | TrayIconEvent::Move { .. } => {
            ipucu_guncelle(app, tepsi);
            yenile(app);
        }
        _ => {}
    }
}

fn menu_olayi(app: &AppHandle, olay: MenuEvent) {
    if kabuk::cikiyor(app) {
        return;
    }
    let kimlik = olay.id().as_ref();
    let sonuc = match kimlik {
        "ac" => {
            kabuk::pencere_ac(app);
            Ok(())
        }
        "cikis" => {
            kabuk::cikis_baslat(app);
            Ok(())
        }
        "isik" => kabuk::degistir(app, |a| {
            a.isik.acik = !a.isik.acik;
            Ok(())
        })
        .map(|_| ()),
        _ => match kimlik.strip_prefix(PROFIL_ONEKI) {
            Some(ad) => {
                let ad = ad.to_string();
                kabuk::degistir(app, |a| {
                    a.aktif_profil = ad;
                    Ok(())
                })
                .map(|_| ())
            }
            None => Ok(()),
        },
    };
    if let Err(e) = sonuc {
        log::warn!("tepsi menusu: {e}");
    }
    // Isaretli ogeler tiklaninca Windows kendi isaretini degistirir; hata olsa bile
    // menunun ayarlarla ayni kalmasi icin yeniden kurulur.
    if kimlik == "isik" || kimlik.starts_with(PROFIL_ONEKI) {
        ana_is_parcaciginda_yenile(app, true);
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn menu_anahtari_degisiklikleri_yakalar() {
        let a = Ayarlar::default();
        let k = menu_anahtari(&a, Dil::Tr);
        let mut b = a.clone();
        b.aktif_profil = "Sessiz".into();
        assert_ne!(menu_anahtari(&b, Dil::Tr), k);
        let mut b = a.clone();
        b.isik.acik = !b.isik.acik;
        assert_ne!(menu_anahtari(&b, Dil::Tr), k);
        assert_ne!(menu_anahtari(&a, Dil::En), k);
        let mut b = a.clone();
        b.yedek_rpm = 900;
        assert_eq!(menu_anahtari(&b, Dil::Tr), k, "menuyu etkilemeyen ayar");
    }
}
