//! Resilience tests of the service: the enclosure rejects commands, the connection drops, the
//! computer sleeps, Synapse changes the fan. Time advances by hand, second by second (the fake enclosure does not wait).

use super::*;
use crate::device::fake::FakeEnclosure;
use std::sync::{Arc, Mutex};

const AUTO: Command = Command::FanMode(FanMode::Auto);
const MANUAL: Command = Command::FanMode(FanMode::Manual);

struct Sim {
    s: Service,
    enclosure: FakeEnclosure,
    /// `None`: the enclosure was unplugged.
    plugged: Arc<Mutex<Option<FakeEnclosure>>>,
    /// Times of the attempts to open (s).
    openings: Arc<Mutex<Vec<u64>>>,
    hour: Arc<Mutex<u64>>,
    t0: Instant,
    /// The next second.
    t: u64,
    notifications: Vec<Notification>,
    path: PathBuf,
    _dir: tempfile::TempDir,
}

fn ready() -> Settings {
    Settings { wizard_done: true, ..Default::default() }
}

fn set_sim(settings: Settings) -> Sim {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ayarlar.json");
    settings.save(&path).unwrap();
    sim_from_file(dir, path)
}

fn sim_from_file(dir: tempfile::TempDir, path: PathBuf) -> Sim {
    let enclosure = FakeEnclosure::new();
    enclosure.set_rpm(1000);
    let plugged = Arc::new(Mutex::new(Some(enclosure.clone())));
    let (openings, hour) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0)));
    let (t2, a2, s2) = (plugged.clone(), openings.clone(), hour.clone());
    let open: Opener = Box::new(move || {
        a2.lock().unwrap().push(*s2.lock().unwrap());
        match t2.lock().unwrap().clone() {
            Some(k) => Ok(Box::new(k) as Box<dyn HidTransport>),
            None => Err(DeviceError::NotFound),
        }
    });
    let s = Service::new(path.clone(), open, Box::new(crate::gpu::NoGpu));
    Sim { s, enclosure, plugged, openings, hour, t0: Instant::now(), t: 0, notifications: Vec::new(), path, _dir: dir }
}

fn sim() -> Sim {
    set_sim(ready())
}

impl Sim {
    fn step(&mut self, requests: Vec<Request>, tick: bool) {
        *self.hour.lock().unwrap() = self.t;
        let b = self.s.step(self.t0 + Duration::from_secs(self.t), requests, tick);
        self.notifications.extend(b);
    }
    /// Runs `secs` ticks.
    fn advance(&mut self, secs: u64) {
        for _ in 0..secs {
            self.step(vec![], true);
            self.t += 1;
        }
    }
    /// Handles the request between ticks.
    fn ask(&mut self, i: Request) {
        self.step(vec![i], false);
    }
    fn n(&self) -> usize {
        self.enclosure.sent().len()
    }
    /// Writes sent after `n` (without reads).
    fn writes(&self, n: usize) -> Vec<Command> {
        self.enclosure.sent()[n..].iter().copied().filter(|k| k.class_command().1 & 0x80 == 0).collect()
    }
    fn count_of(&self, n: usize, k: Command) -> usize {
        self.writes(n).into_iter().filter(|x| *x == k).count()
    }
    fn case_event(&self, t: u8) {
        self.enclosure.add_event(vec![0x05, 0x47, t]);
    }
    fn banner(&self, b: Banner) -> bool {
        self.s.summary().banners.contains(&b)
    }
    /// Synapse is running and holds the fan at 1500: until the service releases it.
    fn cause_conflict(&mut self) {
        self.ask(Request::SynapseOpened);
        self.enclosure.set_rpm(1500);
        for _ in 0..300 {
            self.advance(1);
            if self.s.released {
                return;
            }
        }
        panic!("was not released");
    }
}

// --- F1: conflict and rejection

