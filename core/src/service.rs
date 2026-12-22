//! Service loop: connects the device, curve, controller, conflict watcher, light and GPU.
//!
//! # Architecture
//!
//! All logic is in the synchronous `Service` struct. Time always comes from outside
//! (`now: Instant`); `Service::step` handles a group of requests and, if asked, runs one
//! 1 s tick. A thin async loop (`run_loop`) drives it: with `select!` it waits for either
//! the time of the next tick or an incoming request, moves the `Service` into
//! `tokio::task::spawn_blocking` and runs `step` there (HID and GPU
//! calls block: `send` sleeps 10-20 ms, waiting for events ~800 ms), then
//! publishes the `StatusSummary` with `watch` and notifications with `broadcast`. This way the
//! tokio runtime is never blocked and time is fully deterministic in `start_paused` tests
//! (the virtual clock does not advance during spawn_blocking).
//!
//! # Tick (once per second)
//!
//! Settings file check (every 5 s), Synapse timer, GPU reading, connecting if needed
//! (backoff 1, 2, 5, 10, 10... s), case events (~800 ms) and case reading
//! (every 30 s), writes (Manual, target speed through `Controller`, light), fan reading,
//! `ConflictWatcher`, notifications.
//!
//! # Kinds of errors
//!
//! - Transport error: the enclosure can't be reached. The handle is dropped and it is reopened (`lost`).
//! - Rejection (status 0x03-0x05): the enclosure is connected but refuses the write. Control mode
//!   is repaired first (`repair_control_mode`); if that fails it is retried forever at
//!   1-2-5-10-10... s; reads continue (`write_fan`). The light has its own interval (`write_light`).
//! - Conflict: while Synapse is running the fan stays away from its target. The fan is released to
//!   Auto (`release`); only "Try again" or closing Synapse takes control back.
//!
//! Every path that releases the fan goes through `try_release`.
//!
//! Requests are handled at once (those arriving during a tick when it ends, at most ~1 s).
//! The service never saves the settings file; that is the UI layer's job.

use crate::settings::{Settings, ExitBehavior, LoadError, try_load, load_first};
use crate::conflict::{ConflictWatcher, ConflictDecision};
use crate::frame::{FanMode, Command};
use crate::device::{Device, DeviceError, HidTransport, pause};
use crate::backoff::Backoff;
use crate::gpu::{GpuReader, GpuReading};
use crate::light::{LightSettings, light_commands};
use crate::control::{Controller, Temperatures, compute_target};
use crate::profile::GpuSensor;
use serde::Serialize;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::{broadcast, mpsc, watch};

/// Tick interval.
const TICK: Duration = Duration::from_secs(1);
/// How long case events are listened for in one tick.
const EVENT_WAIT: Duration = Duration::from_millis(800);
/// Maximum events read in one tick (the fake enclosure never blocks; prevents an endless loop).
const MAX_EVENTS: usize = 16;
/// Reconnect and rejected fan write intervals (s); the last value repeats.
const BACKOFF: &[u64] = &[1, 2, 5, 10];
/// Rejected light write intervals (s).
const LIGHT_BACKOFF: &[u64] = &[1, 2, 5, 10, 30, 60];
/// The user is told if writes are refused for this long.
const REJECTION_BANNER_AFTER: Duration = Duration::from_secs(10);
/// The case temperature is requested at this interval.
const CASE_READ_INTERVAL: Duration = Duration::from_secs(30);
/// After a loss longer than this the old case temperature is not used.
const CASE_KEEP: Duration = Duration::from_secs(300);
/// Releasing the fan: maximum attempts, pause between them and the limit for starting a new one.
const RELEASE_ATTEMPTS: usize = 3;
const RELEASE_PAUSE: Duration = Duration::from_millis(50);
const RELEASE_BUDGET: Duration = Duration::from_millis(400);
/// The settings file's modification time is checked at this interval.
const SETTINGS_CHECK: Duration = Duration::from_secs(5);
/// Manual, target and light are resent this long after Synapse opens (Synapse writes its
/// own settings while starting).
const SYNAPSE_RESEND: Duration = Duration::from_secs(10);
/// Each kind of notification at most once per this interval.
const NOTIFICATION_INTERVAL: Duration = Duration::from_secs(300);
/// "Fan stopped" if the fan reads 0 rpm for this long while target > 0.
const FAN_STOPPED_AFTER: Duration = Duration::from_secs(10);
/// If `PowerResume` does not follow `PowerSuspend`, reconnecting starts after this time.
/// Only time running without a break counts (see `check_freeze`).
const SUSPENDED_MAX: Duration = Duration::from_secs(60);
/// The enclosure is opened this long after waking up.
const WAKE_WAIT: Duration = Duration::from_secs(5);
/// A longer gap between two ticks means the process was stopped.
const FREEZE: Duration = Duration::from_secs(5);
/// A lasting condition is logged at most once per this interval.
const LOG_INTERVAL: Duration = Duration::from_secs(600);
/// Tick shift after a reply collision: two programs talking once a second must not stay in step.
const PHASE_SHIFT: Duration = Duration::from_millis(230);
/// Controller: slowdown delay and resend interval.
const SLOWDOWN_DELAY: Duration = Duration::from_secs(20);
const RESEND_INTERVAL: Duration = Duration::from_secs(30);

/// Function that opens the enclosure (real: hidapi, test: fake enclosure).
pub type Opener = Box<dyn Fn() -> Result<Box<dyn HidTransport>, DeviceError> + Send>;

