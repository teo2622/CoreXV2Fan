//! AMD GPU readings: the ADL C API that ships with the driver (`atiadlxx.dll`), PMLog sensors.
//!
//! Sensor indexes and structs come from the GPUOpen ADL SDK (display-library):
//! `include/adl_defines.h` `ADLSensorType`, `include/adl_structures.h`
//! `AdapterInfo`, `ADLSingleSensorData`, `ADLPMLogDataOutput`. LibreHardwareMonitor
//! (`Interop/AtiAdlxx.cs`, `Hardware/Gpu/AmdGpu.cs`) uses the same way.

use super::{Candidate, GpuReading, ErrorLog, Source};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void};

const ADL_OK: c_int = 0;
const ADL_MAX_PATH: usize = 256;
const ADL_PMLOG_MAX_SENSORS: usize = 256;
const AMD_VENDOR: i32 = 0x1002;
const ADL_ASIC_DISCRETE: c_int = 1 << 0;

// ADLSensorType (adl_defines.h).
const PMLOG_CLK_GFXCLK: usize = 1; // MHz
const PMLOG_TEMPERATURE_EDGE: usize = 8; // C
const PMLOG_TEMPERATURE_MEM: usize = 9; // C
const PMLOG_INFO_ACTIVITY_GFX: usize = 19; // %
const PMLOG_GFX_VOLTAGE: usize = 21; // mV
const PMLOG_ASIC_POWER: usize = 23; // W
const PMLOG_TEMPERATURE_HOTSPOT: usize = 27; // C
const PMLOG_BOARD_POWER: usize = 73; // W

#[repr(C)]
#[allow(dead_code, reason = "ADL C layout; not every field is read")]
struct AdapterInfo {
    i_size: c_int,
    i_adapter_index: c_int,
    str_udid: [c_char; ADL_MAX_PATH],
    i_bus_number: c_int,
    i_device_number: c_int,
    i_function_number: c_int,
    i_vendor_id: c_int,
    str_adapter_name: [c_char; ADL_MAX_PATH],
    str_display_name: [c_char; ADL_MAX_PATH],
    i_present: c_int,
    // Windows only (adl_structures.h `#if defined (_WIN32) || defined (_WIN64)`).
    i_exist: c_int,
    str_driver_path: [c_char; ADL_MAX_PATH],
    str_driver_path_ext: [c_char; ADL_MAX_PATH],
    str_pnp_string: [c_char; ADL_MAX_PATH],
    i_os_display_index: c_int,
}
const _: () = assert!(size_of::<AdapterInfo>() == 9 * 4 + 6 * ADL_MAX_PATH);

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct SingleSensor {
    supported: c_int,
    value: c_int,
}

#[repr(C)]
#[allow(dead_code, reason = "ADL C layout; `size` is not read")]
struct PmLogOutput {
    size: c_int,
    sensors: [SingleSensor; ADL_PMLOG_MAX_SENSORS],
}
const _: () = assert!(size_of::<PmLogOutput>() == 4 + 8 * ADL_PMLOG_MAX_SENSORS);

type Context = *mut c_void;
// adl_sdk.h: `typedef void* (__stdcall *ADL_MAIN_MALLOC_CALLBACK)(int);` on x64 "system" = C.
type MallocCallback = unsafe extern "system" fn(c_int) -> *mut c_void;
type FnCreate = unsafe extern "system" fn(MallocCallback, c_int, *mut Context) -> c_int;
type FnDestroy = unsafe extern "system" fn(Context) -> c_int;
type FnCount = unsafe extern "system" fn(Context, *mut c_int) -> c_int;
type FnInfo = unsafe extern "system" fn(Context, *mut AdapterInfo, c_int) -> c_int;
type FnPmLog = unsafe extern "system" fn(Context, c_int, *mut PmLogOutput) -> c_int;
// ADL2_Adapter_ASICFamilyType_Get(context, iAdapterIndex, int *lpAsicTypes, int *lpValids)
type FnAsicType = unsafe extern "system" fn(Context, c_int, *mut c_int, *mut c_int) -> c_int;

unsafe extern "C" {
    // malloc of the C runtime (the ADL SDK samples use malloc too).
    fn malloc(size: usize) -> *mut c_void;
}

/// ADL's memory allocation callback. Memory allocated through it belongs to the caller (ADL
/// does not free it); none of the functions we use call it (measured: 0 calls).
unsafe extern "system" fn adl_malloc(size: c_int) -> *mut c_void {
    if size <= 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: malloc may be called with any positive size. Freeing the memory is up to the caller;
    // this module calls no ADL function that uses the callback, so there is nothing to free.
    unsafe { malloc(size as usize) }
}