#[test]
fn write_errors_without_synapse_do_not_release_and_recover() {
    let mut d = sim();
    d.advance(100);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Manual));
    d.enclosure.write_rejection(true);
    d.advance(60);
    assert!(!d.s.released);
    d.enclosure.write_rejection(false);
    let n = d.n();
    d.advance(12);
    assert!(d.count_of(n, MANUAL) >= 1 && d.count_of(n, Command::fan_speed(1000)) >= 1, "{:?}", d.writes(n));
    assert_eq!(d.s.summary().synapse, SynapseState::Off);
    assert_eq!(d.count_of(0, AUTO), 0);
    assert_eq!(d.notifications, vec![]);
}

#[test]
fn fan_that_cannot_reach_target_keeps_getting_it_for_hours() {
    let mut a = ready();
    a.notifications.case_threshold = None;
    let mut d = set_sim(a);
    d.enclosure.set_rpm(1650);
    d.case_event(60);
    let hour = 3 * 3600;
    d.advance(hour);
    assert!(!d.s.released);
    assert_eq!(d.count_of(0, AUTO), 0);
    assert_eq!(d.enclosure.target_rpm(), Some(1800));
    let speed = d.count_of(0, Command::fan_speed(1800)) as u64;
    assert!(speed >= hour / 31, "target every 30 s: {speed}");
    let manual = d.count_of(0, MANUAL) as u64;
    assert!((hour / 120..=hour / 30).contains(&manual), "Manual at a limited rate: {manual}");
    // still going on in the last hour
    let n = d.n();
    d.advance(120);
    assert!(d.count_of(n, Command::fan_speed(1800)) >= 3 && d.count_of(n, MANUAL) >= 1);
    assert_eq!(d.notifications, vec![]);
}

#[test]
fn speed_is_shown_during_rejection_and_banner_after_10_s() {
    let mut d = sim();
    d.enclosure.set_rpm(1440);
    d.enclosure.write_rejection(true);
    d.advance(10);
    let o = d.s.summary();
    assert!(o.connected, "the enclosure counts as connected while reads work");
    assert_eq!(o.fan_rpm, Some(1440));
    assert!(!d.banner(Banner::EnclosureRejecting));
    d.advance(1);
    for _ in 0..200 {
        d.advance(1);
        let o = d.s.summary();
        assert!(o.connected && o.fan_rpm == Some(1440), "t={}", d.t);
        assert!(d.banner(Banner::EnclosureRejecting) && !d.banner(Banner::NoEnclosure) && !d.banner(Banner::SynapseControls));
        assert_eq!(o.target_rpm, None, "a target that is not applied is not shown");
    }
    assert_eq!(d.notifications, vec![], "a rejection produces no notification");
    d.enclosure.write_rejection(false);
    d.advance(11);
    assert!(!d.banner(Banner::EnclosureRejecting));
    assert_eq!(d.s.summary().target_rpm, Some(1000));
}

#[test]
fn rejection_is_retried_forever_at_1_2_5_10_s() {
    let mut d = sim();
    d.enclosure.write_rejection(true);
    let mut times = Vec::new();
    for t in 0..60 {
        let n = d.n();
        d.advance(1);
        if d.count_of(n, MANUAL) > 0 {
            times.push(t);
        }
    }
    assert_eq!(times, vec![0, 1, 3, 8, 18, 28, 38, 48, 58]);
    d.advance(3600);
    let n = d.n();
    d.advance(60);
    assert_eq!(d.count_of(n, MANUAL), 6, "still every 10 s after an hour");
}

#[test]
fn write_errors_are_not_conflict_even_with_synapse_running() {
    let mut d = sim();
    d.ask(Request::SynapseOpened);
    d.advance(30);
    d.enclosure.write_rejection(true);
    d.enclosure.set_rpm(1500); // the enclosure controls the fan itself
    d.advance(600);
    assert!(!d.s.released);
    assert_eq!(d.s.summary().synapse, SynapseState::RunningIdle);
    // after recovery, the fan slowing to its new target is not a conflict either
    d.enclosure.write_rejection(false);
    d.advance(30);
    assert!(!d.s.released);
    d.enclosure.set_rpm(1000);
    d.advance(200);
    assert!(!d.s.released);
}

