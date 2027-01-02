//! Pictures and files on their way from the server to the screen.

mod common;

use common::{ANH, World, wait, with};
use im_engine::{Change, Frame};
use im_model::{AccountId, ErrorCode};
use serde_json::json;

const ME: &str = "1000001";
const FRAME: Frame = Frame {
    width: 100,
    height: 100,
    fill: false,
    radius: 0,
};

/// A white picture, two pixels wide and one high.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 123, 64, 232, 221, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 248, 15, 6, 0, 20, 242, 5,
    251, 164, 13, 124, 94, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn load(world: &World, account: AccountId, url: &str) -> Result<(u32, u32), ErrorCode> {
    let request = world.engine().load_picture(&account, url, FRAME);
    world.answer(request)?;
    let picture = world.engine().take_picture(request).expect("a picture");
    assert!(world.engine().take_picture(request).is_none(), "only once");
    Ok((picture.width, picture.height))
}

#[test]
fn a_picture_is_fetched_once_and_kept() {
    let mut world = World::new();
    let account = world.sign_in(ME);
    let url = world.server.put_file("a.png", PNG.into());
    let engine = world.engine();
    let requests: Vec<_> = (0..5)
        .map(|_| engine.load_picture(&account, &url, FRAME))
        .collect();
    for request in requests {
        world.answer(request).unwrap();
        assert!(engine.take_picture(request).is_some());
    }
    assert_eq!(world.server.file_reads("a.png"), 1);
    world.restart();
    wait("the account", || {
        world.info(account).status != im_engine::AccountStatus::Connecting
    });
    assert_eq!(load(&world, account, &url), Ok((2, 1)));
    assert_eq!(world.server.file_reads("a.png"), 1, "kept on disk");
}

#[test]
fn what_cannot_be_shown_says_why_and_can_be_tried_again() {
    let world = World::new();
    let account = world.sign_in(ME);
    let missing = world
        .server
        .url()
        .join("files/none.png")
        .unwrap()
        .to_string();
    let broken = world.server.put_file("broken.png", b"<html>".to_vec());
    assert_eq!(load(&world, account, &missing), Err(ErrorCode::NotFound));
    assert_eq!(load(&world, account, &broken), Err(ErrorCode::Rejected));
    assert_eq!(
        load(&world, account, "https://example.com/a.png"),
        Err(ErrorCode::Rejected)
    );
    let text = world.folder.path().join("text.txt");
    std::fs::write(&text, "no picture").unwrap();
    let text = url::Url::from_file_path(text).unwrap();
    assert_eq!(
        load(&world, account, text.as_str()),
        Err(ErrorCode::Rejected)
    );
    assert_eq!(load(&world, account, ""), Err(ErrorCode::NotFound));
    world.server.put_file("none.png", PNG.into());
    assert_eq!(load(&world, account, &missing), Ok((2, 1)));
}

#[test]
fn a_cancelled_picture_is_never_announced() {
    let world = World::new();
    let account = world.sign_in(ME);
    let url = world.server.put_file("a.png", PNG.into());
    let request = world.engine().load_picture(&account, &url, FRAME);
    world.engine().cancel(request);
    load(&world, account, &url).unwrap();
    assert!(world.engine().take_picture(request).is_none());
    let answered =
        |change: &Change| matches!(change, Change::CommandDone { request: r, .. } if *r == request);
    assert!(!world.engine().take_changes().iter().any(answered));
}

#[test]
fn a_file_is_saved_under_a_safe_and_free_name() {
    let world = World::new();
    let account = world.sign_in(ME);
    let url = world.server.put_file("f", vec![5; 200_000]);
    let folder = tempfile::tempdir().unwrap();
    let save = |name: &str| {
        let request = world
            .engine()
            .save_file(&account, &url, folder.path(), name);
        world.answer(request)?;
        Ok::<_, ErrorCode>(world.engine().take_path(request).unwrap())
    };
    assert_eq!(
        save("../Kế hoạch.pdf"),
        Ok(folder.path().join("_Kế hoạch.pdf"))
    );
    assert_eq!(
        save("../Kế hoạch.pdf"),
        Ok(folder.path().join("_Kế hoạch (2).pdf"))
    );
    assert_eq!(
        std::fs::read(folder.path().join("_Kế hoạch.pdf")).unwrap(),
        vec![5; 200_000]
    );
    #[cfg(windows)]
    {
        let mark = folder.path().join("_Kế hoạch.pdf:Zone.Identifier");
        let mark = std::fs::read_to_string(mark).unwrap();
        assert!(mark.contains("ZoneId=3"), "{mark}");
    }

    let gone = world
        .engine()
        .save_file(&account, "http://127.0.0.1:1/x", folder.path(), "x");
    assert_eq!(world.answer(gone), Err(ErrorCode::Network));
    assert_eq!(
        std::fs::read_dir(folder.path()).unwrap().count(),
        2,
        "nothing half done stays"
    );
}

