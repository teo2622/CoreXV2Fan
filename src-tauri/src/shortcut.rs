//! Desktop, Start menu and taskbar icon: in all three, Windows shows the shortcut's icon.
//! When the theme changes, an .ico in that color is written and the shortcuts to this exe are
//! pointed at it; with the Classic green the shortcut uses the exe's own icon again.
//!
//! Only shortcuts named `SHORTCUT` whose target is this exe are touched. Without a shortcut (e.g.
//! portable version, development build) no file is written. The .ico files are next to the exe;
//! uninstalling deletes them (`installer_hooks.nsh`).

use crate::shell::{self, Shell, WINDOW};
use crate::icon::{self, Color};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_UserPinned, IShellLinkW, ITaskbarList, KF_FLAG_DEFAULT, SHCNE_UPDATEITEM,
    SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath, ShellLink, TaskbarList,
};
use windows::core::{GUID, Interface, PCWSTR};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// Name of the shortcut created by the installer (PRODUCTNAME).
const SHORTCUT: &str = "CoreXV2Fan.lnk";
const ICO_PREFIX: &str = "simge_";
/// So that no file is written for every intermediate color while a theme is being edited.
pub const ON_CHANGE: Duration = Duration::from_millis(800);
/// At startup: the installer's last page may still be writing the desktop shortcut while the app opens.
pub const AT_STARTUP: Duration = Duration::from_secs(5);

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn text(buffer: &[u16]) -> OsString {
    OsString::from_wide(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())])
}

/// COM for the lifetime of the thread; closes it when dropped.
struct Com;
impl Com {
    fn open() -> windows::core::Result<Com> {
        // SAFETY: CoUninitialize runs only after a successful open, on the same thread (Drop).
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Com)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: `open` succeeded, so there is a matching CoInitializeEx.
        unsafe { CoUninitialize() };
    }
}

fn folder(ident: &GUID) -> Option<PathBuf> {
    // SAFETY: the returned string is copied and then freed with CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(ident, KF_FLAG_DEFAULT, None).ok()?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0 as *const _));
        Some(path)
    }
}

fn folders() -> Vec<PathBuf> {
    let fixed = folder(&FOLDERID_UserPinned).map(|k| k.join("TaskBar"));
    [folder(&FOLDERID_Desktop), folder(&FOLDERID_Programs), fixed].into_iter().flatten().collect()
}

struct Connection {
    link: IShellLinkW,
    file: IPersistFile,
    path: PathBuf,
}

impl Connection {
    fn open(path: &Path) -> Outcome<Connection> {
        // SAFETY: COM is open on this thread (callers hold a `Com`); the string lives through the call.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(PCWSTR(wide(path).as_ptr()), STGM_READWRITE)?;
            Ok(Connection { link, file, path: path.to_owned() })
        }
    }

    fn is_target(&self, exe: &Path) -> bool {
        let mut t = [0u16; 1024];
        // SAFETY: the buffer is passed with its length; no find data is requested.
        let ready = unsafe { self.link.GetPath(&mut t, std::ptr::null_mut(), 0) }.is_ok();
        ready && text(&t).to_string_lossy().to_lowercase() == exe.to_string_lossy().to_lowercase()
    }

    fn icon(&self) -> Outcome<OsString> {
        let mut t = [0u16; 1024];
        let mut index = 0;
        // SAFETY: the buffer is passed with its length.
        unsafe { self.link.GetIconLocation(&mut t, &mut index)? };
        Ok(text(&t))
    }

    /// Empty path: the target's (the exe's) own icon.
    fn apply_icon(&self, ico: &Path) -> Outcome<()> {
        let path = wide(&self.path);
        // SAFETY: the strings live through the calls; SHCNF_PATHW expects a NUL-terminated wide string.
        unsafe {
            self.link.SetIconLocation(PCWSTR(wide(ico).as_ptr()), 0)?;
            self.file.Save(PCWSTR::null(), true)?;
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW | SHCNF_FLUSH, Some(path.as_ptr().cast()), None);
        }
        Ok(())
    }
}

