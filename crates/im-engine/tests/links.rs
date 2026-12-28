//! A link is sent with what the service has found behind it.

mod common;

use common::{ANH, World, wait, with};
use im_model::{MessageKind, MessageState};

const ME: &str = "1000001";
const PAGE: &str = "https://example.com/news";

#[test]
fn the_service_looks_at_a_link_and_it_is_sent_with_that() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    let engine = world.engine();

    let request = engine.preview_link(&account, PAGE);
    world.answer(request).unwrap();
    let page = engine.take_link(request).unwrap();
    assert_eq!((&*page.title, &*page.site), ("A page", "example.com"));
    assert!(page.picture.ends_with("/files/preview"), "{}", page.picture);

    let words = format!("Look: {PAGE}");
    let request = engine.send_link(&account, &with(ANH), words.clone(), vec![], page.clone());
    world.answer(request).unwrap();
    wait("the answer", || {
        engine.message_window(&account, &with(ANH))[0].state == MessageState::Sent
    });
    let rows = engine.message_window(&account, &with(ANH));
    assert_eq!(rows.len(), 1, "the echo is not a second message");
    let file = rows[0].attachment.as_ref().unwrap();
    assert_eq!((rows[0].kind, &rows[0].body), (MessageKind::Link, &words));
    assert_eq!(
        (&file.url, &file.name, &file.thumb),
        (&page.url, &page.title, &page.picture)
    );
}

#[test]
fn a_page_that_says_nothing_has_no_preview() {
    let world = World::new();
    let account = world.sign_in(ME);
    let engine = world.engine();
    let request = engine.preview_link(&account, "https://example.com/nothing");
    world.answer(request).unwrap();
    assert_eq!(engine.take_link(request), None);
}