pub enum Request {
    /// The UI saved the settings; the service replaces those in memory (does not save).
    SettingsChanged(Settings),
    /// Send this light setting now without changing the settings.
    PreviewLight(LightSettings),
    TryAgain,
    PowerSuspend,
    PowerResume,
    DisplayOff(bool),
    SynapseOpened,
    SynapseClosed,
    Exit,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynapseState {
    Off,
    RunningIdle,
    Controlling,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Banner {
    SynapseInfo,
    SynapseControls,
    WaitingForCase,
    NoGpu,
    NoEnclosure,
    /// The enclosure is connected and readable but refuses fan writes.
    EnclosureRejecting,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub enum Notification {
    CaseThreshold(u8),
    GpuThreshold(u8),
    FanStopped,
    ConnectionLost,
    SynapseControls,
}

impl Notification {
    fn kind(&self) -> usize {
        match self {
            Notification::CaseThreshold(_) => 0,
            Notification::GpuThreshold(_) => 1,
            Notification::FanStopped => 2,
            Notification::ConnectionLost => 3,
            Notification::SynapseControls => 4,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct StatusSummary {
    pub connected: bool,
    /// The computer is asleep or has just woken up: the enclosure is deliberately not opened, not an error.
    pub waiting: bool,
    /// Number of handled `PowerSuspend` requests: when it changes, the enclosure was released (or that was tried).
    #[serde(skip)]
    pub suspend_seq: u32,
    pub synapse: SynapseState,
    pub case_c: Option<f32>,
    pub gpu: Option<GpuReading>,
    pub gpu_names: Vec<String>,
    pub fan_rpm: Option<u16>,
    pub target_rpm: Option<u16>,
    pub active_profile: String,
    pub banners: Vec<Banner>,
}

pub struct ServiceHandle {
    pub request: mpsc::Sender<Request>,
    pub status: watch::Receiver<StatusSummary>,
    pub notification: broadcast::Sender<Notification>,
    pub finished: tokio::task::JoinHandle<()>,
}

/// Modification time and size of the file; `None` if it does not exist.
fn file_signature(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn degrees(c: f32) -> u8 {
    c.round().clamp(0.0, 255.0) as u8
}

/// How the enclosure is left when the app releases the fan.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ReleaseTo {
    /// The enclosure's own firmware controls the fan.
    Auto,
    /// Manual, at this speed.
    Fixed(u16),
}

/// Lines that must not fill the log while a condition lasts (`Service::sparse_log`).
#[derive(Clone, Copy)]
enum Topic {
    Rejection,
    Deviation,
    ControlMode,
    Collision,
    SpeedReading,
    ControlError,
}
const TOPIC_COUNT: usize = 6;

struct Service {
    settings_path: PathBuf,
    settings_signature: Option<(SystemTime, u64)>,
    /// The settings file exists but could not be read (locked, no permission): retried until it is.
    settings_unreadable: bool,
    last_settings_check: Option<Instant>,
    settings: Settings,
    open: Opener,
    gpu: Box<dyn GpuReader>,
    gpu_names: Vec<String>,
    gpu_reading: Option<GpuReading>,

    // --- connection
    device: Option<Device>,
    /// Attempts to open. Reset only once the connection proves healthy.
    opening: Backoff,
    /// A fan command was accepted on this connection (or the speed was read without rejections).
    healthy: bool,
    /// Time of `PowerSuspend`; no connecting while it is set.
    suspended: Option<Instant>,
    /// Number of handled `PowerSuspend` requests (the shell waits for this).
    suspend_seq: u32,
    /// No connecting until this time after waking up.
    wake_at: Option<Instant>,
    last_step: Option<Instant>,

    // --- fan
    controller: Controller,
    conflict: ConflictWatcher,
    mode_needed: bool,
    manual_needed: bool,
    /// Refused fan writes. The enclosure stays connected and reads continue.
    rejection: Backoff,
    /// The handle is renewed before the next write attempt (the enclosure returned a status error).
    renew_handle: bool,
    /// Rejection lasts longer than `REJECTION_BANNER_AFTER`: a banner is shown, readings don't count as a conflict.
    rejecting: bool,
    /// The conflict watcher said `Release`: fan and light are not written, reading continues.
    released: bool,
    /// We released the enclosure to Auto and have not written to the fan since. `released && !in_auto` =
    /// Auto debt: a fan left to Synapse may still be locked at our Manual speed.
    in_auto: bool,
    fan_rpm: Option<u16>,
    read_errors: u32,
    target_rpm: Option<u16>,
    fan_zero_since: Option<Instant>,

    // --- light
    light_needed: bool,
    light_rejection: Backoff,
    display_off: bool,

    // --- case temperature (see `case`)
    case_c: Option<f32>,
    /// First loss after the last value.
    case_lost_since: Option<Instant>,
    next_case: Option<Instant>,
    case_unreadable: bool,

    synapse_running: bool,
    synapse_resend_at: Option<Instant>,
    /// A reply collided with another program's: the next tick is shifted a little.
    collision: bool,
    last_log: [Option<Instant>; TOPIC_COUNT],
    last_notification: [Option<Instant>; 5],
    notifications: Vec<Notification>,
    finished: bool,
}

impl Service {
    fn new(settings_path: PathBuf, open: Opener, mut gpu: Box<dyn GpuReader>) -> Self {
        let signature = file_signature(&settings_path);
        let (settings, settings_signature, settings_unreadable) = match load_first(&settings_path) {
            // Migrating from 1.1 rewrites the file: the signature is taken after reading.
            Ok(a) => (a, file_signature(&settings_path), false),
            Err(e) => {
                log::error!("{e}; running on default settings for now");
                (Settings::default(), signature, true)
            }
        };
        if let Some(name) = &settings.gpu_name {
            gpu.select(name);
        }
        let gpu_names = gpu.names();
        log::info!("service started, profile {}", settings.active().name);
        Service {
            settings_path,
            settings_signature,
            settings_unreadable,
            last_settings_check: None,
            settings,
            open,
            gpu,
            gpu_names,
            gpu_reading: None,
            device: None,
            opening: Backoff::new(BACKOFF),
            healthy: false,
            suspended: None,
            suspend_seq: 0,
            wake_at: None,
            last_step: None,
            controller: Controller::new(SLOWDOWN_DELAY, RESEND_INTERVAL),
            conflict: ConflictWatcher::new(),
            mode_needed: false,
            manual_needed: false,
            rejection: Backoff::new(BACKOFF),
            renew_handle: false,
            rejecting: false,
            released: false,
            in_auto: false,
            fan_rpm: None,
            read_errors: 0,
            target_rpm: None,
            fan_zero_since: None,
            light_needed: false,
            light_rejection: Backoff::new(LIGHT_BACKOFF),
            display_off: false,
            case_c: None,
            case_lost_since: None,
            next_case: None,
            case_unreadable: false,
            synapse_running: false,
            synapse_resend_at: None,
            collision: false,
            last_log: [None; TOPIC_COUNT],
            last_notification: [None; 5],
            notifications: Vec::new(),
            finished: false,
        }
    }

    /// Handles requests; if `tick`, also runs one full tick. Returns the notifications produced.
    fn step(&mut self, now: Instant, requests: Vec<Request>, tick: bool) -> Vec<Notification> {
        // A request may also be the first work after a freeze: checked in every step, not per tick.
        self.check_freeze(now);
        // If a group has several light previews, only the last one is sent.
        let last_preview = requests.iter().rposition(|i| matches!(i, Request::PreviewLight(_)));
        for (n, i) in requests.into_iter().enumerate() {
            if self.finished {
                break;
            }
            if matches!(i, Request::PreviewLight(_)) && Some(n) != last_preview {
                continue;
            }
            self.request(i, now);
        }
        if !self.finished {
            if tick {
                self.tick(now);
            } else {
                self.control_step(now, false);
            }
        }
        std::mem::take(&mut self.notifications)
    }

    fn tick(&mut self, now: Instant) {
        self.check_settings_file(now);
        if self.synapse_resend_at.is_some_and(|t| now >= t) {
            self.synapse_resend_at = None;
            log::info!("resending Manual, target and light after Synapse opened");
            self.resend_fan();
            self.request_light();
        }
        self.gpu_reading = self.gpu.read();
        self.gpu_names = self.gpu.names();
        self.control_step(now, true);
        self.check_notifications(now);
    }

    /// If the process was stopped for a while (Modern Standby), the sleep and wake timers start over:
    /// the enclosure is not touched in the short running slices during sleep.
    fn check_freeze(&mut self, now: Instant) {
        let previous = self.last_step.replace(now);
        if previous.is_some_and(|t| now.saturating_duration_since(t) > FREEZE) {
            if self.suspended.is_some() {
                self.suspended = Some(now);
            }
            if self.wake_at.is_some() {
                self.wake_at = Some(now + WAKE_WAIT);
            }
        }
    }

    /// Connecting (if it is time), reads, writes and the conflict decision.
    fn control_step(&mut self, now: Instant, tick: bool) {
        if self.device.is_none() && self.time_to_connect(now) {
            self.connect(now);
        }
        if tick {
            self.read_events(now);
        }
        if std::mem::take(&mut self.mode_needed) {
            self.repair_control_mode(now);
        }
        self.read_case(now);
        let mut speed = self.write_fan(now);
        self.write_light(now);
        // If a light rejection brought control mode back, Manual and the speed are needed again.
        if self.manual_needed {
            speed = self.write_fan(now).or(speed);
        }
        // Read first (the fan reacts to a new target after ~4 s, so the reading shows the old speed),
        // then write: the watcher's ramp wait is calculated from this reading.
        let decision = if tick || speed.is_some() { self.read_fan(now) } else { ConflictDecision::Nothing };
        if let Some(h) = speed {
            self.conflict.target_sent(h, now);
        }
        self.handle_decision(decision, now);
        if !self.rejecting && self.rejection.ongoing() && self.rejection.elapsed(now) >= REJECTION_BANNER_AFTER {
            log::warn!("the enclosure has refused fan commands for {} s; still trying", REJECTION_BANNER_AFTER.as_secs());
            self.rejecting = true;
        }
        if self.device.as_mut().is_some_and(Device::take_collision) {
            self.collision = true;
            if self.sparse_log(Topic::Collision, now) {
                log::debug!("reply did not match: another program is talking to the enclosure at the same time; shifting the tick");
            }
        }
    }

    // ------------------------------------------------------------ connection

    fn time_to_connect(&mut self, now: Instant) -> bool {
        if let Some(t) = self.suspended {
            if now.saturating_duration_since(t) < SUSPENDED_MAX {
                return false;
            }
            log::warn!("no resume notification after suspend; reconnecting");
            self.suspended = None;
        }
        if self.wake_at.is_some_and(|t| now < t) {
            return false;
        }
        self.wake_at = None;
        self.opening.preset(now)
    }

    fn connect(&mut self, now: Instant) {
        match (self.open)() {
            Ok(t) => {
                if self.opening.number() <= 1 {
                    log::info!("enclosure connected");
                }
                self.device = Some(Device::new(t));
                self.healthy = false;
                self.conflict.reset();
                self.next_case = None;
                if self.case_lost_since.is_some_and(|k| now.saturating_duration_since(k) >= CASE_KEEP) {
                    self.forget_case();
                }
                if self.released {
                    if self.opening.number() <= 1 {
                        log::info!("Synapse is controlling the fan; not taking control on the new connection");
                    }
                } else {
                    self.mode_needed = true;
                    self.resend_fan();
                    self.request_light();
                }
            }
            Err(e) => {
                if self.opening.number() <= 1 {
                    log::info!("could not open the enclosure: {e}");
                }
                self.opening.failed(now);
            }
        }
    }

    /// The enclosure can no longer be reached (transport error): drops the handle and schedules reopening.
    fn lost(&mut self, e: &DeviceError, what: &str, now: Instant) {
        if self.healthy {
            log::warn!("{what} failed ({e}); lost connection to the enclosure, will reopen it");
            if self.settings.notifications.connection {
                self.notify(Notification::ConnectionLost, now);
            }
        } else if self.opening.number() <= 1 {
            log::warn!("{what} failed ({e}); will reopen the enclosure");
        }
        self.close_connection(now);
        self.opening.failed(now);
    }

    /// Drops the handle and the state of this connection.
    fn close_connection(&mut self, now: Instant) {
        self.device = None;
        self.healthy = false;
        self.rejection.reset();
        self.rejecting = false;
        self.fan_rpm = None;
        self.read_errors = 0;
        self.target_rpm = None;
        self.fan_zero_since = None;
        if self.case_c.is_some() {
            self.case_lost_since.get_or_insert(now);
        }
    }

    /// Renews the handle without ending the connection; if it can't be opened it counts as lost (false).
    fn renew_handle(&mut self, now: Instant) -> bool {
        match (self.open)() {
            Ok(t) => {
                self.device = Some(Device::new(t));
                true
            }
            Err(e) => {
                self.lost(&e, "reopening", now);
                false
            }
        }
    }

    fn mark_healthy(&mut self) {
        self.healthy = true;
        self.opening.reset();
    }

    // ------------------------------------------------------------ reading

    fn read_events(&mut self, now: Instant) {
        let started = Instant::now();
        for _ in 0..MAX_EVENTS {
            let remaining = EVENT_WAIT.saturating_sub(started.elapsed());
            // Negative ms waits forever on the real enclosure: at least 1.
            let ms = i32::try_from(remaining.as_millis()).unwrap_or(i32::MAX).max(1);
            let Some(c) = self.device.as_mut() else { return };
            match c.wait_case_event(ms) {
                Ok(Some(t)) => self.case_received(t),
                Ok(None) => break,
                Err(e) => return self.lost(&e, "reading events", now),
            }
            if remaining.is_zero() {
                break;
            }
        }
    }

    /// Requests the case temperature on connect and every `CASE_READ_INTERVAL`. If the enclosure does
    /// not answer, only events are used; the connection and fan control are not affected.
    fn read_case(&mut self, now: Instant) {
        if self.next_case.is_some_and(|t| now < t) {
            return;
        }
        let Some(c) = self.device.as_mut() else { return };
        self.next_case = Some(now + CASE_READ_INTERVAL);
        let reason = match c.read_case() {
            Ok(Some(t)) => {
                self.case_unreadable = false;
                return self.case_received(t);
            }
            Ok(None) => "invalid reply".to_string(),
            Err(e) if e.lost() => return self.lost(&e, "reading the case temperature", now),
            Err(e) => e.to_string(),
        };
        if !std::mem::replace(&mut self.case_unreadable, true) {
            log::warn!("could not read the case temperature ({reason}); waiting for change events");
        }
    }

    fn case_received(&mut self, t: u8) {
        if self.case_c.is_none() {
            log::info!("case temperature received: {t} C");
        }
        self.case_c = Some(f32::from(t));
        self.case_lost_since = None;
    }

    fn forget_case(&mut self) {
        self.case_c = None;
        self.case_lost_since = None;
    }

    /// The valid case temperature. The last value survives short losses but is not given while disconnected.
    fn case(&self) -> Option<f32> {
        self.device.as_ref().and(self.case_c)
    }

    fn read_fan(&mut self, now: Instant) -> ConflictDecision {
        let Some(c) = self.device.as_mut() else { return ConflictDecision::Nothing };
        match c.read_fan() {
            Ok(rpm) => {
                self.read_errors = 0;
                self.fan_rpm = Some(rpm);
                // Reading works even while writes are rejected: on its own it is no proof of health.
                if !self.rejection.ongoing() {
                    self.mark_healthy();
                }
                if self.released || self.rejecting {
                    return ConflictDecision::Nothing;
                }
                self.conflict.reading(rpm, now, self.synapse_running)
            }
            Err(e) if e.lost() => {
                self.lost(&e, "reading the fan", now);
                ConflictDecision::Nothing
            }
            Err(e) => {
                self.read_errors += 1;
                if self.sparse_log(Topic::SpeedReading, now) {
                    log::warn!("could not read the fan speed: {e}");
                }
                if self.read_errors >= 3 {
                    self.fan_rpm = None;
                }
                // During a rejection the write attempts already renew the handle.
                if self.read_errors.is_multiple_of(10) && !self.rejection.ongoing() {
                    self.renew_handle(now);
                }
                ConflictDecision::Nothing
            }
        }
    }

    // ------------------------------------------------------------ writing

    fn target(&self) -> u16 {
        let s = Temperatures::with_gpu(self.case(), self.gpu_reading.as_ref());
        compute_target(self.settings.active(), &s, self.settings.send_limits(), self.settings.fallback_rpm)
    }

    /// The next write always sends Manual mode and the target speed.
    fn resend_fan(&mut self) {
        self.manual_needed = true;
        self.controller.force();
    }

    /// Puts the enclosure back in control mode if it left it (sleep). True if the mode changed: the
    /// enclosure was rejecting writes meanwhile, so Manual and the speed are resent.
    fn repair_control_mode(&mut self, now: Instant) -> bool {
        let Some(c) = self.device.as_mut() else { return false };
        let result = c.ensure_control_mode();
        let read_value = c.last_mode().map_or("unreadable".into(), |m| format!("0x{m:02x}"));
        match result {
            Ok(false) => false,
            Ok(true) => {
                if self.sparse_log(Topic::ControlMode, now) {
                    log::info!("the enclosure was not in control mode (mode {read_value}); switched to control mode");
                }
                self.resend_fan();
                true
            }
            Err(e) => {
                if self.sparse_log(Topic::ControlError, now) {
                    log::warn!("could not switch the enclosure to control mode (mode {read_value}): {e}");
                }
                false
            }
        }
    }

    /// Pending Manual mode and target speed; returns the accepted speed. If the enclosure rejects them,
    /// control mode is repaired first; if that fails, it is retried less and less often but forever.
    fn write_fan(&mut self, now: Instant) -> Option<u16> {
        if self.device.is_none() || !self.rejection.preset(now) {
            return None;
        }
        if self.released {
            if !self.in_auto {
                self.pay_auto_debt(now);
            }
            return None;
        }
        let mut repaired = false;
        if std::mem::take(&mut self.renew_handle) {
            if !self.renew_handle(now) {
                return None;
            }
            self.repair_control_mode(now);
            repaired = true;
        }
        let mut result = self.fan_commands(now);
        if matches!(&result, Err(e) if e.rejected()) && !repaired && self.repair_control_mode(now) {
            result = self.fan_commands(now);
        }
        match result {
            Ok((written, speed)) => {
                if written {
                    self.accepted(now);
                }
                speed
            }
            Err(e) if e.lost() => {
                self.lost(&e, "fan command", now);
                None
            }
            Err(e) => {
                self.resend_fan();
                self.count_rejection(&e, "fan command", now);
                None
            }
        }
    }

    /// Returns (was anything written, speed sent). The speed is tried even if Manual is rejected:
    /// the enclosure applies it in Auto mode too.
    fn fan_commands(&mut self, now: Instant) -> Result<(bool, Option<u16>), DeviceError> {
        let mut written = false;
        let mut error = None;
        if self.manual_needed {
            self.in_auto = false;
            match self.send(Command::FanMode(FanMode::Manual)) {
                Ok(()) => {
                    self.manual_needed = false;
                    written = true;
                }
                Err(e) if e.lost() => return Err(e),
                Err(e) => error = Some(e),
            }
        }
        let speed = self.controller.tick(self.target(), now);
        if let Some(h) = speed {
            self.in_auto = false;
            match self.send(Command::fan_speed(h)) {
                Ok(()) => {
                    self.target_rpm = Some(h);
                    written = true;
                }
                Err(e) => return Err(error.unwrap_or(e)),
            }
        }
        error.map_or(Ok((written, speed)), Err)
    }

    fn send(&mut self, k: Command) -> Result<(), DeviceError> {
        self.device.as_mut().ok_or(DeviceError::NotFound)?.send(k).map(|_| ())
    }

    fn count_rejection(&mut self, e: &DeviceError, what: &str, now: Instant) {
        if self.sparse_log(Topic::Rejection, now) {
            log::warn!("{what} was refused ({e}); will retry (attempt {})", self.rejection.number() + 1);
        }
        self.renew_handle = e.rejected();
        self.rejection.failed(now);
    }

    fn accepted(&mut self, now: Instant) {
        if std::mem::take(&mut self.rejecting) {
            log::info!("the enclosure accepts commands again after {} s", self.rejection.elapsed(now).as_secs());
            self.conflict.restart(self.fan_rpm, now);
        }
        self.rejection.reset();
        self.mark_healthy();
    }

    /// The light is sent in the next step (cancels an earlier rejection wait).
    fn request_light(&mut self) {
        self.light_needed = true;
        self.light_rejection.reset();
    }

    /// Pending light setting. A rejection does not affect the connection or the fan; it has its own retry interval.
    fn write_light(&mut self, now: Instant) {
        if !self.light_needed || self.released || self.device.is_none() || !self.light_rejection.preset(now) {
            return;
        }
        match self.send_light(&light_commands(&self.settings.light, self.display_off), now) {
            Ok(()) => {
                self.light_needed = false;
                self.light_rejection.reset();
            }
            Err(e) if e.lost() => self.lost(&e, "light command", now),
            Err(e) => {
                if !self.light_rejection.ongoing() {
                    log::warn!("the light command was refused ({e}); it will be retried separately");
                }
                self.light_rejection.failed(now);
            }
        }
    }

    fn send_light(&mut self, commands: &[Command], now: Instant) -> Result<(), DeviceError> {
        let all = |s: &mut Self| commands.iter().try_for_each(|k| s.send(*k));
        match all(self) {
            Err(e) if e.rejected() && self.repair_control_mode(now) => all(self),
            result => result,
        }
    }

    // ------------------------------------------------------------ conflict

    fn handle_decision(&mut self, k: ConflictDecision, now: Instant) {
        match k {
            ConflictDecision::Nothing => {}
            ConflictDecision::Reclaim => {
                if self.sparse_log(Topic::Deviation, now) {
                    log::warn!(
                        "the fan is far from its target (read {:?}, target {:?}); resending Manual and the target",
                        self.fan_rpm,
                        self.target_rpm
                    );
                }
                self.resend_fan();
                if let Some(h) = self.write_fan(now) {
                    self.conflict.target_sent(h, now);
                }
            }
            ConflictDecision::Release => self.release(now),
        }
    }

    /// Synapse is controlling the fan: release the enclosure to Auto and stop writing (reading continues).
    fn release(&mut self, now: Instant) {
        log::warn!("Synapse is controlling the fan; stopping writes");
        self.released = true;
        self.target_rpm = None;
        self.pay_auto_debt(now);
        if self.settings.notifications.synapse {
            self.notify(Notification::SynapseControls, now);
        }
    }

    /// A released fan must not stay at our Manual speed: retried until Auto has been accepted once.
    fn pay_auto_debt(&mut self, now: Instant) {
        match self.try_release(ReleaseTo::Auto) {
            Ok(()) => {
                log::info!("fan left to Synapse; the enclosure is in Auto mode");
                self.accepted(now);
            }
            Err(e) if self.device.is_none() => self.lost(&e, "releasing to Auto mode", now),
            Err(e) => {
                self.count_rejection(&e, "releasing to Auto mode", now);
                // Each release attempt repairs control mode itself; the handle is not renewed as well.
                self.renew_handle = false;
            }
        }
    }

    /// Take control back after `Release`: Manual + speed + light again.
    fn reclaim_control(&mut self) {
        if !self.released {
            return;
        }
        log::info!("taking back control of the fan");
        self.released = false;
        self.conflict.reset();
        self.rejection.reset();
        self.rejecting = false;
        self.mode_needed = true;
        self.resend_fan();
        self.request_light();
    }

    // ------------------------------------------------------------ releasing the fan

    /// The only way to release the fan (exit, suspend, panic; `pay_auto_debt` for a conflict).
    /// Logs the result; false if it could not be released.
    fn release_enclosure(&mut self, how: ReleaseTo, reason: &str) -> bool {
        if how == ReleaseTo::Auto && self.in_auto {
            log::info!("{reason}: the enclosure is already in Auto mode");
            return true;
        }
        match self.try_release(how) {
            Ok(()) => {
                log::info!("{reason}: fan released ({how:?})");
                return true;
            }
            Err(e) => log::warn!("{reason}: could NOT release the fan ({how:?}): {e}"),
        }
        // If the fixed speed is refused, the fan must not stay locked at its old speed.
        if how != ReleaseTo::Auto && self.release_once(ReleaseTo::Auto).is_ok() {
            log::info!("{reason}: left the enclosure in Auto mode instead of a fixed speed");
            return true;
        }
        false
    }

    /// At most `RELEASE_ATTEMPTS` times within `RELEASE_BUDGET` in total (on sleep and shutdown Windows
    /// waits only as long as the shell does).
    fn try_release(&mut self, how: ReleaseTo) -> Result<(), DeviceError> {
        let started = Instant::now();
        let mut result = self.release_once(how);
        for _ in 1..RELEASE_ATTEMPTS {
            if result.is_ok() || started.elapsed() >= RELEASE_BUDGET {
                break;
            }
            pause(RELEASE_PAUSE);
            result = self.release_once(how);
        }
        result
    }

    /// Opens the enclosure if there is no handle. If it rejects, sets control mode and sends once more.
    fn release_once(&mut self, how: ReleaseTo) -> Result<(), DeviceError> {
        let mut c = match self.device.take() {
            Some(c) => c,
            None => Device::new((self.open)()?),
        };
        let send = |c: &mut Device| match how {
            ReleaseTo::Auto => c.send_once(Command::FanMode(FanMode::Auto)),
            ReleaseTo::Fixed(rpm) => {
                c.send_once(Command::FanMode(FanMode::Manual))?;
                c.send_once(Command::fan_speed(rpm))
            }
        };
        self.in_auto = false;
        let mut result = send(&mut c);
        if matches!(&result, Err(e) if e.rejected()) && c.ensure_control_mode().unwrap_or(false) {
            result = send(&mut c);
        }
        // The handle is dropped on a transport error: the next attempt opens the enclosure again.
        if !matches!(&result, Err(e) if e.lost()) {
            self.device = Some(c);
        }
        result?;
        self.in_auto = how == ReleaseTo::Auto;
        Ok(())
    }

    // ------------------------------------------------------------ requests

    fn request(&mut self, i: Request, now: Instant) {
        match i {
            Request::SettingsChanged(a) => {
                self.apply_settings(a);
                self.settings_signature = file_signature(&self.settings_path);
                self.settings_unreadable = false; // the shell could read the file and saved it
            }
            Request::PreviewLight(light) => {
                if self.device.is_some()
                    && !self.released
                    && let Err(e) = self.send_light(&light_commands(&light, self.display_off), now)
                    && e.lost()
                {
                    self.lost(&e, "light preview", now);
                }
            }
            Request::TryAgain => {
                self.reclaim_control();
                if self.device.is_none() {
                    self.opening.reset();
                }
            }
            Request::PowerSuspend => {
                self.release_enclosure(ReleaseTo::Auto, "suspend");
                self.close_connection(now);
                self.forget_case();
                self.suspended = Some(now);
                self.wake_at = None;
                self.suspend_seq = self.suspend_seq.wrapping_add(1);
            }
            Request::PowerResume => {
                log::info!("wake: the enclosure will be reopened in {} s", WAKE_WAIT.as_secs());
                // The handle may be stale. Not reopened at once, so that the enclosure stays in Auto during
                // short wakes (Modern Standby).
                self.close_connection(now);
                self.forget_case();
                self.suspended = None;
                self.wake_at = Some(now + WAKE_WAIT);
                self.opening.reset();
                self.last_log = [None; TOPIC_COUNT]; // every wake should appear in the log
            }
            Request::DisplayOff(b) => {
                self.display_off = b;
                self.request_light();
            }
            Request::SynapseOpened => {
                log::info!("Synapse opened");
                self.synapse_running = true;
                self.synapse_resend_at = Some(now + SYNAPSE_RESEND);
            }
            Request::SynapseClosed => {
                log::info!("Synapse closed");
                self.synapse_running = false;
                self.synapse_resend_at = None;
                self.reclaim_control();
            }
            Request::Exit => {
                let how = match self.settings.exit {
                    ExitBehavior::Fixed { rpm } if !self.released => {
                        let (low, ust) = self.settings.send_limits();
                        ReleaseTo::Fixed(rpm.clamp(low, ust))
                    }
                    _ => ReleaseTo::Auto,
                };
                self.release_enclosure(how, "exit");
                self.device = None;
                self.finished = true;
            }
        }
    }

    // ------------------------------------------------------------ settings

    fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new);
        let a = &self.settings;
        if a.gpu_name != old.gpu_name {
            // None: automatic selection (an empty name clears the remembered one)
            self.gpu.select(a.gpu_name.as_deref().unwrap_or(""));
            self.gpu_names = self.gpu.names();
        }
        let light_changed = a.light != old.light;
        if a.active() != old.active()
            || a.send_limits() != old.send_limits()
            || a.fallback_rpm != old.fallback_rpm
        {
            log::info!("profile or fan limits changed (profile {})", a.active().name);
            self.controller.force();
        }
        if light_changed {
            self.request_light();
        }
    }

    fn check_settings_file(&mut self, now: Instant) {
        if self.last_settings_check.is_some_and(|t| now.saturating_duration_since(t) < SETTINGS_CHECK) {
            return;
        }
        self.last_settings_check = Some(now);
        let signature = file_signature(&self.settings_path);
        if !self.settings_unreadable && (signature.is_none() || signature == self.settings_signature) {
            return;
        }
        // The signature is taken BEFORE reading: if the file changes again meanwhile, the next check catches it.
        self.settings_signature = signature;
        match try_load(&self.settings_path) {
            Ok(a) => {
                log::info!("settings file reloaded");
                self.settings_unreadable = false;
                self.apply_settings(a);
            }
            // Another program may have locked the file: retried every 5 s until it is read.
            Err(e @ LoadError::Unreadable(_)) => {
                if !std::mem::replace(&mut self.settings_unreadable, true) {
                    log::warn!("{e}; keeping the current settings, will retry");
                }
            }
            // Half-written, corrupt or deleted file: the settings in memory are kept.
            Err(e) => {
                self.settings_unreadable = false;
                log::warn!("{e}; keeping the current settings");
            }
        }
    }

    // ------------------------------------------------------------ notifications and status

    /// The profile's GPU sensor; core if it is missing.
    fn selected_gpu_c(&self) -> Option<f32> {
        let g = self.gpu_reading.as_ref()?;
        let v = match self.settings.active().gpu_sensor {
            GpuSensor::Core => g.core_c,
            GpuSensor::HotSpot => g.hotspot_c.or(g.core_c),
            GpuSensor::Memory => g.memory_c.or(g.core_c),
        };
        v.filter(|c| c.is_finite())
    }

    fn check_notifications(&mut self, now: Instant) {
        let b = self.settings.notifications.clone();
        if let (Some(threshold), Some(c)) = (b.case_threshold, self.case())
            && c >= threshold as f32
        {
            self.notify(Notification::CaseThreshold(degrees(c)), now);
        }
        if let (Some(threshold), Some(c)) = (b.gpu_threshold, self.selected_gpu_c())
            && c >= threshold as f32
        {
            self.notify(Notification::GpuThreshold(degrees(c)), now);
        }
        // Also while the enclosure rejects commands: a stopped fan matters even more then.
        let stopped = !self.released && (self.target_rpm.is_some() || self.rejection.ongoing()) && self.fan_rpm == Some(0);
        if stopped {
            let since = *self.fan_zero_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= FAN_STOPPED_AFTER && b.fan_stopped {
                self.notify(Notification::FanStopped, now);
            }
        } else {
            self.fan_zero_since = None;
        }
    }

    /// The same kind of notification at most once per 5 minutes. The shell logs it when shown.
    fn notify(&mut self, b: Notification, now: Instant) {
        let last = &mut self.last_notification[b.kind()];
        if last.is_some_and(|t| now.saturating_duration_since(t) < NOTIFICATION_INTERVAL) {
            return;
        }
        *last = Some(now);
        self.notifications.push(b);
    }

    /// Should this topic be logged now? (once per `LOG_INTERVAL` for each topic)
    fn sparse_log(&mut self, topic: Topic, now: Instant) -> bool {
        let last = &mut self.last_log[topic as usize];
        let due = last.is_none_or(|t| now.saturating_duration_since(t) >= LOG_INTERVAL);
        if due {
            *last = Some(now);
        }
        due
    }

    /// Has there been a reply collision since the last call?
    fn take_phase_shift(&mut self) -> bool {
        std::mem::take(&mut self.collision)
    }

    /// After `step` panicked: release the enclosure to Auto if possible and close the device.
    fn after_panic(&mut self) {
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| self.release_enclosure(ReleaseTo::Auto, "panic")));
        if result.is_err() {
            log::error!("panic: panicked again while releasing the fan");
        }
        self.device = None;
        self.finished = true;
    }

    fn summary(&self) -> StatusSummary {
        let connected = self.device.is_some();
        let waiting = self.suspended.is_some() || self.wake_at.is_some();
        let synapse = if self.released {
            SynapseState::Controlling
        } else if self.synapse_running {
            SynapseState::RunningIdle
        } else {
            SynapseState::Off
        };
        let mut banners = Vec::new();
        if !connected && !waiting {
            banners.push(Banner::NoEnclosure);
        }
        if self.rejecting {
            banners.push(Banner::EnclosureRejecting);
        }
        match synapse {
            SynapseState::Controlling => banners.push(Banner::SynapseControls),
            SynapseState::RunningIdle => banners.push(Banner::SynapseInfo),
            SynapseState::Off => {}
        }
        if connected && self.case_c.is_none() {
            banners.push(Banner::WaitingForCase);
        }
        if self.gpu_reading.is_none() {
            banners.push(Banner::NoGpu);
        }
        StatusSummary {
            connected,
            waiting,
            suspend_seq: self.suspend_seq,
            synapse,
            case_c: self.case(),
            gpu: self.gpu_reading.clone(),
            gpu_names: self.gpu_names.clone(),
            fan_rpm: self.fan_rpm,
            target_rpm: if self.released || self.rejecting { None } else { self.target_rpm },
            active_profile: self.settings.active().name.clone(),
            banners,
        }
    }
}

/// Starts the service (must be called inside a tokio runtime).
///
/// It loads the settings from `settings_path` itself and checks every 5 s whether the file
/// has changed; it never writes the file. On a normal exit `finished` ends with `Ok(())`; if a
/// service step panics (the enclosure is put in Auto first), it ends with the panic as a `JoinError`.
pub fn start_service(settings_path: PathBuf, open: Opener, gpu: Box<dyn GpuReader>) -> ServiceHandle {
    let service = Service::new(settings_path, open, gpu);
    let (request, request_rx) = mpsc::channel(32);
    let (status_tx, status) = watch::channel(service.summary());
    let (notification, _) = broadcast::channel(16);
    let finished = tokio::spawn(run_loop(service, request_rx, status_tx, notification.clone()));
    ServiceHandle { request, status, notification, finished }
}

async fn run_loop(
    mut service: Service,
    mut rx: mpsc::Receiver<Request>,
    status: watch::Sender<StatusSummary>,
    notification: broadcast::Sender<Notification>,
) {
    let mut next_tick = tokio::time::Instant::now();
    loop {
        let mut requests = Vec::new();
        let mut tick = false;
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(next_tick) => tick = true,
            // If all senders are closed the app is going away: behave as on exit.
            i = rx.recv() => requests.push(i.unwrap_or(Request::Exit)),
        }
        while let Ok(i) = rx.try_recv() {
            requests.push(i);
        }
        let now = tokio::time::Instant::now().into_std();
        let result = tokio::task::spawn_blocking(move || {
            let b = std::panic::catch_unwind(AssertUnwindSafe(|| service.step(now, requests, tick)));
            if b.is_err() {
                service.after_panic();
            }
            (service, b)
        })
        .await;
        let (s, b) = match result {
            Ok(x) => x,
            Err(e) => {
                // If the task was lost despite catch_unwind (cancelled): there is no service.
                log::error!("the service step was lost: {e}");
                return;
            }
        };
        service = s;
        let notifications = match b {
            Ok(b) => b,
            Err(panic_payload) => {
                log::error!("the service step panicked, service stopped");
                let summary = service.summary();
                status.send_replace(summary);
                std::panic::resume_unwind(panic_payload);
            }
        };
        let summary = service.summary();
        status.send_if_modified(|d| {
            if *d == summary {
                false
            } else {
                *d = summary;
                true
            }
        });
        for b in notifications {
            let _ = notification.send(b);
        }
        if service.finished {
            log::info!("service finished");
            return;
        }
        if tick {
            next_tick += TICK;
            if service.take_phase_shift() {
                next_tick += PHASE_SHIFT;
            }
            let current_time = tokio::time::Instant::now();
            if next_tick < current_time {
                next_tick = current_time;
            }
        }
    }
}

#[cfg(test)]
#[path = "service_resilience.rs"]
mod resilience;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ExitBehavior;
    use crate::frame::{FanMode, Command};
    use crate::device::fake::FakeEnclosure;
    use crate::light::light_commands;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::time::Instant as TInstant;

