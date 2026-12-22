//! Detects whether other software (Synapse) is controlling the fan at the same time.
//!
//! Time always comes from the caller (`Instant` parameters).
//!
//! Rule: after the ramp wait, a decision is made if the reading stays more than 120 rpm away
//! from the target for 30 s without a break. If Synapse is not running the decision is always
//! `Reclaim`: a fan that can't reach its target, or the enclosure's own behavior, is not a
//! conflict. While Synapse is running the first decision is `Reclaim` and the watcher becomes
//! "armed"; every new deviation while armed is `Release`. It is disarmed when the fan agrees
//! with the target (within 120 rpm, outside a ramp) for 60 s without a break, when Synapse
//! closes, or by `reset()`.
//!
//! Failed writes are NOT evidence of a conflict (after sleep the enclosure itself rejects
//! writes); the service tracks them separately and stops passing readings here if it lasts.
//!
//! Contract for the caller: `target_sent` is called after every successful fan write (same or
//! new target). Resending the same target periodically does not reset the counters or the ramp
//! wait. When it returns `Reclaim` the watcher starts its own ramp wait (the service resends
//! Manual mode and the same target). After `Release` the caller stops writing; `reset()` is

use std::time::{Duration, Instant};

const DEVIATION_LIMIT: u16 = 120;
const DEVIATION_TIME: Duration = Duration::from_secs(30);
const AGREEMENT_TIME: Duration = Duration::from_secs(60);
const BASE_WAIT_SECS: f32 = 4.0;
const RAMP_RPM_PER_SEC: f32 = 15.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConflictDecision {
    Nothing,
    Reclaim,
    Release,
}

#[derive(Debug, Default)]
pub struct ConflictWatcher {
    target: Option<u16>,
    last_reading: Option<u16>,
    wait_until: Option<Instant>,
    deviation_since: Option<Instant>,
    armed: bool,
    agreement_since: Option<Instant>,
}