#[test]
fn deviation_built_up_without_synapse_does_not_release_when_it_opens() {
    let mut d = sim();
    d.enclosure.set_rpm(1500);
    d.advance(400);
    d.ask(Request::SynapseOpened);
    d.advance(31);
    assert!(!d.s.released, "reclaimed once first");
    d.advance(120);
    assert!(d.s.released, "a lasting deviation while Synapse is running is a conflict");
}

#[test]
fn release_is_retried_until_auto_debt_is_paid() {
    let mut d = sim();
    d.enclosure.reject(Some(|k| *k == AUTO));
    d.cause_conflict();
    let n = d.n();
    assert_ne!(d.enclosure.fan_mode(), Some(FanMode::Auto));
    d.advance(100);
    assert!(d.count_of(n, AUTO) >= 5);
    assert!(d.writes(n).iter().all(|k| *k == AUTO), "{:?}", d.writes(n));
    d.enclosure.reject(None);
    d.advance(11);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
    let n = d.n();
    d.advance(600);
    assert_eq!(d.writes(n), vec![], "debt paid: no other writes");
}

#[test]
fn auto_debt_is_paid_after_reconnect() {
    let mut d = sim();
    d.enclosure.reject(Some(|k| *k == AUTO));
    d.cause_conflict();
    // the enclosure was unplugged and plugged in
    d.enclosure.disconnect();
    *d.plugged.lock().unwrap() = None;
    d.advance(5);
    let new = FakeEnclosure::new();
    new.set_rpm(1500);
    d.enclosure = new.clone();
    *d.plugged.lock().unwrap() = Some(new);
    d.advance(30);
    assert_eq!(d.writes(0), vec![AUTO]);
    d.advance(300);
    assert_eq!(d.writes(0), vec![AUTO]);
    assert!(d.s.released, "control is not taken back by itself while Synapse is running");
}

// --- F2: reply collision

#[test]
fn mismatched_reply_recovers_within_tick_and_shifts_phase() {
    let mut d = sim();
    d.advance(5);
    assert!(!d.s.take_phase_shift());
    d.enclosure.mismatched_times(1);
    d.advance(1);
    assert_eq!(d.s.summary().fan_rpm, Some(1000));
    assert!(d.s.take_phase_shift());
    assert!(!d.s.take_phase_shift());
}

// --- F3: releasing the fan

#[test]
fn exit_without_handle_opens_and_releases() {
    let mut d = sim();
    d.advance(5);
    d.s.device = None; // the connection dropped a moment ago, reopening is pending
    d.ask(Request::Exit);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
    assert!(d.s.finished && d.s.device.is_none());
}

#[test]
fn release_is_tried_three_times() {
    for (rejection, result) in [(2, Some(FanMode::Auto)), (100, Some(FanMode::Manual))] {
        let mut d = sim();
        d.advance(5);
        let n = d.n();
        // everything is rejected, including mode commands
        d.enclosure.force_status_times(0x04, if rejection == 2 { 4 } else { rejection });
        d.ask(Request::Exit);
        assert_eq!(d.enclosure.fan_mode(), result, "rejection={rejection}: {:?}", d.writes(n));
        assert!(d.count_of(n, AUTO) <= 6, "{:?}", d.writes(n));
        assert!(d.s.finished);
    }
}

#[test]
fn failed_release_returns_false() {
    let mut d = sim();
    d.advance(5);
    d.enclosure.write_rejection(true);
    assert!(!d.s.release_enclosure(ReleaseTo::Auto, "attempt"));
    d.enclosure.write_rejection(false);
    assert!(d.s.release_enclosure(ReleaseTo::Auto, "attempt"));
}