    /// Default settings with the first-run wizard done (Noctua limits apply).
    fn ready() -> Settings {
        Settings { wizard_done: true, ..Default::default() }
    }

    /// Commands sent, except reads.
    fn writes(k: &[Command]) -> Vec<Command> {
        k.iter().copied().filter(|k| k.class_command().1 & 0x80 == 0).collect()
    }

    #[derive(Clone, Default)]
    struct FakeGpu(Arc<Mutex<Option<GpuReading>>>);

    impl GpuReader for FakeGpu {
        fn read(&mut self) -> Option<GpuReading> {
            self.0.lock().unwrap().clone()
        }
        fn names(&self) -> Vec<String> {
            vec!["Fake GPU".into()]
        }
        fn select(&mut self, _name: &str) {}
    }

    fn hotspot(c: f32) -> GpuReading {
        GpuReading { name: "Fake GPU".into(), hotspot_c: Some(c), ..Default::default() }
    }

    struct Setup {
        handle: ServiceHandle,
        plugged: Arc<Mutex<Option<FakeEnclosure>>>,
        open_times: Arc<Mutex<Vec<TInstant>>>,
        t0: TInstant,
        path: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl Setup {
        async fn wait(&self, secs: f64) {
            tokio::time::sleep_until(self.t0 + Duration::from_secs_f64(secs)).await;
        }
        fn status(&self) -> StatusSummary {
            self.handle.status.borrow().clone()
        }
        async fn send(&self, i: Request) {
            assert!(self.handle.request.send(i).await.is_ok(), "the service is closed");
        }
        /// Times of the `open` calls, in seconds from t0.
        fn open_secs(&self) -> Vec<f64> {
            self.open_times.lock().unwrap().iter().map(|t| (*t - self.t0).as_secs_f64()).collect()
        }
    }

