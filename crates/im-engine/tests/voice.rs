//! Voice messages: listening to them and reading them.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{ANH, World, wait, with};
use im_engine::PlayerState;
use im_model::{AccountId, ErrorCode, MessageRow};
use serde_json::json;

const ME: &str = "1000001";
const TONE: &[u8] = include_bytes!("../../im-codec/tests/data/tone.aac");

fn rows(world: &World, account: AccountId) -> Arc<Vec<MessageRow>> {
    world.engine().message_window(&account, &with(ANH))
}

/// Someone has sent a recording, which is on screen. Returns its address, too.
fn spoken_to(world: &World, bytes: &[u8]) -> (AccountId, String) {
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    let url = world.server.put_file("voice.aac", bytes.to_vec());
    let params = json!({"m4a": url, "duration": 2000}).to_string();
    let content = json!({"href": url, "params": params});
    world.server.push_other(ME, ANH, "chat.voice", content);
    wait("the recording", || rows(world, account).len() == 1);
    (account, url)
}

#[test]
fn a_recording_is_played_paused_and_moved() {
    let world = World::new();
    let (account, url) = spoken_to(&world, TONE);
    let request = world.engine().play_voice(&account, &url);
    world.answer(request).unwrap();
    let peaks = world.engine().take_peaks(request).unwrap();
    assert!(peaks[..peaks.len() / 3].iter().any(|p| *p > 200));
    let state = world.engine().voice_state();
    assert!(
        state.playing && state.name == url && state.duration_ms > 1900,
        "{state:?}"
    );

    world.engine().pause_voice();
    world.engine().seek_voice(1500);
    std::thread::sleep(Duration::from_millis(20));
    let state = world.engine().voice_state();
    assert_eq!((state.playing, state.position_ms), (false, 1500));
    // Playing the same one goes on where it stands, without fetching it again.
    world
        .answer(world.engine().play_voice(&account, &url))
        .unwrap();
    let state = world.engine().voice_state();
    assert!(state.playing && state.position_ms >= 1500, "{state:?}");
    assert_eq!(world.server.file_reads("voice.aac"), 1);
    world.engine().stop_voice();
    assert_eq!(world.engine().voice_state(), PlayerState::default());
}

#[test]
fn what_is_no_recording_says_so() {
    let world = World::new();
    let (account, url) = spoken_to(&world, b"<html></html>");
    let refused = world.answer(world.engine().play_voice(&account, &url));
    assert_eq!(refused, Err(ErrorCode::Rejected));
}

#[test]
fn what_was_said_is_read_kept_and_found() {
    let mut world = World::new();
    let (account, _) = spoken_to(&world, TONE);
    let local_id = rows(&world, account)[0].local_id;
    world.server.say(ME, Some("Chiều nay họp nhé"));
    world
        .answer(world.engine().read_voice(&account, local_id))
        .unwrap();
    assert_eq!(rows(&world, account)[0].body, "Chiều nay họp nhé");
    let search = world.engine().search(&account, "hop nhe", None);
    world.answer(search).unwrap();
    assert_eq!(world.engine().take_hits(search).unwrap().len(), 1);

    world.restart();
    assert_eq!(world.open(account, &with(ANH))[0].body, "Chiều nay họp nhé");
}

#[test]
fn silence_and_refusal_are_told_apart() {
    let world = World::new();
    let (account, _) = spoken_to(&world, TONE);
    let local_id = rows(&world, account)[0].local_id;
    world.server.say(ME, Some(""));
    let nothing = world.answer(world.engine().read_voice(&account, local_id));
    assert_eq!(nothing, Err(ErrorCode::NotFound));
    world.server.say(ME, None);
    let refused = world.answer(world.engine().read_voice(&account, local_id));
    assert_eq!(refused, Err(ErrorCode::Rejected));
    assert_eq!(rows(&world, account)[0].body, "");
}
