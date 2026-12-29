//! What the relay between two people understands. Numbers of its own are little endian, those of the
//! sound behind them big endian.

use std::net::{IpAddr, SocketAddr};

const REQUEST: u8 = 1;
const ANSWER: u8 = 2;
/// The second byte of what registers us, and of the answer.
const REGISTER: [u8; 2] = [0x7E, 0x7F];
const PLAIN: u8 = 1;
const HEADER: usize = 21;

const PING: u16 = 2;
/// Somebody is no longer in the room, or nobody is.
const LEFT: u16 = 3;
const ECHO: u16 = 5;
const CALLER: u16 = 11;
const CALLED: u16 = 12;
const DURING_CALL: u16 = 32;
const ROOM: u16 = 50;
const HANG_UP: u8 = 9;
/// Asks for our address as the relay sees it.
const WITH_ADDRESS: u8 = 2;
/// The same for a room, where no other person is named.
const INTO_ROOM: u8 = 4;

/// Why somebody is no longer there: by themselves, put out, or their connection is gone. Otherwise the call is over for all.
const WENT: [u8; 3] = [0, 2, 98];
const ENDED: u8 = 1;

/// An echo belongs to no call, so it carries these two instead.
const ECHO_FROM: u32 = 0x003E_9765;
const ECHO_TOKEN: u32 = 0x012F_833C;

/// Our camera was switched on or off.
const CAMERA_ON: u8 = 7;
const CAMERA_OFF: u8 = 8;

/// Which sizes of a picture somebody has, and which ones somebody wants.
const OFFERED: u8 = 12;
const WANTED: u8 = 13;
/// Nothing of this one.
pub const NONE: u8 = 0xFF;

const SOUND_OUT: u8 = 0x03;
const PICTURE_OUT: u8 = 0x0D;
const REPORT_OUT: u8 = 0x05;
const PICTURE_REPORT_OUT: u8 = 0x0F;

/// Who takes part in a call, as the relay knows them.
#[derive(Clone, Copy)]
pub struct Parties<'a> {
    /// Short ids, which the server tells when it is asked for a call.
    pub us: u32,
    pub them: u32,
    pub call: u32,
    /// The secret that both sides show to the relay.
    pub session: &'a str,
    pub we_called: bool,
    /// There may be more than two. `them` and `call` mean nothing to the relay then.
    pub is_room: bool,
}

fn request(kind: u8, number: u32, from: u32, token: u32, command: u16, part: u8) -> Vec<u8> {
    let mut packet = vec![REQUEST, kind];
    packet.extend(0_u32.to_le_bytes());
    packet.extend(number.to_le_bytes());
    packet.extend(from.to_le_bytes());
    packet.extend(token.to_le_bytes());
    packet.extend(command.to_le_bytes());
    packet.push(part);
    packet
}

/// With its length in two bytes before it. Nothing that long is ever sent.
fn add_text(packet: &mut Vec<u8>, text: &str) {
    let length = u16::try_from(text.len()).unwrap_or(u16::MAX);
    packet.extend(length.to_le_bytes());
    packet.extend(&text.as_bytes()[..usize::from(length)]);
}

/// Tells the relay that we take part in the call. To be repeated until it answers.
pub fn register(who: &Parties<'_>) -> Vec<u8> {
    let command = if who.we_called { CALLER } else { CALLED };
    let (part, call, them) = if who.is_room {
        (INTO_ROOM, 0, 0)
    } else {
        (WITH_ADDRESS, who.call, who.them)
    };
    let mut packet = request(REGISTER[0], 0, who.us, 0, command, part);
    packet.extend(call.to_le_bytes());
    packet.extend(them.to_le_bytes());
    add_text(&mut packet, who.session);
    packet
}

/// Comes back as it is, which tells how far away the relay is.
pub fn echo(number: u32, seconds: u64) -> Vec<u8> {
    let mut packet = request(PLAIN, number, ECHO_FROM, ECHO_TOKEN, ECHO, 0);
    add_text(&mut packet, &seconds.to_string());
    packet
}

