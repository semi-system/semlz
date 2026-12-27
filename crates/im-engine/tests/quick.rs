//! Texts that the user has prepared.

mod common;

use common::World;
use im_model::{ErrorCode, QuickMessage};

const ME: &str = "1000001";

#[test]
fn prepared_texts_are_kept_by_the_server() {
    let world = World::new();
    let account = world.sign_in(ME);
    let settle = |request| {
        let answer = world.answer(request);
        answer.map(|()| world.engine().take_quick_messages(request).unwrap())
    };
    let quick = |id, keyword: &str, text: &str| QuickMessage {
        id,
        keyword: keyword.into(),
        text: text.into(),
    };
    let engine = world.engine();
    assert_eq!(settle(engine.load_quick_messages(&account)), Ok(vec![]));
    let made = settle(engine.save_quick_message(&account, quick(0, "chao", "Chào bạn")));
    let first = quick(1, "chao", "Chào bạn");
    assert_eq!(made, Ok(vec![first]));
    let changed = quick(1, "chao", "Chào anh");
    let list = settle(engine.save_quick_message(&account, changed.clone()));
    assert_eq!(list, Ok(vec![changed]));
    settle(engine.save_quick_message(&account, quick(0, "hai", "Hai"))).unwrap();
    // The fake server has room for two.
    let full = settle(engine.save_quick_message(&account, quick(0, "ba", "Ba")));
    assert_eq!(full, Err(ErrorCode::Rejected));
    let left = settle(engine.remove_quick_message(&account, 1));
    assert_eq!(left, Ok(vec![quick(2, "hai", "Hai")]));
}
