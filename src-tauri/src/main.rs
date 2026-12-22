//! Core X V2 Fan: the shell that runs in the tray. Single instance, service, tray, window, Windows events.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod log_file;
mod shell;
mod shortcut;
mod commands;
mod text;
mod icon;
mod tray;
mod windows_events;

use corexv2fan_core::settings::settings_path;
use corexv2fan_core::service::start_service;
use tauri::{Manager, RunEvent};

/// With this flag no window is opened at startup (start with Windows).
const TRAY_FLAG: &str = "--tepsi";

fn has_tray_flag<S: AsRef<str>>(arguments: &[S]) -> bool {
    arguments.iter().skip(1).any(|a| a.as_ref() == TRAY_FLAG)
}

/// Should the window open at startup? With `--tepsi` (at Windows startup) it stays hidden only
/// if "start in the tray" is on.
fn should_open_window(tray_flag: bool, start_in_tray: bool) -> bool {
    !tray_flag || !start_in_tray
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let in_tray = has_tray_flag(&arguments);
    let path = settings_path();
    let log_path = path.with_file_name("gunluk.txt");
    let install_path = path.clone();
    // On a setup error (build Err) the log may not be installed yet.
    let error_log = log_path.clone();

    let application = tauri::Builder::default()
        // Must be the first plugin: a second 2.0 instance is caught here and closes.
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _dir| {
            log::info!("second start caught");
            if !has_tray_flag(&arguments) {
                shell::open_window(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        // The export save dialog is opened from Rust; the UI gets no dialog permission.
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_settings,
            commands::save_settings,
            commands::select_profile,
            commands::export_profile,
            commands::import_profile,
            commands::export_profile_to_file,
            commands::export_theme_to_file,
            commands::preview_light,
            commands::try_again,
            commands::quit_app,
        ])
        .setup(move |app| {
            // The log starts after the single instance plugin has decided: a second instance that closes writes nothing.
            log_file::setup(log_path);
            log::info!("CoreXV2Fan {} starting{}", env!("CARGO_PKG_VERSION"), if in_tray { " (in tray)" } else { "" });
            // If the mutex can't be acquired although the plugin caught nothing, 1.1 is holding it.
            let Some(single_instance) = windows_events::acquire_mutex() else {
                log::warn!("another process holds the single instance mutex: 1.1 is running, exiting");
                windows_events::warning_box(text::APP_NAME, text::old_version(text::Lang::system()));
                log::logger().flush();
                std::process::exit(1);
            };
            let gpu = corexv2fan_core::gpu::find_gpus();
            let service_path = install_path.clone();
            // start_service uses tokio::spawn: it is called inside Tauri's runtime.
            let t = tauri::async_runtime::block_on(async move {
                start_service(service_path, Box::new(corexv2fan_core::hid::open_enclosure), gpu)
            });
            windows_events::listen_events(t.request.clone(), t.status.clone());
            windows_events::watch_synapse(t.request.clone());
            shell::listen_notifications(app.handle().clone(), t.notification.subscribe());
            app.manage(shell::Shell::new(t, install_path, single_instance));
            if let Err(e) = tray::setup(app.handle()) {
                // Without the tray the app would be invisible and could not be closed: release the enclosure and exit cleanly.
                log::error!("could not create the tray icon: {e}");
                shell::close_during_setup(app.handle());
                log::logger().flush();
                std::process::exit(1);
            }
            let settings = app.state::<shell::Shell>().settings();
            shell::repair_autostart_entry(&settings);
            if should_open_window(in_tray, settings.start_in_tray) {
                shell::open_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let application = match application {
        Ok(u) => u,
        Err(e) => {
            log_file::setup(error_log);
            log::error!("could not start the app: {e}");
            log::logger().flush();
            std::process::exit(1);
        }
    };
    application.run(|app, event| match event {
        // When the last window closes the app stays in the tray; only `begin_exit` (code 0) closes it.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => {
            shell::final_release(app);
            log::logger().flush();
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_flag() {
        assert!(has_tray_flag(&["CoreXV2Fan.exe", "--tepsi"]));
        assert!(!has_tray_flag(&["CoreXV2Fan.exe"]));
        assert!(!has_tray_flag(&["--tepsi"]), "the first argument is the exe path");
    }

    #[test]
    fn window_opens_when_start_in_tray_is_off() {
        assert!(!should_open_window(true, true));
        assert!(should_open_window(true, false));
        assert!(should_open_window(false, true), "the user opened it by hand");
        assert!(should_open_window(false, false));
    }
}
