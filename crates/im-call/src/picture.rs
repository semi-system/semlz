//! Encoded pictures as packets. A large one is cut up, and put together again on the other side, where packets
//! come late, twice, in another order or never. Pictures build upon those before them, so that after a loss
//! nothing can be shown until there is a whole one.

use std::collections::BTreeMap;

use crate::rtp::{self, Packet};

/// The time in packets counts so fast.
pub const CLOCK: u32 = 90_000;
/// Of a picture, in one packet.
const PART: usize = 1140;

const FIRST: [u8; 2] = [0x1C, 0x80];
const BETWEEN: [u8; 2] = [0x1C, 0x00];
const LAST: [u8; 2] = [0x1C, 0x40];

/// So long is waited for a packet that others have overtaken.
const PATIENCE_MS: u64 = 150;
/// So many packets are kept at most, about 2 MB. They come from strangers.
const KEPT: usize = 2048;
/// So many are asked for again at once.
const ASKED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
}

/// Only measures how much the way can carry. It has a number like a picture, but nothing to see.
const MEASURES: u8 = 100;

/// What a kind of packet has: pictures of which codec, and whether they are whole ones or what is needed
/// to read them. `None` if it is something else.
fn known(kind: u8) -> Option<(Codec, bool)> {
    match kind {
        97 => Some((Codec::H264, false)),
        98 => Some((Codec::H264, true)),
        121 => Some((Codec::Hevc, true)),
        122 => Some((Codec::Hevc, false)),
        _ => None,
    }
}

/// Turns our pictures into packets.
#[derive(Clone, Debug)]
pub struct Sender {
    source: u32,
    sequence: u16,
    packets: u32,
    bytes: u32,
    timestamp: u32,
    is_marked: bool,
}

impl Sender {
    /// Both should be random.
    pub fn new(source: u32, sequence: u16) -> Self {
        Self {
            source,
            sequence,
            packets: 0,
            bytes: 0,
            timestamp: 0,
            is_marked: false,
        }
    }

    /// The relay of a room wants to know more about each packet.
    pub fn for_room(self) -> Self {
        Self {
            is_marked: true,
            ..self
        }
    }

    /// `h264` is one picture in the form of Annex B, with everything needed to read it if it is a whole
    /// one. Sound and pictures are counted together, by `sound`.
    pub fn next(
        &mut self,
        sound: &mut rtp::Sender,
        h264: &[u8],
        is_whole: bool,
        timestamp: u32,
    ) -> Vec<Vec<u8>> {
        self.timestamp = timestamp;
        let count = h264.len().div_ceil(PART);
        let parts = h264.chunks(PART).enumerate();
        let packets = parts.map(|(place, part)| {
            let is_last = place + 1 == count;
            let mark: &[u8] = match place {
                _ if count == 1 => &[],
                0 => &FIRST,
                _ if is_last => &LAST,
                _ => &BETWEEN,
            };
            let kind = 97 + u8::from(is_whole);
            let mut packet = rtp::begin(kind, is_last, self.sequence, timestamp, self.source);
            if self.is_marked {
                sound.count_marked(&mut packet, self.sequence);
            } else {
                sound.count(&mut packet);
            }
            packet.extend(mark);
            packet.extend(part);
            self.sequence = self.sequence.wrapping_add(1);
            self.packets = self.packets.wrapping_add(1);
            let length = u32::try_from(mark.len() + part.len()).unwrap_or(0);
            self.bytes = self.bytes.wrapping_add(length);
            packet
        });
        packets.collect()
    }

    pub fn source(&self) -> u32 {
        self.source
    }

    /// The time of the latest picture, and how many packets and bytes there were.
    pub fn sent(&self) -> (u32, u32, u32) {
        (self.timestamp, self.packets, self.bytes)
    }
}

/// Something for the decoder, in the form of Annex B. What is needed to read pictures may come by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub codec: Codec,
    pub is_whole: bool,
    pub timestamp: u32,
    pub bytes: Vec<u8>,
}

struct Part {
    codec: Codec,
    is_whole: bool,
    timestamp: u32,
    arrived_ms: u64,
    /// It came only to be counted.
    is_empty: bool,
    payload: Vec<u8>,
}

impl Part {
    /// Annex B begins with zeros, so this cannot be taken for a small picture.
    fn is_after_first(&self) -> bool {
        self.payload.starts_with(&BETWEEN) || self.payload.starts_with(&LAST)
    }
}

/// Puts the pictures of the other side together. Times are those of any clock that only goes forward.
#[derive(Default)]
pub struct Assembler {
    /// By their number, which goes on where the one in the packet begins again.
    parts: BTreeMap<i64, Part>,
    highest: Option<i64>,
    /// The number the next picture begins with.
    next: i64,
    /// Whether pictures can be read, because none has been missed since the last whole one.
    follows: bool,
}

