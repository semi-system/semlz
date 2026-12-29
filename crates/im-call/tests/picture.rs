//! Pictures as packets, on the way through a bad network.

use im_call::picture::{Assembler, Codec, Picture, Sender};
use im_call::rtp;

struct Camera {
    sound: rtp::Sender,
    pictures: Sender,
    time: u32,
}

impl Camera {
    fn new(sequence: u16) -> Self {
        Self {
            sound: rtp::Sender::new(7, 0, 0),
            pictures: Sender::new(7, sequence),
            time: 1000,
        }
    }
    fn take(&mut self, size: usize, is_whole: bool) -> (Picture, Vec<Vec<u8>>) {
        self.time += 3000;
        let begin = [0, 0, 0, 1, if is_whole { 0x67 } else { 0x41 }];
        let rest = (0..size).map(|n| (n * 7 + self.time as usize / 3000) as u8);
        let bytes: Vec<u8> = begin.into_iter().chain(rest).collect();
        let packets = self
            .pictures
            .next(&mut self.sound, &bytes, is_whole, self.time);
        let picture = Picture {
            codec: Codec::H264,
            is_whole,
            timestamp: self.time,
            bytes,
        };
        (picture, packets)
    }
}

fn put(to: &mut Assembler, packets: &[Vec<u8>], now_ms: u64) {
    for packet in packets {
        to.put(&rtp::read(packet).unwrap(), now_ms);
    }
}

#[test]
fn a_large_picture_is_cut_as_the_other_side_expects_it() {
    let mut camera = Camera::new(65_535);
    camera.sound.next(&[1], true);
    let (picture, packets) = camera.take(3000, true);
    let read: Vec<_> = packets.iter().map(|p| rtp::read(p).unwrap()).collect();
    let marks: Vec<_> = read.iter().map(|p| &p.payload[..2]).collect();
    assert_eq!(marks, [[0x1C, 0x80], [0x1C, 0x00], [0x1C, 0x40]]);
    assert_eq!(read[0].payload.len(), 1142);
    let sequences: Vec<_> = read.iter().map(|p| p.sequence).collect();
    assert_eq!(sequences, [65_535, 0, 1]);
    let marked: Vec<_> = read.iter().map(|p| p.marked).collect();
    assert_eq!(marked, [false, false, true]);
    assert!(read.iter().all(|p| p.kind == 98 && p.timestamp == 4000));
    // Sound and pictures share this number.
    let counted: Vec<_> = packets.iter().map(|p| p[17..19].to_vec()).collect();
    assert_eq!(counted, [[0, 2], [0, 3], [0, 4]]);
    assert_eq!(camera.sound.next(&[1], false)[17..19], [0, 5]);
    let bytes = u32::try_from(picture.bytes.len()).unwrap() + 6;
    assert_eq!(camera.pictures.sent(), (4000, 3, bytes));

    let (picture, packets) = camera.take(20, false);
    let read = rtp::read(&packets[0]).unwrap();
    assert_eq!((packets.len(), read.kind, read.marked), (1, 97, true));
    assert_eq!(read.payload, picture.bytes);
}

#[test]
fn pictures_come_out_in_order_whatever_the_order_of_the_packets() {
    let mut camera = Camera::new(65_530);
    let mut to = Assembler::default();
    let (first, packets) = camera.take(10, true);
    put(&mut to, &packets, 0);
    assert_eq!(to.next(0), Some(first));
    let (second, a) = camera.take(5000, false);
    let (third, b) = camera.take(30, false);
    let mut packets: Vec<_> = a.into_iter().chain(b).collect();
    packets.reverse();
    let last = packets.pop().unwrap();
    put(&mut to, &packets, 10);
    assert_eq!(to.next(20), None);
    assert_eq!(to.missing(), [65_531]);
    put(&mut to, &[last.clone(), last.clone()], 30);
    assert_eq!(to.next(30), Some(second));
    assert_eq!(to.next(30), Some(third));
    put(&mut to, &[last], 40);
    assert_eq!(to.next(1000), None);
    assert!(!to.needs_whole() && to.missing().is_empty());
}

