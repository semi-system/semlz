//! What one hears while a call rings, made here instead of played from files.

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, PoisonError};

use im_codec::{Output, Player, Sound};

const RATE: u32 = 16_000;
/// Longer than anything rings.
const SECONDS: usize = 61;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ring {
    /// Somebody calls.
    Here,
    /// It rings at the other side.
    There,
    /// They do not want to, or are talking to somebody else.
    Busy,
}

/// Rings one thing at a time.
pub(crate) struct Bell {
    player: Player,
    now: Mutex<Option<Ring>>,
}

impl Bell {
    #[cfg(test)]
    pub(crate) fn now(&self) -> Option<Ring> {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn new(output: Output) -> Self {
        Self {
            player: Player::new(output),
            now: Mutex::default(),
        }
    }

    /// `wanted` tells what should ring by the time it is asked. May take a moment, until the loudspeaker is
    /// there.
    pub(crate) fn ring(&self, wanted: impl FnOnce() -> Option<Ring>) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        let ring = wanted();
        if *now == ring {
            return;
        }
        *now = ring;
        self.player.stop();
        if let Some(ring) = ring {
            // Without a loudspeaker there is still the window.
            let _ = self.player.play("ring", Arc::new(sound(ring)));
        }
    }
}

/// Notes as hertz, when they begin and how long they last, both in ms, and after how long all begins again.
fn melody(ring: Ring) -> (&'static [(f32, u32, u32)], u32) {
    match ring {
        Ring::Here => (
            &[
                (659.3, 0, 260),
                (784.0, 180, 260),
                (987.8, 360, 420),
                (659.3, 900, 260),
                (784.0, 1080, 260),
                (1174.7, 1260, 520),
            ],
            3200,
        ),
        Ring::There => (&[(425.0, 0, 1000)], 5000),
        Ring::Busy => (
            &[(425.0, 0, 250), (425.0, 500, 250), (425.0, 1000, 250)],
            u32::MAX,
        ),
    }
}

fn sound(ring: Ring) -> Sound {
    let (notes, again) = melody(ring);
    let samples_of = |ms: u32| ms as usize * RATE as usize / 1000;
    let end = notes
        .iter()
        .map(|(_, begin, long)| samples_of(begin + long))
        .max()
        .unwrap_or(0);
    let mut once = vec![0.0_f32; end];
    for (hertz, begin, long) in notes {
        let (begin, long) = (samples_of(*begin), samples_of(*long));
        for (n, sample) in once[begin..begin + long].iter_mut().enumerate() {
            let turn = n as f32 * hertz / RATE as f32 * TAU;
            // Begins and ends softly, or it would click.
            let edge = (n.min(long - n) as f32 / 160.0).min(1.0);
            let fade = if ring == Ring::Here {
                1.0 - 0.7 * n as f32 / long as f32
            } else {
                1.0
            };
            *sample += 0.16 * edge * fade * (turn.sin() + 0.3 * (2.0 * turn).sin());
        }
    }
    let samples = if again == u32::MAX {
        once
    } else {
        let again = samples_of(again);
        (0..SECONDS * RATE as usize)
            .map(|n| once.get(n % again).copied().unwrap_or(0.0))
            .collect()
    };
    Sound {
        rate: RATE,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ring_can_be_heard_and_none_is_too_loud() {
        for ring in [Ring::Here, Ring::There, Ring::Busy] {
            let sound = sound(ring);
            let loudest = sound
                .samples
                .iter()
                .fold(0.0_f32, |most, sample| most.max(sample.abs()));
            assert!((0.1..0.6).contains(&loudest), "{ring:?}: {loudest}");
            assert!(
                sound
                    .samples
                    .iter()
                    .any(|sample| sample.abs() < f32::EPSILON),
                "{ring:?} has pauses"
            );
        }
        assert_eq!(sound(Ring::Here).samples.len(), SECONDS * RATE as usize);
        assert!(sound(Ring::Busy).samples.len() < 2 * RATE as usize);
    }
}
