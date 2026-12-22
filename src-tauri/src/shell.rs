//! App state (Tauri `State`): service handle, settings cache, window and exit.

use crate::text::{self, Lang};
use crate::icon::{self, Color};
use crate::tray;
use crate::windows_events::{self, MutexHandle};
use corexv2fan_core::settings::{Settings, LoadError, try_load};
use corexv2fan_core::profile::validate_name;
use corexv2fan_core::service::{Notification, StatusSummary, Request, ServiceHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{broadcast, mpsc, watch};

/// Label of the main window.
pub const WINDOW: &str = "main";
/// Maximum wait for the service to finish on exit.
const EXIT_WAIT: Duration = Duration::from_secs(10);
/// Maximum wait at session end: Windows kills the process after about 5 s.
const SESSION_END_WAIT: Duration = Duration::from_secs(3);

type Signature = Option<(SystemTime, u64)>;

fn file_signature(path: &Path) -> Signature {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// In-memory copy of the settings file.
struct Cache {
    path: PathBuf,
    settings: Settings,
    signature: Signature,
    /// The file exists but can't be read: what is in memory is not its content, so it is not overwritten.
    unreadable: bool,
}

/// The UI recognizes this text and translates it (`ERRORS`).
const UNREADABLE_FILE: &str = "Settings could not be saved: The settings file can't be read";

impl Cache {
    /// The service has just read the file (it may have migrated 1.1 or backed up a corrupt one);
    /// here the same result is read without side effects.
    fn new(path: PathBuf) -> Self {
        let signature = file_signature(&path);
        let result = try_load(&path);
        let unreadable = matches!(result, Err(LoadError::Unreadable(_)));
        Cache { settings: result.unwrap_or_default(), signature, unreadable, path }
    }

    /// Rereads the file if it was changed from outside (or could not be read before); the service does
    /// the same every 5 s. If it is unreadable or corrupt, the settings in memory are kept.
    fn refresh(&mut self) {
        let signature = file_signature(&self.path);
        if !self.unreadable && (signature.is_none() || signature == self.signature) {
            return;
        }
        self.signature = signature;
        match try_load(&self.path) {
            Ok(a) => {
                log::info!("settings file read again");
                self.unreadable = false;
                self.settings = a;
            }
            Err(LoadError::Unreadable(e)) => {
                if !std::mem::replace(&mut self.unreadable, true) {
                    log::warn!("could not read the settings file ({e}); nothing will be saved until it can be read");
                }
            }
            Err(e) => {
                self.unreadable = false;
                log::warn!("could not load externally changed settings ({e}); keeping the settings in memory");
            }
        }
    }

    /// Refreshes before a change. If the file was unreadable until now, the change may have been made
    /// while looking at the defaults: it is refused once even if the file can be read now.
    fn prepare_change(&mut self) -> Result<(), String> {
        let was_unreadable = self.unreadable;
        self.refresh();
        if was_unreadable {
            log::error!("settings not saved: the settings file was unreadable until now");
            return Err(UNREADABLE_FILE.into());
        }
        Ok(())
    }

    /// Saves atomically. An unreadable file is not overwritten: the profiles in it would be lost.
    fn save(&mut self, new: Settings) -> Result<(), String> {
        if self.unreadable {
            log::error!("settings not saved: the existing settings file can't be read");
            return Err(UNREADABLE_FILE.into());
        }
        new.save(&self.path).map_err(|e| {
            log::error!("could not save settings: {e}");
            format!("Settings could not be saved: {e}")
        })?;
        self.signature = file_signature(&self.path);
        self.settings = new;
        Ok(())
    }
}

pub struct Shell {
    pub request: mpsc::Sender<Request>,
    pub status: watch::Receiver<StatusSummary>,
    cache: Mutex<Cache>,
    finished: Mutex<Option<tokio::task::JoinHandle<()>>>,
    exiting: AtomicBool,
    /// Increases with every new window; the status broadcast of an old window ends itself.
    window_generation: AtomicU64,
    /// The settings the tray menu was last built with (avoids needless rebuilding).
    pub menu_key: Mutex<String>,
    pub tooltip: Mutex<String>,
    /// The color the tray icon was last painted with.
    pub icon_color: Mutex<Option<Color>>,
    _single_instance: MutexHandle,
}

fn lock_state<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|z| z.into_inner())
}

