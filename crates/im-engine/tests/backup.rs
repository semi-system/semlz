//! The history in one file.

mod common;

use common::{ANH, World, bodies, wait, with};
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
