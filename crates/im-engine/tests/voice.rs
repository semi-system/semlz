//! Voice messages: listening to them and reading them.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{ANH, World, wait, with};
use im_engine::PlayerState;
use im_model::{AccountId, ErrorCode, MessageKind, MessageRow, MessageState};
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

fn record(world: &World, ms: u64) {
    world.answer(world.engine().start_recording()).unwrap();
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn what_is_said_is_sent_and_can_be_heard() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    record(&world, 300);
    let state = world.engine().recording_state();
    assert!(
        state.recording && state.duration_ms >= 290 && state.level > 100,
        "{state:?}"
    );
    world.server.hold_files(ME, true);
    world
        .answer(world.engine().send_recording(&account, &with(ANH)))
        .unwrap();
    assert!(!world.engine().recording_state().recording);
    let row = rows(&world, account)[0].clone();
    assert_eq!(
        (row.kind, row.state),
        (MessageKind::Voice, MessageState::Sending)
    );
    let voice = row.attachment.unwrap();
    assert!(voice.duration_ms >= 290, "{voice:?}");
    // It can be heard while it waits.
    world
        .answer(world.engine().play_voice(&account, &voice.url))
        .unwrap();
    world.engine().stop_voice();

    world.server.hold_files(ME, false);
    wait("the message", || {
        rows(&world, account)[0].state == MessageState::Sent
    });
    let rows = rows(&world, account);
    assert_eq!(rows.len(), 1, "the echo is not a second message");
    let sent = rows[0].attachment.clone().unwrap();
    assert!(
        sent.url.starts_with("http") && sent.thumb.is_empty(),
        "{sent:?}"
    );
    assert_eq!(sent.duration_ms, voice.duration_ms);
    world
        .answer(world.engine().play_voice(&account, &sent.url))
        .unwrap();
}

#[test]
fn a_recording_can_be_dropped_or_sent_again() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    record(&world, 50);
    world.engine().cancel_recording();
    let nothing = world.answer(world.engine().send_recording(&account, &with(ANH)));
    assert_eq!(nothing, Err(ErrorCode::Rejected));
    assert!(rows(&world, account).is_empty());

    record(&world, 50);
    world.server.hold_files(ME, true);
    world
        .answer(world.engine().send_recording(&account, &with(ANH)))
        .unwrap();
    let local_id = rows(&world, account)[0].local_id;
    wait("the upload", || {
        world
            .server
            .requests()
            .iter()
            .any(|r| r.path.contains("voice/upload"))
    });
    world.engine().cancel_sending(&account, local_id);
    wait("the end", || {
        rows(&world, account)[0].state == MessageState::Failed
    });
    world.server.hold_files(ME, false);
    world
        .answer(world.engine().retry_send(&account, local_id))
        .unwrap();
    wait("the message", || {
        rows(&world, account)[0].state == MessageState::Sent
    });
}

#[test]
fn a_film_is_fetched_watched_and_given_back() {
    let world = World::new();
    let account = world.sign_in(ME);
    let film = include_bytes!("../../im-codec/tests/data/film.mp4");
    let url = world.server.put_file("film.mp4", film.to_vec());
    let engine = world.engine();
    let request = engine.open_film(&account, &url, false);
    assert!(!engine.show_film(request), "not yet");
    world.answer(request).unwrap();
    assert!(engine.show_film(request));
    let shown = engine.film(request).unwrap();
    shown.play();
    wait("a picture", || shown.take_picture().is_some());
    engine.close_film(request);
    assert!(engine.film(request).is_none());

    let url = world.server.put_file("page.mp4", b"<html></html>".to_vec());
    let refused = world.answer(engine.open_film(&account, &url, false));
    assert_eq!(refused, Err(ErrorCode::Rejected));
    // Closing gives up what is still on its way.
    let given_up = engine.open_film(&account, &url, false);
    engine.close_film(given_up);
    assert!(!engine.show_film(given_up));
}