impl Shell {
    /// Called after `start_service` (see `Cache::new`).
    pub fn new(t: ServiceHandle, settings_path: PathBuf, single_instance: MutexHandle) -> Self {
        Shell {
            request: t.request,
            status: t.status,
            cache: Mutex::new(Cache::new(settings_path)),
            finished: Mutex::new(Some(t.finished)),
            exiting: AtomicBool::new(false),
            window_generation: AtomicU64::new(0),
            menu_key: Mutex::new(String::new()),
            tooltip: Mutex::new(String::new()),
            icon_color: Mutex::new(None),
            _single_instance: single_instance,
        }
    }

    pub fn settings(&self) -> Settings {
        let mut o = lock_state(&self.cache);
        o.refresh();
        let mut a = o.settings.clone();
        autostart_from_registry(&mut a, || windows_events::autostart_value().is_some());
        a
    }

    pub fn status(&self) -> StatusSummary {
        self.status.borrow().clone()
    }

    pub fn send(&self, i: Request) {
        if let Err(e) = self.request.try_send(i) {
            log::warn!("could not send a request to the service: {e}");
        }
    }

    /// User change: changes and validates the settings, saves them atomically, tells the service
    /// and syncs the start-with-Windows entry. The shell saves settings only here.
    /// If they are saved and only the autostart entry can't be written, it is a success: `Ok(Some(reason))`.
    pub fn change(&self, f: impl FnOnce(&mut Settings) -> Result<(), String>) -> Result<Option<String>, String> {
        let new = {
            let mut o = lock_state(&self.cache);
            o.prepare_change()?;
            let mut new = o.settings.clone();
            autostart_from_registry(&mut new, || windows_events::autostart_value().is_some());
            f(&mut new)?;
            let new = prepare_settings(new)?;
            o.save(new.clone())?;
            new
        };
        log::info!("settings saved");
        // If the queue is full, the service reads the file itself within 5 s.
        self.send(Request::SettingsChanged(new.clone()));
        let warning = windows_events::sync_autostart(new.start_with_windows).err().map(|e| {
            log::error!("could not set start with Windows: {e}");
            e.to_string()
        });
        Ok(warning)
    }
}

/// Until step 3 of the wizard is answered, "Start with Windows" has the real state of the Run
/// entry: skipping the wizard, or saving something from the tray first, does not turn autostart
/// on (although the default is on) and does not delete an entry left by 1.1.
fn autostart_from_registry(a: &mut Settings, saved: impl FnOnce() -> bool) {
    if !a.wizard_done {
        a.start_with_windows = saved();
    }
}

/// "Start with Windows" is on but there is no Run entry: uninstalling deletes it, the settings file stays.
/// An entry with another path does not count as missing (it is fixed when settings are saved).
fn autostart_entry_missing(a: &Settings, saved: Option<&str>) -> bool {
    a.wizard_done && a.start_with_windows && saved.is_none()
}

/// Restores a missing autostart entry at startup. A development build does not write its own path.
pub fn repair_autostart_entry(a: &Settings) {
    if cfg!(debug_assertions) || !autostart_entry_missing(a, windows_events::autostart_value().as_deref()) {
        return;
    }
    log::info!("the start with Windows entry is missing; writing it again to match the setting");
    if let Err(e) = windows_events::set_autostart(true) {
        log::error!("could not set start with Windows: {e}");
    }
}

/// Before saving: the same validation and normalization as when reading from the file
/// (`Settings::validate_and_normalize`), so the settings saved and sent to the service are the
/// same as when the file is read again. Normalizing silently drops a user profile with an
/// invalid name; for a change coming from the UI that would lose data, so it is
/// rejected first.
pub fn prepare_settings(a: Settings) -> Result<Settings, String> {
    for p in a.profiles.iter().filter(|p| !p.preset) {
        validate_name(&p.name)?;
    }
    a.validate_and_normalize().map_err(|e| format!("Invalid settings: {e}"))
}

/// Settings change + tray menu refresh (used by the commands and the tray menu).
pub fn change(app: &AppHandle, f: impl FnOnce(&mut Settings) -> Result<(), String>) -> Result<Option<String>, String> {
    let result = app.state::<Shell>().change(f);
    tray::renew(app);
    result
}