    fn setup(settings: Settings, enclosure: Option<FakeEnclosure>, gpu: Option<GpuReading>) -> Setup {
        setup_gpu(settings, enclosure, Box::new(FakeGpu(Arc::new(Mutex::new(gpu)))))
    }

    fn setup_gpu(settings: Settings, enclosure: Option<FakeEnclosure>, gpu: Box<dyn GpuReader>) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ayarlar.json");
        settings.save(&path).unwrap();
        let plugged = Arc::new(Mutex::new(enclosure));
        let open_times = Arc::new(Mutex::new(Vec::new()));
        let (t2, z2) = (plugged.clone(), open_times.clone());
        let open: Opener = Box::new(move || {
            z2.lock().unwrap().push(TInstant::now());
            match t2.lock().unwrap().clone() {
                Some(k) => Ok(Box::new(k) as Box<dyn HidTransport>),
                None => Err(DeviceError::NotFound),
            }
        });
        let t0 = TInstant::now();
        let handle = start_service(path.clone(), open, gpu);
        Setup { handle, plugged, open_times, t0, path, _dir: dir }
    }

    fn is_light(k: &Command) -> bool {
        matches!(k, Command::LightEffect(_) | Command::LedOn | Command::LightBrightness(_))
    }

    fn is_fan_write(k: &Command) -> bool {
        matches!(k, Command::SetFanSpeed(_))
    }

