//! Reports about sound and pictures, as in RFC 3550. Without them the other side shows a bad connection.

use crate::picture;
use crate::rtp::Sender;

const SENDER: u8 = 200;
const RECEIVER: u8 = 201;
const DESCRIPTION: u8 = 202;
const FEEDBACK: u8 = 205;
const LOST: u8 = 1;
const PICTURE_FEEDBACK: u8 = 206;
const PICTURE_LOST: u8 = 1;
const WHOLE: u8 = 4;

/// A moment as reports write it: seconds since 1900, and the part of a second in 2⁻³² s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub seconds: u32,
    pub fraction: u32,
}

impl Moment {
    pub fn from_unix_ms(ms: u64) -> Self {
        const FROM_1900_TO_1970: u64 = 2_208_988_800;
        // It starts again from 0 in 2036, as everybody expects.
        let seconds = (ms / 1000 + FROM_1900_TO_1970) % (1 << 32);
        let fraction = ((ms % 1000) << 32) / 1000;
        Self {
            seconds: u32::try_from(seconds).unwrap_or(0),
            fraction: u32::try_from(fraction).unwrap_or(0),
        }
    }

    /// In 2⁻¹⁶ s, which is enough to tell how long something took.
    fn middle(self) -> u32 {
        (self.seconds << 16) | (self.fraction >> 16)
    }
}

/// What has reached us from the other side.
#[derive(Clone, Debug)]
pub struct Received {
    /// How fast their time counts.
    per_ms: u64,
    source: u32,
    first: Option<u32>,
    /// With how often the numbers have started again.
    highest: u32,
    packets: u32,
    /// Expected and received at the last report.
    before: (u32, u32),
    /// How unevenly packets arrive, in samples, times 16.
    jitter: u32,
    transit: Option<u32>,
    /// The last report of the other side: its own time, and when it came.
    heard: Option<(u32, Moment)>,
}

impl Default for Received {
    fn default() -> Self {
        Self::with_clock(16_000)
    }
}

impl Received {
    /// `clock` is by how much their time goes up in a second.
    pub fn with_clock(clock: u32) -> Self {
        Self {
            per_ms: u64::from(clock / 1000),
            source: 0,
            first: None,
            highest: 0,
            packets: 0,
            before: (0, 0),
            jitter: 0,
            transit: None,
            heard: None,
        }
    }

    /// Whose packets these are.
    pub fn source(&self) -> Option<u32> {
        self.first.map(|_| self.source)
    }

    /// `now_ms` may count from any moment.
    pub fn note(&mut self, source: u32, sequence: u16, timestamp: u32, now_ms: u64) {
        if self.first.is_none() || source != self.source {
            *self = Self {
                source,
                first: Some(u32::from(sequence)),
                highest: u32::from(sequence),
                heard: self.heard,
                per_ms: self.per_ms,
                ..Self::default()
            };
        }
        let ahead = sequence.wrapping_sub(self.highest.low_16());
        if ahead < 1 << 15 {
            self.highest = self.highest.wrapping_add(u32::from(ahead));
        }
        self.packets = self.packets.wrapping_add(1);

        let arrived = now_ms.wrapping_mul(self.per_ms).low_32();
        let transit = arrived.wrapping_sub(timestamp);
        if let Some(last) = self.transit.replace(transit) {
            let difference = transit.wrapping_sub(last).cast_signed().unsigned_abs();
            // No single packet makes this absurd.
            let difference = difference.min(1 << 20);
            self.jitter = self.jitter + difference - ((self.jitter + 8) >> 4);
        }
    }

    /// The other side has told how it sends.
    pub fn heard(&mut self, sent_at: u32, now: Moment) {
        self.heard = Some((sent_at, now));
    }

    fn block(&mut self, now: Moment) -> Option<[u8; 24]> {
        let expected = self.highest.wrapping_sub(self.first?).wrapping_add(1);
        let (expected_before, packets_before) = self.before;
        self.before = (expected, self.packets);
        let expected_since = expected.wrapping_sub(expected_before);
        let received_since = self.packets.wrapping_sub(packets_before);
        let lost_since = expected_since.saturating_sub(received_since);
        let part = (u64::from(lost_since) << 8) / u64::from(expected_since.max(1));
        let lost = expected.saturating_sub(self.packets).min(0x7F_FFFF);
        let (their_time, waited) = self.heard.map_or((0, 0), |(sent_at, came)| {
            (sent_at, now.middle().wrapping_sub(came.middle()))
        });
        let mut block = [0; 24];
        block[..4].copy_from_slice(&self.source.to_be_bytes());
        block[4..8].copy_from_slice(&lost.to_be_bytes());
        block[4] = u8::try_from(part).unwrap_or(u8::MAX);
        block[8..12].copy_from_slice(&self.highest.to_be_bytes());
        block[12..16].copy_from_slice(&(self.jitter >> 4).to_be_bytes());
        block[16..20].copy_from_slice(&their_time.to_be_bytes());
        block[20..].copy_from_slice(&waited.to_be_bytes());
        Some(block)
    }
}

/// The lower parts of larger numbers.
trait Lower {
    fn low_16(self) -> u16;
    fn low_32(self) -> u32;
}