/// Addresses the window may open: only the app's own origin. On Windows, Tauri 2 serves the embedded
/// UI from `http://tauri.localhost` (https with `use_https_scheme`); elsewhere from
/// `tauri://localhost`. `dev`: the development server if configured (devUrl).
fn navigation_allowed(url: &Url, dev: Option<&Url>) -> bool {
    let own = match url.scheme() {
        "http" | "https" => url.host_str() == Some("tauri.localhost") && url.port().is_none(),
        "tauri" => url.host_str() == Some("localhost"),
        _ => false,
    };
    own || dev.is_some_and(|d| d.origin() == url.origin())
}

/// Brings the window to the front if it exists, otherwise creates it (it is destroyed when closed).
pub fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // The single instance plugin may call this before setup: without state no window is opened.
    if app.try_state::<Shell>().is_none_or(|k| k.exiting.load(Ordering::SeqCst)) {
        return;
    }
    // On Windows, creating a window from an event handler or a synchronous command can
    // deadlock; so it is created from a separate task.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.get_webview_window(WINDOW).is_some() {
            return;
        }
        let dev = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
        let result = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("index.html".into()))
            .title(text::APP_NAME)
            .inner_size(760.0, 600.0)
            .min_inner_size(640.0, 480.0)
            .center()
            // On Windows, Tauri's file drop handler blocks the HTML5 drop event;
            // dropped profile/theme .json files are handled in the UI (FileReader).
            .disable_drag_drop_handler()
            // A link dropped on the window or any other navigation can't leave the app.
            .on_navigation(move |url| {
                let allowed = navigation_allowed(url, dev.as_ref());
                if !allowed {
                    log::warn!("navigation blocked in the window: {}", url.scheme());
                }
                allowed
            })
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .build();
        match result {
            Ok(_) => {
                log::info!("window opened");
                icon::paint_window(&app);
                broadcast_status(app);
            }
            Err(e) => log::error!("could not open the window: {e}"),
        }
    });
}

/// Emits a "status" event every second while the window is open; ends when the window is gone.
fn broadcast_status(app: AppHandle) {
    let Some(k) = app.try_state::<Shell>() else { return };
    let generation = k.window_generation.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let mut range = tokio::time::interval(Duration::from_secs(1));
        range.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            range.tick().await;
            let k = app.state::<Shell>();
            if k.window_generation.load(Ordering::SeqCst) != generation || app.get_webview_window(WINDOW).is_none() {
                break;
            }
            let _ = app.emit_to(WINDOW, "status", k.status());
        }
    });
}

/// Shows the service's notifications as Windows notifications (wakes only when one arrives).
pub fn listen_notifications(app: AppHandle, mut rx: broadcast::Receiver<Notification>) {
    use tauri_plugin_notification::NotificationExt;
    tauri::async_runtime::spawn(async move {
        loop {
            let b = match rx.recv().await {
                Ok(b) => b,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            };
            let (fahrenheit, lang) = {
                let k = app.state::<Shell>();
                let a = k.settings();
                (a.fahrenheit, Lang::from_settings(a.lang.as_deref()))
            };
            let body = text::notification(&b, fahrenheit, lang);
            log::info!("notification: {b:?}");
            if let Err(e) = app.notification().builder().title(text::APP_NAME).body(body).show() {
                log::warn!("could not show the notification: {e}");
            }
        }
    });
}

pub fn exiting(app: &AppHandle) -> bool {
    app.try_state::<Shell>().is_none_or(|k| k.exiting.load(Ordering::SeqCst))
}

/// Sends `Exit` to the service and waits at most `duration` for it to finish (including sending).
pub async fn finish_service(tx: mpsc::Sender<Request>, finished: Option<tokio::task::JoinHandle<()>>, duration: Duration) {
    let wait = async move {
        let _ = tx.send(Request::Exit).await;
        match finished {
            Some(b) => b.await.map_err(|e| e.to_string()),
            None => Ok(()),
        }
    };
    match tokio::time::timeout(duration, wait).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::error!("the service ended with an error: {e}"),
        Err(_) => log::warn!("the service did not finish within {} s", duration.as_secs()),
    }
}

