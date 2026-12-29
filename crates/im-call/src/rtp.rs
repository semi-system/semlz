//! Packets of sound, as in RFC 3550, with a number that counts everything we send (RFC 5285).

pub const HEADER: usize = 12;
/// One channel at 16 kHz.
pub const OPUS: u8 = 112;
/// A packet holds 20 ms.
pub const SAMPLES_PER_PACKET: u32 = 320;

/// The form of the extension, its length in words, and the number of ours with its length less one.
const EXTENSION: [u8; 5] = [0xBE, 0xDE, 0, 1, 0x51];
/// The numbers of the marks for a room: with one counter, or with one for each of three.
const SHORT_MARK: u8 = 12;
const LONG_MARK: u8 = 14;

/// Counts what we send, so that the other side can put it in order.
#[derive(Clone, Debug)]
pub struct Sender {
    source: u32,
    sequence: u16,
    timestamp: u32,
    counter: u16,
    packets: u32,
    bytes: u32,
}

impl Sender {
    /// The first three should be random.
    pub fn new(source: u32, sequence: u16, timestamp: u32) -> Self {
        Self {
            source,
            sequence,
            timestamp,
            counter: 0,
            packets: 0,
            bytes: 0,
        }
    }

    /// `is_first` marks the first sound after a silence.
    pub fn next(&mut self, opus: &[u8], is_first: bool) -> Vec<u8> {
        let mut packet = begin(OPUS, is_first, self.sequence, self.timestamp, self.source);
        self.count(&mut packet);
        packet.extend(opus);
        self.sequence = self.sequence.wrapping_add(1);
        self.timestamp = self.timestamp.wrapping_add(SAMPLES_PER_PACKET);
        self.packets = self.packets.wrapping_add(1);
        let length = u32::try_from(opus.len()).unwrap_or(0);
        self.bytes = self.bytes.wrapping_add(length);
        packet
    }

    /// Gives a packet the next number of everything we send.
    pub(crate) fn count(&mut self, packet: &mut Vec<u8>) {
        self.counter = self.counter.wrapping_add(1);
        packet.extend(EXTENSION);
        packet.extend(self.counter.to_be_bytes());
        packet.push(0);
    }

    /// The same, with a mark for a room: the only layer there is, and the number among its packets.
    pub(crate) fn count_marked(&mut self, packet: &mut Vec<u8>, sequence: u16) {
        self.counter = self.counter.wrapping_add(1);
        packet.extend([EXTENSION[0], EXTENSION[1], 0, 2, EXTENSION[4]]);
        packet.extend(self.counter.to_be_bytes());
        packet.extend([SHORT_MARK << 4 | 2, 0]);
        packet.extend(sequence.to_be_bytes());
        packet.push(0);
    }

    /// Lets 20 ms pass without a packet.
    pub fn skip(&mut self) {
        self.timestamp = self.timestamp.wrapping_add(SAMPLES_PER_PACKET);
    }

    pub fn source(&self) -> u32 {
        self.source
    }

    /// The time in the sound, and how many packets and bytes there were.
    pub fn sent(&self) -> (u32, u32, u32) {
        (self.timestamp, self.packets, self.bytes)
    }
}

/// Up to where the extension follows.
pub(crate) fn begin(kind: u8, marked: bool, sequence: u16, timestamp: u32, source: u32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(1200);
    packet.extend([0x90, kind | u8::from(marked) << 7]);
    packet.extend(sequence.to_be_bytes());
    packet.extend(timestamp.to_be_bytes());
    packet.extend(source.to_be_bytes());
    packet
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    pub kind: u8,
    pub marked: bool,
    pub sequence: u16,
    pub timestamp: u32,
    pub source: u32,
    /// Counts everything that the other side sends, sound and pictures alike.
    pub counter: Option<u16>,
    /// Only in a room.
    pub mark: Option<Mark>,
    pub payload: &'a [u8],
}

/// What a packet of a picture tells in a room, where the relay may leave some of them out. A layer is three times the size
/// of the picture, counted from the smallest, plus how often it comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub layer: u8,
    /// Up to which layer everything comes. Those above it are of no use.
    pub target: u8,
    /// Takes the place of the number of the packet, which has gaps where something was left out.
    pub sequence: u16,
}

/// The counter and the mark among the parts of an extension, of which each says in one byte what it is and how long less one.
fn read_parts(mut parts: &[u8]) -> (Option<u16>, Option<Mark>) {
    let (mut counter, mut mark) = (None, None);
    while let [head, rest @ ..] = parts {
        if *head == 0 {
            parts = rest; // Between two of them.
            continue;
        }
        let Some((part, after)) = rest.split_at_checked(usize::from(head & 0x0F) + 1) else {
            break;
        };
        let two = |at: usize| Some(u16::from_be_bytes(*part.get(at..)?.first_chunk()?));
        match head >> 4 {
            5 => counter = two(0),
            number @ (SHORT_MARK | LONG_MARK) => {
                let (layer, target) = (part[0] >> 4, part[0] & 0x0F);
                let place = if number == LONG_MARK {
                    usize::from(target % 3)
                } else {
                    0
                };
                mark = two(1 + 2 * place).map(|sequence| Mark {
                    layer,
                    target,
                    sequence,
                });
            }
            _ => {}
        }
        parts = after;
    }
    (counter, mark)
}

/// `None` if this is no such packet, or there is nothing in it.
pub fn read(packet: &[u8]) -> Option<Packet<'_>> {
    let header: &[u8; HEADER] = packet.first_chunk()?;
    let [first, second, s0, s1, t0, t1, t2, t3, a, b, c, d] = *header;
    if first >> 6 != 2 {
        return None;
    }
    let mut rest = packet.get(HEADER + 4 * usize::from(first & 0x0F)..)?;
    let (mut counter, mut mark) = (None, None);
    if first & 0x10 != 0 {
        let [_, _, high, low] = *rest.first_chunk()?;
        let end = 4 + 4 * usize::from(u16::from_be_bytes([high, low]));
        if rest.get(..end)?.starts_with(&EXTENSION[..2]) {
            (counter, mark) = read_parts(&rest[4..end]);
        }
        rest = rest.get(end..)?;
    }
    if first & 0x20 != 0 {
        let padding = usize::from(*rest.last()?);
        let kept = rest.len().checked_sub(padding).filter(|_| padding > 0)?;
        rest = &rest[..kept];
    }
    (!rest.is_empty()).then_some(Packet {
        kind: second & 0x7F,
        marked: second & 0x80 != 0,
        sequence: u16::from_be_bytes([s0, s1]),
        timestamp: u32::from_be_bytes([t0, t1, t2, t3]),
        source: u32::from_be_bytes([a, b, c, d]),
        counter,
        mark,
        payload: rest,
    })
}
