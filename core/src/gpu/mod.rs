//! GPU readings: the AMD (ADL) and NVIDIA (NVML) sources are combined in a single reader.
//! A source that can't be opened (no driver, or not loaded yet) is retried now and then.

pub mod amd;
pub mod nvidia;

use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct GpuReading {
    pub name: String,
    pub core_c: Option<f32>,
    pub hotspot_c: Option<f32>,
    pub memory_c: Option<f32>,
    pub power_w: Option<f32>,
    pub voltage_v: Option<f32>,
    pub clock_mhz: Option<f32>,
    pub load_percent: Option<f32>,
}

pub trait GpuReader: Send {
    /// Current reading of the selected GPU; `None` if it can't be read.
    fn read(&mut self) -> Option<GpuReading>;
    /// One name per physical GPU.
    fn names(&self) -> Vec<String>;
    /// Selects a GPU by name. The name is remembered: while that card is missing, another card's
    /// temperature is not used instead (`read` returns `None`), and it is selected once found. Empty name: automatic.
    fn select(&mut self, name: &str);
}

/// The reader used when no GPU is found.
pub struct NoGpu;

impl GpuReader for NoGpu {
    fn read(&mut self) -> Option<GpuReading> {
        None
    }
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
    fn select(&mut self, _name: &str) {}
}

/// A physical GPU found in a scan.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub name: String,
    /// Is it an external (discrete) card; NVIDIA cards always count as external.
    pub external: bool,
}

/// One vendor's GPU source (AMD or NVIDIA).
pub(crate) trait Source: Send {
    /// Scans the physical GPUs again; `gpu_index` in `read` is the position in this list.
    fn scan(&mut self) -> Vec<Candidate>;
    /// Reads the GPU at `gpu_index`; the caller fills the `name` field.
    fn read(&mut self, gpu_index: usize) -> Option<GpuReading>;
}

/// Logs errors that repeat in every scan only once.
#[derive(Default)]
pub(crate) struct ErrorLog(Vec<String>);

impl ErrorLog {
    /// Errors of one scan; not logged if they are the same as before. True if logged.
    pub fn scanning(&mut self, errors: Vec<String>) -> bool {
        let new = errors != self.0;
        if new {
            errors.iter().for_each(|h| log::warn!("{h}"));
            self.0 = errors;
        }
        new
    }
}

type SourceOpener = Box<dyn FnMut() -> Result<Box<dyn Source>, String> + Send>;

/// One vendor: its source if it opened, otherwise the function to retry opening it.
struct Slot {
    vendor_name: &'static str,
    open: SourceOpener,
    source: Option<Box<dyn Source>>,
    error_logged: bool,
}

impl Slot {
    fn new(vendor_name: &'static str, open: SourceOpener) -> Self {
        Slot { vendor_name, open, source: None, error_logged: false }
    }

    /// Tries to open a closed source; true if it has just opened.
    fn attempt(&mut self) -> bool {
        if self.source.is_some() {
            return false;
        }
        match (self.open)() {
            Ok(k) => self.source = Some(k),
            Err(e) if !std::mem::replace(&mut self.error_logged, true) => log::info!("{} not available: {e}", self.vendor_name),
            Err(_) => {}
        }
        self.source.is_some()
    }
}

/// A new scan is made after this many consecutive read errors.
const ERROR_LIMIT: u32 = 5;
/// Shortest time between two scans.
const SCAN_INTERVAL: Duration = Duration::from_secs(10);
/// A source that can't be opened (ADL, NVML) is retried at this interval.
const OPEN_INTERVAL: Duration = Duration::from_secs(30);

/// Selection rule: if a name is wanted, only that one (none if it is missing: when the eGPU goes
/// away the fan must not silently follow the integrated GPU); otherwise the first external card, else the first GPU.
fn choose(names: &[String], external: &[bool], wanted: Option<&str>) -> Option<usize> {
    match wanted {
        Some(name) => names.iter().position(|a| a == name),
        None => external.iter().position(|&h| h).or_else(|| (!names.is_empty()).then_some(0)),
    }
}

struct Record {
    source: usize,
    gpu_index: usize,
    external: bool,
}

