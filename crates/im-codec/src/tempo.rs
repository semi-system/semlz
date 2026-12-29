//! Sound that goes by faster or slower without getting higher or lower: short parts of it are laid over each other where
//! they fit best (WSOLA).

use std::collections::VecDeque;

/// How long a part is that comes out at once, how much of it is laid over the one before, and how far the best place is
/// looked for. In parts of a second.
const PART: f64 = 0.02;
const OVER: f64 = 0.008;
const SEARCH: f64 = 0.012;

/// Left and right in turns, as everywhere here.
#[derive(Default)]
pub(crate) struct Tempo {
    out: VecDeque<f32>,
    /// What the next part is laid over.
    tail: Vec<f32>,
    /// How much of a pair has been passed too little.
    rest: f64,
}

impl Tempo {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// The next pair. `None` if `sound` is not enough for a part; at the end, `is_last`, it comes as it is.
    pub(crate) fn next(
        &mut self,
        sound: &mut VecDeque<f32>,
        rate: u32,
        speed: f64,
        is_last: bool,
    ) -> Option<(f32, f32)> {
        if self.out.is_empty() && !self.stretch(sound, rate, speed) {
            if !is_last {
                return None;
            }
            self.out.append(sound);
            self.tail.clear();
        }
        Some((self.out.pop_front()?, self.out.pop_front()?))
    }

    fn stretch(&mut self, sound: &mut VecDeque<f32>, rate: u32, speed: f64) -> bool {
        let pairs = |seconds: f64| (seconds * f64::from(rate)) as usize;
        let (part, over, search) = (pairs(PART), pairs(OVER), pairs(SEARCH));
        let passed = part as f64 * speed + self.rest;
        let needed = (search + part + over).max(passed as usize) * 2;
        if part <= over || sound.len() < needed {
            return false;
        }
        let near = &sound.make_contiguous()[..needed];
        let begin = if self.tail.is_empty() {
            0
        } else {
            best(&self.tail, near, search) * 2
        };
        let (over, part) = (over * 2, part * 2);
        let taken = &near[begin..begin + part + over];
        if self.tail.is_empty() {
            self.out.extend(&taken[..over]);
        } else {
            for (n, (old, new)) in self.tail.iter().zip(taken).enumerate() {
                let share = (n / 2) as f32 / (over / 2) as f32;
                self.out.push_back(old * (1.0 - share) + new * share);
            }
        }
        self.out.extend(&taken[over..part]);
        self.tail.clear();
        self.tail.extend(&taken[part..]);
        self.rest = passed.fract();
        sound.drain(..passed as usize * 2);
        true
    }
}

/// Where within the first pairs `near` goes on most like `tail`. Every fourth pair is enough to tell.
fn best(tail: &[f32], near: &[f32], search: usize) -> usize {
    let mono = |sound: &[f32], n: usize| sound[n * 2] + sound[n * 2 + 1];
    let likeness = |at: usize| {
        let (mut both, mut loud) = (0.0, 1e-6);
        for n in (0..tail.len() / 2).step_by(4) {
            let new = mono(near, at + n);
            both += mono(tail, n) * new;
            loud += new * new;
        }
        both / f32::sqrt(loud)
    };
    let mut found = (0, f32::MIN);
    for at in (0..search).step_by(2) {
        let like = likeness(at);
        if like > found.1 {
            found = (at, like);
        }
    }
    found.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A tone of 220 Hz, played at this speed: how long it became, and how often it crosses zero in a second.
    fn play(speed: f64) -> (f64, f64) {
        let tone = |n: u32| (f64::from(n) * 220.0 * std::f64::consts::TAU / f64::from(RATE)).sin();
        let mut sound: VecDeque<f32> = (0..RATE * 2)
            .flat_map(|n| [tone(n) as f32 * 0.5; 2])
            .collect();
        let mut tempo = Tempo::default();
        let mut out = Vec::new();
        while let Some((left, right)) = tempo.next(&mut sound, RATE, speed, true) {
            assert!(left == right && left.abs() < 0.6);
            out.push(left);
        }
        let seconds = out.len() as f64 / f64::from(RATE);
        let crossings = out.windows(2).filter(|two| two[0] < 0.0 && two[1] >= 0.0);
        (seconds, crossings.count() as f64 / seconds)
    }

    #[test]
    fn it_takes_another_time_and_sounds_as_high_as_before() {
        for speed in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let (seconds, pitch) = play(speed);
            assert!((seconds - 2.0 / speed).abs() < 0.1, "{speed}: {seconds} s");
            assert!((pitch - 220.0).abs() < 6.0, "{speed}: {pitch} Hz");
        }
    }

    #[test]
    fn it_waits_for_more_and_gives_out_the_rest_at_the_end() {
        let mut tempo = Tempo::default();
        let mut sound = VecDeque::from(vec![0.5; 100]);
        assert_eq!(tempo.next(&mut sound, RATE, 2.0, false), None);
        assert_eq!(sound.len(), 100);
        let pairs = std::iter::from_fn(|| tempo.next(&mut sound, RATE, 2.0, true));
        assert_eq!(pairs.count(), 50);
        assert!(tempo.is_empty());
    }
}