#[test]
fn after_a_loss_only_a_whole_picture_helps() {
    let mut camera = Camera::new(5);
    let mut to = Assembler::default();
    // Whoever joins in the middle has to wait for one as well.
    put(&mut to, &camera.take(10, false).1, 0);
    assert_eq!(to.next(0), None);
    assert!(to.needs_whole());
    let (whole, packets) = camera.take(2000, true);
    put(&mut to, &packets, 1);
    assert_eq!(to.next(1), Some(whole));
    assert!(!to.needs_whole());

    let (_, packets) = camera.take(3000, false);
    put(&mut to, &packets[..1], 100);
    put(&mut to, &packets[2..], 100);
    let (_, after) = camera.take(10, false);
    put(&mut to, &after, 110);
    assert_eq!(to.next(249), None);
    assert!(!to.needs_whole(), "it may still come");
    assert_eq!(to.next(250), None);
    assert!(to.needs_whole());
    let (_, unusable) = camera.take(10, false);
    let (whole, packets) = camera.take(10, true);
    put(&mut to, &unusable, 260);
    put(&mut to, &packets, 260);
    assert_eq!(to.next(260), Some(whole), "without waiting any longer");
    let (next, packets) = camera.take(10, false);
    put(&mut to, &packets, 270);
    assert_eq!(to.next(270), Some(next));
}

#[test]
fn a_number_far_ahead_does_not_stop_everything() {
    let mut camera = Camera::new(100);
    let mut to = Assembler::default();
    let (first, packets) = camera.take(10, true);
    put(&mut to, &packets, 0);
    assert_eq!(to.next(0), Some(first));
    let mut far = Camera::new(30_000);
    put(&mut to, &far.take(10, false).1, 10);
    assert_eq!(to.next(200), None);
    assert!(to.needs_whole() && to.missing().is_empty());
    let (whole, packets) = far.take(10, true);
    put(&mut to, &packets, 210);
    assert_eq!(to.next(210), Some(whole));
}

#[test]
fn packets_that_only_measure_the_way_are_no_loss() {
    let mut camera = Camera::new(9);
    let mut to = Assembler::default();
    let (first, packets) = camera.take(10, true);
    put(&mut to, &packets, 0);
    assert_eq!(to.next(0), Some(first));
    // One stands before a picture, and one in the middle of it.
    let (second, packets) = camera.take(2500, false);
    let moved = |packet: &Vec<u8>, by: u8| {
        let mut packet = packet.clone();
        packet[3] += by;
        packet
    };
    let mut measure = packets[0].clone();
    measure[1] = 100;
    let all = [
        measure.clone(),
        moved(&packets[0], 1),
        moved(&measure, 2),
        moved(&packets[1], 2),
        moved(&packets[2], 2),
    ];
    put(&mut to, &all, 10);
    assert_eq!(to.next(10), Some(second));
    assert!(to.missing().is_empty() && !to.needs_whole());
}

#[test]
fn hevc_brings_what_is_needed_to_read_it_by_itself() {
    let packet = |kind: u8, sequence: u8, payload: &[u8]| {
        let mut packet = vec![0x80, kind, 0, sequence, 0, 0, 0, 9, 0, 0, 0, 1];
        packet.extend(payload);
        packet
    };
    let mut to = Assembler::default();
    let packets = [
        packet(122, 1, &[0, 0, 0, 1, 2]),
        packet(121, 2, &[0, 0, 0, 1, 0x40]),
        packet(122, 3, &[0x1C, 0x80, 0, 0, 0, 1, 0x26]),
        packet(122, 4, &[0x1C, 0x40, 5]),
        packet(112, 5, &[1, 2, 3]),
    ];
    put(&mut to, &packets, 0);
    let first = to.next(0).unwrap();
    assert_eq!((first.codec, first.is_whole), (Codec::Hevc, true));
    assert_eq!(to.next(0).unwrap().bytes, [0, 0, 0, 1, 0x26, 5]);
    assert_eq!(to.next(0), None);
}

/// Small numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }
}