#[test]
fn fixed_speed_release_is_retried_with_auto_fallback() {
    let settings = || Settings { exit: ExitBehavior::Fixed { rpm: 1200 }, ..ready() };
    let mut d = set_sim(settings());
    d.advance(5);
    d.s.device = None;
    d.enclosure.force_status_times(0x04, 1);
    d.ask(Request::Exit);
    assert_eq!((d.enclosure.fan_mode(), d.enclosure.target_rpm()), (Some(FanMode::Manual), Some(1200)));
    // if the speed is never accepted the enclosure is released to Auto: the fan must not stay locked at the old speed
    let mut d = set_sim(settings());
    d.advance(5);
    d.enclosure.reject(Some(|k| matches!(k, Command::SetFanSpeed(_))));
    d.ask(Request::Exit);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
}

#[test]
fn exit_and_sleep_while_released_send_nothing() {
    for i in [Request::Exit, Request::PowerSuspend] {
        let mut d = sim();
        d.cause_conflict();
        assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
        let n = d.n();
        d.ask(i);
        assert_eq!(d.writes(n), vec![]);
    }
}

#[test]
fn auto_on_sleep_even_without_handle() {
    let mut d = sim();
    d.advance(5);
    d.s.device = None;
    d.ask(Request::PowerSuspend);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
    assert!(!d.s.summary().connected);
    assert_eq!(d.s.summary().suspend_seq, 1);
}

#[test]
fn auto_after_panic_even_without_handle() {
    let mut d = sim();
    d.advance(5);
    d.s.device = None;
    d.s.after_panic();
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
}

// --- F4: waking up

#[test]
fn waits_5_s_after_wake() {
    let mut d = sim();
    d.advance(5);
    d.ask(Request::PowerSuspend);
    d.advance(5);
    assert!(d.s.summary().waiting && !d.banner(Banner::NoEnclosure));
    let (n, a) = (d.n(), d.openings.lock().unwrap().len());
    d.ask(Request::PowerResume);
    d.advance(5);
    assert_eq!((d.n(), d.openings.lock().unwrap().len()), (n, a), "the enclosure is not opened before 5 s have passed");
    let o = d.s.summary();
    assert!(!o.connected && o.waiting && !o.banners.contains(&Banner::NoEnclosure));
    d.advance(1);
    assert_eq!(d.writes(n)[..2], [MANUAL, Command::fan_speed(1000)]);
    let o = d.s.summary();
    assert!(o.connected && !o.waiting);
}

#[test]
fn short_wake_leaves_enclosure_in_auto() {
    let mut d = sim();
    d.advance(5);
    d.ask(Request::PowerSuspend);
    let n = d.n();
    for _ in 0..5 {
        d.advance(2);
        d.ask(Request::PowerResume);
        d.advance(3);
        d.ask(Request::PowerSuspend);
        d.advance(20);
    }
    assert_eq!(d.enclosure.sent()[n..], []);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
}

#[test]
fn process_frozen_while_suspended_does_not_reconnect_by_itself() {
    // Modern Standby: the process is stopped for hours and runs for a second now and then
    let mut d = sim();
    d.advance(5);
    d.ask(Request::PowerSuspend);
    let n = d.n();
    for _ in 0..20 {
        d.t += 600;
        d.advance(2);
    }
    assert_eq!(d.enclosure.sent()[n..], []);
    // if it freezes while waiting after wake, the time starts over
    d.ask(Request::PowerResume);
    d.advance(1);
    d.t += 600;
    d.advance(2);
    assert_eq!(d.enclosure.sent()[n..], []);
    d.advance(5);
    assert!(d.s.summary().connected);
}

