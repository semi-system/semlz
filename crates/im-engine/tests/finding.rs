mod common;

use common::{ANH, World, bodies, wait, with};
use im_model::ErrorCode;

#[test]
fn a_found_message_can_be_visited_and_read_on_from() {
    let world = World::new();
    let account = world.sign_in("1000001");
    let engine = world.engine();
    for n in 1..=150 {
        world.server.push("1000001", ANH, &format!("tin số {n}"));
    }
    wait("all of them", || {
        engine
            .conversations(&account)
            .first()
            .is_some_and(|c| c.preview == "tin số 150")
    });
    let search = |words: &str| {
        let request = engine.search(&account, words, None);
        world.answer(request).unwrap();
        engine.take_hits(request).unwrap()
    };
    let hits = search("SỐ 40");
    assert_eq!(
        (hits.len(), &hits[0].0, &*hits[0].1.body),
        (1, &with(ANH), "tin số 40")
    );
    assert!(search("không có").is_empty() && search("  ").is_empty());

    let rows = || engine.message_window(&account, &with(ANH));
    world
        .answer(engine.open_at(&account, &with(ANH), hits[0].1.local_id))
        .unwrap();
    assert_eq!(
        (bodies(&rows())[0], bodies(&rows())[49]),
        ("tin số 15", "tin số 64")
    );
    world
        .answer(engine.load_newer(&account, &with(ANH)))
        .unwrap();
    assert_eq!(bodies(&rows()).last(), Some(&"tin số 114"));
    // What arrives in the meantime waits below, without a gap.
    world.server.push("1000001", ANH, "mới");
    wait("the news", || {
        engine.conversations(&account)[0].preview == "mới"
    });
    assert_eq!(bodies(&rows()).last(), Some(&"tin số 114"));
    world
        .answer(engine.open_conversation(&account, &with(ANH)))
        .unwrap();
    assert_eq!(bodies(&rows()).last(), Some(&"mới"));
    assert_eq!(
        world.answer(engine.open_at(&account, &with(ANH), 9999)),
        Err(ErrorCode::NotFound)
    );
}
