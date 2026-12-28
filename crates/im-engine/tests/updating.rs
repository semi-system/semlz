//! Newer versions of the application, and what else never changes.

mod common;

use common::World;
use im_model::ErrorCode;

const ME: &str = "1000001";
const ENDING: &str = "-windows-x86_64-setup.exe";

#[test]
fn a_newer_version_is_found_and_fetched() {
    let world = World::new();
    let folder = world.folder.path().join("update");
    let look = || {
        let request = world.engine().look_for_update("0.1.0");
        world.answer(request).unwrap();
        world.engine().take_release(request).unwrap()
    };
    assert_eq!(look(), None);
    let early = world.engine().fetch_update(ENDING, &folder);
    assert_eq!(world.answer(early), Err(ErrorCode::NotFound));
    world
        .server
        .publish("0.2.0", "Semlz-0.2.0-windows-x86_64-setup.exe", b"new");
    assert_eq!(look().unwrap().version, "0.2.0");
    let request = world.engine().fetch_update(ENDING, &folder);
    world.answer(request).unwrap();
    let path = world.engine().take_path(request).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"new");
}

#[test]
fn only_the_expected_file_is_taken() {
    let world = World::new();
    let account = world.sign_in(ME);
    let url = world.server.put_file("sheet", b"abc".to_vec());
    // The SHA-256 of these three letters is in the standard.
    let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let request = world.engine().load_exactly(&account, &url, sum);
    world.answer(request).unwrap();
    assert_eq!(world.engine().take_bytes(request).unwrap(), b"abc");
    let other = world.server.put_file("other", b"abd".to_vec());
    let request = world.engine().load_exactly(&account, &other, sum);
    assert_eq!(world.answer(request), Err(ErrorCode::Rejected));
}
