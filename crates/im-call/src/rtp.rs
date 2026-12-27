//! Packets of sound, as in RFC 3550, with a number that counts everything we send (RFC 5285).

pub const HEADER: usize = 12;
/// One channel at 16 kHz.
pub const OPUS: u8 = 112;
/// A packet holds 20 ms.
pub const SAMPLES_PER_PACKET: u32 = 320;

/// The form of the extension, its length in words, and the number of ours with its length less one.
const EXTENSION: [u8; 5] = [0xBE, 0xDE, 0, 1, 0x51];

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
    pub payload: &'a [u8],
}

/// `None` if this is no such packet, or there is nothing in it.
pub fn read(packet: &[u8]) -> Option<Packet<'_>> {
    let header: &[u8; HEADER] = packet.first_chunk()?;
    let [first, second, s0, s1, t0, t1, t2, t3, a, b, c, d] = *header;
    if first >> 6 != 2 {
        return None;
    }
    let mut rest = packet.get(HEADER + 4 * usize::from(first & 0x0F)..)?;
    if first & 0x10 != 0 {
        let [_, _, high, low] = *rest.first_chunk()?;
        rest = rest.get(4 + 4 * usize::from(u16::from_be_bytes([high, low]))..)?;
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
        payload: rest,
    })
}
