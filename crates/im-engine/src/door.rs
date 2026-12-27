use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Wrong codes that cost nothing.
const FREE: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);

/// Makes trying out passcodes slow.
#[derive(Default)]
pub(crate) struct Door {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    wrong: u32,
    closed_until: Option<Instant>,
}

impl Door {
    /// How long nobody may try, or zero.
    pub(crate) fn wait(&self) -> Duration {
        let until = self.lock().closed_until;
        until.map_or(Duration::ZERO, |until| {
            until.saturating_duration_since(Instant::now())
        })
    }

    pub(crate) fn tried(&self, right: bool) {
        let mut state = self.lock();
        if right {
            *state = State::default();
            return;
        }
        state.wrong += 1;
        if let Some(more) = state.wrong.checked_sub(FREE) {
            let wait = FIRST_WAIT.saturating_mul(1 << more.min(10));
            state.closed_until = Some(Instant::now() + wait.min(LONGEST_WAIT));
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guessing_takes_longer_and_longer() {
        let door = Door::default();
        for _ in 0..FREE - 1 {
            door.tried(false);
        }
        assert_eq!(door.wait(), Duration::ZERO);
        door.tried(false);
        assert!((25..=30).contains(&door.wait().as_secs()));
        door.tried(false);
        assert!((55..=60).contains(&door.wait().as_secs()));
        for _ in 0..50 {
            door.tried(false);
        }
        assert!((890..=900).contains(&door.wait().as_secs()));
        door.tried(true);
        assert_eq!(door.wait(), Duration::ZERO);
    }
}
