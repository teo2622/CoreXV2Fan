//! Retrying a failed operation at increasing intervals.
//! Time always comes from the caller.

use std::time::{Duration, Instant};

pub struct Backoff {
    /// Wait times (s); the last value repeats.
    table: &'static [u64],
    step: usize,
    since: Option<Instant>,
    next_time: Option<Instant>,
}

impl Backoff {
    pub fn new(table: &'static [u64]) -> Self {
        Backoff { table, step: 0, since: None, next_time: None }
    }

    /// Is it time for the next attempt? Always if there was no error.
    pub fn preset(&self, now: Instant) -> bool {
        self.next_time.is_none_or(|t| now >= t)
    }

    /// Counts the error and schedules the next attempt.
    pub fn failed(&mut self, now: Instant) {
        let secs = self.table.get(self.step).or(self.table.last()).copied().unwrap_or(0);
        self.step += 1;
        self.since.get_or_insert(now);
        self.next_time = Some(now + Duration::from_secs(secs));
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.table);
    }

    /// Has there been an error since `reset`?
    pub fn ongoing(&self) -> bool {
        self.step > 0
    }

    /// Number of consecutive errors.
    pub fn number(&self) -> usize {
        self.step
    }

    /// Time since the first error (zero without errors).
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.since.map_or(Duration::ZERO, |b| now.saturating_duration_since(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_follow_the_table_and_repeat_the_last() {
        let t0 = Instant::now();
        let secs = |s: u64| t0 + Duration::from_secs(s);
        let mut g = Backoff::new(&[1, 2, 5]);
        assert!(g.preset(t0) && !g.ongoing() && g.elapsed(t0).is_zero());
        let mut attempts = Vec::new();
        for s in 0..25 {
            if g.preset(secs(s)) {
                attempts.push(s);
                g.failed(secs(s));
            }
        }
        assert_eq!(attempts, [0, 1, 3, 8, 13, 18, 23]);
        assert_eq!((g.number(), g.elapsed(secs(25))), (7, Duration::from_secs(25)));
        g.reset();
        assert!(g.preset(secs(25)) && !g.ongoing());
        g.failed(secs(30));
        assert!(!g.preset(secs(30)) && g.preset(secs(31)), "starts over after reset");
    }
}