/// Keeps the way through the routers open.
pub fn ping(who: &Parties<'_>, token: u32) -> Vec<u8> {
    let mut packet = request(PLAIN, 0, who.us, token, PING, 1);
    add_text(&mut packet, who.session);
    packet
}

pub fn hang_up(who: &Parties<'_>) -> Vec<u8> {
    let mut packet = request(PLAIN, 0, who.us, who.call, DURING_CALL, HANG_UP);
    // Only here the length has four bytes.
    let length = u32::try_from(who.session.len()).unwrap_or(0);
    packet.extend(length.to_le_bytes());
    packet.extend(who.session.as_bytes());
    packet
}

/// We go, and the others stay. A 1 for the part would end the call for all of them.
pub fn leave(who: &Parties<'_>, token: u32) -> Vec<u8> {
    let mut packet = request(REGISTER[0], 0, who.us, token, LEFT, 0);
    packet.extend(who.call.to_le_bytes());
    packet
}

/// One size in which a picture can be had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// By which it is asked for.
    pub id: u8,
    pub kbit: u32,
    pub width: u16,
    pub height: u16,
}

/// Tells everybody in the room in which sizes our picture comes, the smallest first.
pub fn offer(who: &Parties<'_>, token: u32, number: u32, qualities: &[Quality]) -> Vec<u8> {
    let mut list = vec![u8::try_from(qualities.len()).unwrap_or(0)];
    for quality in qualities {
        list.push(quality.id);
        list.extend(quality.kbit.to_le_bytes());
        list.extend(quality.width.to_le_bytes());
        list.extend(quality.height.to_le_bytes());
    }
    with_list(who, token, number, OFFERED, &list)
}

/// Asks for the pictures of these people, each in the size with that id, or [`NONE`]. Nothing comes without it.
pub fn want(who: &Parties<'_>, token: u32, number: u32, wanted: &[(u32, u8)]) -> Vec<u8> {
    let mut list = vec![u8::try_from(wanted.len()).unwrap_or(0)];
    for (person, quality) in wanted {
        list.extend(person.to_le_bytes());
        list.push(*quality);
    }
    with_list(who, token, number, WANTED, &list)
}

fn with_list(who: &Parties<'_>, token: u32, number: u32, part: u8, list: &[u8]) -> Vec<u8> {
    let mut packet = request(PLAIN, number, who.us, token, DURING_CALL, part);
    packet.extend(u16::try_from(list.len()).unwrap_or(0).to_le_bytes());
    packet.extend(list);
    packet
}

/// Tells the other side whether there is a picture of us. `number` counts these.
pub fn camera(who: &Parties<'_>, token: u32, number: u32, is_on: bool) -> Vec<u8> {
    let part = if is_on { CAMERA_ON } else { CAMERA_OFF };
    let mut packet = request(PLAIN, number, who.us, token, DURING_CALL, part);
    // The length of the reason, and no reason.
    packet.extend(4_u32.to_le_bytes());
    packet.extend(0_u32.to_le_bytes());
    packet
}

pub fn picture(token: u32, rtp: &[u8]) -> Vec<u8> {
    wrap(PICTURE_OUT, token, rtp)
}

pub fn sound(token: u32, rtp: &[u8]) -> Vec<u8> {
    wrap(SOUND_OUT, token, rtp)
}

pub fn report(token: u32, rtcp: &[u8]) -> Vec<u8> {
    wrap(REPORT_OUT, token, rtcp)
}

/// About the pictures.
pub fn picture_report(token: u32, rtcp: &[u8]) -> Vec<u8> {
    wrap(PICTURE_REPORT_OUT, token, rtcp)
}

fn wrap(kind: u8, token: u32, inner: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(5 + inner.len());
    packet.push(kind);
    packet.extend(token.to_le_bytes());
    packet.extend(inner);
    packet
}