/// Combines the AMD and NVIDIA sources, selects a GPU and scans again when needed: while there
/// is no external or wanted card (late eGPU), or after `ERROR_LIMIT` consecutive errors,
/// at most once per `SCAN_INTERVAL`.
pub struct CombinedReader {
    slots: Vec<Slot>,
    records: Vec<Record>,
    names: Vec<String>,
    selected: Option<usize>,
    wanted: Option<String>,
    consecutive_errors: u32,
    last_scan: Instant,
    last_open: Instant,
    error_reported: bool,
}

impl CombinedReader {
    fn new(slots: Vec<Slot>, now: Instant) -> Self {
        let mut b = CombinedReader {
            slots,
            records: Vec::new(),
            names: Vec::new(),
            selected: None,
            wanted: None,
            consecutive_errors: 0,
            last_scan: now,
            last_open: now,
            error_reported: false,
        };
        b.open_sources(now);
        b.scan(now);
        b
    }

    /// Tries to open the closed sources; true if one has just opened.
    fn open_sources(&mut self, now: Instant) -> bool {
        self.last_open = now;
        self.slots.iter_mut().fold(false, |opened, y| y.attempt() | opened)
    }

    fn reselect(&mut self) {
        let external: Vec<bool> = self.records.iter().map(|k| k.external).collect();
        let new = choose(&self.names, &external, self.wanted.as_deref());
        if new != self.selected {
            self.selected = new;
            self.consecutive_errors = 0;
            self.error_reported = false;
        }
    }

    fn scan(&mut self, now: Instant) {
        let previous = self.selected.map(|i| self.names[i].clone());
        let mut names = Vec::new();
        self.records.clear();
        for (k, y) in self.slots.iter_mut().enumerate() {
            let Some(source) = y.source.as_mut() else { continue };
            for (gpu_index, a) in source.scan().into_iter().enumerate() {
                self.records.push(Record { source: k, gpu_index, external: a.external });
                names.push(a.name);
            }
        }
        self.names = unique_names(names);
        self.reselect();
        let current = self.selected.map(|i| self.names[i].clone());
        if current != previous {
            log::info!("GPU list: [{}], selected: {}", self.names.join(", "), current.as_deref().unwrap_or("-"));
        }
        self.last_scan = now;
        self.consecutive_errors = 0;
    }

    fn read_at(&mut self, now: Instant) -> Option<GpuReading> {
        let passed = |t: Instant, range| now.saturating_duration_since(t) >= range;
        let any_closed = self.slots.iter().any(|y| y.source.is_none());
        let opened = any_closed && passed(self.last_open, OPEN_INTERVAL) && self.open_sources(now);
        let no_external = !self.records.iter().any(|k| k.external);
        let needed = no_external || self.selected.is_none() || self.consecutive_errors >= ERROR_LIMIT;
        // While another external card is present we wait for the selected one: don't reopen NVML often.
        let range = if !no_external && self.selected.is_none() { OPEN_INTERVAL } else { SCAN_INTERVAL };
        if opened || (needed && passed(self.last_scan, range)) {
            self.scan(now);
        }
        let i = self.selected?;
        let k = &self.records[i];
        match self.slots[k.source].source.as_mut()?.read(k.gpu_index) {
            Some(mut o) => {
                o.name = self.names[i].clone();
                self.consecutive_errors = 0;
                self.error_reported = false;
                Some(o)
            }
            None => {
                self.consecutive_errors = self.consecutive_errors.saturating_add(1);
                if !self.error_reported {
                    log::warn!("could not read the GPU: {}", self.names[i]);
                    self.error_reported = true;
                }
                None
            }
        }
    }
}

impl GpuReader for CombinedReader {
    fn read(&mut self) -> Option<GpuReading> {
        self.read_at(Instant::now())
    }

    fn names(&self) -> Vec<String> {
        self.names.clone()
    }

    fn select(&mut self, name: &str) {
        self.wanted = (!name.is_empty()).then(|| name.to_string());
        self.reselect();
        if self.wanted.is_some() && self.selected.is_none() {
            log::warn!("the selected GPU is not present now; it will be used once found: {name}");
        }
    }
}

/// Loads and combines the AMD and NVIDIA sources. A source that can't be loaded is retried
/// later: at Windows startup the driver may be ready after the app.
pub fn find_gpus() -> Box<dyn GpuReader> {
    let slots = vec![
        Slot::new("AMD", Box::new(|| Ok(Box::new(amd::AmdSource::new()?)))),
        Slot::new("NVIDIA", Box::new(|| Ok(Box::new(nvidia::NvidiaSource::new()?)))),
    ];
    let b = CombinedReader::new(slots, Instant::now());
    if b.names.is_empty() {
        log::warn!("no GPU found; will look again");
    }
    Box::new(b)
}

