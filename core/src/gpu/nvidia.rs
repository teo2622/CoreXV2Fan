//! NVIDIA GPU readings (NVML, `nvml-wrapper`; nvml.dll is loaded from System32 at run time).
//! NVML does not report hot spot, memory temperature or voltage: those are `None`.

use super::{Candidate, GpuReading, ErrorLog, Source};
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}

/// Full path of `<System32>\nvml.dll` (never a fake DLL from the working directory).
fn nvml_path() -> Option<PathBuf> {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable and its size is given correctly in characters.
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buffer[..n])).join("nvml.dll"))
}

/// NVIDIA GPU source; NVML device indexes are from the last scan.
pub(crate) struct NvidiaSource {
    /// `None` if it could not be opened in a rescan; the next scan tries again.
    nvml: Option<Nvml>,
    indexes: Vec<u32>,
    /// NVML was just opened; the first scan does not restart it.
    fresh: bool,
    errors: ErrorLog,
}

fn open_nvml() -> Result<Nvml, String> {
    let path = nvml_path().ok_or("could not find the System32 folder")?;
    // Without an NVIDIA driver, loading the DLL is not even tried.
    if !path.exists() {
        return Err("no nvml.dll".into());
    }
    Nvml::builder().lib_path(path.as_os_str()).init().map_err(|e| format!("could not open NVML: {e}"))
}

impl NvidiaSource {
    /// Opens NVML. Succeeds even without an NVIDIA GPU; an error if there is no NVML.
    pub(crate) fn new() -> Result<Self, String> {
        Ok(NvidiaSource { nvml: Some(open_nvml()?), indexes: Vec::new(), fresh: true, errors: ErrorLog::default() })
    }

    fn list(&mut self, errors: &mut Vec<String>) -> Result<Vec<Candidate>, String> {
        self.indexes.clear();
        if !std::mem::take(&mut self.fresh) {
            // NVML sees a replugged card only after it is restarted. Initialization is counted:
            // the old one is closed first, otherwise opening again changes nothing.
            self.nvml = None;
            self.nvml = Some(open_nvml()?);
        }
        let Some(nvml) = &self.nvml else { return Ok(Vec::new()) };
        let number = nvml.device_count().map_err(|e| format!("could not read the NVML device count: {e}"))?;
        let mut candidates = Vec::new();
        for i in 0..number {
            match nvml.device_by_index(i) {
                Ok(d) => {
                    self.indexes.push(i);
                    // Every NVIDIA card NVML sees counts as external.
                    candidates.push(Candidate { name: d.name().unwrap_or_else(|_| format!("NVIDIA GPU {i}")), external: true });
                }
                Err(e) => errors.push(format!("could not open NVML device {i}: {e}")),
            }
        }
        Ok(candidates)
    }
}

impl Source for NvidiaSource {
    fn scan(&mut self) -> Vec<Candidate> {
        let mut errors = Vec::new();
        let candidates = self.list(&mut errors).unwrap_or_else(|e| {
            errors.push(e);
            Vec::new()
        });
        self.errors.scanning(errors);
        candidates
    }

    fn read(&mut self, gpu_index: usize) -> Option<GpuReading> {
        let d = self.nvml.as_ref()?.device_by_index(*self.indexes.get(gpu_index)?).ok()?;
        let o = GpuReading {
            name: String::new(),
            core_c: d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32),
            hotspot_c: None,
            memory_c: None,
            power_w: d.power_usage().ok().map(|mw| mw as f32 / 1000.0),
            voltage_v: None,
            clock_mhz: d.clock_info(Clock::Graphics).ok().map(|m| m as f32),
            load_percent: d.utilization_rates().ok().map(|u| u.gpu as f32),
        };
        // If no sensor could be read there is no reading (CombinedReader logs the warning once).
        let all_missing = o.core_c.is_none() && o.power_w.is_none() && o.clock_mhz.is_none() && o.load_percent.is_none();
        (!all_missing).then_some(o)
    }
}
