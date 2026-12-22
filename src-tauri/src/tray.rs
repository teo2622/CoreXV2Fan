//! Tray icon, tooltip and menu (Open, Profile ▸, Light on/off, Exit).
//!
//! While the window is closed the shell does no work every second: the tooltip and menu are
//! updated when the mouse reaches the icon (and when settings change through the shell).

use crate::shell::{self, Shell};
use crate::shortcut;
use crate::text::{self, Lang};
use crate::icon;
use corexv2fan_core::settings::Settings;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TRAY: &str = "tray";
const PROFILE_PREFIX: &str = "profile:";

/// Everything that requires rebuilding the menu (language, profiles, active profile, light).
pub fn menu_key(a: &Settings, d: Lang) -> String {
    let names: Vec<&str> = a.profiles.iter().map(|p| p.name.as_str()).collect();
    format!("{d:?}|{}|{}|{}", names.join("\u{1f}"), a.active().name, a.light.on)
}

fn build_menu(app: &AppHandle, a: &Settings, d: Lang) -> tauri::Result<Menu<Wry>> {
    let m = text::menu(d);
    let open = MenuItem::with_id(app, "open", m.open, true, None::<&str>)?;
    let active = a.active().name.as_str();
    let profiles = a
        .profiles
        .iter()
        .map(|p| {
            let name = text::profile_name(p, d);
            CheckMenuItem::with_id(app, format!("{PROFILE_PREFIX}{}", p.name), name, true, p.name == active, None::<&str>)
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let items: Vec<&dyn IsMenuItem<Wry>> = profiles.iter().map(|p| p as &dyn IsMenuItem<Wry>).collect();
    let profile = Submenu::with_id_and_items(app, "profile", m.profile, true, &items)?;
    let light = CheckMenuItem::with_id(app, "light", m.light, true, a.light.on, None::<&str>)?;
    let separator_char = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, "exit", m.exit, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &profile, &light, &separator_char, &exit])
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let k = app.state::<Shell>();
    let a = k.settings();
    let d = Lang::from_settings(a.lang.as_deref());
    let menu = build_menu(app, &a, d)?;
    *lock_state(&k.menu_key) = menu_key(&a, d);
    let color = icon::color(&a.appearance);
    *lock_state(&k.icon_color) = Some(color);
    TrayIconBuilder::with_id(TRAY)
        .icon(icon::tray_icon(color)?)
        .tooltip(text::APP_NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(on_icon_event)
        .build(app)?;
    // The installer may have renewed the shortcuts while the app was closed.
    shortcut::schedule(app, shortcut::AT_STARTUP);
    Ok(())
}

fn lock_state<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|z| z.into_inner())
}

/// If the settings changed, paints the icon and rebuilds the menu (can be called from any thread).
pub fn renew(app: &AppHandle) {
    refresh_on_main_thread(app, false);
}

/// Menu work is done on the main thread: from another thread, Tauri's menu calls wait for
/// the main thread, so both cases take the same path and no lock is held
/// during a Tauri call.
fn refresh_on_main_thread(app: &AppHandle, force: bool) {
    let a = app.clone();
    if let Err(e) = app.run_on_main_thread(move || refresh_menu(&a, force)) {
        log::warn!("could not refresh the tray menu: {e}");
    }
}

fn refresh_menu(app: &AppHandle, force: bool) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let Some(k) = app.try_state::<Shell>() else { return };
    let a = k.settings();
    refresh_icon(app, &tray, &k, &a);
    let d = Lang::from_settings(a.lang.as_deref());
    let key = menu_key(&a, d);
    let same = *lock_state(&k.menu_key) == key;
    if same && !force {
        return;
    }
    match build_menu(app, &a, d) {
        Ok(m) => match tray.set_menu(Some(m)) {
            Ok(()) => *lock_state(&k.menu_key) = key,
            Err(e) => log::warn!("could not replace the tray menu: {e}"),
        },
        Err(e) => log::warn!("could not build the tray menu: {e}"),
    }
}

/// If the theme color changed, repaints the tray, window and shortcut icons.
fn refresh_icon(app: &AppHandle, tray: &TrayIcon, k: &Shell, a: &Settings) {
    let color = icon::color(&a.appearance);
    if lock_state(&k.icon_color).replace(color) == Some(color) {
        return;
    }
    if let Err(e) = icon::tray_icon(color).and_then(|s| tray.set_icon(Some(s))) {
        log::warn!("could not change the tray icon: {e}");
    }
    icon::paint_window(app);
    shortcut::schedule(app, shortcut::ON_CHANGE);
}

/// Called only from the tray event (main thread); no lock is held during the Tauri call.
fn update_tooltip(app: &AppHandle, tray: &TrayIcon) {
    let Some(k) = app.try_state::<Shell>() else { return };
    let a = k.settings();
    let text = text::tooltip(&k.status(), a.active().gpu_sensor, a.fahrenheit, Lang::from_settings(a.lang.as_deref()));
    let same = *lock_state(&k.tooltip) == text;
    if !same && tray.set_tooltip(Some(&text)).is_ok() {
        *lock_state(&k.tooltip) = text;
    }
}

fn on_icon_event(tray: &TrayIcon, event: TrayIconEvent) {
    let app = tray.app_handle();
    if shell::exiting(app) {
        return;
    }
    match event {
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            shell::open_window(app);
        }
        // When the mouse reaches the icon: current values are written before Windows shows the tooltip;
        // the menu is also updated before a right click.
        TrayIconEvent::Enter { .. } | TrayIconEvent::Move { .. } => {
            update_tooltip(app, tray);
            renew(app);
        }
        _ => {}
    }
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    if shell::exiting(app) {
        return;
    }
    let ident = event.id().as_ref();
    let result = match ident {
        "open" => {
            shell::open_window(app);
            Ok(())
        }
        "exit" => {
            shell::begin_exit(app);
            Ok(())
        }
        "light" => shell::change(app, |a| {
            a.light.on = !a.light.on;
            Ok(())
        })
        .map(|_| ()),
        _ => match ident.strip_prefix(PROFILE_PREFIX) {
            Some(name) => {
                let name = name.to_string();
                shell::change(app, |a| {
                    a.active_profile = name;
                    Ok(())
                })
                .map(|_| ())
            }
            None => Ok(()),
        },
    };
    if let Err(e) = result {
        log::warn!("tray menu: {e}");
    }
    // Windows toggles the check mark itself when a checked item is clicked; the menu is rebuilt
    // so that it matches the settings even after an error.
    if ident == "light" || ident.starts_with(PROFILE_PREFIX) {
        refresh_on_main_thread(app, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_key_catches_changes() {
        let a = Settings::default();
        let k = menu_key(&a, Lang::Tr);
        let mut b = a.clone();
        b.active_profile = "Sessiz".into();
        assert_ne!(menu_key(&b, Lang::Tr), k);
        let mut b = a.clone();
        b.light.on = !b.light.on;
        assert_ne!(menu_key(&b, Lang::Tr), k);
        assert_ne!(menu_key(&a, Lang::En), k);
        let mut b = a.clone();
        b.fallback_rpm = 900;
        assert_eq!(menu_key(&b, Lang::Tr), k, "a setting that does not affect the menu");
    }
}
