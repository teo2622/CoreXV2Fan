//! Windows-specific parts: single instance mutex, power/display events, the Run key and
//! watching the Synapse process.

use corexv2fan_core::service::{StatusSummary, Request};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WIN32_ERROR,
    WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MB_ICONWARNING, MB_OK, MSG, MessageBoxW, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE,
    RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST, WNDCLASSW,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Name of the single instance mutex (same as 1.1: the two versions can't run at the same time).
pub const MUTEX_NAME: &str = r"Local\CoreXV2Fan_TekKopya";
/// Autostart key (under HKCU) and value name.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "CoreXV2Fan";
/// Synapse's background process.
pub const SYNAPSE_PROCESS: &str = "RazerAppEngine.exe";
/// The Synapse process is looked for at this interval.
const SYNAPSE_INTERVAL: Duration = Duration::from_secs(5);
/// Maximum wait for the service to release the enclosure to Auto on suspend.
const SUSPEND_WAIT: Duration = Duration::from_millis(1500);

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn win32_error(e: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(e.0 as i32)
}

// ---------------------------------------------------------------- single instance

/// Handle of the single instance mutex; closed when dropped.
pub struct MutexHandle(HANDLE);

// SAFETY: a HANDLE is a handle to a kernel object; it can be used and closed from any
// thread. The handle is closed only once, in `Drop`.
unsafe impl Send for MutexHandle {}
// SAFETY: no operation is done through `&MutexHandle`.
unsafe impl Sync for MutexHandle {}

impl Drop for MutexHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateMutexW` and was not closed elsewhere.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Acquires the `Local\CoreXV2Fan_TekKopya` mutex; `None` if another instance (1.1 or 2.0) holds it.
pub fn acquire_mutex() -> Option<MutexHandle> {
    let name = HSTRING::from(MUTEX_NAME);
    // SAFETY: `name` is a NUL-terminated UTF-16 string that lives through the call; no security
    // attributes are passed. `GetLastError` is read right after it, with no other API call in between.
    let (result, last_error) = unsafe {
        let s = CreateMutexW(None, true, &name);
        (s, GetLastError())
    };
    match result {
        Ok(h) if last_error == ERROR_ALREADY_EXISTS => {
            drop(MutexHandle(h));
            None
        }
        Ok(h) => Some(MutexHandle(h)),
        Err(e) => {
            log::warn!("could not create the single instance mutex: {e}");
            None
        }
    }
}

/// Shows a warning box to the user (at startup, when there is no window).
pub fn warning_box(title: &str, text: &str) {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    // SAFETY: both strings live through the call; there is no owner window.
    unsafe {
        MessageBoxW(None, &text, &title, MB_OK | MB_ICONWARNING);
    }
}

// ---------------------------------------------------------------- Run key

/// The command line written to the Run key: `"<exe>" --tepsi`.
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" --tepsi", exe.display())
}

/// The `CoreXV2Fan` value of the Run key (`None` if missing or unreadable).
pub fn autostart_value() -> Option<String> {
    let key = wide(RUN_KEY);
    let value = wide(RUN_VALUE);
    let mut byte: u32 = 0;
    // SAFETY: the strings are NUL-terminated and live through the call; no data buffer is passed,
    // only the required size is written to `byte`.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut byte),
        )
    }
    .ok()
    .ok()?;
    let mut buffer = vec![0u16; (byte as usize).div_ceil(2) + 1];
    let mut byte = u32::try_from(buffer.len() * 2).ok()?;
    // SAFETY: `buffer` is a writable buffer of `byte` bytes and lives through the
    // call; the API writes at most `byte` bytes and stores the written size in `byte`.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut byte),
        )
    }
    .ok()
    .ok()?;
    let n = (byte as usize / 2).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..n]).trim_end_matches('\0').to_string())
}

/// What to do with the Run entry: `Some(true)` write, `Some(false)` delete, `None` leave it.
/// If it is on and the saved value differs from the expected command (old path), it is fixed.
pub fn autostart_action(on: bool, saved: Option<&str>, expected: &str) -> Option<bool> {
    match (on, saved) {
        (true, Some(v)) if v.eq_ignore_ascii_case(expected) => None,
        (true, _) => Some(true),
        (false, None) => None,
        (false, Some(_)) => Some(false),
    }
}

/// Syncs the Run entry with the setting (writes or deletes only when needed).
pub fn sync_autostart(on: bool) -> io::Result<()> {
    let expected = autostart_command(&std::env::current_exe()?);
    match autostart_action(on, autostart_value().as_deref(), &expected) {
        Some(a) => set_autostart(a),
        None => Ok(()),
    }
}

/// Turns start with Windows on (writes `"<exe>" --tepsi`) or off (deletes the value).
pub fn set_autostart(on: bool) -> io::Result<()> {
    let key = wide(RUN_KEY);
    let value = wide(RUN_VALUE);
    if on {
        let exe = std::env::current_exe()?;
        let data = wide(&autostart_command(&exe));
        let byte = u32::try_from(data.len() * 2).map_err(io::Error::other)?;
        // SAFETY: the strings are NUL-terminated; `data` is a valid REG_SZ buffer of `byte` bytes
        // including the final 0 and lives through the call.
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(value.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                byte,
            )
        };
        result.ok().map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        log::info!("start with Windows turned on");
    } else {
        // SAFETY: the strings are NUL-terminated and live through the call.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr())) };
        if result != ERROR_FILE_NOT_FOUND && result.0 != 0 {
            return Err(win32_error(result));
        }
        log::info!("start with Windows turned off");
    }
    Ok(())
}

// ---------------------------------------------------------------- power and display events

/// Context used by the window procedure (local to the event window's thread).
struct EventContext {
    tx: mpsc::Sender<Request>,
    status: watch::Receiver<StatusSummary>,
    display_off: Option<bool>,
}

thread_local! {
    static CONTEXT: RefCell<Option<EventContext>> = const { RefCell::new(None) };
}

fn send(tx: &mpsc::Sender<Request>, i: Request) {
    if tx.blocking_send(i).is_err() {
        log::warn!("could not send the event: the service is closed");
    }
}

/// Sends `PowerSuspend` and waits at most `SUSPEND_WAIT` until the service has handled it. Windows does
/// not sleep before this message is handled, so Auto is sent before the computer stops. It also waits
/// if the enclosure isn't connected: the service tries to open it to release it. The service logs the result.
fn suspend(b: &EventContext) {
    let previous = b.status.borrow().suspend_seq;
    send(&b.tx, Request::PowerSuspend);
    if !wait_until_processed(&b.status, previous, SUSPEND_WAIT) {
        log::warn!("suspend: the service did not finish the request within {} ms", SUSPEND_WAIT.as_millis());
    }
}

/// Waits until the number of handled suspends changes or the service ends.
fn wait_until_processed(status: &watch::Receiver<StatusSummary>, previous: u32, at_most: Duration) -> bool {
    let last = Instant::now() + at_most;
    loop {
        // The channel closes when the service ends.
        if status.has_changed().is_err() || status.borrow().suspend_seq != previous {
            return true;
        }
        if Instant::now() >= last {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// `GUID_CONSOLE_DISPLAY_STATE` data: 0 off, 1 on, 2 dimmed.
fn is_display_off(status: u32) -> bool {
    status == 0
}

extern "system" fn event_window(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_POWERBROADCAST {
        let event = wparam.0 as u32;
        CONTEXT.with_borrow_mut(|b| {
            let Some(b) = b.as_mut() else { return };
            match event {
                PBT_APMSUSPEND => {
                    log::info!("power: suspending");
                    suspend(b);
                }
                PBT_APMRESUMEAUTOMATIC => {
                    log::info!("power: resumed");
                    send(&b.tx, Request::PowerResume);
                }
                PBT_POWERSETTINGCHANGE if lparam.0 != 0 => {
                    // SAFETY: for PBT_POWERSETTINGCHANGE, lparam points to a POWERBROADCAST_SETTING that is
                    // valid during the message; the header is read first, and the data only if
                    // DataLength is large enough (the Data array follows the header directly).
                    let (guid, off) = unsafe {
                        let p = lparam.0 as *const POWERBROADCAST_SETTING;
                        let guid = (*p).PowerSetting;
                        let length = (*p).DataLength as usize;
                        let data = std::ptr::addr_of!((*p).Data) as *const u8;
                        let value = if length >= 4 {
                            Some(std::ptr::read_unaligned(data as *const u32))
                        } else if length >= 1 {
                            Some(u32::from(*data))
                        } else {
                            None
                        };
                        (guid, value.map(is_display_off))
                    };
                    if guid == GUID_CONSOLE_DISPLAY_STATE
                        && let Some(k) = off
                        && b.display_off != Some(k)
                    {
                        log::info!("display {}", if k { "turned off" } else { "on" });
                        b.display_off = Some(k);
                        send(&b.tx, Request::DisplayOff(k));
                    }
                }
                _ => {}
            }
        });
        return LRESULT(1);
    }
    // SAFETY: messages that are not handled are passed unchanged to the default procedure.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn event_loop(context: EventContext) -> windows::core::Result<()> {
    CONTEXT.with_borrow_mut(|b| *b = Some(context));
    // SAFETY: a NULL name = the module of this process.
    let sample = unsafe { GetModuleHandleW(None)? };
    let class = w!("CoreXV2FanEventWindow");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(event_window),
        hInstance: sample.into(),
        lpszClassName: class,
        ..Default::default()
    };
    // SAFETY: `wc` is a valid window class definition; the class name is static.
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: the class was registered above; with HWND_MESSAGE as parent this creates an invisible,
    // message-only window. The window belongs to this thread.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("CoreXV2Fan events"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(sample.into()),
            None,
        )?
    };
    // Message-only windows do not receive broadcast messages: suspend/resume and the display
    // state are registered specifically for this window. The registrations last as long as the process.
    // SAFETY: hwnd is a valid window on this thread; passing it as a HANDLE is the
    // documented use with DEVICE_NOTIFY_WINDOW_HANDLE.
    unsafe {
        RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE)?;
        RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE)?;
    }
    log::info!("listening for power and display events");
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid MSG; messages of the windows on this thread are handled.
    // The loop ends when GetMessageW returns an error (-1) or WM_QUIT (0).
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Listens for power and display events with a hidden message window (on its own thread).
///
/// Suspend -> `PowerSuspend` (waits at most 1.5 s until the service has handled it), resume -> `PowerResume`, display off/on -> `DisplayOff` (only on change).
/// Session end is not handled here: see `shell::final_release`.
pub fn listen_events(tx: mpsc::Sender<Request>, status: watch::Receiver<StatusSummary>) {
    let context = EventContext { tx, status, display_off: None };
    let result = std::thread::Builder::new().name("windows-events".into()).spawn(move || {
        if let Err(e) = event_loop(context) {
            log::error!("can't listen for power events: {e}");
        }
    });
    if let Err(e) = result {
        log::error!("could not start the event thread: {e}");
    }
}

// ---------------------------------------------------------------- Synapse process

/// Is Synapse among the process names (case-insensitive).
pub fn is_synapse_running<'a>(names: impl IntoIterator<Item = &'a OsStr>) -> bool {
    names.into_iter().any(|a| a.to_str().is_some_and(|s| s.eq_ignore_ascii_case(SYNAPSE_PROCESS)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynapseEdge {
    Opened,
    Closed,
}

/// Finds changes in Synapse's running/closed state; the same state is not reported again.
/// The initial state is "closed" (the service starts that way too): if Synapse is running at startup, `Opened` is reported.
#[derive(Debug, Default)]
pub struct SynapseWatcher {
    on: bool,
}

impl SynapseWatcher {
    pub fn update(&mut self, on: bool) -> Option<SynapseEdge> {
        if on == self.on {
            return None;
        }
        self.on = on;
        Some(if on { SynapseEdge::Opened } else { SynapseEdge::Closed })
    }
}

/// Looks at the process list every 5 s (names only; CPU/memory are not read) and tells the service
/// when Synapse opens or closes. The thread ends when the service closes.
pub fn watch_synapse(tx: mpsc::Sender<Request>) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let result = std::thread::Builder::new().name("watch-synapse".into()).spawn(move || {
        let mut system = System::new();
        let mut watcher = SynapseWatcher::default();
        while !tx.is_closed() {
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
            let on = is_synapse_running(system.processes().values().map(|p| p.name()));
            if let Some(k) = watcher.update(on) {
                let request = match k {
                    SynapseEdge::Opened => Request::SynapseOpened,
                    SynapseEdge::Closed => Request::SynapseClosed,
                };
                if tx.blocking_send(request).is_err() {
                    break;
                }
            }
            std::thread::sleep(SYNAPSE_INTERVAL);
        }
    });
    if let Err(e) = result {
        log::error!("could not start watching Synapse: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn mutex_name_matches_1_1() {
        assert_eq!(MUTEX_NAME, "Local\\CoreXV2Fan_TekKopya");
    }

    #[test]
    fn run_command_is_quoted_with_tray_flag() {
        let exe = PathBuf::from(r"C:\Users\a b\AppData\Local\Programs\CoreXV2Fan\CoreXV2Fan.exe");
        assert_eq!(
            autostart_command(&exe),
            r#""C:\Users\a b\AppData\Local\Programs\CoreXV2Fan\CoreXV2Fan.exe" --tepsi"#
        );
        assert_eq!(RUN_KEY, r"Software\Microsoft\Windows\CurrentVersion\Run");
        assert_eq!(RUN_VALUE, "CoreXV2Fan");
    }

    #[test]
    fn run_entry_changes_only_when_needed() {
        let b = r#""C:\Programs\CoreXV2Fan\CoreXV2Fan.exe" --tepsi"#;
        assert_eq!(autostart_action(true, Some(b), b), None);
        assert_eq!(autostart_action(true, Some(&b.to_lowercase()), b), None, "the path is case-insensitive");
        assert_eq!(
            autostart_action(true, Some(r#""D:\old\CoreXV2Fan.exe" --tepsi"#), b),
            Some(true),
            "an old path is fixed"
        );
        assert_eq!(autostart_action(true, None, b), Some(true));
        assert_eq!(autostart_action(false, Some(b), b), Some(false));
        assert_eq!(autostart_action(false, None, b), None);
    }

    #[test]
    fn synapse_name_is_case_insensitive() {
        let names = ["explorer.exe", "razerappengine.EXE"].map(OsStr::new);
        assert!(is_synapse_running(names));
        let names = ["explorer.exe", "RazerAppEngine.exe.bak", "Razer Synapse.exe"].map(OsStr::new);
        assert!(!is_synapse_running(names));
        assert!(!is_synapse_running(std::iter::empty()));
    }

    #[test]
    fn synapse_is_reported_only_on_changes() {
        let mut trace_id = SynapseWatcher::default();
        let lists: [&[&str]; 6] = [
            &["explorer.exe"],
            &["explorer.exe", "RazerAppEngine.exe"],
            &["RazerAppEngine.exe", "RazerAppEngine.exe"],
            &["RazerAppEngine.exe"],
            &["explorer.exe"],
            &[],
        ];
        let edges: Vec<_> = lists.iter().map(|l| trace_id.update(is_synapse_running(l.iter().map(OsStr::new)))).collect();
        assert_eq!(edges, vec![None, Some(SynapseEdge::Opened), None, None, Some(SynapseEdge::Closed), None]);
    }

    #[test]
    fn synapse_running_at_startup_reports_opened() {
        let mut trace_id = SynapseWatcher::default();
        assert_eq!(trace_id.update(true), Some(SynapseEdge::Opened));
        assert_eq!(trace_id.update(true), None);
    }

    #[test]
    fn suspend_and_exit_wait_for_service() {
        let summary = |connected, suspend_seq| StatusSummary {
            connected,
            waiting: false,
            suspend_seq,
            synapse: corexv2fan_core::service::SynapseState::Off,
            case_c: None,
            gpu: None,
            gpu_names: vec![],
            fan_rpm: None,
            target_rpm: None,
            active_profile: String::new(),
            banners: vec![],
        };
        let short = Duration::from_millis(60);
        let (tx, rx) = watch::channel(summary(false, 3));
        assert!(!wait_until_processed(&rx, 3, short), "it also waits while disconnected");
        let worker = std::thread::spawn(move || {
            std::thread::sleep(short);
            tx.send(summary(false, 4)).unwrap();
            std::thread::sleep(short);
        });
        assert!(wait_until_processed(&rx, 3, Duration::from_secs(5)));
        assert!(wait_until_processed(&rx, 4, Duration::from_secs(5)));
        worker.join().unwrap();
    }

    #[test]
    fn display_state() {
        assert!(is_display_off(0));
        assert!(!is_display_off(1));
        assert!(!is_display_off(2), "a dimmed display does not count as off");
    }
}