/// When setup is aborted: if the service is running, leaves the enclosure as the exit setting says.
pub fn close_during_setup(app: &AppHandle) {
    if let Some(k) = app.try_state::<Shell>() {
        k.exiting.store(true, Ordering::SeqCst);
        let tx = k.request.clone();
        let finished = lock_state(&k.finished).take();
        tauri::async_runtime::block_on(finish_service(tx, finished, EXIT_WAIT));
    }
}

/// If the service is still running, sends `Exit` and waits until its channel closes (the service ends).
/// `None`: the service had already finished; `Some(false)`: it did not finish in time.
async fn finish_running(tx: &mpsc::Sender<Request>, duration: Duration) -> Option<bool> {
    if tx.is_closed() {
        return None;
    }
    let finish = async {
        let _ = tx.send(Request::Exit).await;
        tx.closed().await;
    };
    Some(tokio::time::timeout(duration, finish).await.is_ok())
}

/// `RunEvent::Exit`: the last work of the event loop. On a normal exit the service finished long ago.
/// When Windows shuts down or the user signs out, tao ends the process right after this event in
/// WM_ENDSESSION; listening from another window is too late, the enclosure can only be released here.
pub fn final_release(app: &AppHandle) {
    let Some(k) = app.try_state::<Shell>() else { return };
    k.exiting.store(true, Ordering::SeqCst);
    match tauri::async_runtime::block_on(finish_running(&k.request, SESSION_END_WAIT)) {
        None => {}
        Some(true) => log::info!("session end: service finished"),
        Some(false) => log::warn!("session end: the service did not finish within {} s", SESSION_END_WAIT.as_secs()),
    }
}