#[test]
fn request_as_first_work_after_freeze_does_not_open_enclosure() {
    // When the freeze ends, the display message may be handled before the tick and the power message
    for wake_at in [false, true] {
        let mut d = sim();
        d.advance(5);
        d.ask(Request::PowerSuspend);
        if wake_at {
            d.ask(Request::PowerResume);
        }
        let n = d.n();
        d.t += 116;
        d.ask(Request::DisplayOff(false));
        assert_eq!(d.enclosure.sent()[n..], [], "wake={wake_at}");
        d.ask(Request::PowerResume);
        d.advance(4);
        assert_eq!(d.enclosure.sent()[n..], [], "wake={wake_at}");
        d.advance(3);
        assert!(d.s.summary().connected);
    }
}

#[test]
fn reads_during_rejection_do_not_mark_connection_healthy() {
    let mut d = sim();
    d.enclosure.write_rejection(true);
    d.advance(30);
    assert!(d.s.summary().connected);
    assert!(!d.s.healthy);
    d.enclosure.write_rejection(false);
    d.advance(15);
    assert!(d.s.healthy);
}

#[test]
fn log_is_sparse_per_topic_and_restarts_on_wake() {
    let mut d = sim();
    let t = |secs| d.t0 + Duration::from_secs(secs);
    let (t0, t1, t2) = (t(0), t(10), t(20));
    assert!(d.s.sparse_log(Topic::Rejection, t0));
    assert!(!d.s.sparse_log(Topic::Rejection, t1));
    assert!(d.s.sparse_log(Topic::ControlError, t1));
    d.s.request(Request::PowerResume, t1);
    assert!(d.s.sparse_log(Topic::Rejection, t2), "every wake should appear in the log");
}

// --- F5: light and case temperature

#[test]
fn light_rejection_keeps_connection_and_fan_control() {
    let mut d = sim();
    d.enclosure.reject(Some(|k| k.class_command().0 == 0x03));
    d.case_event(46);
    d.advance(300);
    assert_eq!(*d.openings.lock().unwrap(), vec![0]);
    let o = d.s.summary();
    assert!(o.connected && o.case_c == Some(46.0) && !d.banner(Banner::EnclosureRejecting));
    assert_eq!(d.enclosure.target_rpm(), Some(1100));
    let effect = Command::LightEffect(crate::frame::Effect::Static);
    let k = d.count_of(0, effect);
    assert!((5..=20).contains(&k), "the light is retried at its own interval: {k}");
    d.enclosure.reject(None);
    d.advance(61);
    assert_eq!(d.writes(0).iter().filter(|k| matches!(k, Command::LightBrightness(_))).count(), 1);
}

#[test]
fn case_temperature_survives_short_loss_but_not_sleep() {
    let mut d = sim();
    d.case_event(46);
    d.advance(3);
    let disconnect = |d: &mut Sim, secs: u64| {
        d.enclosure.disconnect();
        *d.plugged.lock().unwrap() = None;
        d.advance(secs);
        assert_eq!(d.s.summary().case_c, None, "not shown while disconnected");
        let new = FakeEnclosure::new();
        new.set_rpm(1000);
        d.enclosure = new.clone();
        *d.plugged.lock().unwrap() = Some(new);
        d.advance(11);
        assert!(d.s.summary().connected);
    };
    disconnect(&mut d, 60);
    assert_eq!(d.s.summary().case_c, Some(46.0));
    assert_eq!(d.enclosure.target_rpm(), Some(1100));
    disconnect(&mut d, 290);
    assert_eq!(d.s.summary().case_c, None, "a value older than 5 minutes is not used");
    d.case_event(46);
    d.advance(1);
    d.ask(Request::PowerSuspend);
    d.ask(Request::PowerResume);
    d.advance(7);
    assert!(d.s.summary().connected);
    assert_eq!(d.s.summary().case_c, None, "no old value after sleep");
}

// --- F6: first start

