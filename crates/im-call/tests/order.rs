use std::collections::BTreeMap;

use im_call::order::{Next, Order};

fn sound(number: u32) -> Vec<u8> {
    number.to_be_bytes().to_vec()
}

fn put(order: &mut Order, number: u32) {
    let [.., high, low] = number.to_be_bytes();
    order.put(u16::from_be_bytes([high, low]), sound(number));
}

/// Plays until something else than sound is due.
fn drain(order: &mut Order) -> Vec<u32> {
    let mut played = vec![];
    while let Next::Sound(sound) = order.take() {
        played.push(u32::from_be_bytes(sound.try_into().unwrap()));
    }
    played
}

/// Sends a packet every 20 ms, which arrives after `delay` ms or never, and plays one every 20 ms.
/// Returns what was heard, how much was missing, and the delay when the last packet was sent.
fn call(
    order: &mut Order,
    packets: u32,
    delay: impl Fn(u32) -> Option<u32>,
) -> (Vec<u32>, usize, u32) {
    let mut arrivals: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for number in 0..packets {
        if let Some(delay) = delay(number) {
            arrivals
                .entry(number * 20 + delay)
                .or_default()
                .push(number);
        }
    }
    let (mut heard, mut missing, mut delay_ms) = (vec![], 0, 0);
    for ms in 0..packets * 20 + 500 {
        for number in arrivals.remove(&ms).into_iter().flatten() {
            put(order, number);
        }
        if ms == packets * 20 {
            delay_ms = order.delay_ms();
        }
        if ms % 20 == 10 {
            match order.take() {
                Next::Sound(sound) => heard.push(u32::from_be_bytes(sound.try_into().unwrap())),
                Next::Missing { .. } if ms < packets * 20 => missing += 1,
                _ => {}
            }
        }
    }
    (heard, missing, delay_ms)
}

fn is_in_order(heard: &[u32]) -> bool {
    heard.windows(2).all(|two| two[0] < two[1])
}

#[test]
fn packets_come_out_in_order_and_once() {
    let mut order = Order::default();
    assert_eq!(order.take(), Next::Nothing);
    for number in [2, 1, 1, 3, 2] {
        put(&mut order, number);
    }
    assert_eq!(drain(&mut order), [1, 2, 3]);
}

#[test]
fn numbers_may_start_again() {
    let mut order = Order::default();
    for number in 65_533..65_539 {
        put(&mut order, number);
    }
    assert_eq!(
        drain(&mut order),
        [65_533, 65_534, 65_535, 65_536, 65_537, 65_538]
    );
}

#[test]
fn a_missing_packet_comes_with_the_one_after_it() {
    let mut order = Order::default();
    for number in [1, 2, 4, 7, 8] {
        put(&mut order, number);
    }
    assert_eq!(drain(&mut order), [1, 2]);
    // This one was about 3, and `drain` has taken it.
    assert_eq!(order.take(), Next::Sound(sound(4)));
    assert_eq!(order.take(), Next::Missing { following: None });
    let following = Some(sound(7));
    assert_eq!(order.take(), Next::Missing { following });
    assert_eq!(drain(&mut order), [7, 8]);
}

#[test]
fn a_good_connection_loses_nothing_and_gets_quicker() {
    let mut order = Order::default();
    let before = order.delay_ms();
    let (heard, missing, delay_ms) = call(&mut order, 1500, |_| Some(30));
    assert!(is_in_order(&heard));
    assert_eq!(missing, 0);
    assert!(heard.len() >= 1498, "{}", heard.len());
    assert!(delay_ms < before, "{} ms", delay_ms);
}

#[test]
fn an_uneven_connection_is_waited_for() {
    let mut order = Order::default();
    // Every seventh packet needs 100 ms longer.
    let (heard, missing, delay_ms) = call(&mut order, 3000, |n| {
        Some(if n % 7 == 0 { 130 } else { 30 })
    });
    assert!(is_in_order(&heard));
    assert!(delay_ms >= 80, "{} ms", delay_ms);
    assert!(missing < 60, "{missing} missing");
    assert!(heard.len() > 2900, "{}", heard.len());
}

#[test]
fn what_is_lost_on_the_way_does_not_make_us_late() {
    let mut order = Order::default();
    let (heard, missing, delay_ms) = call(&mut order, 2000, |n| (n % 10 != 3).then_some(30));
    assert!(is_in_order(&heard));
    assert!((190..=210).contains(&missing), "{missing} missing");
    assert!(delay_ms <= 60, "{} ms", delay_ms);
}

#[test]
fn after_a_halt_only_the_latest_is_heard() {
    let mut order = Order::default();
    for number in 0..45 {
        put(&mut order, number);
    }
    let heard = drain(&mut order);
    assert_eq!(heard.last(), Some(&44));
    assert!(heard.len() <= 17, "{} packets of the past", heard.len());
}

#[test]
fn a_pause_and_another_beginning_are_no_loss() {
    let mut order = Order::default();
    for number in 0..5 {
        put(&mut order, number);
    }
    assert_eq!(drain(&mut order).len(), 5);
    let quiet = (0..100)
        .map(|_| order.take())
        .filter(|next| *next == Next::Nothing);
    assert!(quiet.count() > 70);
    // The other side has changed its device and counts from somewhere else.
    for number in 30_000..30_004 {
        put(&mut order, number);
    }
    assert_eq!(drain(&mut order), [30_000, 30_001, 30_002, 30_003]);
}

#[test]
fn whatever_comes_it_stays_small_and_in_order() {
    let mut order = Order::default();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    for _ in 0..200_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let [a, b, c, ..] = state.to_le_bytes();
        if c < 160 {
            order.put(u16::from_le_bytes([a, b]) % 400, vec![a, b]);
        } else {
            order.take();
        }
        assert!(order.delay_ms() <= 1000);
    }
}

/// As when somebody walks away from the router and comes back.
#[test]
fn a_hole_in_the_connection_costs_delay_only_for_a_while() {
    let mut order = Order::default();
    let (heard, _, late) = call(&mut order, 1000, |n| {
        // Everything from the hole arrives at once behind it.
        Some(if (300..310).contains(&n) {
            30 + (310 - n) * 20
        } else {
            30
        })
    });
    assert!(is_in_order(&heard));
    assert!(heard.len() > 985, "{}", heard.len());
    let mut order = Order::default();
    let (_, _, delay_ms) = call(&mut order, 6000, |n| {
        Some(if (300..310).contains(&n) {
            30 + (310 - n) * 20
        } else {
            30
        })
    });
    assert!(delay_ms < late.min(60), "{} after {late} ms", delay_ms);
}
