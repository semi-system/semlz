//! The test the design asks for: two accounts at once, and nothing of one reaches the other.

mod common;

use common::{ANH, World, wait, with};
use im_engine::AccountStatus;

#[test]
fn two_accounts_run_side_by_side_and_never_mix() {
    const RECEIVED: usize = 500;
    const SENT: usize = 50;
    let world = World::new();
    let (a, b) = (world.sign_in("1000001"), world.sign_in("2000001"));
    let engine = world.engine();
    assert_ne!(a, b);

    for n in 0..RECEIVED {
        world.server.push("1000001", ANH, &format!("cho A {n}"));
        world.server.push("2000001", ANH, &format!("cho B {n}"));
        if n % (RECEIVED / SENT) == 0 {
            engine.send_text(&a, &with(ANH), format!("từ A {n}"), None, vec![]);
            engine.send_text(&b, &with(ANH), format!("từ B {n}"), None, vec![]);
        }
    }
    wait("everything to be sent", || {
        world.server.sent_by("1000001").len() == SENT
            && world.server.sent_by("2000001").len() == SENT
    });

    // Every request carried the cookie of the account whose device it names.
    let requests = world.server.requests();
    assert!(requests.len() >= 2 * SENT);
    for request in &requests {
        if let Some(user) = &request.payload_user {
            assert_eq!(user, &request.cookie_user, "{}", request.path);
        }
    }
    assert!(
        world
            .server
            .sent_by("1000001")
            .iter()
            .all(|text| text.starts_with("từ A"))
    );
    assert!(
        world
            .server
            .sent_by("2000001")
            .iter()
            .all(|text| text.starts_with("từ B"))
    );

    // Every message is in its own account's database, once.
    for (account, own, other) in [(a, " A ", " B "), (b, " B ", " A ")] {
        let read_all = || {
            let mut rows = world.open(account, &with(ANH)).to_vec();
            loop {
                let first = rows[0].local_id;
                world
                    .answer(engine.load_older(&account, &with(ANH)))
                    .unwrap();
                let window = engine.message_window(&account, &with(ANH));
                let older: Vec<_> = window
                    .iter()
                    .take_while(|row| row.local_id != first)
                    .cloned()
                    .collect();
                if older.is_empty() {
                    return rows;
                }
                rows.splice(0..0, older);
            }
        };
        wait("all messages", || read_all().len() == RECEIVED + SENT);
        let rows = read_all();
        assert!(
            rows.iter()
                .all(|row| row.body.contains(own) && !row.body.contains(other))
        );
        let title = &engine.conversations(&account)[0].title;
        assert_eq!(
            title,
            if account == a {
                "Đỗ Ngọc Ánh"
            } else {
                "Ánh (cơ quan)"
            }
        );
    }

    // Signing A out while B receives leaves B's connection alone.
    let connections = world.server.connections_made("2000001");
    let request = engine.sign_out(&a);
    for n in 0..100 {
        world
            .server
            .push("2000001", ANH, &format!("sau đó cho B {n}"));
    }
    world.answer(request).unwrap();
    wait("A to disconnect", || {
        world.server.open_sockets("1000001") == 0
    });
    wait("B's messages", || {
        engine.conversations(&b)[0].preview == "sau đó cho B 99"
    });
    assert_eq!(
        world.server.connections_made("2000001"),
        connections,
        "B never had to reconnect"
    );
    assert_eq!(world.info(b).status, AccountStatus::Online);
    assert_eq!(world.info(a).status, AccountStatus::Expired);
}