#[test]
fn no_speed_below_1000_rpm_before_wizard_is_done() {
    let exit = ExitBehavior::Fixed { rpm: 500 };
    let mut d = set_sim(Settings { exit, ..Default::default() });
    d.case_event(30); // Noctua Balanced: 600
    d.advance(60);
    assert_eq!(d.enclosure.target_rpm(), Some(1000));
    d.ask(Request::SettingsChanged(Settings { exit, ..ready() }));
    d.advance(1);
    assert_eq!(d.enclosure.target_rpm(), Some(600), "after Noctua is chosen");
    d.ask(Request::SettingsChanged(Settings { exit, ..Default::default() }));
    d.ask(Request::Exit);
    assert_eq!(d.enclosure.target_rpm(), Some(1000), "the exit speed too");
}

#[test]
fn migrated_1_1_settings_apply_even_before_wizard() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ayarlar.json");
    std::fs::write(&path, include_str!("../tests/fixtures/settings_v11.json")).unwrap();
    for _ in 0..2 {
        // second round: the migrated file is read again
        let d2 = tempfile::tempdir().unwrap();
        let y2 = d2.path().join("ayarlar.json");
        std::fs::copy(&path, &y2).unwrap();
        let mut d = sim_from_file(d2, y2);
        d.case_event(30); // "Gece" profile: 400
        d.advance(5);
        assert_eq!(d.enclosure.target_rpm(), Some(400));
        std::fs::copy(&d.path, &path).unwrap();
    }
}

// --- F7: unreadable settings file

#[test]
fn unreadable_settings_file_is_read_once_available() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ayarlar.json");
    Settings { active_profile: "Performans".into(), ..ready() }.save(&path).unwrap();
    let before = std::fs::read(&path).unwrap();
    let lock_guard = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let mut d = sim_from_file(dir, path.clone());
    d.advance(12);
    assert_eq!(d.s.summary().active_profile, "Dengeli");
    drop(lock_guard);
    d.advance(6);
    assert_eq!(d.s.summary().active_profile, "Performans");
    // a file changed while locked at run time is also read later
    Settings { active_profile: "Sessiz".into(), ..ready() }.save(&path).unwrap();
    let lock_guard = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    d.advance(12);
    assert_eq!(d.s.summary().active_profile, "Performans");
    drop(lock_guard);
    d.advance(6);
    assert_eq!(d.s.summary().active_profile, "Sessiz");
    assert_ne!(std::fs::read(&path).unwrap(), before);
}

// --- F10

#[test]
fn manual_target_and_light_10_s_after_synapse_opens() {
    let mut d = sim();
    d.advance(3);
    d.ask(Request::SynapseOpened);
    let n = d.n();
    d.advance(10);
    assert_eq!(d.writes(n), vec![]);
    d.advance(1);
    let y = d.writes(n);
    assert_eq!(y[..2], [MANUAL, Command::fan_speed(1000)]);
    assert_eq!(y.len(), 5, "{y:?}");
}

// --- F11: control mode and case reading

#[test]
fn enclosure_in_mode_0_is_put_in_control_mode_and_managed() {
    let mut d = sim();
    d.enclosure.set_device_mode(0);
    d.advance(1);
    let k = d.enclosure.sent();
    assert_eq!(k[..2], [Command::ReadDeviceMode, Command::ControlMode]);
    assert_eq!(d.writes(0)[1..3], [MANUAL, Command::fan_speed(1000)]);
    assert_eq!((d.enclosure.fan_mode(), d.enclosure.target_rpm()), (Some(FanMode::Manual), Some(1000)));
    d.advance(60);
    assert_eq!(d.count_of(0, Command::ControlMode), 1);
    assert_eq!(*d.openings.lock().unwrap(), vec![0]);
}

#[test]
fn recovers_by_itself_after_sleep() {
    let mut d = sim();
    d.advance(10);
    d.ask(Request::PowerSuspend);
    d.enclosure.put_to_sleep();
    d.t += 3600;
    d.ask(Request::PowerResume);
    let n = d.n();
    d.advance(7);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Manual));
    assert_eq!(d.count_of(n, Command::ControlMode), 1);
    assert_eq!(d.count_of(n, Command::fan_speed(1000)), 1, "no rejection: {:?}", d.writes(n));
    assert!(!d.banner(Banner::EnclosureRejecting));
}

