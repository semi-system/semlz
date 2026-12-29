use std::net::SocketAddr;

use im_call::relay::{self, FromRelay, Parties};
use im_call::rtcp::{self, Moment, Received};
use im_call::rtp::{self, Sender};

const WHO: Parties<'_> = Parties {
    us: 0x0102_0304,
    them: 0x0506_0708,
    call: 0x1112_1314,
    session: "ab",
    we_called: true,
    is_room: false,
};

/// What the relay answers, by the notes of other projects.
fn answer(kind: u8, command: u8, body: &[u8]) -> Vec<u8> {
    let mut packet = vec![2, kind];
    packet.extend([0; 16]);
    packet.extend([command, 0, 2]);
    packet.extend(body);
    packet
}

#[test]
fn registering_says_who_calls_whom() {
    let packet = relay::register(&WHO);
    let mut expected = vec![1, 0x7E, 0, 0, 0, 0, 0, 0, 0, 0];
    expected.extend([4, 3, 2, 1, 0, 0, 0, 0, 11, 0, 2]);
    expected.extend([0x14, 0x13, 0x12, 0x11, 8, 7, 6, 5, 2, 0, b'a', b'b']);
    assert_eq!(packet, expected);
    let called = relay::register(&Parties {
        we_called: false,
        ..WHO
    });
    assert_eq!(called[18], 12);
}

#[test]
fn a_room_is_entered_without_naming_anybody() {
    let packet = relay::register(&Parties {
        we_called: false,
        is_room: true,
        ..WHO
    });
    let mut expected = vec![4, 3, 2, 1, 0, 0, 0, 0, 12, 0, 4];
    expected.extend([0, 0, 0, 0, 0, 0, 0, 0, 2, 0, b'a', b'b']);
    assert_eq!(packet[10..], expected);
}

#[test]
fn the_relay_tells_who_is_in_the_room() {
    let told = |command: u8, part: u8, body: &[u8]| {
        let mut packet = vec![2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0];
        packet.extend([command, 0, part]);
        packet.extend(body);
        packet
    };
    let people = told(50, 0, &[7, 0, 0, 0, 1, 2, 0, 0]);
    assert_eq!(relay::read(&people), Some(FromRelay::Room(vec![7, 0x0201])));
    let nobody = told(50, 0, &[]);
    assert_eq!(relay::read(&nobody), Some(FromRelay::Room(vec![])));
    assert_eq!(relay::read(&told(50, 0, &[7, 0, 0])), None);
    for why in [0, 98, 2] {
        assert_eq!(relay::read(&told(3, why, &[])), Some(FromRelay::Left(7)));
    }
    assert_eq!(relay::read(&told(3, 1, &[])), Some(FromRelay::Ended));
    assert_eq!(relay::read(&told(3, 5, &[])), None);
}

#[test]
fn people_in_a_room_offer_and_want_pictures() {
    let quality = relay::Quality {
        id: 2,
        kbit: 600,
        width: 640,
        height: 360,
    };
    let offer = relay::offer(&WHO, 0xA1A2_A3A4, 3, &[quality]);
    let mut expected = vec![
        1, 1, 0, 0, 0, 0, 3, 0, 0, 0, 4, 3, 2, 1, 0xA4, 0xA3, 0xA2, 0xA1, 32, 0, 12,
    ];
    expected.extend([10, 0, 1, 2, 0x58, 2, 0, 0, 0x80, 2, 0x68, 1]);
    assert_eq!(offer, expected);
    // The others get it as it is.
    let offers = |ids| Some(FromRelay::Offers { who: WHO.us, ids });
    assert_eq!(relay::read(&offer), offers(vec![2]));
    assert_eq!(relay::read(&offer[..30]), offers(vec![]));
    assert_eq!(relay::read(&offer[..23]), None);

    let want = relay::want(&WHO, 0xA1A2_A3A4, 4, &[(7, 1), (0x0201, relay::NONE)]);
    assert_eq!(
        want[18..],
        [32, 0, 13, 11, 0, 2, 7, 0, 0, 0, 1, 1, 2, 0, 0, 0xFF]
    );
    let leave = relay::leave(&WHO, 0xA1A2_A3A4);
    assert_eq!(leave[..2], [1, 0x7E]);
    assert_eq!(
        leave[14..],
        [0xA4, 0xA3, 0xA2, 0xA1, 3, 0, 0, 0x14, 0x13, 0x12, 0x11]
    );
}