#[test]
fn deleting_an_account_removes_its_pictures() {
    let world = World::new();
    let account = world.sign_in(ME);
    let url = world.server.put_file("a.png", PNG.into());
    load(&world, account, &url).unwrap();
    assert!(world.folder_of(account).join("media").exists());
    world.answer(world.engine().delete_data(&account)).unwrap();
    assert!(!world.folder_of(account).exists());
}

#[test]
fn pictures_can_be_measured_and_let_go() {
    let world = World::new();
    let account = world.sign_in(ME);
    let engine = world.engine();
    let size = || {
        let request = engine.measure_pictures(&account);
        world.answer(request).unwrap();
        engine.take_size(request).unwrap()
    };
    assert_eq!(size(), 0);
    let url = world.server.put_file("a.png", PNG.into());
    load(&world, account, &url).unwrap();
    assert!(size() > PNG.len() as u64);
    world.answer(engine.clear_pictures(&account)).unwrap();
    assert_eq!(size(), 0);
    assert_eq!(load(&world, account, &url), Ok((2, 1)));
    assert_eq!(world.server.file_reads("a.png"), 2);
}

#[test]
fn a_bank_card_is_read_from_its_page() {
    let world = World::new();
    let account = world.sign_in("1000001");
    let page = include_bytes!("../../../contract/pages/bank_card.html");
    let url = world.server.put_file("card", page.to_vec());
    let request = world.engine().load_bank_card(&account, &url);
    world.answer(request).unwrap();
    let (card, code) = world.engine().take_bank_card(request).unwrap();
    assert_eq!(
        (&*card.bank, &*card.number),
        ("Ngân hàng Mẫu", "100000000001")
    );
    assert_eq!(&code[1..4], b"PNG");
    let url = world.server.put_file("other", b"<p>hello</p>".to_vec());
    let refused = world.answer(world.engine().load_bank_card(&account, &url));
    assert_eq!(refused, Err(ErrorCode::Rejected));
}

#[test]
fn what_is_written_in_a_picture_is_read() {
    let world = World::new();
    let account = world.sign_in(ME);
    let chat = include_bytes!("../../im-ocr/tests/chat.png");
    let url = world.server.put_file("chat.png", chat.to_vec());
    let engine = world.engine();
    // Whoever turns the pages quickly only waits for the last one.
    for _ in 0..3 {
        engine.cancel(engine.load_words(&account, &url));
    }
    for _ in 0..2 {
        let request = engine.load_words(&account, &url);
        world.answer(request).unwrap();
        let words = engine.take_words(request).unwrap();
        assert_eq!(words[0].text, "Chiều");
        assert_eq!(words.last().unwrap().line, 2);
        engine.close_eyes();
    }
    let nothing = world.server.put_file("a.png", PNG.into());
    let request = engine.load_words(&account, &nothing);
    world.answer(request).unwrap();
    assert_eq!(engine.take_words(request), Some(vec![]));
}

#[test]
fn pictures_are_fetched_before_anybody_looks_if_that_is_wanted() {
    let world = World::new();
    let account = world.sign_in(ME);
    let engine = world.engine();
    let send = |name: &str| {
        let small = world.server.put_file(&format!("small-{name}"), PNG.into());
        let large = world.server.put_file(name, PNG.into());
        let params = json!({"hd": large, "width": 2, "height": 1}).to_string();
        let content = json!({"href": small, "thumb": small, "params": params});
        world.server.push_other(ME, ANH, "chat.photo", content);
        large
    };
    let reads = |name: &str| {
        (
            world.server.file_reads(name),
            world.server.file_reads(&format!("small-{name}")),
        )
    };
    send("one.png");
    wait("the first", || world.info(account).unread == 1);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(reads("one.png"), (0, 0), "nobody has asked for that");

    engine.fetch_ahead(&world.sign_in("2000001"), true);
    send("other.png");
    wait("another", || world.info(account).unread == 2);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(
        reads("other.png"),
        (0, 0),
        "only the other account wants that"
    );

    engine.fetch_ahead(&account, true);
    let large = send("two.png");
    wait("both sizes", || reads("two.png") == (1, 1));
    // It is here, whatever becomes of the message.
    let row = |_: ()| engine.message_window(&account, &with(ANH)).len();
    assert_eq!(row(()), 0, "nobody has looked");
    assert_eq!(load(&world, account, &large), Ok((2, 1)));
    assert_eq!(reads("two.png"), (1, 1));

    engine.fetch_ahead(&account, false);
    send("three.png");
    wait("the third", || world.info(account).unread == 4);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(reads("three.png"), (0, 0));
}
