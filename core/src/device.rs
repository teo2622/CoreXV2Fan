//! Device layer: send a command, match the reply by tid/class/command, retry while busy.
//!
//! Only a `Command` can be sent from outside; there is no way to send raw bytes.

use crate::frame::{
    Reply, Status, CONTROL_MODE, Command, REPORT_SIZE, parse_reply, parse_case_reply, parse_case_event, build_report,
};
use std::time::Duration;

/// Waiting for the real enclosure; in unit tests the fake one does not wait (hours are tested fast).
pub(crate) fn pause(d: Duration) {
    if !cfg!(test) {
        std::thread::sleep(d);
    }
}

/// Time to wait after sending before the reply is read.
const AFTER_SEND: Duration = Duration::from_millis(10);
/// Time between re-reads after a foreign reply.
const REREAD_PAUSE: Duration = Duration::from_millis(20);
/// If the reply does not match, the same command is sent at most this many more times (new tid).
const MISMATCH_RETRIES: usize = 2;
/// Maximum number of reads for one send (including waiting while busy).
const MAX_READS: usize = 25;
/// Maximum number of foreign replies that are skipped.
const MAX_FOREIGN: usize = 3;
/// The transaction ID cycles through 0x00-0x1E.
const TID_LAST: u8 = 0x1e;

/// Device transport layer (real hidapi or fake).
pub trait HidTransport: Send {
    fn send_feature(&mut self, r: &[u8; REPORT_SIZE]) -> std::io::Result<()>;
    fn get_feature(&mut self) -> std::io::Result<Vec<u8>>;
    fn read_event(&mut self, ms: i32) -> std::io::Result<Option<Vec<u8>>>;
}

#[derive(thiserror::Error, Debug)]
pub enum DeviceError {
    /// The device's raw status byte (0x01 busy until the end, 0x03 failed, ...).
    #[error("device status error 0x{0:02x}")]
    Status(u8),
    #[error("reply did not match")]
    Mismatch,
    #[error("transport error: {0}")]
    Transport(#[from] std::io::Error),
    #[error("device not found")]
    NotFound,
}

impl DeviceError {
    /// The enclosure explicitly refused the command (0x03 failed, 0x04 timeout, 0x05 not supported).
    pub fn rejected(&self) -> bool {
        matches!(self, DeviceError::Status(3..=5))
    }

    /// The enclosure can't be reached (unplugged or stale handle). Rejecting a command
    /// (status byte) is not a lost connection: reads may keep working.
    pub fn lost(&self) -> bool {
        matches!(self, DeviceError::Transport(_) | DeviceError::NotFound)
    }
}

fn status_byte(d: &Status) -> u8 {
    match d {
        Status::Request => 0x00,
        Status::Busy => 0x01,
        Status::Success => 0x02,
        Status::Failed => 0x03,
        Status::Timeout => 0x04,
        Status::Unsupported => 0x05,
        Status::Unknown(x) => *x,
    }
}

/// Wait after a mismatched reply, 50-150 ms: it varies with `seed`, so that we don't stay
/// in step with another program (Synapse) talking at the same moment.
fn retry_pause(seed: u32) -> Duration {
    Duration::from_millis(50 + u64::from(seed % 101))
}

fn seed() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_micros())
}

pub struct Device {
    transport: Box<dyn HidTransport>,
    next_tid: u8,
    collision: bool,
    /// The last device mode read; `None` if it could not be read (for the log).
    last_mode: Option<u8>,
}

impl Device {
    pub fn new(t: Box<dyn HidTransport>) -> Self {
        Device { transport: t, next_tid: 0, collision: false, last_mode: None }
    }

    fn take_tid(&mut self) -> u8 {
        let t = self.next_tid;
        self.next_tid = if t >= TID_LAST { 0 } else { t + 1 };
        t
    }

    /// Has a reply mismatched since the last call (another program is talking at the same time)?
    pub fn take_collision(&mut self) -> bool {
        std::mem::take(&mut self.collision)
    }

