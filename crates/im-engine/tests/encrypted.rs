//! Conversations that only the devices of two people can read.

mod common;

use common::{ANH, World, bodies, wait, with};
use im_engine::AccountStatus;
use im_model::{AccountId, ErrorCode, MessageKind, MessageState, Style};

const ME: &str = "1000001";
const OTHER: &str = "2000001";

fn texts(world: &World, account: AccountId, who: &str) -> Vec<String> {
    let rows = world.engine().message_window(&account, &with(who));
    bodies(&rows).into_iter().map(str::to_owned).collect()
}

fn say(world: &World, account: AccountId, to: &str, text: &str) {
    let sent = world
        .engine()
        .send_text(&account, &with(to), text.into(), None, vec![]);
    world.answer(sent).unwrap();
}

/// Both on this computer, with an encrypted conversation that the first of them has begun.
fn two() -> (World, AccountId, AccountId) {
    let world = World::new();
    let (me, other) = (world.sign_in(ME), world.sign_in(OTHER));
    world.open(me, &with(OTHER));
    let alone = world.engine().encrypt(&me, &with(ANH));
    assert_eq!(world.answer(alone), Err(ErrorCode::Unavailable));
    // The other one has to have keys first.
    let _ = world.answer(world.engine().encrypt(&other, &with(ANH)));
    let begun = world.engine().encrypt(&me, &with(OTHER));
    world.answer(begun).unwrap();
    assert!(world.engine().is_encrypted(&me, &with(OTHER)));
    wait("the other side to know", || {
        world.engine().is_encrypted(&other, &with(ME))
    });
    (world, me, other)
}

#[test]
fn two_people_write_and_the_service_cannot_read_it() {
    let (mut world, me, other) = two();
    say(&world, me, OTHER, "bí mật một");
    wait("it to arrive", || world.info(other).unread == 1);
    // Whoever is not looked at is not shown yet.
    world.open(other, &with(ME));
    wait("it to be read", || {
        texts(&world, other, ME) == ["bí mật một"]
    });
    say(&world, other, ME, "bí mật hai");
    say(&world, other, ME, "bí mật ba");
    world.open(me, &with(OTHER));
    // The clock of the stand-in is not ours, so the order says nothing here.
    let all = ["bí mật ba", "bí mật hai", "bí mật một"];
    wait("the answers", || {
        let mut texts = texts(&world, me, OTHER);
        texts.sort();
        texts == all
    });
    for request in world.server.requests() {
        let whole = request.body.to_string();
        assert!(!whole.contains("bí mật"), "{}: {whole}", request.path);
    }
    assert!(world.server.sent_by(ME).is_empty());

    // The sessions go on after a start, and so does what is written.
    world.restart();
    world.wait_status(me, AccountStatus::Online);
    world.wait_status(other, AccountStatus::Online);
    assert!(world.engine().is_encrypted(&me, &with(OTHER)));
    say(&world, me, OTHER, "bí mật bốn");
    world.open(other, &with(ME));
    wait("the fourth", || {
        texts(&world, other, ME).contains(&"bí mật bốn".to_owned())
    });
}

#[test]
fn an_answer_and_how_it_looks_are_sealed_as_well() {
    let (world, me, other) = two();
    say(&world, me, OTHER, "mấy giờ");
    world.open(other, &with(ME));
    wait("the question", || texts(&world, other, ME) == ["mấy giờ"]);
    let question = world.engine().message_window(&other, &with(ME))[0].local_id;
    let bold = Style {
        start: 0,
        length: 4,
        look: "b".into(),
    };
    let sent = world.engine().send_styled(
        &other,
        &with(ME),
        "chín giờ".into(),
        Some(question),
        vec![],
        vec![bold.clone()],
    );
    world.answer(sent).unwrap();
    world.open(me, &with(OTHER));
    let answer = || {
        let rows = world.engine().message_window(&me, &with(OTHER));
        rows.iter().find(|row| row.body == "chín giờ").cloned()
    };
    wait("the answer", || answer().is_some());
    let answer = answer().unwrap();
    assert_eq!(answer.styles, [bold]);
    let quote = answer.quote.unwrap();
    assert_eq!((&*quote.text, quote.kind), ("mấy giờ", MessageKind::Text));
    for request in world.server.requests() {
        let whole = request.body.to_string();
        let shown = ["mấy giờ", "chín giờ", "\"st\""];
        let shown = shown.iter().any(|word| whole.contains(word));
        assert!(!shown, "{}: {whole}", request.path);
    }
}

#[test]
fn what_cannot_be_sealed_is_not_sent_in_the_open() {
    let (world, me, other) = two();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let sent = world
        .engine()
        .send_files(&me, &with(OTHER), vec![file], String::new());
    world.answer(sent).unwrap();
    world.open(me, &with(OTHER));
    wait("it to fail", || {
        let rows = world.engine().message_window(&me, &with(OTHER));
        !rows.is_empty() && rows.iter().all(|row| row.state == MessageState::Failed)
    });
    assert_eq!(world.info(other).unread, 0);
    assert!(!world.engine().is_encrypted(&me, &with(ANH)));
    say(&world, me, ANH, "chữ thường");
    wait("it to be sent", || {
        world.server.sent_by(ME) == ["chữ thường"]
    });
}
