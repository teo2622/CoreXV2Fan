//! Small log writer: `%APPDATA%\CoreXV2Fan\gunluk.txt`.
//!
//! Each line is `2026-12-20 14:03:11 WARN message` (local time). When the file exceeds 1 MB
//! it is rotated to `gunluk.1.txt` (a single backup, the old one is deleted).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Rotation limit (bytes).
pub const LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// Local time (Windows `GetLocalTime`).
pub fn now() -> Time {
    // SAFETY: GetLocalTime takes no parameters and always returns a valid SYSTEMTIME.
    let s = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Time { year: s.wYear, month: s.wMonth, day: s.wDay, hour: s.wHour, minute: s.wMinute, second: s.wSecond }
}

pub fn level_name(s: log::Level) -> &'static str {
    match s {
        log::Level::Error => "ERROR",
        log::Level::Warn => "WARN",
        log::Level::Info => "INFO",
        log::Level::Debug => "DEBUG",
        log::Level::Trace => "TRACE",
    }
}

/// One log line (ending in CRLF). Line breaks in the message become spaces.
pub fn line(z: Time, level: log::Level, message: &str) -> String {
    let message = message.replace(['\r', '\n'], " ");
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {} {}\r\n",
        z.year,
        z.month,
        z.day,
        z.hour,
        z.minute,
        z.second,
        level_name(level),
        message
    )
}

struct Inner {
    file: Option<File>,
    size: u64,
    /// When both rotating and starting over fail, they are not retried until this time.
    rotate_blocked_until: Option<Instant>,
}

/// Time to wait before retrying when rotation fails completely.
const ROTATE_PAUSE: Duration = Duration::from_secs(60);

pub struct LogFile {
    path: PathBuf,
    backup: PathBuf,
    limit: u64,
    inner: Mutex<Inner>,
}

impl LogFile {
    pub fn new(path: PathBuf, limit: u64) -> Self {
        let backup = backup_path(&path);
        LogFile { path, backup, limit, inner: Mutex::new(Inner { file: None, size: 0, rotate_blocked_until: None }) }
    }

    fn open(&self, inner: &mut Inner) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = OpenOptions::new().create(true).append(true).open(&self.path)?;
        inner.size = f.metadata()?.len();
        inner.file = Some(f);
        Ok(())
    }

    /// Writes one line; rotates first if the file would exceed its limit. Errors are swallowed
    /// (the app does not stop because the log can't be written).
    pub fn write(&self, line: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|z| z.into_inner());
        if inner.file.is_none() && self.open(&mut inner).is_err() {
            return;
        }
        let added = line.len() as u64;
        let blocked = inner.rotate_blocked_until.is_some_and(|t| Instant::now() < t);
        if inner.size > 0 && inner.size + added > self.limit && !blocked {
            inner.file = None;
            if std::fs::rename(&self.path, &self.backup).is_ok() {
                if self.open(&mut inner).is_err() {
                    return;
                }
            } else {
                // The backup name can't be used: to avoid retrying on every line the file is started over;
                // if that fails too, lines are appended beyond the limit for a while.
                match OpenOptions::new().create(true).write(true).truncate(true).open(&self.path) {
                    Ok(f) => {
                        inner.file = Some(f);
                        inner.size = 0;
                        let not =
                            self::line(now(), log::Level::Warn, "could not rotate the log; starting the file over");
                        if let Some(f) = inner.file.as_mut()
                            && f.write_all(not.as_bytes()).is_ok()
                        {
                            inner.size += not.len() as u64;
                        }
                    }
                    Err(_) => {
                        inner.rotate_blocked_until = Some(Instant::now() + ROTATE_PAUSE);
                        if self.open(&mut inner).is_err() {
                            return;
                        }
                    }
                }
            }
        }
        if let Some(f) = inner.file.as_mut()
            && f.write_all(line.as_bytes()).is_ok()
        {
            inner.size += added;
        }
    }
}

