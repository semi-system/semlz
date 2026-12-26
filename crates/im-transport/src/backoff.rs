use std::time::Duration;

const FIRST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(30);

/// How long to wait before connecting again: twice as long each time, up to 30 seconds.
#[derive(Debug)]
pub struct Backoff(Duration);

impl Default for Backoff {
    fn default() -> Self {
        Self(FIRST)
    }
}

impl Backoff {
    /// `unit` is a random number from 0 to 1. It decides half of the wait, so that many clients
    /// losing the same server do not all return at the same moment.
    pub fn next(&mut self, unit: f64) -> Duration {
        let full = self.0;
        self.0 = (full * 2).min(LONGEST);
        let unit = if unit.is_finite() {
            unit.clamp(0.0, 1.0)
        } else {
            0.0
        };
        full.mul_f64(0.5 + unit / 2.0)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