#[test]
fn a_ping_and_the_end_name_the_session() {
    let ping = relay::ping(&WHO, 0xA1A2_A3A4);
    assert_eq!(ping[..2], [1, 1]);
    assert_eq!(
        ping[10..],
        [
            4, 3, 2, 1, 0xA4, 0xA3, 0xA2, 0xA1, 2, 0, 1, 2, 0, b'a', b'b'
        ]
    );
    let end = relay::hang_up(&WHO);
    assert_eq!(
        end[10..],
        [
            4, 3, 2, 1, 0x14, 0x13, 0x12, 0x11, 32, 0, 9, 2, 0, 0, 0, b'a', b'b'
        ]
    );
}

#[test]
fn an_echo_is_recognized_when_it_comes_back() {
    let packet = relay::echo(7, 1_766_700_000);
    assert_eq!(packet[21..], *b"\x0a\x001766700000");
    assert_eq!(relay::read(&packet), Some(FromRelay::Echo { number: 7 }));
}

#[test]
fn the_relay_welcomes_or_refuses_us() {
    let mut body = vec![0; 8];
    body.extend([0xA4, 0xA3, 0xA2, 0xA1, 14, 0]);
    body.extend(b"192.0.2.7|4200");
    let address: SocketAddr = "192.0.2.7:4200".parse().unwrap();
    let registered = |address| FromRelay::Registered {
        token: 0xA1A2_A3A4,
        address,
    };
    let packet = answer(0x7E, 11, &body);
    assert_eq!(relay::read(&packet), Some(registered(Some(address))));
    for broken in [&body[..12], &body[..20]] {
        let packet = answer(0x7F, 12, broken);
        assert_eq!(relay::read(&packet), Some(registered(None)));
    }
    let refused = answer(0x7E, 11, &(-106_i32).to_le_bytes());
    assert_eq!(relay::read(&refused), Some(FromRelay::Refused(-106)));
}

#[test]
fn sound_arrives_as_it_was_sent() {
    let mut sender = Sender::new(9, u16::MAX, u32::MAX);
    let first = sender.next(b"mot", true);
    sender.skip();
    let second = sender.next(b"hai", false);
    let read = rtp::read(&first).unwrap();
    assert_eq!((read.kind, read.marked, read.source), (112, true, 9));
    assert_eq!(
        (read.sequence, read.timestamp, read.payload),
        (u16::MAX, u32::MAX, &b"mot"[..])
    );
    let read = rtp::read(&second).unwrap();
    assert_eq!(
        (read.marked, read.sequence, read.timestamp),
        (false, 0, 639)
    );
    assert_eq!(second[12..20], [0xBE, 0xDE, 0, 1, 0x51, 0, 2, 0]);

    // Going out it has the token in front, coming in only one byte.
    let out = relay::sound(5, &first);
    assert_eq!(out[..5], [3, 5, 0, 0, 0]);
    let mut incoming = vec![4];
    incoming.extend(&first);
    assert_eq!(relay::read(&incoming), Some(FromRelay::Media(&first[..])));
    assert_eq!(relay::read(&out), Some(FromRelay::Media(&first[..])));
}

#[test]
fn a_report_tells_what_is_missing() {
    let mut received = Received::default();
    // Numbers start again from 0 in between, and 1 is lost.
    for (sequence, at) in [(65_534_u16, 0_u32), (65_535, 1), (0, 2), (2, 4)] {
        received.note(77, sequence, at * 320, u64::from(at) * 20);
    }
    let now = Moment::from_unix_ms(1_766_700_000_500);
    received.heard(0x1234_5678, now);
    let later = Moment::from_unix_ms(1_766_700_002_000);
    let mut sender = Sender::new(9, 0, 0);
    sender.next(b"abc", false);
    let report = rtcp::report(&sender, &mut received, later);
    let word = |at: usize| u32::from_be_bytes(report[4 * at..4 * at + 4].try_into().unwrap());
    assert_eq!(report[..4], [0x81, 200, 0, 12]);
    assert_eq!([word(1), word(4), word(5), word(6)], [9, 320, 1, 3]);
    // One of five, which is 51 of 256.
    assert_eq!(
        [word(7), word(8), word(9), word(10)],
        [77, 51 << 24 | 1, 65_536 + 2, 0]
    );
    assert_eq!(
        [word(11), word(12)],
        [0x1234_5678, 3 << 15],
        "one and a half seconds ago"
    );
    assert_eq!(report[52..], [0x81, 202, 0, 2, 0, 0, 0, 9, 1, 0, 0, 0]);
    assert_eq!(
        relay::read(&relay::report(5, &report)),
        Some(FromRelay::Report(&report[..]))
    );

    // Since then nothing was lost.
    received.note(77, 3, 5 * 320, 100);
    let report = rtcp::report(&sender, &mut received, later);
    assert_eq!(report[32..36], [0, 0, 0, 1]);
}

