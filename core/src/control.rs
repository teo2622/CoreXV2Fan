//! Target speed calculation and send timing (controller).

use crate::gpu::GpuReading;
use crate::profile::{GpuSensor, Source, Profile};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Temperatures {
    pub case: Option<f32>,
    pub core: Option<f32>,
    pub hotspot: Option<f32>,
    pub memory: Option<f32>,
}

impl Temperatures {
    /// Combines the case temperature with the GPU reading; without a reading the GPU fields are `None`.
    pub fn with_gpu(case: Option<f32>, g: Option<&GpuReading>) -> Self {
        Temperatures {
            case,
            core: g.and_then(|g| g.core_c),
            hotspot: g.and_then(|g| g.hotspot_c),
            memory: g.and_then(|g| g.memory_c),
        }
    }
}

fn valid(v: Option<f32>) -> Option<f32> {
    v.filter(|x| x.is_finite())
}

/// GPU temperature for the profile's GPU sensor; if there is no reading, Core and then HotSpot is tried.
fn gpu_temperature(p: &Profile, s: &Temperatures) -> Option<f32> {
    let (core, hotspot, memory) = (valid(s.core), valid(s.hotspot), valid(s.memory));
    match p.gpu_sensor {
        GpuSensor::Core => core.or(hotspot),
        GpuSensor::HotSpot => hotspot.or(core),
        GpuSensor::Memory => memory.or(core).or(hotspot),
    }
}

/// Target speed: read from the curve, rounded to the nearest 10, clamped to the limits.
pub fn compute_target(p: &Profile, s: &Temperatures, limit: (u16, u16), backup: u16) -> u16 {
    let case = valid(s.case).map(|c| p.case.rpm(c));
    let gpu = gpu_temperature(p, s).map(|c| p.gpu.rpm(c));
    let memory = valid(s.memory).map(|c| p.memory.rpm(c));
    let raw = match p.source {
        Source::Case => case.or(gpu),
        Source::Gpu => gpu.or(case),
        Source::Highest => [case, gpu, memory].into_iter().flatten().reduce(f32::max),
    };
    let raw = raw.unwrap_or(backup as f32);
    let rounded = (raw / 10.0).round() * 10.0;
    let (low, ust) = (limit.0, limit.1.max(limit.0));
    (rounded.clamp(low as f32, ust as f32) as u16).clamp(low, ust)
}

/// Send timing: rises at once, drops after `delay`, and resends every `resend_every` even if unchanged.
pub struct Controller {
    delay: Duration,
    resend_every: Duration,
    last_sent: Option<u16>,
    last_send_time: Option<Instant>,
    drop_since: Option<Instant>,
}

impl Controller {
    pub fn new(delay: Duration, resend_every: Duration) -> Self {
        Controller { delay, resend_every, last_sent: None, last_send_time: None, drop_since: None }
    }

    /// Returns the speed to send, if any; if the caller sends it successfully the state has advanced.
    pub fn tick(&mut self, wanted: u16, now: Instant) -> Option<u16> {
        let Some(last) = self.last_sent else {
            return self.send(wanted, now);
        };
        if wanted > last {
            return self.send(wanted, now);
        }
        if wanted < last {
            let since = *self.drop_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= self.delay {
                return self.send(wanted, now);
            }
        } else {
            self.drop_since = None;
        }
        let elapsed = self.last_send_time.map(|t| now.saturating_duration_since(t));
        if elapsed.is_none_or(|g| g >= self.resend_every) {
            // A resend deliberately sends the old value even while a drop is pending; it leaves the drop timer alone.
            self.last_send_time = Some(now);
            return Some(last);
        }
        None
    }

    fn send(&mut self, speed: u16, now: Instant) -> Option<u16> {
        self.last_sent = Some(speed);
        self.last_send_time = Some(now);
        self.drop_since = None;
        Some(speed)
    }