/// Reads NUL-terminated text from a C array (the whole array if there is no NUL).
fn c_text(d: &[c_char]) -> String {
    let bytes: Vec<u8> = d.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// ADL's `iVendorID` field can be wrong on Windows (LibreHardwareMonitor note);
/// `PCI_VEN_xxxx` from the UDID is used when present.
fn vendor_name(udid: &str, vendor: i32) -> i32 {
    udid.find("PCI_VEN_")
        .and_then(|i| udid.get(i + 8..i + 12))
        .and_then(|h| i32::from_str_radix(h, 16).ok())
        .unwrap_or(vendor)
}

#[derive(Debug, Clone, PartialEq)]
struct AdapterRecord {
    index: c_int,
    name: String,
    udid: String,
    bus: c_int,
    device_no: c_int,
    vendor_name: i32,
}

#[derive(Debug, Clone, PartialEq)]
struct PhysicalGpu {
    name: String,
    indexes: Vec<c_int>,
}

/// Groups adapter indexes of the same physical GPU by (bus, device); drops non-AMD ones.
fn physical_gpus(records: &[AdapterRecord]) -> Vec<PhysicalGpu> {
    let mut keys: Vec<(c_int, c_int)> = Vec::new();
    let mut gpus: Vec<PhysicalGpu> = Vec::new();
    for k in records.iter().filter(|k| k.vendor_name == AMD_VENDOR && !k.udid.is_empty()) {
        let key = (k.bus, k.device_no);
        match keys.iter().position(|a| *a == key) {
            Some(i) => gpus[i].indexes.push(k.index),
            None => {
                keys.push(key);
                gpus.push(PhysicalGpu { name: k.name.clone(), indexes: vec![k.index] });
            }
        }
    }
    gpus
}

fn sensor(s: &[SingleSensor], i: usize) -> Option<f32> {
    s.get(i).filter(|s| s.supported != 0).map(|s| s.value as f32)
}

/// Converts PMLog sensors to a reading; an unsupported sensor is `None`. `name` is empty; the caller fills it.
/// Power: board total (BOARD_POWER) first; the RX 9070 XT does not support ASIC_POWER
/// (LibreHardwareMonitor also uses BOARD_POWER for RDNA3 and later).
fn to_reading(s: &[SingleSensor]) -> GpuReading {
    GpuReading {
        name: String::new(),
        core_c: sensor(s, PMLOG_TEMPERATURE_EDGE),
        hotspot_c: sensor(s, PMLOG_TEMPERATURE_HOTSPOT),
        memory_c: sensor(s, PMLOG_TEMPERATURE_MEM),
        power_w: sensor(s, PMLOG_BOARD_POWER).or_else(|| sensor(s, PMLOG_ASIC_POWER)),
        voltage_v: sensor(s, PMLOG_GFX_VOLTAGE).map(|mv| mv / 1000.0),
        clock_mhz: sensor(s, PMLOG_CLK_GFXCLK),
        load_percent: sensor(s, PMLOG_INFO_ACTIVITY_GFX),
    }
}

/// The loaded ADL library and an open ADL2 context.
struct Adl {
    context: Context,
    destroy_context: FnDestroy,
    count: FnCount,
    info: FnInfo,
    pmlog: FnPmLog,
    asic_type: Option<FnAsicType>,
    // The function pointers belong to this library. `Drop::drop` (destroying the context) runs
    // before the fields are dropped, so the library is still loaded at that point.
    _library: Library,
}

impl Adl {
    fn open() -> Result<Adl, String> {
        // Load from System32 only (never a fake DLL from the working directory).
        // SAFETY: DllMain of atiadlxx.dll has no side effects (it is part of the AMD driver).
        let library: Library = unsafe {
            libloading::os::windows::Library::load_with_flags(
                "atiadlxx.dll",
                libloading::os::windows::LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| format!("could not load atiadlxx.dll: {e}"))?
        .into();
        // SAFETY: the signatures match adl_sdk.h / the LibreHardwareMonitor declarations; the pointers
        // live together with `_library`.
        let (create, destroy_context, count, info, pmlog, asic_type) = unsafe {
            (
                *library.get::<FnCreate>(b"ADL2_Main_Control_Create\0").map_err(|e| e.to_string())?,
                *library.get::<FnDestroy>(b"ADL2_Main_Control_Destroy\0").map_err(|e| e.to_string())?,
                *library.get::<FnCount>(b"ADL2_Adapter_NumberOfAdapters_Get\0").map_err(|e| e.to_string())?,
                *library.get::<FnInfo>(b"ADL2_Adapter_AdapterInfo_Get\0").map_err(|e| e.to_string())?,
                *library.get::<FnPmLog>(b"ADL2_New_QueryPMLogData_Get\0").map_err(|e| e.to_string())?,
                library.get::<FnAsicType>(b"ADL2_Adapter_ASICFamilyType_Get\0").ok().map(|s| *s),
            )
        };
        let mut context: Context = std::ptr::null_mut();
        // SAFETY: the callback is C malloc; 1 = connected adapters only; `context` is writable.
        let status = unsafe { create(adl_malloc, 1, &mut context) };
        if status != ADL_OK || context.is_null() {
            return Err(format!("ADL2_Main_Control_Create failed: {status}"));
        }
        Ok(Adl { context, destroy_context, count, info, pmlog, asic_type, _library: library })
    }

    /// Is the adapter an external (discrete) GPU; false if unknown.
    fn is_external(&self, index: c_int) -> bool {
        let Some(f) = self.asic_type else { return false };
        let (mut kinds, mut valid): (c_int, c_int) = (0, 0);
        // SAFETY: the context is open; both output pointers are writable c_ints.
        let status = unsafe { f(self.context, index, &mut kinds, &mut valid) };
        status == ADL_OK && kinds & valid & ADL_ASIC_DISCRETE != 0
    }

    fn adapters(&self) -> Result<Vec<AdapterRecord>, String> {
        let mut count: c_int = 0;
        // SAFETY: the context is open; `count` is a writable c_int.
        let status = unsafe { (self.count)(self.context, &mut count) };
        if status != ADL_OK {
            return Err(format!("ADL2_Adapter_NumberOfAdapters_Get failed: {status}"));
        }
        let Ok(n) = usize::try_from(count) else { return Ok(Vec::new()) };
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut infos: Vec<AdapterInfo> = (0..n)
            .map(|_| {
                // SAFETY: AdapterInfo consists only of integers and c_char arrays; zero is a valid value.
                let mut b: AdapterInfo = unsafe { std::mem::zeroed() };
                b.i_size = size_of::<AdapterInfo>() as c_int;
                b
            })
            .collect();
        let byte = (n * size_of::<AdapterInfo>()) as c_int;
        // SAFETY: the buffer holds `n` AdapterInfo values and its size is passed as `byte`.
        let status = unsafe { (self.info)(self.context, infos.as_mut_ptr(), byte) };
        if status != ADL_OK {
            return Err(format!("ADL2_Adapter_AdapterInfo_Get failed: {status}"));
        }
        Ok(infos
            .iter()
            .map(|b| {
                let udid = c_text(&b.str_udid);
                AdapterRecord {
                    index: b.i_adapter_index,
                    name: c_text(&b.str_adapter_name),
                    vendor_name: vendor_name(&udid, b.i_vendor_id),
                    udid,
                    bus: b.i_bus_number,
                    device_no: b.i_device_number,
                }
            })
            .collect())
    }

    /// Writes PMLog data to `output`; true on success.
    fn read_pmlog(&self, index: c_int, output: &mut PmLogOutput) -> bool {
        // SAFETY: the context is open; `output` has the layout of ADLPMLogDataOutput and is writable.
        unsafe { (self.pmlog)(self.context, index, output) == ADL_OK }
    }
}

impl Drop for Adl {
    fn drop(&mut self) {
        // SAFETY: the context was created in `open` and is destroyed once; the library is still loaded.
        unsafe {
            (self.destroy_context)(self.context);
        }
    }
}

fn empty_output() -> PmLogOutput {
    // `size` is left at 0, as in LibreHardwareMonitor.
    PmLogOutput { size: 0, sensors: [SingleSensor::default(); ADL_PMLOG_MAX_SENSORS] }
}

/// AMD GPU source: the ADL context and the adapter index read per physical GPU in the last scan.
pub(crate) struct AmdSource {
    adl: Adl,
    indexes: Vec<c_int>,
    /// The context was just opened; the first scan does not recreate it.
    fresh: bool,
    errors: ErrorLog,
}

// SAFETY: an ADL2 context is not tied to a thread (default ADL_THREADING_UNLOCKED);
// AmdSource is not `Sync` and uses the context only through `&mut self` or sole ownership,
// so two threads can't make calls at the same time.
unsafe impl Send for AmdSource {}

impl AmdSource {
    /// Loads atiadlxx.dll and opens an ADL2 context. Succeeds even without an AMD GPU
    /// (the eGPU may come later); an error if the DLL or the context is missing.
    pub(crate) fn new() -> Result<Self, String> {
        Ok(AmdSource { adl: Adl::open()?, indexes: Vec::new(), fresh: true, errors: ErrorLog::default() })
    }

    fn list(&mut self, errors: &mut Vec<String>) -> Result<Vec<Candidate>, String> {
        let records = self.adl.adapters()?;
        let mut output = empty_output();
        let mut candidates = Vec::new();
        self.indexes.clear();
        for f in physical_gpus(&records) {
            // The external flag is queried once per GPU.
            let external = self.adl.is_external(f.indexes[0]);
            let index = f.indexes.iter().copied().find(|&i| self.adl.read_pmlog(i, &mut output));
            if index.is_none() {
                errors.push(format!("could not read ADL PMLog: {}", f.name));
            }
            self.indexes.push(index.unwrap_or(f.indexes[0]));
            candidates.push(Candidate { name: f.name, external });
        }
        Ok(candidates)
    }
}

impl Source for AmdSource {
    fn scan(&mut self) -> Vec<Candidate> {
        let mut errors = Vec::new();
        if !std::mem::take(&mut self.fresh) {
            // Adapter indexes may change when a card is unplugged and plugged in: rebuild the context.
            // The new one opens before the old one is dropped, so the DLL stays loaded (~17 ms measured).
            match Adl::open() {
                Ok(new) => self.adl = new,
                Err(e) => errors.push(format!("could not reopen ADL, scanning with the old context: {e}")),
            }
        }
        let candidates = self.list(&mut errors).unwrap_or_else(|e| {
            errors.push(format!("AMD GPU scan failed: {e}"));
            self.indexes.clear();
            Vec::new()
        });
        self.errors.scanning(errors);
        candidates
    }

    fn read(&mut self, gpu_index: usize) -> Option<GpuReading> {
        let index = *self.indexes.get(gpu_index)?;
        let mut output = empty_output();
        self.adl.read_pmlog(index, &mut output).then(|| to_reading(&output.sensors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(index: c_int, name: &str, bus: c_int, vendor_name: i32) -> AdapterRecord {
        AdapterRecord { index, name: name.into(), udid: format!("PCI_VEN_{vendor_name:04X}&DEV_7550"), bus, device_no: 0, vendor_name }
    }

    #[test]
    fn vendor_is_read_from_udid() {
        assert_eq!(vendor_name("PCI_VEN_1002&DEV_7550&SUBSYS_E4901DA2&REV_C0_6&1234", 0), 0x1002);
        assert_eq!(vendor_name("unknown", 0x10DE), 0x10DE);
    }

    #[test]
    fn indexes_of_same_gpu_are_merged() {
        let k = [
            record(0, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            record(1, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            record(2, "Intel", 0, 0x8086),
            record(3, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            record(4, "AMD Radeon(TM) Graphics", 9, AMD_VENDOR),
        ];
        assert_eq!(
            physical_gpus(&k),
            vec![
                PhysicalGpu { name: "AMD Radeon RX 9070 XT".into(), indexes: vec![0, 1, 3] },
                PhysicalGpu { name: "AMD Radeon(TM) Graphics".into(), indexes: vec![4] },
            ]
        );
    }

    #[test]
    fn pmlog_becomes_reading() {
        let mut s = [SingleSensor::default(); ADL_PMLOG_MAX_SENSORS];
        let mut put = |i: usize, v: c_int| s[i] = SingleSensor { supported: 1, value: v };
        put(PMLOG_TEMPERATURE_EDGE, 41);
        put(PMLOG_TEMPERATURE_HOTSPOT, 52);
        put(PMLOG_GFX_VOLTAGE, 850);
        put(PMLOG_ASIC_POWER, 18);
        put(PMLOG_CLK_GFXCLK, 120);
        put(PMLOG_INFO_ACTIVITY_GFX, 7);
        s[PMLOG_TEMPERATURE_MEM] = SingleSensor { supported: 0, value: 99 };
        let o = to_reading(&s);
        assert_eq!(
            o,
            GpuReading {
                name: String::new(),
                core_c: Some(41.0),
                hotspot_c: Some(52.0),
                memory_c: None,
                power_w: Some(18.0),
                voltage_v: Some(0.85),
                clock_mhz: Some(120.0),
                load_percent: Some(7.0),
            }
        );
        s[PMLOG_BOARD_POWER] = SingleSensor { supported: 1, value: 25 };
        assert_eq!(to_reading(&s).power_w, Some(25.0));
    }

    #[test]
    fn c_text_ends_at_nul() {
        let mut d = [0 as c_char; 8];
        for (i, b) in b"RX 9070".iter().enumerate() {
            d[i] = *b as c_char;
        }
        assert_eq!(c_text(&d), "RX 9070");
    }
}
