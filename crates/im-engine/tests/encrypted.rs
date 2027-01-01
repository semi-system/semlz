//! Conversations that only the devices of two people can read.

mod common;

use common::{ANH, World, bodies, wait, with};
use im_engine::{AccountStatus, Frame};
use im_model::{AccountId, ErrorCode, MessageKind, MessageRow, MessageState, StickerId, Style};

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

fn code(world: &World, account: AccountId, who: &str) -> String {
    let request = world.engine().load_safety_code(&account, &with(who));
    world.answer(request).unwrap();
    world.engine().take_safety_code(request).unwrap()
}

#[test]
fn both_see_the_same_code_until_keys_change() {
    let (world, me, other) = two();
    let first = code(&world, me, OTHER);
    assert!(first.len() == 60 && first.bytes().all(|digit| digit.is_ascii_digit()));
    assert_eq!(code(&world, other, ME), first);
    assert!(!world.engine().is_doubted(&me, &with(OTHER)));
    let none = world.engine().load_safety_code(&me, &with(ANH));
    assert_eq!(world.answer(none), Err(ErrorCode::NotFound));

    // The other one begins again on a new computer, and so with other keys.
    world.answer(world.engine().delete_data(&other)).unwrap();
    let other = world.sign_in(OTHER);
    let begun = world.engine().encrypt(&other, &with(ME));
    world.answer(begun).unwrap();
    wait("the change to be noticed", || {
        world.engine().is_doubted(&me, &with(OTHER))
    });
    let second = code(&world, me, OTHER);
    assert_ne!(second, first);
    assert_eq!(code(&world, other, ME), second);
    world
        .answer(world.engine().trust(&me, &with(OTHER)))
        .unwrap();
    assert!(!world.engine().is_doubted(&me, &with(OTHER)));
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

fn rows(world: &World, account: AccountId, who: &str) -> Vec<MessageRow> {
    // Only one conversation is looked at.
    world.open(account, &with(who));
    world.engine().message_window(&account, &with(who)).to_vec()
}

fn of(world: &World, account: AccountId, who: &str, kind: MessageKind) -> Option<MessageRow> {
    let rows = rows(world, account, who);
    rows.into_iter().find(|row| row.kind == kind)
}

#[test]
fn pictures_files_and_stickers_are_sealed_before_they_leave() {
    let (world, me, other) = two();
    let folder = tempfile::tempdir().unwrap();
    let place = |name: &str| folder.path().join(name);
    image::RgbImage::from_pixel(900, 600, image::Rgb([200, 0, 0]))
        .save(place("biển.png"))
        .unwrap();
    std::fs::write(place("hợp đồng.txt"), "điều một".repeat(1000)).unwrap();
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../im-codec/tests/data/film.mp4"
        ),
        place("chuyến đi.mp4"),
    )
    .unwrap();
    let engine = world.engine();
    let send = |name: &str, words: &str| {
        let sent = engine.send_files(&me, &with(OTHER), vec![place(name)], words.into());
        world.answer(sent).unwrap();
    };
    send("biển.png", "Đẹp không");
    send("hợp đồng.txt", "");
    send("chuyến đi.mp4", "");
    let sticker = StickerId {
        id: 70_000,
        category: 10,
        style: 7,
    };
    world
        .answer(engine.send_sticker(&me, &with(OTHER), sticker))
        .unwrap();
    wait("all to be sent", || {
        let rows = rows(&world, me, OTHER);
        rows.len() == 4 && rows.iter().all(|row| row.state == MessageState::Sent)
    });
    wait("all to arrive", || rows(&world, other, ME).len() == 4);

    let photo = of(&world, other, ME, MessageKind::Photo).unwrap();
    let picture = photo.attachment.unwrap();
    assert_eq!(
        (&*photo.body, picture.width, picture.height),
        ("Đẹp không", 900, 600)
    );
    for (url, width) in [(&picture.url, 900), (&picture.thumb, 900)] {
        let request = engine.load_picture(&other, url, Frame::default());
        world.answer(request).unwrap();
        assert_eq!(engine.take_picture(request).unwrap().width, width);
    }
    let file = of(&world, other, ME, MessageKind::File).unwrap();
    let file = file.attachment.unwrap();
    assert_eq!(file.name, "hợp đồng.txt");
    let saved = engine.save_file(&other, &file.url, &place("đã lưu"), &file.name);
    world.answer(saved).unwrap();
    let whole = |path: &std::path::Path| std::fs::read(path).unwrap();
    assert_eq!(
        whole(&place("đã lưu/hợp đồng.txt")),
        whole(&place("hợp đồng.txt"))
    );
    let film = of(&world, other, ME, MessageKind::Video).unwrap();
    let film = film.attachment.unwrap();
    assert!(film.duration_ms > 0 && film.width > 0, "{film:?}");
    let request = engine.load_picture(&other, &film.thumb, Frame::default());
    world.answer(request).unwrap();
    let there = of(&world, other, ME, MessageKind::Sticker).unwrap();
    assert_eq!(there.attachment.unwrap().sticker, Some(sticker));

    // The service has nothing that it could read: neither the content nor names nor keys.
    let shown = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|part| part == what);
    for bytes in world.server.files() {
        // Long enough not to turn up by chance among bytes that look random.
        for what in [
            &b"PNG\r\n\x1a\n"[..],
            b"JFIF\0",
            b"ftypisom",
            "điều một".as_bytes(),
        ] {
            assert!(!shown(&bytes, what));
        }
    }
    let key = picture.url.split_once("e2esession=").unwrap().1;
    for request in world.server.requests() {
        let whole = request.body.to_string();
        for what in ["Đẹp không", "hợp đồng", "chuyến đi", "biển", key] {
            assert!(!whole.contains(what), "{}: {whole}", request.path);
        }
    }

    // Nobody else gets the key.
    let mine = of(&world, me, OTHER, MessageKind::Photo).unwrap();
    let passed = engine.forward(&me, vec![mine.local_id], vec![with(ANH)]);
    let _ = world.answer(passed);
    wait("it to fail", || {
        let rows = rows(&world, me, ANH);
        rows.iter().all(|row| row.state == MessageState::Failed)
    });
    let requests = world.server.requests();
    let mut paths = requests.iter().map(|request| &*request.path);
    assert!(!paths.any(|path| path == "/api/message/photo_original/send"));

    world
        .answer(engine.recall(&me, vec![mine.local_id]))
        .unwrap();
    wait("it to be taken back there", || {
        rows(&world, other, ME).iter().any(|row| row.recalled)
    });
    let paths: Vec<_> = world
        .server
        .requests()
        .into_iter()
        .map(|r| r.path)
        .collect();
    assert!(paths.contains(&"/api/e2ee/pc/message/undo".to_owned()));
    assert!(!paths.contains(&"/api/message/undo".to_owned()));
}