    #[tokio::test(start_paused = true)]
    async fn connecting_sends_manual_then_speed() {
        let enclosure = FakeEnclosure::new();
        enclosure.set_rpm(1000);
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(0.5).await;
        assert_eq!(enclosure.sent()[0], Command::ReadDeviceMode, "device mode first");
        let k = writes(&enclosure.sent());
        assert_eq!(k.len(), 5, "{k:?}");
        assert_eq!(k[0], Command::FanMode(FanMode::Manual));
        assert_eq!(k[1], Command::fan_speed(1000));
        assert_eq!(&k[2..5], &light_commands(&LightSettings::default(), false)[..]);
        assert_eq!(enclosure.fan_mode(), Some(FanMode::Manual));
        let s = d.status();
        assert!(s.connected);
        assert_eq!(s.target_rpm, Some(1000));
        assert_eq!(s.fan_rpm, Some(1000));
        assert_eq!(s.active_profile, "Dengeli");
        assert!(!s.banners.contains(&Banner::NoEnclosure));
        assert!(s.banners.contains(&Banner::WaitingForCase));
        assert!(s.banners.contains(&Banner::NoGpu));
    }

    #[tokio::test(start_paused = true)]
    async fn suspend_switches_to_auto() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(2.5).await;
        d.send(Request::PowerSuspend).await;
        d.wait(3.0).await;
        let k = enclosure.sent();
        assert_eq!(k.last(), Some(&Command::FanMode(FanMode::Auto)));
        assert_eq!(enclosure.fan_mode(), Some(FanMode::Auto));
        assert!(!d.status().connected);
        // while suspended it does not reconnect or send commands
        let n = k.len();
        d.wait(15.0).await;
        assert_eq!(enclosure.sent().len(), n);
        assert_eq!(d.open_secs(), vec![0.0]);
        // wake: reopened after 5 s, Manual + speed
        d.send(Request::PowerResume).await;
        d.wait(19.9).await;
        assert_eq!(d.open_secs(), vec![0.0]);
        d.wait(21.2).await;
        assert_eq!(d.open_secs().len(), 2);
        let new = writes(&enclosure.sent()[n..]);
        assert_eq!(new[0], Command::FanMode(FanMode::Manual));
        assert!(is_fan_write(&new[1]), "{new:?}");
        assert!(d.status().connected);
    }

    #[tokio::test(start_paused = true)]
    async fn exit_hands_enclosure_back_in_auto() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), Some(hotspot(65.0)));
        d.wait(2.5).await;
        d.send(Request::Exit).await;
        tokio::time::timeout(Duration::from_secs(5), d.handle.finished).await.expect("the service did not finish").unwrap();
        assert_eq!(enclosure.sent().last(), Some(&Command::FanMode(FanMode::Auto)));
        assert_eq!(enclosure.fan_mode(), Some(FanMode::Auto));
    }

    #[tokio::test(start_paused = true)]
    async fn exit_fixed_1000() {
        let enclosure = FakeEnclosure::new();
        let settings = Settings { exit: ExitBehavior::Fixed { rpm: 1000 }, ..ready() };
        let d = setup(settings, Some(enclosure.clone()), Some(hotspot(65.0)));
        d.wait(2.5).await;
        assert_eq!(enclosure.target_rpm(), Some(750));
        d.send(Request::Exit).await;
        tokio::time::timeout(Duration::from_secs(5), d.handle.finished).await.expect("the service did not finish").unwrap();
        let k = enclosure.sent();
        assert_eq!(&k[k.len() - 2..], &[Command::FanMode(FanMode::Manual), Command::fan_speed(1000)]);
        assert_eq!(enclosure.target_rpm(), Some(1000));
    }

    #[tokio::test(start_paused = true)]
    async fn reconnects_after_loss() {
        let old = FakeEnclosure::new();
        let d = setup(ready(), Some(old.clone()), None);
        let mut notification = d.handle.notification.subscribe();
        d.wait(2.5).await;
        assert!(d.status().connected);
        // the enclosure was unplugged: transport error
        old.disconnect();
        *d.plugged.lock().unwrap() = None;
        d.wait(3.5).await;
        let s = d.status();
        assert!(!s.connected);
        assert!(s.banners.contains(&Banner::NoEnclosure));
        assert_eq!(s.target_rpm, None);
        assert_eq!(notification.try_recv().ok(), Some(Notification::ConnectionLost));
        d.wait(11.5).await;
        // lost at t=3: attempts after 1, 3 and 8 s
        assert_eq!(d.open_secs(), vec![0.0, 4.0, 6.0, 11.0]);
        assert!(!d.status().connected);
        // plugged in again: next attempt after 10 s (t=21)
        let new = FakeEnclosure::new();
        *d.plugged.lock().unwrap() = Some(new.clone());
        d.wait(20.5).await;
        assert!(new.sent().is_empty());
        d.wait(21.5).await;
        assert_eq!(d.open_secs(), vec![0.0, 4.0, 6.0, 11.0, 21.0]);
        let k = writes(&new.sent());
        assert_eq!(k[0], Command::FanMode(FanMode::Manual));
        assert!(is_fan_write(&k[1]));
        assert_eq!(k.iter().filter(|k| is_light(k)).count(), 3);
        let s = d.status();
        assert!(s.connected);
        assert!(!s.banners.contains(&Banner::NoEnclosure));
    }

    #[tokio::test(start_paused = true)]
    async fn releases_when_synapse_controls() {
        let enclosure = FakeEnclosure::new();
        // other software holds the fan at 1500; our target is 1000 (fallback)
        enclosure.set_rpm(1500);
        let d = setup(ready(), Some(enclosure.clone()), None);
        let mut notification = d.handle.notification.subscribe();
        d.send(Request::SynapseOpened).await;
        d.wait(150.5).await;
        let s = d.status();
        assert_eq!(s.synapse, SynapseState::Controlling);
        assert!(s.banners.contains(&Banner::SynapseControls));
        assert_eq!(s.target_rpm, None);
        let k = enclosure.sent();
        assert_eq!(writes(&k).last(), Some(&Command::FanMode(FanMode::Auto)));
        // connection, 10 s after Synapse opened, one reclaim; then released
        let manual = k.iter().filter(|k| **k == Command::FanMode(FanMode::Manual)).count();
        assert_eq!(manual, 3, "{k:?}");
        assert_eq!(notification.try_recv().ok(), Some(Notification::SynapseControls));
        // no writes in the next 60 s, reading continues
        let n = k.len();
        d.wait(210.5).await;
        let after = &enclosure.sent()[n..];
        assert_eq!(writes(after), vec![]);
        assert!(after.len() >= 59);
        assert_eq!(d.status().fan_rpm, Some(1500));
        // Try again: Manual + speed
        d.send(Request::TryAgain).await;
        d.wait(211.0).await;
        let new = writes(&enclosure.sent()[n + after.len()..]);
        assert_eq!(new[0], Command::FanMode(FanMode::Manual));
        assert_eq!(new[1], Command::fan_speed(1000));
        assert_ne!(d.status().synapse, SynapseState::Controlling);
    }

    #[tokio::test(start_paused = true)]
    async fn closing_synapse_reclaims_control() {
        let enclosure = FakeEnclosure::new();
        enclosure.set_rpm(1500);
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.send(Request::SynapseOpened).await;
        d.wait(150.5).await;
        assert_eq!(d.status().synapse, SynapseState::Controlling);
        let n = enclosure.sent().len();
        d.send(Request::SynapseClosed).await;
        d.wait(151.0).await;
        let new = writes(&enclosure.sent()[n..]);
        assert_eq!(new[0], Command::FanMode(FanMode::Manual));
        assert_eq!(new[1], Command::fan_speed(1000));
        assert_eq!(d.status().synapse, SynapseState::Off);
    }

    #[tokio::test(start_paused = true)]
    async fn light_10_s_after_synapse_opens() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(2.5).await;
        let light = || enclosure.sent().iter().filter(|k| is_light(k)).count();
        assert_eq!(light(), 3);
        d.send(Request::SynapseOpened).await;
        d.wait(3.0).await;
        let s = d.status();
        assert_eq!(s.synapse, SynapseState::RunningIdle);
        assert!(s.banners.contains(&Banner::SynapseInfo));
        d.wait(12.4).await;
        assert_eq!(light(), 3);
        d.wait(13.5).await;
        assert_eq!(light(), 6);
        d.wait(30.5).await;
        assert_eq!(light(), 6);
        d.send(Request::SynapseClosed).await;
        d.wait(31.0).await;
        assert_eq!(d.status().synapse, SynapseState::Off);
        assert!(!d.status().banners.contains(&Banner::SynapseInfo));
    }

    #[tokio::test(start_paused = true)]
    async fn banner_without_case_event() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), Some(hotspot(65.0)));
        d.wait(5.5).await;
        let s = d.status();
        assert!(s.banners.contains(&Banner::WaitingForCase));
        assert!(!s.banners.contains(&Banner::NoGpu));
        assert_eq!(s.case_c, None);
        // target from the GPU curve (Balanced, hot spot 65 C = 750), not the 1000 fallback
        assert_eq!(s.target_rpm, Some(750));
        assert_eq!(enclosure.target_rpm(), Some(750));
        assert_eq!(s.gpu.as_ref().and_then(|g| g.hotspot_c), Some(65.0));
        enclosure.add_event(vec![0x05, 0x47, 0x28, 0, 0]);
        d.wait(6.5).await;
        let s = d.status();
        assert_eq!(s.case_c, Some(40.0));
        assert!(!s.banners.contains(&Banner::WaitingForCase));
    }

    #[tokio::test(start_paused = true)]
    async fn notification_once_per_five_minutes() {
        // no enclosure; GPU hot spot above the threshold (95)
        let d = setup(ready(), None, Some(hotspot(100.0)));
        let mut rx = d.handle.notification.subscribe();
        let mut collect_new = || {
            let mut v = Vec::new();
            while let Ok(b) = rx.try_recv() {
                v.push(b);
            }
            v
        };
        d.wait(299.5).await;
        assert_eq!(collect_new(), vec![Notification::GpuThreshold(100)]);
        d.wait(300.5).await;
        assert_eq!(collect_new(), vec![Notification::GpuThreshold(100)]);
        d.wait(599.5).await;
        assert_eq!(collect_new(), vec![]);
        // no notification if the threshold is off
        let mut a = ready();
        a.notifications.gpu_threshold = None;
        d.send(Request::SettingsChanged(a)).await;
        d.wait(900.5).await;
        assert_eq!(collect_new(), vec![]);
        assert!(d.status().banners.contains(&Banner::NoEnclosure));
    }

    #[tokio::test(start_paused = true)]
    async fn stopped_fan_notifies() {
        let enclosure = FakeEnclosure::new();
        enclosure.set_rpm(0);
        let d = setup(ready(), Some(enclosure.clone()), None);
        let mut rx = d.handle.notification.subscribe();
        d.wait(9.5).await;
        assert!(rx.try_recv().is_err());
        d.wait(10.5).await;
        assert_eq!(rx.try_recv().ok(), Some(Notification::FanStopped));
        d.wait(60.5).await;
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn light_goes_off_with_display_and_preview_keeps_settings() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(1.5).await;
        d.send(Request::DisplayOff(true)).await;
        d.wait(1.6).await;
        assert_eq!(enclosure.sent().last(), Some(&Command::LightBrightness(0)));
        d.send(Request::DisplayOff(false)).await;
        d.wait(1.7).await;
        assert_eq!(enclosure.sent().last(), Some(&Command::LightBrightness(0x99)));
        let preview = LightSettings { brightness: 100, ..Default::default() };
        d.send(Request::PreviewLight(preview)).await;
        d.wait(1.8).await;
        assert_eq!(enclosure.sent().last(), Some(&Command::LightBrightness(0xFF)));
        assert_eq!(try_load(&d.path).unwrap().light.brightness, 60);
    }

    #[tokio::test(start_paused = true)]
    async fn busy_error_keeps_connection() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(1.5).await;
        // one read gives a "mismatch": the connection stays
        for _ in 0..4 {
            enclosure.add_foreign_reply(crate::frame::Reply {
                status: crate::frame::Status::Success,
                tid: 0x1d,
                class: 0x0d,
                command: 0x02,
                arg: vec![0, 6, 1],
            });
        }
        d.wait(3.5).await;
        assert!(d.status().connected);
        assert_eq!(d.open_secs(), vec![0.0]);
    }

    #[tokio::test(start_paused = true)]
    async fn changed_settings_apply_at_once_without_writing_file() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), Some(hotspot(65.0)));
        d.wait(2.5).await;
        assert_eq!(enclosure.target_rpm(), Some(750));
        let before = std::fs::read(&d.path).unwrap();
        let a = Settings { active_profile: "Performans".into(), ..ready() };
        let expected = compute_target(
            a.active(),
            &Temperatures::with_gpu(None, Some(&hotspot(65.0))),
            a.fan_type.limits(),
            a.fallback_rpm,
        );
        assert_ne!(expected, 750);
        d.send(Request::SettingsChanged(a)).await;
        d.wait(2.6).await;
        assert_eq!(enclosure.target_rpm(), Some(expected));
        assert_eq!(d.status().active_profile, "Performans");
        // the service does not write the file and does not reload its own memory from it
        d.wait(12.5).await;
        assert_eq!(std::fs::read(&d.path).unwrap(), before);
        assert_eq!(d.status().active_profile, "Performans");
    }

    #[tokio::test(start_paused = true)]
    async fn external_change_is_reloaded() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(0.5).await;
        assert_eq!(d.status().active_profile, "Dengeli");
        let mut a = try_load(&d.path).unwrap();
        a.active_profile = "Performans".into();
        a.save(&d.path).unwrap();
        d.wait(6.5).await;
        assert_eq!(d.status().active_profile, "Performans");
    }

    // --- fix round 1 ---

    /// The fan Synapse holds at 1500: `Release`.
    async fn released_service(enclosure: &FakeEnclosure) -> Setup {
        enclosure.set_rpm(1500);
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.send(Request::SynapseOpened).await;
        d.wait(150.5).await;
        assert_eq!(d.status().synapse, SynapseState::Controlling);
        d
    }

    #[tokio::test(start_paused = true)]
    async fn constant_errors_grow_backoff_without_release() {
        // the failure of 19-20 December: the enclosure opens but every command returns 0x03
        let enclosure = FakeEnclosure::new();
        enclosure.force_status(0x03);
        let d = setup(ready(), Some(enclosure.clone()), None);
        let mut rx = d.handle.notification.subscribe();
        d.wait(30.5).await;
        // not every second: 1, 2, 5, 10, 10
        assert_eq!(d.open_secs(), vec![0.0, 1.0, 3.0, 8.0, 18.0, 28.0]);
        let k = enclosure.sent();
        let manual = k.iter().filter(|k| **k == Command::FanMode(FanMode::Manual)).count();
        assert_eq!(manual, 6, "{k:?}");
        // a rejection is not a conflict: no release, no notification, only the banner
        let s = d.status();
        assert_eq!(s.synapse, SynapseState::Off);
        assert!(s.connected && s.banners.contains(&Banner::EnclosureRejecting));
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn suspend_while_released_does_not_send_auto() {
        let enclosure = FakeEnclosure::new();
        let d = released_service(&enclosure).await;
        let n = enclosure.sent().len();
        d.send(Request::PowerSuspend).await;
        d.wait(151.0).await;
        assert_eq!(&enclosure.sent()[n..], &[]);
        assert!(!d.status().connected);
    }

    #[tokio::test(start_paused = true)]
    async fn exit_while_released_sends_no_command() {
        let enclosure = FakeEnclosure::new();
        let d = released_service(&enclosure).await;
        let n = enclosure.sent().len();
        d.send(Request::Exit).await;
        tokio::time::timeout(Duration::from_secs(5), d.handle.finished).await.expect("the service did not finish").unwrap();
        assert_eq!(&enclosure.sent()[n..], &[]);
    }

    #[tokio::test(start_paused = true)]
    async fn exit_finishes_when_not_connected() {
        let d = setup(ready(), None, None);
        d.wait(2.5).await;
        d.send(Request::Exit).await;
        tokio::time::timeout(Duration::from_secs(5), d.handle.finished).await.expect("the service did not finish").unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn reconnects_60_s_after_suspend() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(2.5).await;
        d.send(Request::PowerSuspend).await;
        d.wait(62.5).await;
        assert_eq!(d.open_secs(), vec![0.0]);
        d.wait(63.5).await;
        assert_eq!(d.open_secs(), vec![0.0, 63.0]);
        assert!(d.status().connected);
    }

    #[tokio::test(start_paused = true)]
    async fn corrupt_external_change_keeps_settings() {
        let enclosure = FakeEnclosure::new();
        let settings = Settings { active_profile: "Performans".into(), ..ready() };
        let d = setup(settings, Some(enclosure.clone()), None);
        d.wait(0.5).await;
        std::fs::write(&d.path, b"{\"surum\": 2, \"aktif_pro").unwrap();
        d.wait(6.5).await;
        assert_eq!(d.status().active_profile, "Performans");
        assert!(!d.path.with_file_name("ayarlar.bozuk.json").exists());
        // reloaded once the file is complete
        let a = Settings { active_profile: "Sessiz".into(), ..ready() };
        a.save(&d.path).unwrap();
        d.wait(11.5).await;
        assert_eq!(d.status().active_profile, "Sessiz");
    }

    #[tokio::test(start_paused = true)]
    async fn light_previews_are_merged() {
        let enclosure = FakeEnclosure::new();
        let d = setup(ready(), Some(enclosure.clone()), None);
        d.wait(1.5).await;
        let n = enclosure.sent().len();
        for p in [10, 20, 100] {
            d.send(Request::PreviewLight(LightSettings { brightness: p, ..Default::default() })).await;
        }
        d.wait(1.6).await;
        let new = &enclosure.sent()[n..];
        assert_eq!(new.len(), 3, "{new:?}");
        assert_eq!(new.last(), Some(&Command::LightBrightness(0xFF)));
    }

    #[tokio::test(start_paused = true)]
    async fn unchanged_status_does_not_wake() {
        let enclosure = FakeEnclosure::new();
        enclosure.set_rpm(1000);
        let d = setup(ready(), Some(enclosure.clone()), None);
        let mut rx = d.handle.status.clone();
        d.wait(2.5).await;
        rx.borrow_and_update();
        d.wait(6.5).await;
        assert!(!rx.has_changed().unwrap());
        enclosure.set_rpm(1100);
        d.wait(7.5).await;
        assert!(rx.has_changed().unwrap());
    }

    struct FakeGpuLog(Arc<Mutex<Vec<String>>>);

    impl GpuReader for FakeGpuLog {
        fn read(&mut self) -> Option<GpuReading> {
            None
        }
        fn names(&self) -> Vec<String> {
            Vec::new()
        }
        fn select(&mut self, name: &str) {
            self.0.lock().unwrap().push(name.to_string());
        }
    }

    #[test]
    fn clearing_gpu_name_selects_automatically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ayarlar.json");
        let a = Settings { gpu_name: Some("Card A".into()), ..ready() };
        a.save(&path).unwrap();
        let selections = Arc::new(Mutex::new(Vec::new()));
        let open: Opener = Box::new(|| Err(DeviceError::NotFound));
        let mut s = Service::new(path, open, Box::new(FakeGpuLog(selections.clone())));
        assert_eq!(*selections.lock().unwrap(), ["Card A"]);
        let t0 = Instant::now();
        s.step(t0, vec![Request::SettingsChanged(ready())], false);
        assert_eq!(*selections.lock().unwrap(), ["Card A", ""], "None -> empty name (automatic)");
        s.step(t0, vec![Request::SettingsChanged(ready())], false);
        assert_eq!(selections.lock().unwrap().len(), 2, "an unchanged name is not selected again");
    }

    struct PanickingGpu(Arc<std::sync::atomic::AtomicBool>);

    impl GpuReader for PanickingGpu {
        fn read(&mut self) -> Option<GpuReading> {
            assert!(!self.0.load(std::sync::atomic::Ordering::SeqCst), "test panic");
            None
        }
        fn names(&self) -> Vec<String> {
            Vec::new()
        }
        fn select(&mut self, _name: &str) {}
    }

    #[tokio::test(start_paused = true)]
    async fn panic_switches_to_auto_and_finishes_with_error() {
        let enclosure = FakeEnclosure::new();
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = setup_gpu(ready(), Some(enclosure.clone()), Box::new(PanickingGpu(flag.clone())));
        d.wait(2.5).await;
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let result = tokio::time::timeout(Duration::from_secs(5), d.handle.finished).await.expect("the service did not finish");
        assert!(result.unwrap_err().is_panic());
        assert_eq!(enclosure.sent().last(), Some(&Command::FanMode(FanMode::Auto)));
    }
}