#[test]
fn reports_of_the_other_side_are_read() {
    let mut theirs = Received::default();
    for sequence in [1, 2, 4] {
        theirs.note(
            9,
            sequence,
            u32::from(sequence) * 320,
            u64::from(sequence) * 20,
        );
    }
    let sent = Moment::from_unix_ms(1_766_700_000_500);
    let mut packet = rtcp::report(&Sender::new(77, 0, 0), &mut theirs, sent);
    packet.extend([
        0x81,
        205,
        0,
        4,
        0,
        0,
        0,
        77,
        0,
        0,
        0,
        9,
        0,
        3,
        0b1000_0000,
        1,
        255,
        255,
        0,
        1,
    ]);
    let told = rtcp::read(&packet, 9);
    assert_eq!(told.lost, Some(64));
    assert_eq!(told.sent_at, Some((sent.seconds << 16) | 0x8000));
    assert_eq!(told.wanted, [3, 4, 19, 65_535, 0]);
    // About somebody else.
    let other = rtcp::read(&packet, 10);
    assert_eq!((other.lost, other.wanted), (None, vec![]));
}

#[test]
fn before_anything_came_there_is_nothing_to_tell_about_it() {
    let report = rtcp::report(
        &Sender::new(9, 0, 0),
        &mut Received::default(),
        Moment::default(),
    );
    assert_eq!(report[..4], [0x80, 200, 0, 6]);
    assert_eq!(report.len(), 28 + 12);
}

/// Anyone can send us a packet.
#[test]
fn no_packet_of_a_stranger_does_any_harm() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state.to_le_bytes()
    };
    let mut good = vec![relay::echo(1, 2), answer(0x7E, 11, &[0; 40]), vec![4]];
    good[2].extend(Sender::new(9, 0, 0).next(b"abc", false));
    let mut received = Received::default();
    received.note(1, 1, 1, 1);
    good.push(rtcp::report(
        &Sender::new(9, 0, 0),
        &mut received,
        Moment::default(),
    ));
    for round in 0..200_000_usize {
        let mut packet = if round % 5 == 0 {
            (0..8).flat_map(|_| random()).collect()
        } else {
            good[round % 4].clone()
        };
        let [a, b, c, d, ..] = random();
        let at = usize::from(a) % packet.len();
        packet[at] = b;
        packet.truncate(usize::from(c) % (packet.len() + 1) + usize::from(d & 1) * 200);
        relay::read(&packet);
        rtcp::read(&packet, 9);
        if let Some(read) = rtp::read(&packet) {
            received.note(
                read.source,
                read.sequence,
                read.timestamp,
                u64::from_le_bytes(random()),
            );
            rtcp::report(&Sender::new(9, 0, 0), &mut received, Moment::default());
        }
    }
}

#[test]
fn pictures_are_asked_for_again() {
    let again = rtcp::ask_again(1, 2, &[65_535, 7]);
    assert_eq!(rtcp::read(&again, 2).wanted, [65_535, 7]);
    assert_eq!(rtcp::read(&again, 3).wanted, []);
    let whole = rtcp::ask_for_whole(1, 2);
    assert_eq!(whole, [0x81, 206, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2]);
    let mut received = rtcp::Received::with_clock(90_000);
    assert_eq!(received.source(), None);
    let now = rtcp::Moment::from_unix_ms(0);
    assert_eq!(rtcp::receipt(1, &mut received, now).len(), 8);
    received.note(2, 10, 0, 0);
    // Exactly in time, so there is nothing uneven about it.
    received.note(2, 12, 9000, 100);
    let receipt = rtcp::receipt(1, &mut received, now);
    assert_eq!((receipt[1], receipt.len()), (201, 32));
    assert_eq!(rtcp::read(&receipt, 2).lost, Some(85), "one of three");
    assert_eq!(receipt[20..24], [0; 4]);
}
