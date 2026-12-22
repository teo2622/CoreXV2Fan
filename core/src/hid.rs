//! Real hidapi transport: MI_00 commands (feature report), MI_01 events (interrupt).

use crate::frame::REPORT_SIZE;
use crate::device::{DeviceError, HidTransport};
use hidapi::{HidApi, HidDevice};

const VID: u16 = 0x1532;
const PID: u16 = 0x0F51;

struct RealEnclosure {
    command: HidDevice,
    event: Option<HidDevice>,
}

fn io_error(e: hidapi::HidError) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

impl HidTransport for RealEnclosure {
    fn send_feature(&mut self, r: &[u8; REPORT_SIZE]) -> std::io::Result<()> {
        self.command.send_feature_report(r).map_err(io_error)
    }

    fn get_feature(&mut self) -> std::io::Result<Vec<u8>> {
        let mut buffer = [0u8; REPORT_SIZE];
        buffer[0] = 0;
        let n = self.command.get_feature_report(&mut buffer).map_err(io_error)?;
        Ok(buffer[..n.min(REPORT_SIZE)].to_vec())
    }

    fn read_event(&mut self, ms: i32) -> std::io::Result<Option<Vec<u8>>> {
        let Some(event) = self.event.as_ref() else {
            // No event interface: sleep for the wait time and report no event.
            std::thread::sleep(std::time::Duration::from_millis(ms.max(0) as u64));
            return Ok(None);
        };
        let mut buffer = [0u8; 64];
        let n = event.read_timeout(&mut buffer, ms).map_err(io_error)?;
        if n == 0 { Ok(None) } else { Ok(Some(buffer[..n].to_vec())) }
    }
}

/// The enclosure may be reopened every few seconds: the event interface warning is logged once per process.
fn warn_once(message: &str) {
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| log::warn!("{message}"));
}

/// Opens the Core X V2. The command interface (0) is required; if the event interface (1)
/// can't be opened, a warning is logged and it continues without events.
pub fn open_enclosure() -> Result<Box<dyn HidTransport>, DeviceError> {
    let api = HidApi::new().map_err(io_error)?;
    let mut command_path = None;
    let mut event_path = None;
    for d in api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == PID) {
        match d.interface_number() {
            0 => command_path = command_path.or_else(|| Some(d.path().to_owned())),
            1 => event_path = event_path.or_else(|| Some(d.path().to_owned())),
            _ => {}
        }
    }
    let command_path = command_path.ok_or(DeviceError::NotFound)?;
    let command = api.open_path(&command_path).map_err(io_error)?;
    let event = match event_path {
        Some(y) => match api.open_path(&y) {
            Ok(d) => Some(d),
            Err(e) => {
                warn_once(&format!("could not open the event interface: {e}"));
                None
            }
        },
        None => {
            warn_once("event interface not found");
            None
        }
    };
    Ok(Box::new(RealEnclosure { command, event }))
}