impl GpuReading {
    /// One-line summary: `<name> core=..C hotspot=..C memory=..C power=..W voltage=..V clock=..MHz load=..%`.
    pub fn summary_line(&self) -> String {
        let decimal = |v: Option<f32>| v.map_or("-".to_string(), |x| format!("{x:.1}"));
        let whole = |v: Option<f32>| v.map_or("-".to_string(), |x| format!("{x:.0}"));
        format!(
            "{} core={}C hotspot={}C memory={}C power={}W voltage={}V clock={}MHz load={}%",
            self.name,
            decimal(self.core_c),
            decimal(self.hotspot_c),
            decimal(self.memory_c),
            decimal(self.power_w),
            decimal(self.voltage_v),
            whole(self.clock_mhz),
            whole(self.load_percent),
        )
    }
}

/// Tells GPUs with the same name apart: from the second one on, ` #2`, ` #3`... is added.
fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut result: Vec<String> = Vec::with_capacity(names.len());
    for (i, name) in names.iter().enumerate() {
        let previous = names[..i].iter().filter(|a| *a == name).count();
        result.push(if previous == 0 { name.clone() } else { format!("{name} #{}", previous + 1) });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Temperatures;
    use std::sync::{Arc, Mutex};

    #[test]
    fn no_gpu_is_always_none() {
        let mut g = NoGpu;
        assert_eq!(g.read(), None);
        assert!(g.names().is_empty());
        g.select("AMD Radeon RX 9070 XT");
        assert_eq!(g.read(), None);
        assert!(g.names().is_empty());
    }

    #[test]
    fn temperatures_with_gpu() {
        let g = GpuReading {
            name: "Card".into(),
            core_c: Some(45.0),
            hotspot_c: Some(60.5),
            memory_c: Some(50.0),
            power_w: Some(30.0),
            voltage_v: Some(0.8),
            clock_mhz: Some(500.0),
            load_percent: Some(3.0),
        };
        let s = Temperatures::with_gpu(Some(40.0), Some(&g));
        assert_eq!(
            s,
            Temperatures { case: Some(40.0), core: Some(45.0), hotspot: Some(60.5), memory: Some(50.0) }
        );
        let s = Temperatures::with_gpu(Some(41.0), None);
        assert_eq!(s, Temperatures { case: Some(41.0), ..Default::default() });
        let partial = GpuReading { core_c: Some(45.0), ..Default::default() };
        let s = Temperatures::with_gpu(None, Some(&partial));
        assert_eq!(s, Temperatures { core: Some(45.0), ..Default::default() });
    }

    fn names(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn gpu_selection_rule() {
        // (vendor order: AMD, then NVIDIA) integrated AMD + external NVIDIA: NVIDIA.
        let a = names(&["AMD Radeon(TM) 880M Graphics", "NVIDIA GeForce RTX 4090"]);
        assert_eq!(choose(&a, &[false, true], None), Some(1));
        // Two external cards: the first in the list (AMD).
        let a = names(&["AMD Radeon(TM) 880M Graphics", "AMD Radeon RX 9070 XT", "NVIDIA GeForce RTX 4090"]);
        assert_eq!(choose(&a, &[false, true, true], None), Some(1));
        // If the wanted name is there, it wins even if integrated.
        assert_eq!(choose(&a, &[false, true, true], Some("AMD Radeon(TM) 880M Graphics")), Some(0));
        assert_eq!(choose(&a, &[false, true, true], Some("NVIDIA GeForce RTX 4090")), Some(2));
        // If the wanted card is missing, none: no other card takes its place.
        assert_eq!(choose(&a, &[false, true, true], Some("Missing")), None);
        // Without an external card the first GPU; no selection for an empty list.
        assert_eq!(choose(&names(&["iGPU"]), &[false], None), Some(0));
        assert_eq!(choose(&[], &[], Some("iGPU")), None);
    }

    #[test]
    fn gpu_names_are_unique() {
        let a = unique_names(vec!["RX".into(), "RX".into(), "iGPU".into(), "RX".into()]);
        assert_eq!(a, ["RX", "RX #2", "iGPU", "RX #3"]);
    }

    #[test]
    fn gpu_summary_line() {
        let g = GpuReading {
            name: "AMD Radeon RX 9070 XT".into(),
            core_c: Some(41.0),
            hotspot_c: Some(52.0),
            memory_c: None,
            power_w: Some(17.5),
            voltage_v: Some(0.85),
            clock_mhz: Some(1234.4),
            load_percent: None,
        };
        assert_eq!(
            g.summary_line(),
            "AMD Radeon RX 9070 XT core=41.0C hotspot=52.0C memory=-C power=17.5W voltage=0.9V clock=1234MHz load=-%"
        );
    }

    /// Fake source that can be changed from the test.
    #[derive(Default)]
    struct FakeState {
        candidates: Vec<Candidate>,
        readable: bool,
        scanning: usize,
    }

    struct Fake(Arc<Mutex<FakeState>>);

    impl Source for Fake {
        fn scan(&mut self) -> Vec<Candidate> {
            let mut d = self.0.lock().unwrap();
            d.scanning += 1;
            d.candidates.clone()
        }
        fn read(&mut self, gpu_index: usize) -> Option<GpuReading> {
            let d = self.0.lock().unwrap();
            (d.readable && gpu_index < d.candidates.len()).then(|| GpuReading { core_c: Some(gpu_index as f32), ..Default::default() })
        }
    }

    fn fake(candidates: &[(&str, bool)]) -> (Arc<Mutex<FakeState>>, Slot) {
        let d = Arc::new(Mutex::new(FakeState {
            candidates: candidates.iter().map(|(a, h)| Candidate { name: a.to_string(), external: *h }).collect(),
            readable: true,
            scanning: 0,
        }));
        let d2 = d.clone();
        (d, Slot::new("Fake", Box::new(move || Ok(Box::new(Fake(d2.clone()))))))
    }

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn gpu_vendors_merge_and_external_is_selected() {
        let t0 = Instant::now();
        let (_, amd) = fake(&[("AMD Radeon(TM) 880M Graphics", false)]);
        let (_, nv) = fake(&[("NVIDIA GeForce RTX 4090", true)]);
        let mut b = CombinedReader::new(vec![amd, nv], t0);
        assert_eq!(b.names(), ["AMD Radeon(TM) 880M Graphics", "NVIDIA GeForce RTX 4090"]);
        let o = b.read_at(t0).unwrap();
        assert_eq!(o.name, "NVIDIA GeForce RTX 4090");
        assert_eq!(o.core_c, Some(0.0)); // index 0 of the NVIDIA source
        b.select("AMD Radeon(TM) 880M Graphics");
        assert_eq!(b.read_at(t0).unwrap().name, "AMD Radeon(TM) 880M Graphics");
    }

    #[test]
    fn empty_gpu_name_returns_to_automatic() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("AMD Radeon(TM) 880M Graphics", false), ("AMD Radeon RX 9070 XT", true)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        b.select("AMD Radeon(TM) 880M Graphics");
        assert_eq!(b.read_at(t0).unwrap().name, "AMD Radeon(TM) 880M Graphics");
        b.select("");
        assert_eq!(b.read_at(t0).unwrap().name, "AMD Radeon RX 9070 XT", "rule: first external card");
        // The wanted name was forgotten: the automatic rule also applies when scanning again.
        d.lock().unwrap().candidates.reverse();
        b.scan(secs(t0, 10));
        assert_eq!(b.read_at(secs(t0, 10)).unwrap().name, "AMD Radeon RX 9070 XT");
    }

    #[test]
    fn late_egpu_is_selected() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("AMD Radeon(TM) 880M Graphics", false)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        assert_eq!(b.read_at(t0).unwrap().name, "AMD Radeon(TM) 880M Graphics");
        // The saved card isn't there yet: the integrated one is not read instead ("no GPU" banner).
        b.select("AMD Radeon RX 9070 XT");
        assert_eq!(b.read_at(secs(t0, 1)), None);
        assert_eq!(b.names(), ["AMD Radeon(TM) 880M Graphics"], "still shown in the list");
        // The eGPU arrives (indexes shift: external is listed first).
        d.lock().unwrap().candidates.insert(0, Candidate { name: "AMD Radeon RX 9070 XT".into(), external: true });
        assert_eq!(b.read_at(secs(t0, 9)), None, "no scan before 10 s have passed");
        assert_eq!(d.lock().unwrap().scanning, 1);
        let o = b.read_at(secs(t0, 10)).unwrap();
        assert_eq!(o.name, "AMD Radeon RX 9070 XT");
        assert_eq!(o.core_c, Some(0.0));
        assert_eq!(d.lock().unwrap().scanning, 2);
        // No more scans while there is an external card and reads succeed.
        b.read_at(secs(t0, 100));
        assert_eq!(d.lock().unwrap().scanning, 2);
    }

    #[test]
    fn other_external_gpu_is_not_used_when_wanted_one_is_missing() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("RX A", true)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        b.select("RX B");
        for s in 0..70 {
            assert_eq!(b.read_at(secs(t0, s)), None);
        }
        assert_eq!(d.lock().unwrap().scanning, 3, "looked for every 30 s");
        d.lock().unwrap().candidates.push(Candidate { name: "RX B".into(), external: true });
        assert_eq!(b.read_at(secs(t0, 90)).unwrap().name, "RX B");
        b.select("");
        assert_eq!(b.read_at(secs(t0, 91)).unwrap().name, "RX A", "automatic");
    }

    #[test]
    fn unavailable_source_is_retried_every_30_s() {
        let t0 = Instant::now();
        let (_, amd) = fake(&[("RX", true)]);
        let (d, _) = fake(&[("RTX", true)]);
        let attempts = Arc::new(Mutex::new(0));
        let counter = attempts.clone();
        let nv = Slot::new(
            "NVIDIA",
            Box::new(move || {
                let mut n = counter.lock().unwrap();
                *n += 1;
                if *n < 4 { Err("none".into()) } else { Ok(Box::new(Fake(d.clone()))) }
            }),
        );
        let mut b = CombinedReader::new(vec![amd, nv], t0);
        for s in 0..89 {
            assert_eq!(b.read_at(secs(t0, s)).unwrap().name, "RX", "an open source keeps being read");
        }
        assert_eq!(*attempts.lock().unwrap(), 3);
        assert_eq!(b.names(), ["RX"]);
        b.read_at(secs(t0, 90));
        assert_eq!(b.names(), ["RX", "RTX"], "scanned as soon as it opens");
        for s in 91..300 {
            b.read_at(secs(t0, s));
        }
        assert_eq!(*attempts.lock().unwrap(), 4, "an open source is not opened again");
    }

    #[test]
    fn same_scan_error_is_logged_once() {
        let mut g = ErrorLog::default();
        assert!(!g.scanning(vec![]));
        assert!(g.scanning(vec!["a".into(), "b".into()]));
        assert!(!g.scanning(vec!["a".into(), "b".into()]));
        assert!(g.scanning(vec![]), "recovered");
        assert!(g.scanning(vec!["a".into()]));
    }

    #[test]
    fn gpu_scans_every_10_s_without_external() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("iGPU", false)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        for s in [0, 3, 9, 10, 15, 19, 20, 21] {
            b.read_at(secs(t0, s));
        }
        assert_eq!(d.lock().unwrap().scanning, 3); // start, 10 s, 20 s
        // If no external card arrives, the first GPU stays selected.
        assert_eq!(b.read_at(secs(t0, 22)).unwrap().name, "iGPU");
    }

    #[test]
    fn gpu_rescans_after_five_errors() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("RX", true)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        d.lock().unwrap().readable = false;
        // 4 errors: below the limit; no scan even after 10 s.
        for s in [11, 12, 13, 14] {
            assert_eq!(b.read_at(secs(t0, s)), None);
        }
        assert_eq!(d.lock().unwrap().scanning, 1);
        assert_eq!(b.read_at(secs(t0, 15)), None); // 5th error
        assert_eq!(d.lock().unwrap().scanning, 1, "the scan happens on the next read");
        // The card was plugged in again.
        d.lock().unwrap().readable = true;
        assert_eq!(b.read_at(secs(t0, 16)).unwrap().name, "RX");
        assert_eq!(d.lock().unwrap().scanning, 2);
    }

    #[test]
    fn gpu_error_scan_is_limited_to_10_s() {
        let t0 = Instant::now();
        let (d, amd) = fake(&[("RX", true)]);
        let mut b = CombinedReader::new(vec![amd], t0);
        d.lock().unwrap().readable = false;
        for s in 0..30 {
            b.read_at(secs(t0, s));
        }
        // errors at 0..9: first scan at 10 s; then 5 errors + 10 s: at 20 s.
        assert_eq!(d.lock().unwrap().scanning, 3);
    }
}