#[test]
fn recordings_and_cards_are_sealed_as_well() {
    let (world, me, other) = two();
    let engine = world.engine();
    world.answer(engine.start_recording()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    world
        .answer(engine.send_recording(&me, &with(OTHER)))
        .unwrap();
    world
        .answer(engine.send_contact(&me, &with(OTHER), ANH))
        .unwrap();
    wait("both to arrive", || rows(&world, other, ME).len() == 2);
    let voice = of(&world, other, ME, MessageKind::Voice).unwrap();
    let recording = voice.attachment.unwrap();
    assert!(recording.duration_ms >= 290, "{recording:?}");
    world
        .answer(engine.play_voice(&other, &recording.url))
        .unwrap();
    assert!(engine.voice_state().duration_ms > 200);
    // The service would have to hear it for that.
    let read = engine.read_voice(&other, voice.local_id);
    assert_eq!(world.answer(read), Err(ErrorCode::Rejected));

    let card = of(&world, other, ME, MessageKind::Contact).unwrap();
    assert_eq!(card.body, "Đỗ Ngọc Ánh");
    let url = card.attachment.unwrap().url;
    let who = url.split_once("#uid=").unwrap().1;
    let request = engine.load_person(&other, who);
    world.answer(request).unwrap();
    assert_eq!(engine.take_person(request).unwrap().unwrap().id, ANH);

    // What is sent is as it is written: AAC begins with FF F1 or FF F9.
    for bytes in world.server.files() {
        assert!(
            !(bytes[0] == 0xFF && bytes[1] & 0xF0 == 0xF0),
            "a recording"
        );
    }
    for request in world.server.requests() {
        let whole = request.body.to_string();
        let is_sending = request.path.contains("message");
        assert!(
            !is_sending || !whole.contains(ANH),
            "{}: {whole}",
            request.path
        );
        assert!(!whole.contains("Đỗ Ngọc Ánh"), "{}: {whole}", request.path);
    }
}

#[test]
fn other_conversations_stay_as_they_are() {
    let (world, me, _) = two();
    assert!(!world.engine().is_encrypted(&me, &with(ANH)));
    say(&world, me, ANH, "chữ thường");
    wait("it to be sent", || {
        world.server.sent_by(ME) == ["chữ thường"]
    });
}