#[test]
fn through_a_bad_network_nothing_wrong_is_ever_shown() {
    let mut dice = Dice(1);
    let mut camera = Camera::new(64_000);
    let mut to = Assembler::default();
    let (mut taken, mut on_the_way) = (Vec::new(), Vec::new());
    let mut shown: Vec<Picture> = Vec::new();
    for turn in 0..3000_u64 {
        let now = turn * 33;
        let is_whole = turn % 50 == 0;
        let size = dice.below(if is_whole { 30_000 } else { 4000 });
        let (picture, packets) = camera.take(size as usize, is_whole);
        taken.push(picture);
        for packet in packets {
            if dice.below(300) == 0 {
                continue;
            }
            on_the_way.push((now + dice.below(60), packet.clone()));
            if dice.below(100) == 0 {
                on_the_way.push((now + dice.below(400), packet));
            }
        }
        on_the_way.sort_by_key(|(at, _)| *at);
        let here = on_the_way.partition_point(|(at, _)| *at <= now);
        for (at, packet) in on_the_way.drain(..here) {
            put(&mut to, &[packet], at);
        }
        while let Some(picture) = to.next(now) {
            shown.push(picture);
        }
    }
    let mut at = 0;
    let mut before = None;
    for picture in &shown {
        let found = taken[at..].iter().position(|one| one == picture);
        let place = at + found.expect("one that was sent, unchanged and in order");
        assert!(
            picture.is_whole || before == Some(place - 1),
            "it needs the one before"
        );
        before = Some(place);
        at = place + 1;
    }
    assert!(shown.len() > 1500, "only {}", shown.len());
}

#[test]
fn anything_at_all_may_arrive() {
    let mut dice = Dice(5);
    let mut to = Assembler::default();
    for turn in 0..60_000_u64 {
        let kind = [97, 98, 121, 122, 112][dice.below(5) as usize];
        let sequence = if dice.below(50) == 0 {
            dice.below(65_536)
        } else {
            turn % 65_536
        };
        let [high, low] = (sequence as u16).to_be_bytes();
        let mark = [0x80, 0x00, 0x40, 0xC0][dice.below(4) as usize];
        let first = [0x1C, 0x00][dice.below(2) as usize];
        let mut packet = vec![0x80, kind, high, low, 0, 0, 0, dice.below(3) as u8];
        packet.extend([0, 0, 0, 1, first, mark]);
        packet.truncate(13 + dice.below(2) as usize);
        to.put(&rtp::read(&packet).unwrap(), turn);
        if dice.below(4) == 0 {
            while to.next(turn).is_some() {}
        }
        assert!(to.missing().len() <= 64);
    }
}

#[test]
fn packets_for_a_room_are_marked() {
    let mut sound = rtp::Sender::new(1, 0, 0);
    let mut sender = Sender::new(11, 500).for_room();
    let packets = sender.next(&mut sound, &[7; 2000], true, 90);
    let read: Vec<_> = packets
        .iter()
        .map(|packet| rtp::read(packet).unwrap())
        .collect();
    assert_eq!(read.len(), 2);
    for (n, packet) in (0..).zip(&read) {
        let mark = packet.mark.unwrap();
        assert_eq!((mark.layer, mark.target, mark.sequence), (0, 0, 500 + n));
        assert_eq!((packet.sequence, packet.counter), (500 + n, Some(1 + n)));
    }
    let mut assembler = Assembler::default();
    assert!(read.iter().all(|packet| assembler.put(packet, 0)));
    assert_eq!(assembler.next(0).unwrap().bytes, [7; 2000]);
    // Between two there is no mark.
    let packets = Sender::new(1, 0).next(&mut sound, &[7], true, 90);
    assert_eq!(rtp::read(&packets[0]).unwrap().mark, None);
}

#[test]
fn a_mark_with_three_numbers_names_the_one_that_counts() {
    let mut packet = vec![0x90, 97, 0, 9, 0, 0, 0, 0, 0, 0, 0, 22, 0xBE, 0xDE, 0, 2];
    packet.extend([14 << 4 | 6, 3 << 4 | 4, 0, 1, 0, 2, 0, 3, 5]);
    let mark = rtp::read(&packet).unwrap().mark.unwrap();
    assert_eq!((mark.layer, mark.target, mark.sequence), (3, 4, 2));
    // Cut off in the middle.
    packet[15] = 1;
    assert_eq!(rtp::read(&packet).unwrap().mark, None);
}
