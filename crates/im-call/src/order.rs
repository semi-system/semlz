//! Puts sound that arrives unevenly back into an even order. It waits as little as the connection allows:
//! long enough that nearly every packet is there when its turn comes, and no longer, because people
//! interrupt each other if they hear each other late.

use std::collections::BTreeMap;

const PACKET_MS: u32 = 20;
/// In packets. Less is not enough even at home, and with more nobody can talk.
const LEAST: i64 = 2;
const MOST: i64 = 15;
const MOST_IN_STORE: usize = 17;
/// More than a second behind or ahead is no late packet but another beginning.
const FAR: i64 = 50;
/// So many times nothing at all, and the other side has stopped sending.
const PAUSE: i64 = 25;
/// After so many packets that came early enough we try it with less delay.
const PATIENCE: u32 = 250;

/// What to play for the next 20 ms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Sound(Vec<u8>),
    /// Something is missing. `following` is the packet after it, which may hold a rough copy.
    Missing {
        following: Option<Vec<u8>>,
    },
    /// Nothing has come yet, or nobody is sending.
    Nothing,
}

/// One packet goes in when it arrives, and one comes out every 20 ms.
#[derive(Debug)]
pub struct Order {
    waiting: BTreeMap<i64, Vec<u8>>,
    /// Counts on where the 16 bits of a packet start again.
    newest: Option<i64>,
    /// The one to be played next. `None` until enough is there.
    turn: Option<i64>,
    /// How many packets late we play on purpose.
    delay: i64,
    /// How many times nothing is to be played, so that we get as late as that.
    owed: i64,
    /// How many times in a row nothing was there.
    empty: i64,
    /// How many turns before its own a packet came, at the worst, among the last `seen` ones.
    margin: i64,
    seen: u32,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            waiting: BTreeMap::new(),
            newest: None,
            turn: None,
            delay: LEAST + 1,
            owed: 0,
            empty: 0,
            margin: i64::MAX,
            seen: 0,
        }
    }
}

impl Order {
    /// How late we play on purpose.
    pub fn delay_ms(&self) -> u32 {
        u32::try_from(self.delay).unwrap_or(0) * PACKET_MS
    }

    pub fn put(&mut self, sequence: u16, opus: Vec<u8>) {
        let mut number = self.unfold(sequence);
        if self
            .newest
            .is_some_and(|newest| (number - newest).abs() > FAR)
        {
            self.begin_again();
            number = i64::from(sequence);
        }
        self.newest = Some(self.newest.map_or(number, |newest| newest.max(number)));
        if let Some(turn) = self.turn {
            let margin = number - turn;
            if margin < 0 {
                // Its turn is over. The next one like that is waited for, half of the way at a time
                // because it may have been the only one.
                self.get_later((1 - margin) / 2);
                return;
            }
            self.margin = self.margin.min(margin);
            self.seen += 1;
        }
        self.waiting.entry(number).or_insert(opus);
        while self.waiting.len() > MOST_IN_STORE {
            // Far too much, as after a halt of the computer: only the latest is worth hearing.
            self.waiting.pop_first();
            self.turn = self.waiting.keys().next().copied();
        }
    }

    /// What is to be heard now. To be asked for every 20 ms.
    pub fn take(&mut self) -> Next {
        let Some(turn) = self.turn else {
            if i64::try_from(self.waiting.len()).unwrap_or(i64::MAX) < self.delay {
                return Next::Nothing;
            }
            self.turn = self.waiting.keys().next().copied();
            return self.take();
        };
        if self.owed > 0 {
            self.owed -= 1;
            return Next::Missing { following: None };
        }
        if let Some(sound) = self.waiting.remove(&turn) {
            self.empty = 0;
            self.turn = Some(turn + 1);
            self.get_earlier();
            return Next::Sound(sound);
        }
        if !self.waiting.is_empty() {
            self.empty = 0;
            self.turn = Some(turn + 1);
            let following = self.waiting.get(&(turn + 1)).cloned();
            return Next::Missing { following };
        }
        self.empty += 1;
        if self.empty >= PAUSE {
            // Not the connection, so it says nothing about how long to wait.
            self.delay = (self.delay - self.empty).max(LEAST + 1);
            self.begin_again();
            return Next::Nothing;
        }
        // It may only be late: then everything moves back instead of being left out.
        self.delay += 1;
        Next::Missing { following: None }
    }

    fn get_later(&mut self, turns: i64) {
        let turns = turns.min(MOST - self.delay).max(0);
        self.delay += turns;
        self.owed += turns;
        self.margin = i64::MAX;
        self.seen = 0;
    }

    /// Leaves one packet out if all came earlier than needed for a while.
    fn get_earlier(&mut self) {
        let too_late = self.delay > MOST;
        if self.seen < PATIENCE && !too_late {
            return;
        }
        if (self.margin >= LEAST || too_late) && self.delay > LEAST {
            self.delay -= 1;
            if let Some(turn) = &mut self.turn {
                self.waiting.remove(turn);
                *turn += 1;
            }
        }
        self.margin = i64::MAX;
        self.seen = 0;
    }

    fn begin_again(&mut self) {
        *self = Self {
            delay: self.delay.min(MOST),
            ..Self::default()
        };
    }

    fn unfold(&self, sequence: u16) -> i64 {
        let Some(newest) = self.newest else {
            return i64::from(sequence);
        };
        let [low, high, ..] = newest.to_le_bytes();
        let ahead = sequence.wrapping_sub(u16::from_le_bytes([low, high]));
        newest + i64::from(ahead.cast_signed())
    }
}
