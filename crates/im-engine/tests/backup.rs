//! The history in one file.

mod common;

use common::{ANH, World, bodies, wait, with};
use im_engine::Engine;
use im_model::{AccountId, ErrorCode};

const ME: &str = "1000001";
const OTHER: &str = "2000001";
const PASSWORD: &str = "một câu dài";

fn texts(world: &World, account: AccountId) -> Vec<String> {
    let rows = world.engine().message_window(&account, &with(ANH));
    bodies(&rows).into_iter().map(str::to_owned).collect()
}

#[test]
fn the_history_moves_to_another_computer_in_a_file() {
    let old = World::new();
    let account = old.sign_in(ME);
    old.server.push(ME, ANH, "một");
    old.server.push(ME, ANH, "hai");
    wait("both", || old.info(account).unread == 2);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("history.semlz");
    let written = old.engine().back_up(&account, &file, PASSWORD);
    old.answer(written).unwrap();
    assert_eq!(old.engine().take_size(written), Some(2));

    let new = World::new();
    let account = new.sign_in(ME);
    new.open(account, &with(ANH));
    assert!(texts(&new, account).is_empty());
    let wrong = new.engine().take_in(&account, &file, "sai rồi nhé");
    assert_eq!(new.answer(wrong), Err(ErrorCode::Rejected));
    let taken = new.engine().take_in(&account, &file, PASSWORD);
    new.answer(taken).unwrap();
    assert_eq!(new.engine().take_size(taken), Some(2));
    assert_eq!(new.engine().progress(taken), None, "it was collected");
    wait("them in the window", || {
        texts(&new, account) == ["một", "hai"]
    });
    assert_eq!(new.info(account).unread, 0);
    let here = std::fs::read_dir(new.folder_of(account)).unwrap();
    let mut names = here.map(|file| file.unwrap().file_name());
    assert!(!names.any(|name| name.to_string_lossy().contains("taking-in")));

    let other = new.sign_in(OTHER);
    let taken = new.engine().take_in(&other, &file, PASSWORD);
    assert_eq!(new.answer(taken), Err(ErrorCode::WrongAccount));
    let gone = new
        .engine()
        .take_in(&account, &folder.path().join("no"), PASSWORD);
    assert_eq!(new.answer(gone), Err(ErrorCode::Internal));
    let nowhere = folder.path().join("no folder").join("a.semlz");
    let written = new.engine().back_up(&account, &nowhere, PASSWORD);
    assert_eq!(new.answer(written), Err(ErrorCode::Internal));
}

#[test]
fn the_phone_gets_what_is_here() {
    let world = World::new();
    let account = world.sign_in(ME);
    let nothing = world.engine().back_up_for_phone(&account);
    assert_eq!(world.answer(nothing), Err(ErrorCode::NotFound));
    world.server.push(ME, ANH, "một");
    world.server.push(ME, ANH, "hai");
    wait("both", || world.info(account).unread == 2);
    let given = world.engine().back_up_for_phone(&account);
    world.answer(given).unwrap();
    assert_eq!(world.engine().take_size(given), Some(2));
    let restored = world.server.restored(ME).unwrap();
    let (place, sender) = (format!("oneone/noise-{ANH}"), format!("noise-{ANH}"));
    let short: Vec<_> = restored
        .iter()
        .map(|(place, sender, _, text)| (&**place, &**sender, &**text))
        .collect();
    assert_eq!(
        short,
        [(&*place, &*sender, "một"), (&*place, &*sender, "hai")]
    );
    let here = std::fs::read_dir(world.folder_of(account)).unwrap();
    let mut names = here.map(|file| file.unwrap().file_name());
    assert!(!names.any(|name| name.to_string_lossy().contains("for-the-phone")));

    world.server.refuse_backups(ME);
    let refused = world.engine().back_up_for_phone(&account);
    assert_eq!(world.answer(refused), Err(ErrorCode::Rejected));
}

#[test]
fn the_history_moves_straight_to_another_computer() {
    let old = World::new();
    let account = old.sign_in(ME);
    old.server.push(ME, ANH, "một");
    old.server.push(ME, ANH, "hai");
    wait("both", || old.info(account).unread == 2);
    let code = Engine::new_moving_code();
    let offered = old.engine().offer_history(&account, &code);
    wait("it to be ready", || {
        old.engine()
            .progress(offered)
            .is_some_and(|(done, all)| done * 5 >= all && all > 0)
    });

    let new = World::new();
    let account = new.sign_in(ME);
    new.open(account, &with(ANH));
    let fetch = |code: &str, address: &str| new.engine().fetch_history(&account, code, address);
    let wrong = fetch(&Engine::new_moving_code(), "127.0.0.1");
    assert_eq!(new.answer(wrong), Err(ErrorCode::Rejected));
    assert_eq!(new.answer(fetch("abc", "")), Err(ErrorCode::Rejected));
    assert_eq!(
        new.answer(fetch(&code, "8.8.8.8")),
        Err(ErrorCode::NotFound)
    );
    let taken = fetch(&code.to_lowercase(), "127.0.0.1");
    new.answer(taken).unwrap();
    assert_eq!(new.engine().take_size(taken), Some(2));
    wait("them in the window", || {
        texts(&new, account) == ["một", "hai"]
    });
    old.answer(offered).unwrap();
    assert_eq!(old.engine().take_size(offered), Some(2));
    for world in [&old, &new] {
        let folder = std::fs::read_dir(world.folder_of(account))
            .into_iter()
            .flatten();
        let mut names = folder.map(|file| file.unwrap().file_name());
        assert!(!names.any(|name| name.to_string_lossy().contains("another-computer")));
    }

    // It can be given up while nobody comes.
    let offered = new.engine().offer_history(&account, &code);
    wait("it to be ready again", || {
        new.engine()
            .progress(offered)
            .is_some_and(|(done, _)| done >= 200)
    });
    new.engine().cancel(offered);
    wait("the door to be closed", || {
        std::net::TcpListener::bind(("0.0.0.0", 47_653)).is_ok()
    });
}
