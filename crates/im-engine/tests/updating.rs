//! Newer versions of the application.

mod common;

use common::World;
use im_model::ErrorCode;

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