    /// The next `tick` always sends (reconnect, waking from sleep).
    pub fn force(&mut self) {
        self.last_sent = None;
        self.last_send_time = None;
        self.drop_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{FanType, preset_profiles};

    fn profile(t: &FanType, name: &str) -> Profile {
        preset_profiles(t).into_iter().find(|p| p.name == name).unwrap()
    }
    fn noctua(name: &str) -> Profile {
        profile(&FanType::Noctua, name)
    }
    const LIMIT: (u16, u16) = (400, 1800);

    #[test]
    fn highest_takes_the_largest() {
        let s = Temperatures { case: Some(46.0), hotspot: Some(80.0), ..Default::default() };
        assert_eq!(compute_target(&noctua("Dengeli"), &s, LIMIT, 1000), 1500);
        let s = Temperatures { case: Some(46.0), hotspot: Some(65.0), ..Default::default() };
        assert_eq!(compute_target(&noctua("Dengeli"), &s, LIMIT, 1000), 1100);
    }

    #[test]
    fn gpu_curve_without_case() {
        let mut p = noctua("Dengeli");
        p.source = Source::Case;
        let s = Temperatures { case: None, hotspot: Some(65.0), ..Default::default() };
        assert_eq!(compute_target(&p, &s, LIMIT, 1000), 750);
    }

    #[test]
    fn gpu_source_falls_back_to_case_without_gpu() {
        let mut p = noctua("Dengeli");
        p.source = Source::Gpu;
        let s = Temperatures { case: Some(46.0), ..Default::default() };
        assert_eq!(compute_target(&p, &s, LIMIT, 1000), 1100);
    }

    #[test]
    fn fallback_when_none() {
        assert_eq!(compute_target(&noctua("Dengeli"), &Temperatures::default(), LIMIT, 1000), 1000);
        // NaN and infinity are ignored
        let s = Temperatures { case: Some(f32::NAN), hotspot: Some(f32::INFINITY), ..Default::default() };
        assert_eq!(compute_target(&noctua("Dengeli"), &s, LIMIT, 1000), 1000);
    }

    #[test]
    fn missing_hotspot_falls_back_to_core() {
        let mut p = noctua("Dengeli");
        p.source = Source::Gpu;
        let s = Temperatures { core: Some(65.0), ..Default::default() };
        assert_eq!(compute_target(&p, &s, LIMIT, 1000), 750);
    }

    #[test]
    fn memory_curve_takes_part() {
        let s = Temperatures { memory: Some(90.0), ..Default::default() };
        assert_eq!(compute_target(&noctua("Dengeli"), &s, LIMIT, 1000), 1800);
    }

    #[test]
    fn memory_sensor_feeds_gpu_curve() {
        let mut p = noctua("Dengeli");
        p.source = Source::Gpu;
        p.gpu_sensor = GpuSensor::Memory;
        let s = Temperatures { memory: Some(65.0), ..Default::default() };
        assert_eq!(compute_target(&p, &s, LIMIT, 1000), 750);
    }

    #[test]
    fn limits_clamp() {
        let t = FanType::Custom { min: 600, max: 1200 };
        let limit = t.limits();
        let s = Temperatures { case: Some(52.0), ..Default::default() };
        assert_eq!(compute_target(&profile(&t, "Dengeli"), &s, limit, 1000), 1200);
        let s = Temperatures { case: Some(30.0), ..Default::default() };
        assert_eq!(compute_target(&profile(&t, "Sessiz"), &s, limit, 1000), 600);
        // a limit that is not a multiple of 10 is kept exactly
        let s = Temperatures { case: Some(52.0), ..Default::default() };
        assert_eq!(compute_target(&noctua("Dengeli"), &s, (400, 1795), 1000), 1795);
    }

    fn controller() -> Controller {
        Controller::new(Duration::from_secs(20), Duration::from_secs(30))
    }

    #[test]
    fn rise_at_once_drop_after_20_s() {
        let t0 = Instant::now();
        let secs = |n| t0 + Duration::from_secs(n);
        let mut k = controller();
        assert_eq!(k.tick(800, t0), Some(800));
        assert_eq!(k.tick(1200, secs(1)), Some(1200));
        assert_eq!(k.tick(900, secs(2)), None);
        assert_eq!(k.tick(900, secs(21)), None);
        assert_eq!(k.tick(900, secs(22)), Some(900));
    }

    #[test]
    fn drop_timer_resets_on_rise_and_sends_latest_value() {
        let t0 = Instant::now();
        let secs = |n| t0 + Duration::from_secs(n);
        let mut k = controller();
        assert_eq!(k.tick(1200, t0), Some(1200));
        assert_eq!(k.tick(900, secs(1)), None); // the timer started at 1
        assert_eq!(k.tick(1300, secs(10)), Some(1300)); // a rise cancels the timer
        assert_eq!(k.tick(900, secs(11)), None); // new timer at 11
        assert_eq!(k.tick(800, secs(25)), None); // the value changed, the timer goes on
        assert_eq!(k.tick(800, secs(31)), Some(800)); // at the end the LATEST value
    }

    #[test]
    fn resends_every_thirty_seconds() {
        let t0 = Instant::now();
        let secs = |n| t0 + Duration::from_secs(n);
        let mut k = controller();
        assert_eq!(k.tick(1000, t0), Some(1000));
        assert_eq!(k.tick(1000, secs(29)), None);
        assert_eq!(k.tick(1000, secs(30)), Some(1000));
        assert_eq!(k.tick(1000, secs(59)), None);
        assert_eq!(k.tick(1000, secs(60)), Some(1000));
    }

    #[test]
    fn thirty_s_resend_does_not_delay_drop() {
        let t0 = Instant::now();
        let secs = |n| t0 + Duration::from_secs(n);
        let mut k = controller();
        assert_eq!(k.tick(1200, t0), Some(1200));
        assert_eq!(k.tick(900, secs(11)), None);
        assert_eq!(k.tick(900, secs(30)), Some(1200));
        assert_eq!(k.tick(900, secs(31)), Some(900));
    }

    #[test]
    fn force_sends_at_once() {
        let t0 = Instant::now();
        let mut k = controller();
        assert_eq!(k.tick(1000, t0), Some(1000));
        assert_eq!(k.tick(1000, t0 + Duration::from_secs(1)), None);
        k.force();
        assert_eq!(k.tick(700, t0 + Duration::from_secs(2)), Some(700));
    }
}
