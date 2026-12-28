//! Moving pictures are found, sent and passed on.

mod common;

use common::{ANH, World, wait, with};
use im_model::{MessageKind, MessageState};

#[test]
fn one_that_was_found_is_sent_and_passed_on() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    let engine = world.engine();
    let look = |words: &str, from| {
        let request = engine.load_gifs(&account, words, from);
        world.answer(request).unwrap();
        engine.take_gifs(request).unwrap()
    };
    let (gifs, more) = look("", 0);
    assert_eq!((gifs.len(), more), (3, true));
    assert_eq!(look("", 3).1, false);
    assert!(look("nothing", 0).0.is_empty());

    let request = engine.send_gif(&account, &with(ANH), gifs[1].clone());
    world.answer(request).unwrap();
    let rows = || engine.message_window(&account, &with(ANH));
    wait("the answer", || rows()[0].state == MessageState::Sent);
    let request = engine.forward(&account, vec![rows()[0].local_id], vec![with(ANH)]);
    world.answer(request).unwrap();
    wait("the second", || {
        rows().len() == 2 && rows()[1].state == MessageState::Sent
    });
    for row in rows().iter() {
        let file = row.attachment.as_ref().unwrap();
        assert_eq!((row.kind, &file.url), (MessageKind::Gif, &gifs[1].url));
        assert_eq!((file.width, file.height), (gifs[1].width, gifs[1].height));
    }
}
