//! A message is translated, unless it is a secret.

mod common;

use common::{ANH, World, wait, with};
use im_model::ErrorCode;

#[test]
fn a_message_is_translated_but_not_in_an_encrypted_conversation() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    let engine = world.engine();
    let sent = engine.send_text(&account, &with(ANH), "Good morning".into(), None, vec![]);
    world.answer(sent).unwrap();
    wait("the message", || {
        !engine.message_window(&account, &with(ANH)).is_empty()
    });
    let id = engine.message_window(&account, &with(ANH))[0].local_id;
    for (part, translated) in [("", "vi: Good morning"), ("morning", "vi: morning")] {
        let request = engine.translate(&account, id, part, "vi");
        world.answer(request).unwrap();
        assert_eq!(
            engine.take_translation(request).as_deref(),
            Some(translated)
        );
    }

    world.server.give_keys(ANH);
    world.answer(engine.encrypt(&account, &with(ANH))).unwrap();
    let refused = world.answer(engine.translate(&account, id, "morning", "vi"));
    assert_eq!(refused, Err(ErrorCode::Rejected));
}