/// The only way out ("Exit" in the tray and `quit_app`): sends `Exit` to the service, waits
/// for it to finish (the enclosure is left in Auto or at a fixed speed), then closes the app.
pub fn begin_exit(app: &AppHandle) {
    let Some(k) = app.try_state::<Shell>() else { return };
    if k.exiting.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("exit requested");
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.destroy();
    }
    let tx = k.request.clone();
    let finished = lock_state(&k.finished).take();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        finish_service(tx, finished, EXIT_WAIT).await;
        log::info!("the app is closing");
        log::logger().flush();
        app.exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    use corexv2fan_core::curve::{Curve, Point};
    use corexv2fan_core::profile::{FanType, Source, preset_profiles};

    #[tokio::test]
    async fn session_end_finishes_running_service() {
        let duration = Duration::from_secs(5);
        let (tx, mut rx) = mpsc::channel(4);
        let service = tokio::spawn(async move { matches!(rx.recv().await, Some(Request::Exit)) });
        assert_eq!(finish_running(&tx, duration).await, Some(true));
        assert!(service.await.unwrap(), "the service must receive Exit");
        assert_eq!(finish_running(&tx, duration).await, None, "on a normal exit the service has already finished");

        let (tx, _rx) = mpsc::channel(4);
        assert_eq!(finish_running(&tx, Duration::from_millis(50)).await, Some(false), "a stuck service does not block");
    }

    #[test]
    fn preparing_matches_reading_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ayarlar.json");
        let mut a = Settings { fan_type: FanType::Stock, fallback_rpm: 300, ..Default::default() };
        a.profiles[1].source = Source::Case; // preset profile edit
        let h = prepare_settings(a).unwrap();
        assert_eq!(h.profiles, preset_profiles(&FanType::Stock), "presets are rebuilt for the fan type");
        assert_eq!(h.fallback_rpm, 1000, "clamped to the stock fan limit");
        h.save(&path).unwrap();
        assert_eq!(try_load(&path).unwrap(), h);
    }

    #[test]
    fn unreadable_file_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ayarlar.json");
        let a = Settings { active_profile: "Performans".into(), wizard_done: true, ..Default::default() };
        a.save(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        // starting while locked: defaults are shown but can't be saved
        let lock_guard = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let mut o = Cache::new(path.clone());
        o.refresh();
        assert_eq!(o.save(Settings::default()).unwrap_err(), UNREADABLE_FILE);
        drop(lock_guard);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // once it is available the real settings arrive and saving works again
        o.refresh();
        assert_eq!(o.settings, a);
        o.save(Settings { fallback_rpm: 900, ..a.clone() }).unwrap();
        assert_eq!(try_load(&path).unwrap().fallback_rpm, 900);
        // at run time: if a changed file can't be read, the old memory is not written over it
        Settings { fallback_rpm: 1100, ..a }.save(&path).unwrap();
        let lock_guard = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        o.signature = None;
        o.refresh();
        assert!(o.save(Settings::default()).is_err());
        drop(lock_guard);
        // the file became readable but the change was made on the old view: rejected once
        assert_eq!(o.prepare_change().unwrap_err(), UNREADABLE_FILE);
        assert_eq!(o.settings.fallback_rpm, 1100);
        assert!(o.prepare_change().is_ok());
    }

    #[test]
    fn preparing_keeps_or_rejects_user_profile() {
        let mut a = Settings::default();
        let mut p = a.profiles[0].clone();
        p.preset = false;
        p.name = "Gece".into();
        p.case = Curve::new(vec![Point { c: 30.0, rpm: 500 }, Point { c: 50.0, rpm: 900 }]).unwrap();
        a.profiles.push(p.clone());
        a.active_profile = "Gece".into();
        let h = prepare_settings(a.clone()).unwrap();
        assert_eq!(h.active().name, "Gece");
        assert_eq!(h.profiles.last(), Some(&p));
        a.profiles.last_mut().unwrap().name = " ".into();
        assert!(prepare_settings(a).is_err(), "an invalid name is rejected, not dropped silently");
        let a = Settings { fan_type: FanType::Custom { min: 1200, max: 600 }, ..Default::default() };
        assert!(prepare_settings(a).is_err());
    }

    #[test]
    fn navigation_only_to_own_address() {
        let allowed = |u: &str, dev: Option<&str>| {
            navigation_allowed(&u.parse().unwrap(), dev.map(|d| d.parse().unwrap()).as_ref())
        };
        for u in ["http://tauri.localhost/", "http://tauri.localhost/index.html#a", "https://tauri.localhost/index.html", "tauri://localhost/index.html"] {
            assert!(allowed(u, None), "{u}");
        }
        for u in [
            "https://example.com/",
            "http://localhost:8765/index.html",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost@example.com/",
            "http://tauri.localhost:8080/",
            "ftp://tauri.localhost/",
            "tauri://example.com/",
            "file:///C:/profil.json",
            "data:text/html,<p>a</p>",
            "javascript:alert(1)",
            "about:blank",
        ] {
            assert!(!allowed(u, None), "{u}");
        }
        let dev = Some("http://localhost:1420");
        assert!(allowed("http://localhost:1420/index.html", dev));
        assert!(!allowed("http://localhost:1421/index.html", dev));
        assert!(!allowed("https://example.com/", dev));
    }

    /// Until the wizard is done, "Start with Windows" is the state in the registry: the default (on)
    /// does not turn autostart on when the wizard is skipped or something is saved from the tray.
    #[test]
    fn unanswered_autostart_comes_from_registry() {
        let mut a = Settings::default();
        assert!(!a.wizard_done);
        autostart_from_registry(&mut a, || false);
        assert!(!a.start_with_windows, "without an entry, skipping does not turn autostart on");
        autostart_from_registry(&mut a, || true);
        assert!(a.start_with_windows, "an entry left by 1.1 is kept");
        // answered: the setting applies, the entry is not consulted
        for value in [true, false] {
            let mut a = Settings { wizard_done: true, start_with_windows: value, ..Default::default() };
            autostart_from_registry(&mut a, || panic!("the entry must not be read"));
            assert_eq!(a.start_with_windows, value);
        }
    }

    /// Uninstalling deletes the Run entry but keeps the settings file: after reinstalling, the setting
    /// said "on" but the app did not start with Windows.
    #[test]
    fn deleted_autostart_entry_is_restored_at_startup() {
        let a = |wizard_done, start_with_windows| Settings { wizard_done, start_with_windows, ..Default::default() };
        assert!(autostart_entry_missing(&a(true, true), None));
        assert!(!autostart_entry_missing(&a(true, true), Some("\"D:\\other\\CoreXV2Fan.exe\" --tepsi")), "an existing entry is left alone");
        assert!(!autostart_entry_missing(&a(true, false), None), "the setting is off");
        assert!(!autostart_entry_missing(&a(false, true), None), "the wizard was not answered");
    }
}
