use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

/// Wrong codes that cost nothing.
const FREE: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);

/// Makes trying out passcodes slow, also for whoever starts the application anew.
#[derive(Default)]
pub(crate) struct Door {
    state: Mutex<State>,
}

#[derive(Clone, Copy, Default)]
struct State {
    /// What was kept by an earlier run has been read.
    known: bool,
    wrong: u32,
    /// In seconds since 1970, or 0.
    closed_until: u64,
}

impl Door {
    /// `kept` is asked once for what [`Self::tried`] gave to an earlier run.
    pub(crate) fn remember(&self, kept: impl FnOnce() -> Option<Vec<u8>>) {
        let mut state = self.lock();
        if state.known {
            return;
        }
        state.known = true;
        let kept = kept().unwrap_or_default();
        let Some((wrong, until)) = kept.split_first_chunk() else {
            return;
        };
        state.wrong = u32::from_le_bytes(*wrong);
        state.closed_until = until.try_into().map_or(0, u64::from_le_bytes);
    }

    /// How long nobody may try, or zero.
    pub(crate) fn wait(&self) -> Duration {
        let left = self.lock().closed_until.saturating_sub(now_s());
        // The clock may have been set back.
        Duration::from_secs(left).min(LONGEST_WAIT)
    }

    /// Returns what is to be kept for the next run, or nothing if there is no need.
    pub(crate) fn tried(&self, right: bool) -> Option<Vec<u8>> {
        let mut state = self.lock();
        if right {
            *state = State {
                known: true,
                ..State::default()
            };
            return None;
        }
        state.wrong = state.wrong.saturating_add(1);
        if let Some(more) = state.wrong.checked_sub(FREE) {
            let wait = FIRST_WAIT.saturating_mul(1 << more.min(10));
            state.closed_until = now_s() + wait.min(LONGEST_WAIT).as_secs();
        }
        let kept = [
            &state.wrong.to_le_bytes()[..],
            &state.closed_until.to_le_bytes(),
        ];
        Some(kept.concat())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn now_s() -> u64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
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
        let kept = door.tried(false);
        assert!((55..=60).contains(&door.wait().as_secs()));

        let next = Door::default();
        next.remember(|| kept);
        next.remember(|| panic!("only once"));
        assert!((55..=60).contains(&next.wait().as_secs()));
        for damaged in [None, Some(vec![]), Some(vec![9; 5])] {
            let door = Door::default();
            door.remember(|| damaged);
            assert_eq!(door.wait(), Duration::ZERO);
        }

        for _ in 0..50 {
            door.tried(false);
        }
        assert!((890..=900).contains(&door.wait().as_secs()));
        assert_eq!(door.tried(true), None);
        assert_eq!(door.wait(), Duration::ZERO);
    }
}
