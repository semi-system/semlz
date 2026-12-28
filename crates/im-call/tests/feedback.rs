//! Which packets have come and when, as the other side reads it.

use im_call::feedback::Arrivals;

/// Reads a report as the draft describes it: numbers with their time in ms, or `None` where one is missing.
fn read(report: &[u8]) -> Vec<(u16, Option<f64>)> {
    let two = |at: usize| u16::from_be_bytes([report[at], report[at + 1]]);
    assert_eq!((report[0] & 0xDF, report[1]), (0x8F, 205));
    assert_eq!(report.len(), 4 * (usize::from(two(2)) + 1));
    let padding = if report[0] & 0x20 == 0 {
        0
    } else {
        report[report.len() - 1]
    };
    let (first, count) = (two(12), usize::from(two(14)));
    let mut time = f64::from(u32::from_be_bytes([0, report[16], report[17], report[18]])) * 64.0;
    let mut marks = Vec::new();
    let mut at = 20;
    while marks.len() < count {
        let chunk = two(at);
        at += 2;
        match chunk >> 14 {
            0 | 1 => marks.extend(vec![chunk >> 13; usize::from(chunk & 0x1FFF)]),
            2 => marks.extend((0..14).map(|bit| chunk >> (13 - bit) & 1)),
            _ => marks.extend((0..7).map(|place| chunk >> (12 - 2 * place) & 3)),
        }
    }
    marks.truncate(count);
    let mut read = Vec::new();
    for (n, mark) in marks.iter().enumerate() {
        let steps = match mark {
            0 => None,
            1 => Some(i32::from(report[at])),
            2 => Some(i32::from(two(at).cast_signed())),
            _ => panic!("no such mark"),
        };
        at += usize::from(*mark);
        time += f64::from(steps.unwrap_or(0)) * 0.25;
        read.push((first.wrapping_add(n as u16), steps.map(|_| time)));
    }
    assert_eq!(at + usize::from(padding), report.len());
    read
}

#[test]
fn the_other_side_learns_what_has_come_and_when() {
    let mut arrivals = Arrivals::default();
    assert_eq!(arrivals.report(1, 2), None);
    // One gets lost, one is late, and the numbers start again.
    for (number, ms) in [
        (65_534, 1000),
        (65_535, 1003),
        (1, 1010),
        (0, 1012),
        (3, 1200),
    ] {
        arrivals.note(number, ms * 1000);
    }
    let read_back = read(&arrivals.report(1, 2).unwrap());
    let expected = [
        (65_534, Some(1000.0)),
        (65_535, Some(1003.0)),
        (0, Some(1012.0)),
        (1, Some(1010.0)),
        (2, None),
        (3, Some(1200.0)),
    ];
    assert_eq!(read_back, expected);
    assert_eq!(arrivals.report(1, 2), None, "everything is told");
    // What was said to be missing comes after all.
    arrivals.note(4, 1_210_000);
    arrivals.note(2, 1_211_000);
    let read_back = read(&arrivals.report(1, 2).unwrap());
    assert_eq!(read_back[0], (2, Some(1211.0)));
    assert_eq!(read_back.last(), Some(&(4, Some(1210.0))));
}

#[test]
fn a_long_silence_and_many_packets_fit() {
    let mut arrivals = Arrivals::default();
    let mut told = Vec::new();
    for number in 0..2000_u16 {
        if number % 97 != 0 {
            arrivals.note(
                number,
                u64::from(number) * 1700 + u64::from(number / 500) * 9_000_000,
            );
        }
        if number % 700 == 699 {
            while let Some(report) = arrivals.report(1, 2) {
                assert!(report.len() < 1100, "{}", report.len());
                told.extend(read(&report));
            }
        }
    }
    while let Some(report) = arrivals.report(1, 2) {
        told.extend(read(&report));
    }
    let came = told.iter().filter(|(_, time)| time.is_some()).count();
    assert_eq!(came, 2000 - 2000_usize.div_ceil(97));
    assert!(
        told.windows(2).all(|two| two[1].0 == two[0].0 + 1),
        "none twice"
    );
}

#[test]
fn whatever_numbers_a_stranger_sends_it_stays_small() {
    let mut arrivals = Arrivals::default();
    let mut state = 3_u32;
    for turn in 0..20_000_u64 {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let number = if turn % 3 == 0 {
            (state >> 16) as u16
        } else {
            turn as u16
        };
        arrivals.note(number, turn * 100);
        if turn % 50 == 0
            && let Some(report) = arrivals.report(1, 2)
        {
            assert!(report.len() < 1300);
            read(&report);
        }
    }
}
