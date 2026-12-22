//! Hardware test tool. Talks to the device only through `Command`.
//! Usage: read | control | mode auto|manual | speed <300-1800> | light <0-100> static|breathing | listen <s> | gpu
//! `gpu` only reads the graphics card; it does not open the enclosure.

use corexv2fan_core::frame::{Effect, FanMode, Command};
use corexv2fan_core::device::{Device, DeviceError};
use corexv2fan_core::gpu::find_gpus;
use corexv2fan_core::hid::open_enclosure;
use std::time::{Duration, Instant};

const USAGE: &str = "Usage:\n  device_probe read\n  device_probe control\n  device_probe mode auto|manual\n  device_probe speed <300-1800>\n  device_probe light <0-100> static|breathing\n  device_probe listen <seconds>\n  device_probe gpu";

enum Action {
    Read,
    /// Put the enclosure in control mode (0x00/0x04 `03 00`).
    Control,
    Mode(FanMode),
    Speed(u16),
    Light(u8, Effect),
    Listen(u64),
}

fn split(a: &[String]) -> Result<Action, String> {
    let s: Vec<&str> = a.iter().map(String::as_str).collect();
    match s.as_slice() {
        ["read"] => Ok(Action::Read),
        ["control"] => Ok(Action::Control),
        ["mode", "auto"] => Ok(Action::Mode(FanMode::Auto)),
        ["mode", "manual"] => Ok(Action::Mode(FanMode::Manual)),
        ["mode", _] => Err("mode can only be 'auto' or 'manual'.".into()),
        ["speed", v] => {
            let r: u16 = v.parse().map_err(|_| "speed must be a number.".to_string())?;
            if (300..=1800).contains(&r) {
                Ok(Action::Speed(r))
            } else {
                Err("speed must be in the range 300–1800 rpm.".into())
            }
        }
        ["light", p, e] => {
            let p: u8 = p.parse().map_err(|_| "the light percentage must be 0–100.".to_string())?;
            if p > 100 {
                return Err("the light percentage must be 0–100.".into());
            }
            let e = match *e {
                "static" => Effect::Static,
                "breathing" => Effect::Breathing,
                _ => return Err("effect must be 'static' or 'breathing'.".into()),
            };
            Ok(Action::Light(p, e))
        }
        ["listen", n] => Ok(Action::Listen(n.parse().map_err(|_| "the time must be a number of seconds.".to_string())?)),
        _ => Err(USAGE.into()),
    }
}

fn run_ticks(action: Action) -> Result<(), DeviceError> {
    let mut c = Device::new(open_enclosure()?);
    match action {
        Action::Read => {
            let rpm = c.read_fan()?;
            println!("status=0x02 rpm={rpm}");
            // If one is not supported, the others are still printed.
            match c.read_device_mode() {
                Ok(m) => println!("device_mode=0x{m:02x}"),
                Err(e) => println!("could not read device_mode: {e}"),
            }
            match c.read_fan_mode() {
                Ok(m) => println!("fan_mode=0x{m:02x}"),
                Err(e) => println!("could not read fan_mode: {e}"),
            }
            match c.read_case() {
                Ok(Some(t)) => println!("case={t}"),
                Ok(None) => println!("case: invalid reply"),
                Err(e) => println!("could not read case: {e}"),
            }
        }
        Action::Control => {
            c.send(Command::ControlMode)?;
            println!("status=0x02");
        }
        Action::Mode(m) => {
            c.send(Command::FanMode(m))?;
            println!("status=0x02");
        }
        Action::Speed(r) => {
            c.send(Command::fan_speed(r))?;
            println!("status=0x02");
        }
        Action::Light(p, e) => {
            c.send(Command::LedOn)?;
            c.send(Command::LightEffect(e))?;
            c.send(Command::LightBrightness(((p as u16 * 255 + 50) / 100) as u8))?;
            println!("status=0x02");
        }
        Action::Listen(secs) => {
            let end = Instant::now() + Duration::from_secs(secs);
            while let Some(remaining) = end.checked_duration_since(Instant::now()) {
                let ms = remaining.as_millis().min(500) as i32;
                if let Some(t) = c.wait_case_event(ms.max(1))? {
                    println!("case={t}");
                }
            }
        }
    }
    Ok(())
}

/// Reads the selected GPU once and prints one line. Does not touch the enclosure.
fn print_gpu() -> i32 {
    let mut g = find_gpus();
    if g.names().is_empty() {
        eprintln!("No GPU found.");
        return 1;
    }
    match g.read() {
        Some(o) => {
            println!("{}", o.summary_line());
            0
        }
        None => {
            eprintln!("Could not read the GPU.");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["gpu"] {
        std::process::exit(print_gpu());
    }
    let action = match split(&args) {
        Ok(i) => i,
        Err(m) => {
            eprintln!("{m}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run_ticks(action) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