/// Name based on the content: Windows caches icons by path, so a different image is never written to the same path.
fn ico_name(r: Color, data: &[u8]) -> String {
    let summary = data.iter().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    format!("{ICO_PREFIX}{:02x}{:02x}{:02x}_{summary:08x}.ico", r[0], r[1], r[2])
}

fn prepare_ico(dir: &Path, r: Color) -> Outcome<PathBuf> {
    let data = icon::ico(r)?;
    let path = dir.join(ico_name(r, &data));
    if std::fs::metadata(&path).is_ok_and(|m| m.len() == data.len() as u64) {
        return Ok(path);
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, data)?;
    std::fs::rename(&temporary, &path)?;
    Ok(path)
}

/// Gives the shortcuts the color `r`; returns how many were changed.
fn update(exe: &Path, folders: &[PathBuf], r: Color) -> Outcome<usize> {
    let connected: Vec<Connection> = folders
        .iter()
        .map(|k| k.join(SHORTCUT))
        .filter(|y| y.is_file())
        .filter_map(|y| Connection::open(&y).inspect_err(|e| log::warn!("could not read the shortcut ({}): {e}", y.display())).ok())
        .filter(|b| b.is_target(exe))
        .collect();
    if connected.is_empty() {
        return Ok(0);
    }
    let dir = exe.parent().ok_or("no exe folder")?;
    let ico = if r == icon::DEFAULT { PathBuf::new() } else { prepare_ico(dir, r)? };
    let mut changed = 0;
    let mut error = false;
    for b in &connected {
        if b.icon().is_ok_and(|s| s == ico.as_os_str()) {
            continue;
        }
        match b.apply_icon(&ico) {
            Ok(()) => changed += 1,
            Err(e) => {
                error = true;
                log::warn!("could not change the shortcut icon ({}): {e}", b.path.display());
            }
        }
    }
    // Files of old colors; a shortcut that could not be changed may still point to one.
    if !error {
        for d in std::fs::read_dir(dir)?.flatten() {
            let name = d.file_name().to_string_lossy().into_owned();
            if name.starts_with(ICO_PREFIX) && name.ends_with(".ico") && d.path() != ico {
                let _ = std::fs::remove_file(d.path());
            }
        }
    }
    Ok(changed)
}

/// The taskbar does not refresh the icon of an open window by itself: its button is recreated.
fn refresh_button(window: isize) -> windows::core::Result<()> {
    let h = HWND(window as *mut _);
    // SAFETY: COM is open; if the window was closed meanwhile the calls have no effect.
    unsafe {
        let t: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        t.HrInit()?;
        t.DeleteTab(h)?;
        std::thread::sleep(Duration::from_millis(300));
        t.AddTab(h)
    }
}

fn apply(app: &AppHandle) -> Outcome<()> {
    let Some(k) = app.try_state::<Shell>() else { return Ok(()) };
    let r = icon::color(&k.settings().appearance);
    let _com = Com::open()?;
    let n = update(&std::env::current_exe()?, &folders(), r)?;
    if n == 0 {
        return Ok(());
    }
    log::info!("the icon of {n} shortcuts now follows the theme");
    if let Some(w) = app.get_webview_window(WINDOW).filter(|w| w.is_visible().unwrap_or(false)) {
        // Until Explorer reads the new shortcut the button comes back with the old icon.
        std::thread::sleep(Duration::from_secs(1));
        refresh_button(w.hwnd()?.0 as isize)?;
    }
    Ok(())
}