impl ConflictWatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// The target was sent successfully. A new (different) target starts the ramp wait and resets the deviation/agreement counters; the same target leaves them alone.
    pub fn target_sent(&mut self, target: u16, now: Instant) {
        if self.target == Some(target) {
            return;
        }
        self.target = Some(target);
        self.start_ramp(now);
        self.deviation_since = None;
        self.agreement_since = None;
    }

    fn start_ramp(&mut self, now: Instant) {
        let Some(target) = self.target else { return };
        let difference = self
            .last_reading
            .map(|o| (o as f32 - target as f32).abs())
            .unwrap_or(0.0);
        let secs = BASE_WAIT_SECS + difference / RAMP_RPM_PER_SEC;
        self.wait_until = Some(now + Duration::from_secs_f32(secs));
    }

    /// After a long gap (the enclosure rejected writes): the fan will move from `rpm` to the target again.
    /// The ramp wait and the counters start over, the armed state is kept.
    pub fn restart(&mut self, rpm: Option<u16>, now: Instant) {
        self.last_reading = rpm.or(self.last_reading);
        self.deviation_since = None;
        self.agreement_since = None;
        self.start_ramp(now);
    }

    /// `synapse`: is Synapse running right now (only then can it return `Release`).
    pub fn reading(&mut self, rpm: u16, now: Instant, synapse: bool) -> ConflictDecision {
        self.armed &= synapse;
        self.last_reading = Some(rpm);
        let Some(target) = self.target else {
            return ConflictDecision::Nothing;
        };
        if self.wait_until.is_some_and(|b| now < b) {
            return ConflictDecision::Nothing;
        }
        if rpm.abs_diff(target) <= DEVIATION_LIMIT {
            self.deviation_since = None;
            if self.armed {
                let since = *self.agreement_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= AGREEMENT_TIME {
                    self.armed = false;
                    self.agreement_since = None;
                }
            }
            return ConflictDecision::Nothing;
        }
        self.agreement_since = None;
        let since = *self.deviation_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= DEVIATION_TIME {
            self.decision(now, synapse)
        } else {
            ConflictDecision::Nothing
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn decision(&mut self, now: Instant, synapse: bool) -> ConflictDecision {
        self.deviation_since = None;
        self.agreement_since = None;
        if self.armed {
            ConflictDecision::Release
        } else {
            self.armed = synapse;
            self.start_ramp(now);
            ConflictDecision::Reclaim
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn no_conflict_during_ramp() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.reading(600, t0, true);
        c.target_sent(1800, t0);
        for s in 1..=40 {
            assert_eq!(c.reading(900, secs(t0, s), true), ConflictDecision::Nothing);
        }
    }

    #[test]
    fn thirty_s_deviation_reclaims() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.reading(1100, t0, true);
        c.target_sent(1100, t0);
        for s in 1..10 {
            assert_eq!(c.reading(1100, secs(t0, s), true), ConflictDecision::Nothing);
        }
        for s in 10..40 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing, "s={s}");
        }
        assert_eq!(c.reading(1500, secs(t0, 40), true), ConflictDecision::Reclaim);
    }

    #[test]
    fn close_value_is_not_deviation() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.reading(1100, t0, true);
        c.target_sent(1100, t0);
        for s in 5..100 {
            assert_eq!(c.reading(1220, secs(t0, s), true), ConflictDecision::Nothing);
        }
    }

    #[test]
    fn normal_reading_in_between_resets_deviation() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.reading(1100, t0, true);
        c.target_sent(1100, t0);
        for s in 10..30 {
            c.reading(1500, secs(t0, s), true);
        }
        c.reading(1100, secs(t0, 30), true);
        for s in 31..60 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing);
        }
    }

    fn first_reclaim(t0: Instant) -> ConflictWatcher {
        let mut c = ConflictWatcher::new();
        c.reading(600, t0, true);
        c.target_sent(600, t0);
        for s in 1..10 {
            c.reading(600, secs(t0, s), true);
        }
        for s in 10..40 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing);
        }
        assert_eq!(c.reading(1500, secs(t0, 40), true), ConflictDecision::Reclaim);
        c
    }

    #[test]
    fn deviation_again_within_60_s_releases() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        // the service resends the target; ramp = 4 + 900/15 = 64 s
        c.target_sent(600, secs(t0, 40));
        for s in 41..134 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing, "s={s}");
        }
        assert_eq!(c.reading(1500, secs(t0, 134), true), ConflictDecision::Release);
    }

    #[test]
    fn agreement_for_60_s_disarms() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        // Reclaim started the ramp wait (64 s, until t+104)
        for s in 41..=164 {
            assert_eq!(c.reading(600, secs(t0, s), true), ConflictDecision::Nothing);
        }
        for s in 165..195 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing);
        }
        assert_eq!(c.reading(1500, secs(t0, 195), true), ConflictDecision::Reclaim);
    }

    #[test]
    fn short_agreement_does_not_disarm() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        for s in 41..=160 {
            c.reading(600, secs(t0, s), true);
        }
        for s in 161..191 {
            c.reading(1500, secs(t0, s), true);
        }
        assert_eq!(c.reading(1500, secs(t0, 191), true), ConflictDecision::Release);
    }

    #[test]
    fn resending_same_target_does_not_reset_counters() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.reading(600, t0, true);
        c.target_sent(600, t0);
        for s in 1..10 {
            c.reading(600, secs(t0, s), true);
        }
        let mut decision = ConflictDecision::Nothing;
        let mut late = Vec::new();
        for s in 10..=134 {
            if s % 30 == 0 {
                c.target_sent(600, secs(t0, s));
            }
            let k = c.reading(1500, secs(t0, s), true);
            if k != ConflictDecision::Nothing {
                late.push((s, k));
                decision = k;
            }
        }
        assert_eq!(decision, ConflictDecision::Release);
        // Reclaim at t+40, ramp 64 s (t+104), then 30 s => Release at t+134
        assert_eq!(late, vec![(40, ConflictDecision::Reclaim), (134, ConflictDecision::Release)]);
    }

    #[test]
    fn agreement_on_same_target_disarms() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        let mut result = Vec::new();
        for s in 41..=165 {
            if s % 30 == 0 {
                c.target_sent(600, secs(t0, s));
            }
            c.reading(600, secs(t0, s), true);
        }
        // disarmed: a new deviation gives Reclaim
        for s in 166..196 {
            result.push(c.reading(1500, secs(t0, s), true));
        }
        assert!(result.iter().all(|k| *k == ConflictDecision::Nothing));
        assert_eq!(c.reading(1500, secs(t0, 196), true), ConflictDecision::Reclaim);
    }

    #[test]
    fn always_reclaims_without_synapse() {
        let t0 = Instant::now();
        let mut c = ConflictWatcher::new();
        c.target_sent(1800, t0);
        let mut decisions = Vec::new();
        for s in 0..600 {
            match c.reading(1650, secs(t0, s), false) {
                ConflictDecision::Nothing => {}
                k => decisions.push((s, k)),
            }
        }
        // ramp 4 + 150/15 = 14 s, then 30 s: every 44 s
        assert!(decisions.iter().all(|(_, k)| *k == ConflictDecision::Reclaim), "{decisions:?}");
        assert!((10..=15).contains(&decisions.len()), "{decisions:?}");
    }

    #[test]
    fn closing_synapse_disarms() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        c.reading(1500, secs(t0, 41), false);
        for s in 42..200 {
            let k = c.reading(1500, secs(t0, s), true);
            if k != ConflictDecision::Nothing {
                assert_eq!(k, ConflictDecision::Reclaim);
                return;
            }
        }
        panic!("no decision");
    }

    #[test]
    fn restart_waits_for_ramp_and_stays_armed() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        c.restart(Some(1500), secs(t0, 100)); // ramp 64 s: t+164
        for s in 100..194 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing, "s={s}");
        }
        assert_eq!(c.reading(1500, secs(t0, 194), true), ConflictDecision::Release);
    }

    #[test]
    fn reset_clears_everything() {
        let t0 = Instant::now();
        let mut c = first_reclaim(t0);
        c.reset();
        assert_eq!(c.reading(1500, secs(t0, 500), true), ConflictDecision::Nothing);
        c.target_sent(600, secs(t0, 500));
        for s in 564..594 {
            assert_eq!(c.reading(1500, secs(t0, s), true), ConflictDecision::Nothing);
        }
        assert_eq!(c.reading(1500, secs(t0, 594), true), ConflictDecision::Reclaim, "also disarmed");
    }
}