impl Lower for u32 {
    fn low_16(self) -> u16 {
        let [a, b, ..] = self.to_le_bytes();
        u16::from_le_bytes([a, b])
    }
    fn low_32(self) -> u32 {
        self
    }
}

impl Lower for u64 {
    fn low_16(self) -> u16 {
        self.low_32().low_16()
    }
    fn low_32(self) -> u32 {
        let [a, b, c, d, ..] = self.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }
}

/// Tells how much we have sent and how well the other side reaches us. To be sent every few seconds.
pub fn report(sender: &Sender, received: &mut Received, now: Moment) -> Vec<u8> {
    report_of(sender.source(), sender.sent(), received, now)
}

/// The same about our pictures and theirs.
pub fn picture_report(sender: &picture::Sender, received: &mut Received, now: Moment) -> Vec<u8> {
    report_of(sender.source(), sender.sent(), received, now)
}

fn report_of(
    source: u32,
    (timestamp, packets, bytes): (u32, u32, u32),
    received: &mut Received,
    now: Moment,
) -> Vec<u8> {
    let block = received.block(now);
    let mut report = head(
        u8::from(block.is_some()),
        SENDER,
        6 + 6 * usize::from(block.is_some()),
    );
    for number in [source, now.seconds, now.fraction, timestamp, packets, bytes] {
        report.extend(number.to_be_bytes());
    }
    report.extend(block.into_iter().flatten());
    // A name is required, and an empty one is allowed.
    report.extend(head(1, DESCRIPTION, 2));
    report.extend(source.to_be_bytes());
    report.extend([1, 0, 0, 0]);
    report
}

/// Tells how well the other side reaches us, without sending anything of the same kind ourselves.
pub fn receipt(us: u32, received: &mut Received, now: Moment) -> Vec<u8> {
    let block = received.block(now);
    let mut report = head(
        u8::from(block.is_some()),
        RECEIVER,
        1 + 6 * usize::from(block.is_some()),
    );
    report.extend(us.to_be_bytes());
    report.extend(block.into_iter().flatten());
    report
}

/// Asks for packets once more.
pub fn ask_again(us: u32, them: u32, numbers: &[u16]) -> Vec<u8> {
    let mut report = head(LOST, FEEDBACK, 2 + numbers.len());
    report.extend(us.to_be_bytes());
    report.extend(them.to_be_bytes());
    for number in numbers {
        report.extend(number.to_be_bytes());
        report.extend([0, 0]);
    }
    report
}

/// Asks for a picture that can be read without those before it.
pub fn ask_for_whole(us: u32, them: u32) -> Vec<u8> {
    let mut report = head(PICTURE_LOST, PICTURE_FEEDBACK, 2);
    report.extend(us.to_be_bytes());
    report.extend(them.to_be_bytes());
    report
}

fn head(count: u8, kind: u8, words: usize) -> Vec<u8> {
    let words = u16::try_from(words).unwrap_or(0).to_be_bytes();
    vec![0x80 | count, kind, words[0], words[1]]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// When the other side sent this, as it wants to see it again.
    pub sent_at: Option<u32>,
    /// How much of our sound gets lost, from 0 to 255.
    pub lost: Option<u8>,
    /// The numbers of packets that they want again.
    pub wanted: Vec<u16>,
    /// They cannot read our pictures until there is a whole one.
    pub wants_whole: bool,
}

/// Reads all reports of one packet that are about `source`, which is us. What makes no sense is left out.
pub fn read(mut packet: &[u8], source: u32) -> Told {
    let mut told = Told::default();
    let number = |part: &[u8], at: usize| {
        let four = part.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(four))
    };
    while let [first, kind, high, low, ..] = *packet {
        let length = 4 * (usize::from(u16::from_be_bytes([high, low])) + 1);
        if first >> 6 != 2 || length > packet.len() {
            break;
        }
        let (part, rest) = packet.split_at(length);
        packet = rest;
        let count = first & 0x1F;
        let blocks = match kind {
            SENDER => {
                told.sent_at = number(part, 8)
                    .zip(number(part, 12))
                    .map(|(seconds, fraction)| Moment { seconds, fraction }.middle());
                part.get(28..)
            }
            RECEIVER => part.get(8..),
            FEEDBACK if count == LOST && number(part, 8) == Some(source) => {
                for entry in part[12..].as_chunks::<4>().0 {
                    let first = u16::from_be_bytes([entry[0], entry[1]]);
                    let others = u16::from_be_bytes([entry[2], entry[3]]);
                    let others = (0..16).filter(|bit| others >> bit & 1 == 1);
                    told.wanted.push(first);
                    told.wanted
                        .extend(others.map(|bit| first.wrapping_add(bit + 1)));
                }
                None
            }
            PICTURE_FEEDBACK if [PICTURE_LOST, WHOLE].contains(&count) => {
                told.wants_whole = true;
                None
            }
            _ => None,
        };
        let mut blocks = blocks
            .unwrap_or_default()
            .as_chunks::<24>()
            .0
            .iter()
            .take(usize::from(count));
        if let Some(block) = blocks.find(|block| number(block.as_slice(), 0) == Some(source)) {
            told.lost = Some(block[4]);
        }
    }
    told
}