/// After a while (unless a new request arrives) gives the shortcuts the theme from the settings.
pub fn schedule(app: &AppHandle, delay: Duration) {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    static IS: Mutex<()> = Mutex::new(());
    let mine = SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        let _single = IS.lock().unwrap_or_else(|z| z.into_inner());
        if SEQUENCE.load(Ordering::SeqCst) != mine || shell::exiting(&app) {
            return;
        }
        if let Err(e) = apply(&app) {
            log::warn!("could not update the shortcut icons: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICE: Color = [0x6c, 0xc3, 0xff];

    fn make_shortcut(path: &Path, target: &Path) {
        // SAFETY: COM is open in the test, the strings live through the calls.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(PCWSTR(wide(target).as_ptr())).unwrap();
            let d: IPersistFile = link.cast().unwrap();
            d.Save(PCWSTR(wide(path).as_ptr()), true).unwrap();
        }
    }

    fn icos(d: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|u| u == "ico")).collect()
    }

    #[test]
    fn shortcut_follows_theme() {
        let _com = Com::open().unwrap();
        let t = tempfile::tempdir().unwrap();
        // A short (8.3) temporary path is not equal to the long path the shortcut returns.
        let root = PathBuf::from(std::fs::canonicalize(t.path()).unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
        let (setup, desktop, start_menu) = (root.join("install"), root.join("desktop"), root.join("start_menu"));
        for d in [&setup, &desktop, &start_menu] {
            std::fs::create_dir(d).unwrap();
        }
        let (exe, other) = (setup.join("CoreXV2Fan.exe"), setup.join("other.exe"));
        std::fs::write(&exe, b"").unwrap();
        std::fs::write(&other, b"").unwrap();
        std::fs::write(setup.join("logo.ico"), b"").unwrap();
        make_shortcut(&desktop.join(SHORTCUT), &exe);
        make_shortcut(&start_menu.join(SHORTCUT), &other);
        let places = [desktop.clone(), start_menu.clone(), root.join("missing")];
        let icon_of = |d: &Path| PathBuf::from(Connection::open(&d.join(SHORTCUT)).unwrap().icon().unwrap());

        // not touched in the default color
        assert_eq!(update(&exe, &places, icon::DEFAULT).unwrap(), 0);
        assert_eq!(icos(&setup).len(), 1);

        assert_eq!(update(&exe, &places, ICE).unwrap(), 1);
        let blue = icon_of(&desktop);
        assert!(blue.is_file() && blue.starts_with(&setup), "{}", blue.display());
        // Windows can open the file in a small and a large size
        for n in [48, 256] {
            use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IMAGE_ICON, LR_LOADFROMFILE, LoadImageW};
            // SAFETY: the path lives through the call; the icon is destroyed at once.
            unsafe {
                let h = LoadImageW(None, PCWSTR(wide(&blue).as_ptr()), IMAGE_ICON, n, n, LR_LOADFROMFILE).unwrap();
                DestroyIcon(HICON(h.0)).unwrap();
            }
        }
        assert_eq!(icon_of(&start_menu), PathBuf::new(), "another program's shortcut is not changed");
        assert!(Connection::open(&desktop.join(SHORTCUT)).unwrap().is_target(&exe));
        assert_eq!(update(&exe, &places, ICE).unwrap(), 0, "not rewritten for the same color");

        assert_eq!(update(&exe, &places, [255, 128, 0]).unwrap(), 1);
        assert_ne!(icon_of(&desktop), blue);
        assert!(!blue.exists(), "the old color's file is deleted");

        assert_eq!(update(&exe, &places, icon::DEFAULT).unwrap(), 1);
        assert_eq!(icon_of(&desktop), PathBuf::new());
        assert_eq!(icos(&setup), [setup.join("logo.ico")], "only our own files are deleted");
    }

    #[test]
    fn no_file_is_written_without_shortcut() {
        let _com = Com::open().unwrap();
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("CoreXV2Fan.exe");
        assert_eq!(update(&exe, &[t.path().to_owned()], ICE).unwrap(), 0);
        assert!(icos(t.path()).is_empty());
    }
}
