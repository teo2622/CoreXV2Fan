//! Tauri IPC commands of the UI.
//!
//! The shell saves settings only when the user changes something (`save_settings`,
//! `select_profile`, `import_profile`); the service never saves.

use crate::shell::{self, Shell};
use corexv2fan_core::settings::{Settings, unique_name};
use corexv2fan_core::light::LightSettings;
use corexv2fan_core::service::{StatusSummary, Request};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_status(k: State<'_, Shell>) -> StatusSummary {
    k.status()
}

#[tauri::command]
pub fn get_settings(k: State<'_, Shell>) -> Settings {
    k.settings()
}

/// `Ok(Some(reason))`: the settings were saved, only the start-with-Windows entry could not be written.
#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Result<Option<String>, String> {
    shell::change(&app, move |a| {
        *a = settings;
        Ok(())
    })
}

/// Same result as `save_settings`.
#[tauri::command]
pub async fn select_profile(app: AppHandle, name: String) -> Result<Option<String>, String> {
    shell::change(&app, move |a| {
        if !a.profiles.iter().any(|p| p.name == name) {
            return Err(format!("Profile not found: {name}"));
        }
        a.active_profile = name;
        Ok(())
    })
}

#[tauri::command]
pub fn export_profile(k: State<'_, Shell>, name: String) -> Result<String, String> {
    let a = k.settings();
    let p = a.profiles.iter().find(|p| p.name == name).ok_or_else(|| format!("Profile not found: {name}"))?;
    Ok(corexv2fan_core::profile::export_profile(p))
}

/// Imports a profile file; "(2)" is added if the name is taken. Returns the new profile's name.
/// If the autostart entry can't be written (`change` logs it), the import is still a success.
#[tauri::command]
pub async fn import_profile(app: AppHandle, json: String) -> Result<String, String> {
    let mut p = corexv2fan_core::profile::import_profile(&json)?;
    let mut new_name = String::new();
    shell::change(&app, |a| {
        let taken = |x: &str| a.profiles.iter().any(|q| q.name == x);
        if taken(&p.name) {
            p.name = unique_name(&p.name, &taken);
        }
        p.preset = false;
        new_name = p.name.clone();
        a.profiles.push(p);
        Ok(())
    })?;
    log::info!("profile imported: {new_name}");
    Ok(new_name)
}

/// Maximum size of an exported file (a theme with an embedded 2 MB image).
const EXPORT_LIMIT: usize = 3 * 1024 * 1024;

/// A file name stem that is valid on Windows, from a profile or theme name.
fn file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let s = s.trim().trim_end_matches('.').trim();
    if s.is_empty() { "profile".into() } else { s.into() }
}

/// Opens the save dialog (from Rust; the UI has no dialog/fs permission) and writes to the chosen place.
/// `Ok(false)` if the user cancels.
async fn save_to_file(app: &AppHandle, suggestion: &str, content: &str) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut d = app.dialog().file().set_file_name(suggestion).add_filter("JSON", &["json"]);
    if let Some(w) = app.get_webview_window(shell::WINDOW) {
        d = d.set_parent(&w);
    }
    d.save_file(move |path| {
        let _ = tx.send(path);
    });
    let Some(path) = rx.await.ok().flatten() else { return Ok(false) };
    let path = path.into_path().map_err(|e| format!("The file could not be written: {e}"))?;
    std::fs::write(&path, content).map_err(|e| {
        log::warn!("could not write the export ({}): {e}", path.display());
        format!("The file could not be written: {e}")
    })?;
    log::info!("exported: {}", path.display());
    Ok(true)
}

/// Exports the profile as `<profile>.corexv2fan.json` through the save dialog.
#[tauri::command]
pub async fn export_profile_to_file(app: AppHandle, name: String) -> Result<bool, String> {
    let json = {
        let a = app.state::<Shell>().settings();
        let p = a.profiles.iter().find(|p| p.name == name).ok_or_else(|| format!("Profile not found: {name}"))?;
        corexv2fan_core::profile::export_profile(p)
    };
    save_to_file(&app, &format!("{}.corexv2fan.json", file_name(&name)), &json).await
}

/// Writes the theme file produced by the UI (`{"tip":"CoreXV2Fan-tema",...}`) through the save dialog.
#[tauri::command]
pub async fn export_theme_to_file(app: AppHandle, json: String) -> Result<bool, String> {
    let valid = json.len() <= EXPORT_LIMIT
        && serde_json::from_str::<serde_json::Value>(&json)
            .is_ok_and(|v| v.get("tip").and_then(|t| t.as_str()) == Some("CoreXV2Fan-tema"));
    if !valid {
        return Err("This isn't a Core X V2 Fan theme".into());
    }
    save_to_file(&app, "theme.corexv2fan-tema.json", &json).await
}

#[tauri::command]
pub async fn preview_light(k: State<'_, Shell>, light: LightSettings) -> Result<(), String> {
    k.request.send(Request::PreviewLight(light)).await.map_err(|_| "The service isn't running".to_string())
}

#[tauri::command]
pub async fn try_again(k: State<'_, Shell>) -> Result<(), String> {
    k.request.send(Request::TryAgain).await.map_err(|_| "The service isn't running".to_string())
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) {
    shell::begin_exit(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_is_cleaned_for_windows() {
        assert_eq!(file_name("Dengeli (özel)"), "Dengeli (özel)");
        assert_eq!(file_name("a/b:c*?"), "a_b_c__");
        assert_eq!(file_name(" Gece. "), "Gece");
        assert_eq!(file_name("..."), "profile");
    }
}
