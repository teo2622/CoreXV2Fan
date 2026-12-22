//! Core X V2 command frame and allowlist.
//!
//! Every frame sent to the device is built through `Command`. There is no open way to
//! create a class/command pair outside `Command`; the fan speed is clamped to 300-2800
//! through `Rpm`, so the fan can never be set to stop.

/// Lower limit of the fan speed (rpm). The fan is never set below this.
pub const RPM_MIN: u16 = 300;
/// Upper limit of the fan speed (rpm).
pub const RPM_MAX: u16 = 2800;

/// Report size: 90 bytes + the report ID in front.
pub const REPORT_SIZE: usize = 91;
const FRAME_SIZE: usize = 90;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FanMode {
    Auto = 0,
    Manual = 1,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Effect {
    #[serde(rename = "Sabit")]
    Static = 0,
    #[serde(rename = "Nefes")]
    Breathing = 1,
}

/// Clamped fan speed. The field is private: it is only built by `Command::fan_speed`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rpm(u16);

impl Rpm {
    pub fn value(&self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    SetFanSpeed(Rpm),
    FanMode(FanMode),
    ReadFanSpeed,
    LedOn,
    LightEffect(Effect),
    LightBrightness(u8),
    /// Reads the device mode (reply arg[0]; 0x00 was seen after sleep).
    ReadDeviceMode,
    /// Puts the enclosure in control mode. It has no parameter: only `03 00` can be built.
    ControlMode,
    /// Reads the fan mode (only `device_probe`).
    ReadFanMode,
    /// Reads the case temperature (reply `01 TT`).
    ReadCase,
}

/// The device mode Synapse uses; writes are accepted in this mode.
pub const CONTROL_MODE: u8 = 0x03;

impl Command {
    /// Fan speed command; the speed is clamped to 300-2800.
    pub fn fan_speed(rpm: u16) -> Command {
        Command::SetFanSpeed(Rpm(rpm.clamp(RPM_MIN, RPM_MAX)))
    }

    /// (command class, command ID)
    pub fn class_command(&self) -> (u8, u8) {
        match self {
            Command::SetFanSpeed(_) => (0x0d, 0x01),
            Command::FanMode(_) => (0x0d, 0x02),
            Command::ReadFanSpeed => (0x0d, 0x81),
            Command::LedOn => (0x03, 0x00),
            Command::LightEffect(_) => (0x03, 0x02),
            Command::LightBrightness(_) => (0x03, 0x03),
            Command::ReadDeviceMode => (0x00, 0x84),
            Command::ControlMode => (0x00, 0x04),
            Command::ReadFanMode => (0x0d, 0x82),
            Command::ReadCase => (0x0d, 0x85),
        }
    }

    pub fn arguments(&self) -> Vec<u8> {
        match self {
            Command::SetFanSpeed(r) => {
                let b = r.0.to_be_bytes();
                vec![0x00, 0x06, b[0], b[1]]
            }
            Command::FanMode(m) => vec![0x00, 0x06, *m as u8],
            Command::ReadFanSpeed => vec![0x00, 0x06],
            Command::LedOn => vec![0x00, 0x04, 0x01],
            Command::LightEffect(e) => vec![0x00, 0x04, *e as u8],
            Command::LightBrightness(p) => vec![0x00, 0x04, *p],
            Command::ReadDeviceMode => vec![0x00, 0x00],
            Command::ControlMode => vec![CONTROL_MODE, 0x00],
            Command::ReadFanMode => vec![0x00, 0x06, 0x00, 0x00],
            Command::ReadCase => vec![0x00; 80],
        }
    }

    /// Data sizes from the Synapse captures.
    fn size(&self) -> u8 {
        match self {
            Command::SetFanSpeed(_) | Command::FanMode(_) | Command::ReadFanSpeed => 0x06,
            Command::LedOn | Command::LightEffect(_) | Command::LightBrightness(_) => 0x03,
            Command::ReadDeviceMode | Command::ControlMode => 0x02,
            Command::ReadFanMode => 0x04,
            Command::ReadCase => 0x50,
        }
    }
}

/// 91-byte report: byte 0 = report ID (0), then the 90-byte frame.
/// CRC = XOR of frame bytes 2..87 (frame[88]).
pub fn build_report(k: &Command, tid: u8) -> [u8; REPORT_SIZE] {
    let mut r = [0u8; REPORT_SIZE];
    let (class, command) = k.class_command();
    let arg = k.arguments();
    r[2] = tid;
    r[6] = k.size();
    r[7] = class;
    r[8] = command;
    r[9..9 + arg.len()].copy_from_slice(&arg);
    r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
    r
}

#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    Request,
    Busy,
    Success,
    Failed,
    Timeout,
    Unsupported,
    Unknown(u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Reply {
    pub status: Status,
    pub tid: u8,
    pub class: u8,
    pub command: u8,
    pub arg: Vec<u8>,
}

/// Parses a device reply. If it is 91 bytes, the first byte (report ID) is dropped;
/// `None` if it is shorter than 90 bytes.
pub fn parse_reply(b: &[u8]) -> Option<Reply> {
    let b = if b.len() >= REPORT_SIZE { &b[1..] } else { b };
    if b.len() < FRAME_SIZE {
        return None;
    }
    let status = match b[0] {
        0x00 => Status::Request,
        0x01 => Status::Busy,
        0x02 => Status::Success,
        0x03 => Status::Failed,
        0x04 => Status::Timeout,
        0x05 => Status::Unsupported,
        x => Status::Unknown(x),
    };
    let size = (b[5] as usize).min(FRAME_SIZE - 8);
    Some(Reply {
        status,
        tid: b[1],
        class: b[6],
        command: b[7],
        arg: b[8..8 + size].to_vec(),
    })
}

/// Reply to `Command::ReadCase`: only `01 TT` with TT 1-100 is accepted.
pub fn parse_case_reply(arg: &[u8]) -> Option<u8> {
    match arg {
        [0x01, t @ 1..=100] => Some(*t),
        _ => None,
    }
}

/// Case temperature event: `05 47 TT` -> `Some(TT)`.
pub fn parse_case_event(b: &[u8]) -> Option<u8> {
    match b {
        [0x05, 0x47, t, ..] => Some(*t),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_1300_bytes() {
        let r = build_report(&Command::fan_speed(1300), 0x0a);
        assert_eq!(&r[1..12], &[0x00, 0x0a, 0, 0, 0, 0x06, 0x0d, 0x01, 0x00, 0x06, 0x05]);
        assert_eq!(r[12], 0x14);
        assert_eq!(r[89], 0x1d);
        assert_eq!(r[90], 0);
    }
    #[test]
    fn mode_manual_crc() {
        assert_eq!(build_report(&Command::FanMode(FanMode::Manual), 0)[89], 0x0e);
    }
    #[test]
    fn brightness_50_crc() {
        let r = build_report(&Command::LightBrightness(0x80), 0);
        assert_eq!(&r[6..12], &[0x03, 0x03, 0x03, 0x00, 0x04, 0x80]);
        assert_eq!(r[89], 0x87);
    }
    #[test]
    fn fan_speed_is_clamped() {
        assert_eq!(Command::fan_speed(0).arguments(), vec![0, 6, 0x01, 0x2c]); // 300
        assert_eq!(Command::fan_speed(9000).arguments(), vec![0, 6, 0x0a, 0xf0]); // 2800
    }
    #[test]
    fn read_fan_reply() {
        let mut b = [0u8; 90];
        b[0] = 0x02;
        b[1] = 0x0c;
        b[5] = 4;
        b[6] = 0x0d;
        b[7] = 0x81;
        b[8..12].copy_from_slice(&[0, 6, 0x04, 0x4c]);
        let c = parse_reply(&b).unwrap();
        assert!(matches!(c.status, Status::Success));
        assert_eq!((c.tid, c.class, c.command), (0x0c, 0x0d, 0x81));
        assert_eq!(&c.arg[2..4], &[0x04, 0x4c]);
    }
    #[test]
    fn case_event() {
        assert_eq!(parse_case_event(&[0x05, 0x47, 0x28, 0, 0]), Some(40));
        assert_eq!(parse_case_event(&[0x05, 0x48, 0x28]), None);
    }
    #[test]
    fn led_on_is_only_01() {
        assert_eq!(Command::LedOn.arguments(), vec![0x00, 0x04, 0x01]);
    }

    /// The four frames in `captures/6_synapse_startup.pcapng`, byte by byte (CRC as captured).
    #[test]
    fn synapse_startup_frames() {
        let frame = |head: &[u8], crc: u8| {
            let mut c = [0u8; 90];
            c[..head.len()].copy_from_slice(head);
            c[88] = crc;
            c
        };
        for (k, tid, expected) in [
            (Command::ReadDeviceMode, 0x01, frame(&[0, 0x01, 0, 0, 0, 0x02, 0x00, 0x84, 0x00, 0x00], 0x86)),
            (Command::ControlMode, 0x02, frame(&[0, 0x02, 0, 0, 0, 0x02, 0x00, 0x04, 0x03, 0x00], 0x05)),
            (Command::ReadFanMode, 0x0a, frame(&[0, 0x0a, 0, 0, 0, 0x04, 0x0d, 0x82, 0x00, 0x06], 0x8d)),
            (Command::ReadCase, 0x0d, frame(&[0, 0x0d, 0, 0, 0, 0x50, 0x0d, 0x85], 0xd8)),
        ] {
            let r = build_report(&k, tid);
            assert_eq!(r[0], 0);
            assert_eq!(&r[1..], &expected[..], "{k:?}");
        }
    }

    #[test]
    fn case_reply_only_01_and_1_to_100() {
        assert_eq!(parse_case_reply(&[0x01, 0x29]), Some(41));
        assert_eq!(parse_case_reply(&[0x01, 100]), Some(100));
        for bad in [&[0x01, 0][..], &[0x01, 101], &[0x00, 0x29], &[0x01], &[], &[0x01, 0x29, 0x00]] {
            assert_eq!(parse_case_reply(bad), None, "{bad:?}");
        }
    }
}