    /// Sends the command and reads the reply. If the reply does not match, the same command is
    /// sent up to `MISMATCH_RETRIES` more times with a new tid; other errors return at once.
    pub fn send(&mut self, k: Command) -> Result<Reply, DeviceError> {
        for _ in 0..MISMATCH_RETRIES {
            match self.send_once(k) {
                Err(DeviceError::Mismatch) => pause(retry_pause(seed())),
                result => return result,
            }
        }
        self.send_once(k)
    }

    /// Sends the command once (single tid) and reads the reply. No resending.
    ///
    /// The first read is after 10 ms, the next ones 20 ms apart; at most 25 reads in total
    /// for one send. For each read: if the reply does not match by tid/class/command
    /// it counts as foreign (at most 3 foreign replies are skipped, the fourth is a
    /// `Mismatch`); if the matching reply is busy (0x01), the next read follows;
    /// if it is still busy after 25 reads, `Status(1)`. The caller logs the error.
    pub fn send_once(&mut self, k: Command) -> Result<Reply, DeviceError> {
        let (class, command) = k.class_command();
        let tid = self.take_tid();
        self.transport.send_feature(&build_report(&k, tid))?;
        pause(AFTER_SEND);
        let mut foreign = 0;
        for reading in 0..MAX_READS {
            if reading > 0 {
                pause(REREAD_PAUSE);
            }
            let raw = self.transport.get_feature()?;
            let reply = match parse_reply(&raw) {
                Some(c) if (c.tid, c.class, c.command) == (tid, class, command) => c,
                _ => {
                    foreign += 1;
                    if foreign > MAX_FOREIGN {
                        log::trace!("reply did not match class=0x{class:02x} command=0x{command:02x}");
                        self.collision = true;
                        return Err(DeviceError::Mismatch);
                    }
                    continue;
                }
            };
            match reply.status {
                Status::Success => return Ok(reply),
                Status::Busy => continue,
                ref d => {
                    let b = status_byte(d);
                    log::trace!("command failed class=0x{class:02x} command=0x{command:02x} status=0x{b:02x}");
                    return Err(DeviceError::Status(b));
                }
            }
        }
        log::trace!("command failed class=0x{class:02x} command=0x{command:02x} status=0x01");
        Err(DeviceError::Status(0x01))
    }

    /// Reads the fan speed (0x0D/0x81).
    pub fn read_fan(&mut self) -> Result<u16, DeviceError> {
        let c = self.send(Command::ReadFanSpeed)?;
        match c.arg.get(2..4) {
            Some(&[h, l]) => Ok(u16::from_be_bytes([h, l])),
            _ => Err(DeviceError::Mismatch),
        }
    }

    /// Reads the device mode (0x00/0x84): 0x03 = control mode.
    pub fn read_device_mode(&mut self) -> Result<u8, DeviceError> {
        self.send(Command::ReadDeviceMode)?.arg.first().copied().ok_or(DeviceError::Mismatch)
    }

    /// Puts the enclosure in control mode if it isn't (or if the mode can't be read): in any other
    /// mode it rejects all writes with 0x03. `true` if the mode was changed.
    pub fn ensure_control_mode(&mut self) -> Result<bool, DeviceError> {
        let read_value = self.read_device_mode();
        self.last_mode = read_value.as_ref().ok().copied();
        match read_value {
            Ok(CONTROL_MODE) => return Ok(false),
            Ok(m) => log::trace!("device mode 0x{m:02x}; switching to control mode"),
            Err(e) if e.lost() => return Err(e),
            Err(e) => log::trace!("could not read the device mode ({e}); switching to control mode"),
        }
        self.send(Command::ControlMode)?;
        Ok(true)
    }

    pub fn last_mode(&self) -> Option<u8> {
        self.last_mode
    }

    /// Reads the fan mode (0x0D/0x82): 0x00 = Auto, 0x01 = Manual.
    pub fn read_fan_mode(&mut self) -> Result<u8, DeviceError> {
        self.send(Command::ReadFanMode)?.arg.get(2).copied().ok_or(DeviceError::Mismatch)
    }