#[derive(Debug, PartialEq, Eq)]
pub enum FromRelay<'a> {
    /// We take part. The token goes with everything that we send.
    Registered {
        token: u32,
        /// Ours, as seen from outside. We tell it to nobody.
        address: Option<SocketAddr>,
    },
    Refused(i32),
    Echo {
        number: u32,
    },
    /// Sound or a picture.
    Media(&'a [u8]),
    Report(&'a [u8]),
    /// Everybody who is in the room now.
    Room(Vec<u32>),
    /// One of them went, or was put out.
    Left(u32),
    /// The call is over for all.
    Ended,
    /// Somebody in the room tells in which sizes their picture comes, the smallest first.
    Offers {
        who: u32,
        ids: Vec<u8>,
    },
}

/// `None` for what we do not know, and for whatever strangers may send us.
pub fn read(packet: &[u8]) -> Option<FromRelay<'_>> {
    match *packet.first()? {
        REQUEST | ANSWER if packet.len() >= HEADER => read_answer(packet),
        // One byte of the relay, or its token as well.
        kind @ 0x03..=0x10 => {
            let behind = |start: usize| packet.get(start..).filter(|inner| is_version_2(inner));
            // It is not certain which reports have a token before them, but they tell their own length.
            let report = [1, 5].into_iter().filter_map(behind);
            if let Some(report) = report.into_iter().find(|inner| is_report(inner)) {
                return Some(FromRelay::Report(report));
            }
            let start = match kind {
                0x04 | 0x07 | 0x0E => 1,
                0x03 | 0x0D => 5,
                _ => return None,
            };
            let media = behind(start).filter(|inner| inner.len() > crate::rtp::HEADER);
            media.map(FromRelay::Media)
        }
        _ if is_report(packet) => Some(FromRelay::Report(packet)),
        _ => None,
    }
}

fn is_version_2(inner: &[u8]) -> bool {
    inner.first().is_some_and(|first| first >> 6 == 2)
}

fn is_report(inner: &[u8]) -> bool {
    let [first, 200..=207, high, low, ..] = *inner else {
        return false;
    };
    let length = 4 * (usize::from(u16::from_be_bytes([high, low])) + 1);
    first >> 6 == 2 && length <= inner.len()
}

fn read_answer(packet: &[u8]) -> Option<FromRelay<'_>> {
    let four = |at: usize| packet.get(at..at + 4)?.try_into().ok();
    let number = |at: usize| four(at).map(u32::from_le_bytes);
    let command = u16::from_le_bytes([packet[18], packet[19]]);
    if command == ECHO && packet[1] == PLAIN {
        return Some(FromRelay::Echo { number: number(6)? });
    }
    if packet[0] == REQUEST && command == DURING_CALL && packet[20] == OFFERED {
        const ENTRY: usize = 9;
        let (count, list) = packet.get(HEADER + 2..)?.split_first()?;
        let list = list.as_chunks::<ENTRY>().0.iter().take(usize::from(*count));
        return Some(FromRelay::Offers {
            who: number(10)?,
            ids: list.map(|entry| entry[0]).collect(),
        });
    }
    if packet[0] == ANSWER && command == ROOM {
        let (people, rest) = packet[HEADER..].as_chunks();
        let people = people.iter().map(|id| u32::from_le_bytes(*id));
        return rest.is_empty().then(|| FromRelay::Room(people.collect()));
    }
    if packet[0] == ANSWER && command == LEFT {
        return match packet[20] {
            ENDED => Some(FromRelay::Ended),
            why if WENT.contains(&why) => Some(FromRelay::Left(number(10)?)),
            _ => None,
        };
    }
    if !REGISTER.contains(&packet[1]) || ![CALLER, CALLED].contains(&command) {
        return None;
    }
    let result = i32::from_le_bytes(four(HEADER)?);
    if result != 0 {
        return Some(FromRelay::Refused(result));
    }
    let token = number(HEADER + 8)?;
    let length = packet.get(HEADER + 12..HEADER + 14);
    let address = length.and_then(|length| {
        let length = usize::from(u16::from_le_bytes(length.try_into().ok()?));
        let text = packet.get(HEADER + 14..)?.get(..length)?;
        let (host, port) = std::str::from_utf8(text)
            .ok()?
            .trim()
            .rsplit_once(['|', ':'])?;
        let host: IpAddr = host.trim().parse().ok()?;
        Some(SocketAddr::new(host, port.trim().parse().ok()?))
    });
    Some(FromRelay::Registered { token, address })
}