/// `gunluk.txt` -> `gunluk.1.txt`.
fn backup_path(path: &Path) -> PathBuf {
    let body = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "gunluk".into());
    let extension_text = path.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    path.with_file_name(format!("{body}.1{extension_text}"))
}

impl log::Log for LogFile {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || (m.level() == log::Level::Debug && ours(m.target()))
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        // Info lines of other libraries (tauri, wry...) must not bloat the log.
        if r.level() > log::Level::Warn && !ours(r.target()) {
            return;
        }
        let s = line(now(), r.level(), &r.args().to_string());
        #[cfg(debug_assertions)]
        eprint!("{s}");
        self.write(&s);
    }

    fn flush(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|z| z.into_inner());
        if let Some(f) = inner.file.as_mut() {
            let _ = f.flush();
        }
    }
}

fn ours(target: &str) -> bool {
    target.starts_with("corexv2fan_core") || target.starts_with("CoreXV2Fan")
}

/// Installs the global logger. In debug builds lines are also written to stderr.
/// If called more than once, the first one counts.
pub fn setup(path: PathBuf) {
    static LOGGER: OnceLock<LogFile> = OnceLock::new();
    let g = LOGGER.get_or_init(|| LogFile::new(path, LIMIT));
    if log::set_logger(g).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z: Time = Time { year: 2026, month: 12, day: 20, hour: 14, minute: 3, second: 11 };

    #[test]
    fn line_format() {
        assert_eq!(line(Z, log::Level::Warn, "message"), "2026-12-20 14:03:11 WARN message\r\n");
        assert_eq!(line(Z, log::Level::Error, "a\nb"), "2026-12-20 14:03:11 ERROR a b\r\n");
        let z = Time { year: 2027, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        assert_eq!(line(z, log::Level::Info, "x"), "2027-01-02 03:04:05 INFO x\r\n");
    }

    #[test]
    fn backup_name() {
        assert_eq!(backup_path(Path::new(r"C:\a\gunluk.txt")), PathBuf::from(r"C:\a\gunluk.1.txt"));
    }

    #[test]
    fn rotates_to_single_backup_at_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("alt").join("gunluk.txt");
        let backup = dir.path().join("alt").join("gunluk.1.txt");
        let g = LogFile::new(path.clone(), 100);
        let s = line(Z, log::Level::Info, "012345678901234567890123456789012"); // 60 bytes
        assert_eq!(s.len(), 60);
        g.write(&s);
        assert!(path.is_file(), "the directory and file are created");
        assert!(!backup.exists());
        g.write(&s); // 120 > 100: rotates first
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), s);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), s);
        g.write(&s); // again: the old backup is deleted, a single one remains
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), s);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), s);
        let files = std::fs::read_dir(dir.path().join("alt")).unwrap().count();
        assert_eq!(files, 2);
    }

    #[test]
    fn counts_size_of_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gunluk.txt");
        std::fs::write(&path, "x".repeat(90)).unwrap();
        let g = LogFile::new(path.clone(), 100);
        g.write("0123456789AB");
        assert_eq!(std::fs::read_to_string(dir.path().join("gunluk.1.txt")).unwrap().len(), 90);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "0123456789AB");
    }

    #[test]
    fn when_rotation_fails_it_restarts_and_does_not_retry_every_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gunluk.txt");
        // A directory with the backup's name: renaming fails.
        std::fs::create_dir(dir.path().join("gunluk.1.txt")).unwrap();
        let g = LogFile::new(path.clone(), 100);
        let s = line(Z, log::Level::Info, "012345678901234567890123456789012"); // 60 bytes
        g.write(&s);
        g.write(&s);
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("WARN could not rotate the log"), "{content}");
        assert!(content.ends_with(&s));
        assert!(content.len() < 100 + s.len(), "the file does not keep growing");
        assert!(dir.path().join("gunluk.1.txt").is_dir());
    }

    #[test]
    fn single_line_over_limit_is_still_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gunluk.txt");
        let g = LogFile::new(path.clone(), 10);
        g.write("this line is longer than the limit");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "this line is longer than the limit");
    }
}