    /// Reads the case temperature (0x0D/0x85); `None` if the reply is not in the expected form.
    pub fn read_case(&mut self) -> Result<Option<u8>, DeviceError> {
        Ok(parse_case_reply(&self.send(Command::ReadCase)?.arg))
    }

    /// Waits for a case temperature event (`05 47 TT`); `None` if there is none or it is another event.
    pub fn wait_case_event(&mut self, ms: i32) -> Result<Option<u8>, DeviceError> {
        Ok(self.transport.read_event(ms)?.and_then(|b| parse_case_event(&b)))
    }
}

/// Fake enclosure: replies like the real one. For tests and the `fake` feature.
/// `FakeEnclosure` can be cloned; clones share the same state. Box one clone for the
/// `Device` and keep the other for the test.
#[cfg(any(test, feature = "fake"))]
pub mod fake {
    use super::HidTransport;
    use crate::frame::{Reply, Effect, FanMode, CONTROL_MODE, Command, REPORT_SIZE};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, MutexGuard};

    #[derive(Default)]
    struct Inner {
        sent: Vec<Command>,
        tids: Vec<u8>,
        mode: Option<FanMode>,
        target: Option<u16>,
        rpm: u16,
        pending: VecDeque<Vec<u8>>,
        foreign: VecDeque<Vec<u8>>,
        force: Option<(u8, u32)>,
        busy_reads: u32,
        lost: bool,
        events: VecDeque<Vec<u8>>,
        device_mode: u8,
        rejection: Option<fn(&Command) -> bool>,
        mismatched: u32,
        case: Option<u8>,
    }

    #[derive(Clone, Default)]
    pub struct FakeEnclosure(Arc<Mutex<Inner>>);

    fn io_error() -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::BrokenPipe, "fake enclosure disconnected")
    }

    fn reply_bytes(status: u8, tid: u8, class: u8, command: u8, arg: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; REPORT_SIZE];
        r[1] = status;
        r[2] = tid;
        r[6] = arg.len() as u8;
        r[7] = class;
        r[8] = command;
        r[9..9 + arg.len()].copy_from_slice(arg);
        r
    }

    impl FakeEnclosure {
        /// Starts in control mode (0x03); see `set_device_mode`.
        pub fn new() -> Self {
            let k = Self::default();
            k.set_device_mode(CONTROL_MODE);
            k
        }
        /// Outside control mode the enclosure rejects all writes with 0x03; reads work.
        pub fn set_device_mode(&self, m: u8) {
            self.inner().device_mode = m;
        }
        pub fn device_mode(&self) -> u8 {
            self.inner().device_mode
        }
        /// The computer slept: the device mode drops to 0 (seen on the real enclosure).
        pub fn put_to_sleep(&self) {
            self.set_device_mode(0x00);
        }
        /// Writes that meet the condition get 0x03 whatever the device mode (`None`: no rejection).
        pub fn reject(&self, condition: Option<fn(&Command) -> bool>) {
            self.inner().rejection = condition;
        }
        /// All writes (including control mode) get 0x03; reads work.
        pub fn write_rejection(&self, yes: bool) {
            self.reject(if yes { Some(|_| true) } else { None });
        }
        /// The replies to the next `n` commands carry another tid (the command still takes effect).
        pub fn mismatched_times(&self, n: u32) {
            self.inner().mismatched = n;
        }
        /// Value of the 0x0D/0x85 read; `None`: invalid reply (`00 00`).
        pub fn set_case(&self, t: Option<u8>) {
            self.inner().case = t;
        }
        fn inner(&self) -> MutexGuard<'_, Inner> {
            self.0.lock().unwrap()
        }
        pub fn sent(&self) -> Vec<Command> {
            self.inner().sent.clone()
        }
        pub fn tids(&self) -> Vec<u8> {
            self.inner().tids.clone()
        }
        pub fn fan_mode(&self) -> Option<FanMode> {
            self.inner().mode
        }
        pub fn target_rpm(&self) -> Option<u16> {
            self.inner().target
        }
        /// The speed returned by the 0x81 read.
        pub fn set_rpm(&self, rpm: u16) {
            self.inner().rpm = rpm;
        }
        /// A foreign reply that arrives on the next read (its tid/class/command may not match).
        pub fn add_foreign_reply(&self, c: Reply) {
            let d = super::status_byte(&c.status);
            self.inner().foreign.push_back(reply_bytes(d, c.tid, c.class, c.command, &c.arg));
        }
        /// All following replies carry this status. For 0x01 (busy), reads
        /// return busy forever.
        pub fn force_status(&self, d: u8) {
            self.force_status_times(d, u32::MAX);
        }
        /// 0x01: the next `n` READS return busy (same transaction, no resend
        /// needed; like the real enclosure). Other statuses: the replies to the next `n`
        /// commands carry this status.
        pub fn force_status_times(&self, d: u8, n: u32) {
            let mut inner = self.inner();
            if d == 0x01 {
                inner.busy_reads = n;
            } else {
                inner.force = Some((d, n));
            }
        }
        /// From now on every transport call returns an io error.
        pub fn disconnect(&self) {
            self.inner().lost = true;
        }
        pub fn add_event(&self, b: Vec<u8>) {
            self.inner().events.push_back(b);
        }
    }

    impl HidTransport for FakeEnclosure {
        fn send_feature(&mut self, r: &[u8; REPORT_SIZE]) -> std::io::Result<()> {
            let mut inner = self.inner();
            if inner.lost {
                return Err(io_error());
            }
            let (tid, size, class, command) = (r[2], r[6] as usize, r[7], r[8]);
            let arg = &r[9..9 + size];
            let k = match (class, command) {
                (0x0d, 0x01) => Command::fan_speed(u16::from_be_bytes([arg[2], arg[3]])),
                (0x0d, 0x02) => Command::FanMode(if arg[2] == 0 { FanMode::Auto } else { FanMode::Manual }),
                (0x0d, 0x81) => Command::ReadFanSpeed,
                (0x03, 0x00) => Command::LedOn,
                (0x03, 0x02) => Command::LightEffect(if arg[2] == 0 { Effect::Static } else { Effect::Breathing }),
                (0x03, 0x03) => Command::LightBrightness(arg[2]),
                (0x00, 0x84) => Command::ReadDeviceMode,
                (0x00, 0x04) => {
                    assert_eq!(arg, [CONTROL_MODE, 0x00], "fake enclosure: another device mode was requested");
                    Command::ControlMode
                }
                (0x0d, 0x82) => Command::ReadFanMode,
                (0x0d, 0x85) => Command::ReadCase,
                _ => panic!("fake enclosure: command not on the allowlist {class:#04x}/{command:#04x}"),
            };
            inner.sent.push(k);
            inner.tids.push(tid);
            let mut status = 0x02;
            let writing = command & 0x80 == 0;
            let mode_rejection = inner.device_mode != CONTROL_MODE && k != Command::ControlMode;
            if writing && (mode_rejection || inner.rejection.is_some_and(|f| f(&k))) {
                status = 0x03;
            }
            if let Some((d, n)) = inner.force {
                status = d;
                inner.force = if n <= 1 { None } else { Some((d, n.saturating_sub(1))) };
            }
            let reply_args: Vec<u8> = match k {
                Command::ReadFanSpeed => {
                    let b = inner.rpm.to_be_bytes();
                    vec![0x00, 0x06, b[0], b[1]]
                }
                Command::ReadDeviceMode => vec![inner.device_mode],
                Command::ReadFanMode => vec![0x00, 0x06, inner.mode.map_or(0, |m| m as u8)],
                Command::ReadCase => inner.case.map_or(vec![0x00, 0x00], |t| vec![0x01, t]),
                _ => arg.to_vec(),
            };
            if status == 0x02 {
                match k {
                    Command::FanMode(m) => inner.mode = Some(m),
                    Command::SetFanSpeed(h) => inner.target = Some(h.value()),
                    Command::ControlMode => inner.device_mode = CONTROL_MODE,
                    _ => {}
                }
            }
            let mut reply_tid = tid;
            if inner.mismatched > 0 {
                inner.mismatched -= 1;
                reply_tid ^= 0x40;
            }
            inner.pending.push_back(reply_bytes(status, reply_tid, class, command, &reply_args));
            Ok(())
        }

        fn get_feature(&mut self) -> std::io::Result<Vec<u8>> {
            let mut inner = self.inner();
            if inner.lost {
                return Err(io_error());
            }
            if let Some(y) = inner.foreign.pop_front() {
                return Ok(y);
            }
            if inner.busy_reads > 0 && !inner.pending.is_empty() {
                if inner.busy_reads != u32::MAX {
                    inner.busy_reads -= 1;
                }
                let mut m = inner.pending[0].clone();
                m[1] = 0x01;
                return Ok(m);
            }
            Ok(inner.pending.pop_front().unwrap_or_else(|| vec![0u8; REPORT_SIZE]))
        }

        fn read_event(&mut self, _ms: i32) -> std::io::Result<Option<Vec<u8>>> {
            let mut inner = self.inner();
            if inner.lost {
                return Err(io_error());
            }
            Ok(inner.events.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeEnclosure;
    use super::*;
    use crate::frame::{Reply, Status, FanMode, Command};

    fn setup() -> (Device, FakeEnclosure) {
        let enclosure = FakeEnclosure::new();
        (Device::new(Box::new(enclosure.clone())), enclosure)
    }

    #[test]
    fn successful_reply_is_returned() {
        let (mut c, enclosure) = setup();
        let reply = c.send(Command::FanMode(FanMode::Manual)).unwrap();
        assert_eq!(reply.status, Status::Success);
        assert_eq!(enclosure.sent(), vec![Command::FanMode(FanMode::Manual)]);
    }

    #[test]
    fn foreign_reply_is_skipped() {
        let (mut c, enclosure) = setup();
        enclosure.add_foreign_reply(Reply { status: Status::Success, tid: 0x0c, class: 0x0d, command: 0x81, arg: vec![0, 6, 0x04, 0x4c] });
        assert!(c.send(Command::fan_speed(1000)).is_ok());
        assert_eq!(enclosure.sent().len(), 1);
    }

    #[test]
    fn four_foreign_replies_are_a_mismatch() {
        let (mut c, enclosure) = setup();
        // each send gives up after 4 foreign replies; 3 sends
        for _ in 0..12 {
            enclosure.add_foreign_reply(Reply { status: Status::Success, tid: 0x0c, class: 0x0d, command: 0x81, arg: vec![0, 6, 0x04, 0x4c] });
        }
        let h = c.send(Command::fan_speed(1000)).unwrap_err();
        assert!(matches!(h, DeviceError::Mismatch));
        assert!(!h.lost() && !h.rejected());
    }

    #[test]
    fn busy_then_success() {
        let (mut c, enclosure) = setup();
        enclosure.force_status_times(0x01, 3);
        assert!(c.send(Command::fan_speed(1000)).is_ok());
        assert_eq!(enclosure.sent().len(), 1);
    }

    #[test]
    fn disconnected_enclosure_is_transport_error() {
        let (mut c, enclosure) = setup();
        enclosure.disconnect();
        let h = c.send(Command::fan_speed(1000)).unwrap_err();
        assert!(matches!(h, DeviceError::Transport(_)));
        assert!(h.lost() && !h.rejected());
    }

    #[test]
    fn endless_busy_is_status_1() {
        let (mut c, enclosure) = setup();
        enclosure.force_status_times(0x01, 30);
        let h = c.send(Command::fan_speed(1000)).unwrap_err();
        assert!(matches!(h, DeviceError::Status(1)));
        assert!(!h.lost() && !h.rejected());
        assert_eq!(enclosure.sent().len(), 1);
    }

    #[test]
    fn same_tid_with_other_command_is_rejected() {
        let (mut c, enclosure) = setup();
        // single send, its tid is 0; same tid, other command (0x0d/0x02)
        for _ in 0..4 {
            enclosure.add_foreign_reply(Reply { status: Status::Success, tid: 0, class: 0x0d, command: 0x02, arg: vec![0, 6, 1] });
        }
        let h = c.send_once(Command::fan_speed(1000)).unwrap_err();
        assert!(matches!(h, DeviceError::Mismatch));
    }

    #[test]
    fn status_03_counts_as_rejection() {
        let (mut c, enclosure) = setup();
        enclosure.force_status(0x03);
        let h = c.send(Command::fan_speed(1000)).unwrap_err();
        assert!(matches!(h, DeviceError::Status(3)));
        assert!(h.rejected() && !h.lost());
    }

    #[test]
    fn tid_wraps_to_0_after_0x1e() {
        let (mut c, enclosure) = setup();
        for _ in 0..32 {
            c.send(Command::FanMode(FanMode::Manual)).unwrap();
        }
        let t = enclosure.tids();
        assert_eq!(t[0x1e], 0x1e);
        assert_eq!(t[0x1f], 0x00);
    }

    #[test]
    fn read_fan_rpm() {
        let (mut c, enclosure) = setup();
        enclosure.set_rpm(1100);
        assert_eq!(c.read_fan().unwrap(), 1100);
    }

    #[test]
    fn wait_case_event_40() {
        let (mut c, enclosure) = setup();
        enclosure.add_event(vec![0x05, 0x47, 0x28, 0, 0]);
        assert_eq!(c.wait_case_event(10).unwrap(), Some(40));
        assert_eq!(c.wait_case_event(10).unwrap(), None);
    }

    #[test]
    fn mismatched_reply_is_resent_twice_with_new_tid() {
        let (mut c, enclosure) = setup();
        enclosure.mismatched_times(2);
        assert!(c.send(Command::fan_speed(1000)).is_ok());
        assert_eq!(enclosure.sent(), vec![Command::fan_speed(1000); 3]);
        assert_eq!(enclosure.tids(), vec![0, 1, 2]);
        assert!(c.take_collision(), "the tick phase should shift");
        assert!(!c.take_collision());
        enclosure.mismatched_times(3);
        assert!(matches!(c.send(Command::fan_speed(1000)), Err(DeviceError::Mismatch)));
        assert_eq!(enclosure.sent().len(), 6);
    }

    #[test]
    fn rejected_command_returns_at_once() {
        let (mut c, enclosure) = setup();
        enclosure.force_status(0x03);
        let h = c.send(Command::fan_speed(1000)).unwrap_err();
        assert!(!h.lost(), "a rejection is not a lost connection");
        assert_eq!(enclosure.sent().len(), 1);
    }

    #[test]
    fn retry_pause_is_50_to_150_ms() {
        for t in [0, 1, 50, 100, 101, 999_999] {
            let ms = retry_pause(t).as_millis();
            assert!((50..=150).contains(&ms), "{t}: {ms}");
        }
        assert_ne!(retry_pause(3), retry_pause(40));
    }

    #[test]
    fn control_mode_only_when_needed() {
        let (mut c, enclosure) = setup();
        assert!(!c.ensure_control_mode().unwrap());
        assert_eq!(enclosure.sent(), vec![Command::ReadDeviceMode]);
        enclosure.put_to_sleep();
        assert!(matches!(c.send(Command::fan_speed(1000)), Err(DeviceError::Status(3))));
        assert_eq!(c.read_fan().unwrap(), 0, "reads work in mode 0");
        assert!(c.ensure_control_mode().unwrap());
        assert_eq!(enclosure.device_mode(), 0x03);
        assert!(c.send(Command::fan_speed(1000)).is_ok());
    }

    #[test]
    fn unreadable_mode_still_sends_control_mode() {
        let (mut c, enclosure) = setup();
        enclosure.force_status_times(0x05, 1);
        assert!(c.ensure_control_mode().unwrap());
        assert_eq!(enclosure.sent(), vec![Command::ReadDeviceMode, Command::ControlMode]);
    }

    #[test]
    fn fan_mode_and_case_reading() {
        let (mut c, enclosure) = setup();
        c.send(Command::FanMode(FanMode::Manual)).unwrap();
        assert_eq!(c.read_fan_mode().unwrap(), 1);
        assert_eq!(c.read_case().unwrap(), None);
        enclosure.set_case(Some(41));
        assert_eq!(c.read_case().unwrap(), Some(41));
    }
}
