//! An account in the background must cost little. Alone in its file, so that nothing else
//! changes the figures of the process.
#![cfg(target_os = "linux")]

mod common;

use common::{World, wait};

fn private_kb() -> u64 {
    let figures = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let private = figures.lines().filter(|line| line.starts_with("Private_"));
    private
        .map(|line| {
            let number = line.split_whitespace().nth(1).unwrap();
            number.parse::<u64>().unwrap()
        })
        .sum()
}

#[test]
fn a_background_account_with_a_thousand_conversations_stays_small() {
    const CONVERSATIONS: usize = 1000;
    let world = World::new();
    world.sign_in("1000001");
    let before = private_kb();

    let account = world.sign_in("2000001");
    for n in 0..CONVERSATIONS {
        let person = format!("30{n:05}");
        world
            .server
            .push("2000001", &person, "một tin nhắn dài vừa phải");
    }
    wait("all conversations", || {
        world.engine().conversations(&account).len() == CONVERSATIONS
    });

    // Includes the fake server's own copy of the messages, so the true cost is lower.
    let cost_mb = private_kb().saturating_sub(before) as f64 / 1024.0;
    println!("one more account: {cost_mb:.1} MB");
    assert!(cost_mb < 10.0, "{cost_mb:.1} MB");
}