impl Assembler {
    /// Whether it belongs to a picture at all.
    pub fn put(&mut self, packet: &Packet<'_>, now_ms: u64) -> bool {
        let is_empty = packet.kind == MEASURES;
        if is_empty && self.highest.is_none() {
            return true;
        }
        let Some((codec, is_whole)) =
            known(packet.kind).or(is_empty.then_some((Codec::H264, false)))
        else {
            return false;
        };
        let number = match self.highest {
            // The nearest one with these 16 bits.
            Some(highest) => {
                let ahead = packet.sequence.wrapping_sub(highest as u16) as i16;
                highest + i64::from(ahead)
            }
            None => i64::from(packet.sequence),
        };
        if self.highest.is_none() {
            self.next = number;
        }
        if number < self.next {
            return true;
        }
        self.highest = self.highest.max(Some(number));
        self.parts.entry(number).or_insert_with(|| Part {
            codec,
            is_whole,
            timestamp: packet.timestamp,
            arrived_ms: now_ms,
            is_empty,
            payload: if is_empty {
                Vec::new()
            } else {
                packet.payload.to_vec()
            },
        });
        if self.parts.len() > KEPT {
            self.parts.clear();
            self.next = number + 1;
            self.follows = false;
        }
        true
    }

    /// The next picture that can be read, if all of it is here.
    pub fn next(&mut self, now_ms: u64) -> Option<Picture> {
        loop {
            while self.parts.get(&self.next).is_some_and(|part| part.is_empty) {
                self.parts.remove(&self.next);
                self.next += 1;
            }
            if !self.follows {
                self.find_whole();
            }
            match self.end_of(self.next) {
                End::At(last) => {
                    self.follows = true;
                    return Some(self.take(last));
                }
                End::Unknown => {
                    // Whatever came later has been waiting for it since then.
                    let later = self.parts.range(self.next_gap()..).map(|(_, part)| part);
                    let since = later.map(|part| part.arrived_ms).min()?;
                    if now_ms.saturating_sub(since) < PATIENCE_MS {
                        return None;
                    }
                }
                End::Never => {}
            }
            // Something is lost for good. At least one number is passed, so this ends, and a hole is passed
            // at once, however large it is.
            self.follows = false;
            let mut later = self.parts.range(self.next + 1..);
            let after_all = self.highest? + 1;
            self.next = later.next().map_or(after_all, |(number, _)| *number);
            self.parts = self.parts.split_off(&self.next);
            if self.parts.is_empty() {
                return None;
            }
        }
    }

    /// Whether the other side has to send a whole picture before anything can be shown again.
    pub fn needs_whole(&self) -> bool {
        self.highest.is_some() && !self.follows
    }

    /// What could still help if it was sent again.
    pub fn missing(&self) -> Vec<u16> {
        let Some(highest) = self.highest else {
            return Vec::new();
        };
        let gaps = (self.next..highest).filter(|number| !self.parts.contains_key(number));
        gaps.take(ASKED).map(|number| number as u16).collect()
    }

    /// Goes to the first one that stands by itself. If there is none, only to where one may still begin.
    fn find_whole(&mut self) {
        let begins = |part: &Part| part.is_whole && !part.is_after_first();
        let mut found = self.parts.iter().filter(|(_, part)| begins(part));
        if let Some((&number, _)) = found.next() {
            self.next = number;
            self.parts = self.parts.split_off(&number);
        }
    }

    fn end_of(&self, first: i64) -> End {
        let Some(part) = self.parts.get(&first) else {
            return End::Unknown;
        };
        if !self.follows && !part.is_whole || part.is_after_first() {
            return End::Never;
        }
        if !part.payload.starts_with(&FIRST) {
            return End::At(first);
        }
        for number in first + 1.. {
            let Some(next) = self.parts.get(&number) else {
                return End::Unknown;
            };
            if next.is_empty {
                continue;
            }
            if !next.is_after_first() || next.timestamp != part.timestamp {
                return End::Never;
            }
            if next.payload.starts_with(&LAST) {
                return End::At(number);
            }
        }
        End::Never
    }

    /// The first number that is not here.
    fn next_gap(&self) -> i64 {
        let mut number = self.next;
        while self.parts.contains_key(&number) {
            number += 1;
        }
        number
    }

    fn take(&mut self, last: i64) -> Picture {
        let later = self.parts.split_off(&(last + 1));
        let parts = std::mem::replace(&mut self.parts, later);
        self.next = last + 1;
        let is_cut = parts.len() > 1;
        let mut picture = Picture {
            codec: Codec::H264,
            is_whole: false,
            timestamp: 0,
            bytes: Vec::with_capacity(parts.values().map(|part| part.payload.len()).sum()),
        };
        for part in parts.values().filter(|part| !part.is_empty) {
            picture.codec = part.codec;
            picture.is_whole = part.is_whole;
            picture.timestamp = part.timestamp;
            let skipped = if is_cut { FIRST.len() } else { 0 };
            picture.bytes.extend(&part.payload[skipped..]);
        }
        picture
    }
}

enum End {
    At(i64),
    /// Something is not here yet.
    Unknown,
    /// This is no picture, or one that cannot be read.
    Never,
}