#[test]
fn mode_lost_while_running_is_repaired_in_same_tick() {
    // the sleep notification was missed: the next 30 s resend is rejected
    let mut d = sim();
    d.advance(5);
    d.enclosure.put_to_sleep();
    d.enclosure.set_case(None);
    let n = d.n();
    d.advance(30);
    assert_eq!(d.enclosure.device_mode(), 3);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Manual));
    assert_eq!(d.writes(n), vec![Command::fan_speed(1000), Command::ControlMode, MANUAL, Command::fan_speed(1000)]);
    // a light rejection repairs the mode too
    d.enclosure.put_to_sleep();
    let n = d.n();
    d.ask(Request::DisplayOff(true));
    assert_eq!(d.enclosure.device_mode(), 3);
    let y = d.writes(n);
    assert_eq!(y[1], Command::ControlMode);
    assert!(y.contains(&Command::LightBrightness(0)));
    assert_eq!(y[y.len() - 2..], [MANUAL, Command::fan_speed(1000)], "the fan is resent in the same step: {y:?}");
}

#[test]
fn release_works_in_mode_0() {
    for i in [Request::Exit, Request::PowerSuspend] {
        let mut d = sim();
        d.advance(5);
        d.enclosure.put_to_sleep();
        let n = d.n();
        d.ask(i);
        assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Auto));
        assert_eq!(d.writes(n), vec![AUTO, Command::ControlMode, AUTO], "the mode is not reverted on exit");
    }
}

#[test]
fn control_mode_is_not_sent_while_released() {
    let mut d = sim();
    d.cause_conflict();
    let n = d.n();
    d.enclosure.put_to_sleep();
    d.enclosure.set_case(Some(44));
    d.advance(100);
    assert_eq!(d.writes(n), vec![]);
    assert_eq!(d.s.summary().case_c, Some(44.0), "reads continue");
}

#[test]
fn case_temperature_is_read_on_connect_and_every_30_s() {
    let mut d = sim();
    d.enclosure.set_case(Some(46));
    d.advance(1);
    assert_eq!(d.s.summary().case_c, Some(46.0));
    assert!(!d.banner(Banner::WaitingForCase));
    assert_eq!(d.enclosure.target_rpm(), Some(1100), "the first target also uses the temperature read");
    assert!(!d.enclosure.sent().contains(&Command::fan_speed(1000)));
    d.enclosure.set_case(Some(49));
    d.advance(29);
    assert_eq!(d.s.summary().case_c, Some(46.0));
    d.advance(1);
    assert_eq!(d.s.summary().case_c, Some(49.0));
    d.case_event(43);
    d.advance(1);
    assert_eq!(d.s.summary().case_c, Some(43.0), "an event updates the same value");
    // an invalid or rejected reading does not break the connection or the value
    d.enclosure.set_case(None);
    d.advance(60);
    assert_eq!(d.s.summary().case_c, Some(43.0));
    assert_eq!(*d.openings.lock().unwrap(), vec![0]);
}

#[test]
fn rejection_rule_holds_when_control_mode_does_not_help() {
    let mut d = sim();
    d.enclosure.set_device_mode(0);
    d.enclosure.write_rejection(true); // `03 00` is rejected too
    d.advance(3600);
    assert!(!d.s.released && d.banner(Banner::EnclosureRejecting) && d.s.summary().connected);
    let k = d.count_of(0, Command::ControlMode);
    assert!((300..=800).contains(&k), "at a limited rate: {k}");
    d.enclosure.write_rejection(false);
    d.advance(11);
    assert_eq!(d.enclosure.fan_mode(), Some(FanMode::Manual));
}
