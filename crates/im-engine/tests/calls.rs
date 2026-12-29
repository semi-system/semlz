//! Calls from the first ring to the end.

mod common;

use std::sync::atomic::Ordering::SeqCst;

use common::{ANH, World, wait};
use im_engine::{
    CallEnd, CallPartner, CallState, CallStep, DeviceKind, NotShown, Output, ScreenPlace, Showing,
    choose_device,
};
use im_model::{AccountId, ErrorCode};
use serde_json::json;

const ME: &str = "1000001";
const OTHER: &str = "1000003";
/// The number that the server gives to our calls.
const OURS: u32 = 4711;

fn state(world: &World) -> CallState {
    world.engine().call_state().expect("a call")
}

fn until(world: &World, step: CallStep) {
    let mut last = None;
    wait(&format!("{step:?}"), || {
        last = world.engine().call_state().map(|state| state.step);
        assert!(
            !matches!(last, Some(CallStep::Over(_))) || last == Some(step),
            "{last:?}"
        );
        last == Some(step)
    });
}

fn call(world: &World, account: AccountId) {
    world
        .answer(world.engine().call(&account, ANH, false))
        .unwrap();
}

fn asked(world: &World, path: &str) -> usize {
    let requests = world.server.requests();
    requests
        .iter()
        .filter(|r| r.path == format!("/api/voicecall/{path}"))
        .count()
}

fn picked_up(world: &World) {
    world
        .server
        .tell_of_call(ME, "answer", &json!({"callId": OURS, "status": 0}));
}

#[test]
fn a_friend_is_called_and_talks() {
    let world = World::new();
    let account = world.sign_in(ME);
    call(&world, account);
    assert_eq!(
        (&*state(&world).person, state(&world).incoming),
        (ANH, false)
    );
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    let relay = world.server.relay();
    wait("sound", || relay.sounds.load(SeqCst) > 20);
    wait("a report", || relay.reports.load(SeqCst) > 0);
    wait("arrivals", || relay.acknowledged.load(SeqCst) > 3);
    assert!(state(&world).level > 0);
    world.engine().mute_call(true);
    wait("silence", || {
        state(&world).muted && state(&world).level == 0
    });
    assert_eq!(asked(&world, "answerack"), 1);
    world.engine().mute_call(false);
    wait("our voice", || state(&world).level > 0);
    world.engine().hold_call(true);
    wait("it to be on hold", || {
        state(&world).held
            && !state(&world).muted
            && state(&world).level == 0
            && asked(&world, "holdreq") == 1
    });
    world.engine().hold_call(false);
    wait("it to go on", || {
        !state(&world).held && state(&world).level > 0 && asked(&world, "unholdreq") == 1
    });

    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
    assert!(
        state(&world).talked.as_millis() > 300,
        "{:?}",
        state(&world).talked
    );
    wait("the relay to know", || relay.left.load(SeqCst) == 1);
    assert_eq!((asked(&world, "endcall"), asked(&world, "cancel")), (1, 0));
    world.engine().dismiss_call();
    assert_eq!(world.engine().call_state(), None);
}

#[test]
fn without_a_microphone_one_still_hears_the_other_side() {
    let mut world = World::new();
    world.sound = Output::Deaf;
    world.restart();
    let account = world.sign_in(ME);
    call(&world, account);
    until(&world, CallStep::Ringing);
    wait("it to be told early", || state(&world).deaf);
    picked_up(&world);
    until(&world, CallStep::Talking);
    let relay = world.server.relay();
    wait("silence to be sent", || relay.sounds.load(SeqCst) > 20);
    assert!(state(&world).deaf && state(&world).level == 0);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
}

#[test]
fn it_may_come_to_nothing() {
    let world = World::new();
    let account = world.sign_in(ME);
    call(&world, account);
    until(&world, CallStep::Ringing);
    // Only one at a time.
    assert_eq!(
        world.answer(world.engine().call(&account, OTHER, false)),
        Err(ErrorCode::Rejected)
    );
    world
        .server
        .tell_of_call(ME, "answer", &json!({"callId": 1, "status": 3})); // Another call.
    world
        .server
        .tell_of_call(ME, "answer", &json!({"callId": OURS, "status": 3}));
    until(&world, CallStep::Over(CallEnd::Declined));
    assert_eq!(asked(&world, "cancel"), 0);

    call(&world, account);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::GivenUp));
    assert_eq!((asked(&world, "cancel"), asked(&world, "endcall")), (1, 0));

    world.server.refuse_calls(ME);
    call(&world, account);
    until(&world, CallStep::Over(CallEnd::Refused));
}

/// Status, whether it was our call, and the seconds of every call that the service was told of.
fn told(world: &World) -> Vec<(i64, bool, i64)> {
    let requests = world.server.requests();
    let told = requests
        .iter()
        .filter(|r| r.path == "/api/voicecall/logendcall");
    told.map(|r| {
        assert_eq!(r.body["partner_id"], ANH);
        let number = |name: &str| r.body[name].as_i64().unwrap();
        (
            number("status"),
            r.body["role"].as_bool().unwrap(),
            number("duration"),
        )
    })
    .collect()
}

#[test]
fn the_service_learns_how_every_call_went() {
    let world = World::new();
    let account = world.sign_in(ME);
    let mut expected = Vec::new();
    let mut ends = |end: CallEnd, status: i64, by_us: bool| {
        until(&world, CallStep::Over(end));
        expected.push((status, by_us, 0));
        wait("the report", || told(&world).len() == expected.len());
        assert_eq!(told(&world), expected);
        world.engine().dismiss_call();
    };
    let answered = |status: i64| {
        call(&world, account);
        until(&world, CallStep::Ringing);
        world
            .server
            .tell_of_call(ME, "answer", &json!({"callId": OURS, "status": status}));
    };
    answered(3);
    ends(CallEnd::Declined, 106, true);
    answered(1);
    ends(CallEnd::Declined, 105, true);
    call(&world, account);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    ends(CallEnd::GivenUp, 104, true);

    world.server.call(ME, ANH, 21);
    until(&world, CallStep::Ringing);
    world
        .server
        .tell_of_call(ME, "cancel", &json!({"callId": 21}));
    ends(CallEnd::GivenUp, 158, false);
    world.server.call(ME, ANH, 22);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    ends(CallEnd::Declined, 160, false);

    // Whatever another device of ours has taken care of, it tells itself.
    world.server.call(ME, ANH, 23);
    until(&world, CallStep::Ringing);
    world
        .server
        .tell_of_call(ME, "answer", &json!({"callId": 23, "status": 0}));
    until(&world, CallStep::Over(CallEnd::Elsewhere));
    world.engine().dismiss_call();

    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    for (kind, silent) in [(1, true), (0, false)] {
        world
            .server
            .tell_of_call(ME, "mute_audio", &json!({"callId": OURS, "type": kind}));
        wait("their microphone", || state(&world).silent_there == silent);
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
    wait("the last report", || told(&world).len() == 6);
    let (status, by_us, seconds) = told(&world)[5];
    assert_eq!((status, by_us), (50, true));
    assert!((1..5).contains(&seconds), "{seconds}");
}

#[test]
fn a_relay_that_lets_nobody_in_ends_it_before_it_rings() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.server.relay().refuses.store(true, SeqCst);
    call(&world, account);
    until(&world, CallStep::Over(CallEnd::Lost));
    assert_eq!(asked(&world, "request"), 0);
}

#[test]
fn whoever_calls_us_learns_nothing_before_we_pick_up() {
    let world = World::new();
    world.sign_in(ME);
    world.server.call(ME, ANH, 9);
    until(&world, CallStep::Ringing);
    assert_eq!(
        (&*state(&world).person, state(&world).incoming),
        (ANH, true)
    );
    wait("the caller to know", || asked(&world, "ringring") == 1);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let relay = world.server.relay();
    assert_eq!(
        relay.registered.load(SeqCst),
        0,
        "a packet tells where we are"
    );
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    assert!(relay.registered.load(SeqCst) > 0);
    world
        .server
        .tell_of_call(ME, "end_call", &json!({"callId": 9}));
    until(&world, CallStep::Over(CallEnd::HungUp));
    assert_eq!(asked(&world, "endcall"), 0, "they know");
}

#[test]
fn only_the_phone_rings_if_nobody_wants_calls_here() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.sign_in("2000001");
    world.engine().take_calls(&account, false);
    world.server.call(ME, ANH, 8);
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(world.engine().call_state(), None);
    assert_eq!((asked(&world, "ringring"), asked(&world, "answer")), (0, 0));
    // Another account may want them.
    world.server.call("2000001", ANH, 7);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::Declined));
    world.engine().dismiss_call();
    // We can still call somebody ourselves.
    call(&world, account);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::GivenUp));
    world.engine().dismiss_call();
    world.engine().take_calls(&account, true);
    world.server.call(ME, ANH, 9);
    until(&world, CallStep::Ringing);
}

#[test]
fn a_call_stops_ringing_when_it_is_settled() {
    let world = World::new();
    world.sign_in(ME);
    let answers = || {
        let requests = world.server.requests();
        let answers = requests
            .iter()
            .filter(|r| r.path == "/api/voicecall/answer");
        answers
            .map(|r| (r.body["callId"].clone(), r.body["status"].clone()))
            .collect::<Vec<_>>()
    };
    world.server.call(ME, ANH, 9);
    until(&world, CallStep::Ringing);
    world
        .server
        .tell_of_call(ME, "cancel", &json!({"callId": 9}));
    until(&world, CallStep::Over(CallEnd::GivenUp));

    world.engine().dismiss_call();
    world.server.call(ME, ANH, 10);
    until(&world, CallStep::Ringing);
    world
        .server
        .tell_of_call(ME, "answer", &json!({"callId": 10, "status": 0}));
    until(&world, CallStep::Over(CallEnd::Elsewhere));
    assert_eq!(answers(), []);

    world.engine().dismiss_call();
    world.server.call(ME, ANH, 11);
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::Declined));
    wait("a no", || answers() == [(json!(11), json!(3))]);
}

/// Who waits for us to pick up.
fn ringing(world: &World) -> Vec<(AccountId, String)> {
    let calls = world.engine().ringing_calls().into_iter();
    calls.map(|call| (call.account, call.person)).collect()
}

fn number_of(world: &World, person: &str) -> u64 {
    let calls = world.engine().ringing_calls();
    let call = calls.iter().find(|call| call.person == person);
    call.expect("a call").number
}

#[test]
fn many_call_at_once_and_one_is_picked() {
    const SHOP: &str = "2000001";
    let world = World::new();
    let account = world.sign_in(ME);
    let shop = world.sign_in(SHOP);
    let answers = |call: u32| -> Vec<serde_json::Value> {
        let requests = world.server.requests();
        let answers = requests
            .iter()
            .filter(|r| r.path == "/api/voicecall/answer");
        let ours = answers.filter(|r| r.body["callId"] == call);
        ours.map(|r| r.body["status"].clone()).collect()
    };
    let (anh, other) = ((account, ANH.to_owned()), (shop, OTHER.to_owned()));
    world.server.call(ME, ANH, 61);
    wait("the first", || ringing(&world) == [anh.clone()]);
    world.server.call(SHOP, OTHER, 62);
    wait("both", || ringing(&world) == [anh.clone(), other.clone()]);
    // Comes again, and nobody is told anything yet but that it rings.
    world.server.call(ME, ANH, 61);
    wait("both to be told", || asked(&world, "ringring") == 2);
    assert_eq!(state(&world).person, ANH);

    world.engine().pick_call(number_of(&world, OTHER));
    until(&world, CallStep::Talking);
    assert_eq!(
        (state(&world).account, &*state(&world).person),
        (shop, OTHER)
    );
    assert_eq!(ringing(&world), std::slice::from_ref(&anh));
    assert_eq!((answers(61).len(), answers(62)), (0, vec![json!(0)]));

    // A third one, who is not wanted, and a fourth one, who gives up.
    world.server.call(ME, OTHER, 63);
    wait("a third", || ringing(&world).len() == 2);
    world.engine().decline_call(number_of(&world, OTHER));
    wait("a no", || answers(63) == [json!(3)]);
    world.server.call(ME, "1000004", 64);
    wait("a fourth", || ringing(&world).len() == 2);
    world
        .server
        .tell_of_call(ME, "cancel", &json!({"callId": 64}));
    wait("them to go", || ringing(&world) == [anh.clone()]);
    assert_eq!(state(&world).step, CallStep::Talking);
    assert_eq!(state(&world).account, shop);

    // Going over to the first one ends the second.
    world.engine().pick_call(number_of(&world, ANH));
    wait("the first to talk", || {
        let state = state(&world);
        state.person == ANH && state.step == CallStep::Talking
    });
    assert_eq!((ringing(&world), asked(&world, "endcall")), (Vec::new(), 1));
    world.server.call(SHOP, OTHER, 65);
    wait("another", || ringing(&world).len() == 1);
    world.engine().hang_up_call();
    // Whoever still waits rings again, and nothing is told of the one that has ended.
    wait("it to ring", || {
        let state = state(&world);
        state.person == OTHER && state.step == CallStep::Ringing
    });
    world.answer(world.engine().sign_out(&shop)).unwrap();
    wait("a no from whoever signs out", || answers(65) == [json!(3)]);
}

#[test]
fn signing_out_hangs_up() {
    let world = World::new();
    let account = world.sign_in(ME);
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    world.answer(world.engine().sign_out(&account)).unwrap();
    assert_eq!(state(&world).step, CallStep::Over(CallEnd::HungUp));
    assert_eq!(asked(&world, "endcall"), 1);
}

/// The pictures of `crates/im-codec/tests/data/camera.h264`, of which each begins with a delimiter.
fn camera() -> Vec<Vec<u8>> {
    let bytes = include_bytes!("../../im-codec/tests/data/camera.h264");
    let begins = |at: &usize| bytes[*at..].starts_with(&[0, 0, 0, 1, 9]);
    let mut starts: Vec<_> = (0..bytes.len()).filter(begins).collect();
    starts.push(bytes.len());
    let pictures = starts.windows(2).map(|two| bytes[two[0]..two[1]].to_vec());
    pictures.collect()
}

#[test]
fn whoever_shows_themselves_is_seen() {
    let world = World::new();
    world.sign_in(ME);
    let relay = world.server.relay();
    *relay.camera.lock().unwrap() = camera();
    world.server.call_with_picture(ME, ANH, 9);
    until(&world, CallStep::Ringing);
    assert!(state(&world).is_video && state(&world).sight.is_none());
    assert!(world.engine().take_call_picture().is_none());
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    let answers = world.server.requests();
    let answer = answers.iter().find(|r| r.path.ends_with("/answer"));
    let abilities = answer.unwrap().body["extendData"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(abilities.contains(r#""callType":1"#), "{abilities}");
    let mut seen = Vec::new();
    let next = |seen: &mut Vec<Vec<u8>>| {
        wait("a picture", || {
            let picture = world.engine().take_call_picture();
            seen.extend(picture.map(|picture| picture.pixels));
            !seen.is_empty()
        });
        seen.pop().unwrap()
    };
    let first = next(&mut seen);
    assert_eq!(first.len(), 320 * 240 * 4);
    wait("its size", || state(&world).sight == Some((320, 240)));
    assert_ne!(next(&mut seen), first, "it moves");
    wait("reports", || relay.picture_reports.load(SeqCst) > 1);

    // What is lost on the way is asked for, and then it goes on.
    let before = relay.wholes.load(SeqCst);
    relay.loses.store(true, SeqCst);
    wait("a whole one to be wanted", || {
        relay.wholes.load(SeqCst) > before
    });
    while world.engine().take_call_picture().is_some() {}
    next(&mut seen);

    relay.camera.lock().unwrap().clear();
    wait("the camera to be off", || state(&world).sight.is_none());
    assert_eq!(state(&world).step, CallStep::Talking, "the sound goes on");
    *relay.camera.lock().unwrap() = camera();
    wait("it to be on again", || state(&world).sight.is_some());
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
    assert!(state(&world).sight.is_none());
}

/// Cisco's own file, as `tools/fetch_openh264.py` has fetched it, at the server for tests.
fn with_openh264() -> World {
    let mut world = World::new();
    world.openh264 = Some(world.server.openh264());
    world.restart();
    world
}

#[test]
fn we_are_seen_when_we_want_to_be() {
    let world = with_openh264();
    let account = world.sign_in(ME);
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    let relay = world.server.relay();
    assert_eq!(state(&world).showing, Showing::Off);
    world.engine().show_in_call(true);
    wait("us to be seen", || relay.seen.lock().unwrap().len() > 10);
    assert_eq!(state(&world).showing, Showing::On);
    assert_eq!(state(&world).own_sight, Some((320, 240)));
    assert!(world.engine().take_own_picture().is_some());
    assert!(relay.camera_is_on.load(SeqCst));
    wait("the service to be told", || {
        asked(&world, "requestaudio2video") == 1 && asked(&world, "conf") == 1
    });
    // Another camera takes over in the middle of it.
    let brightest = || {
        let mut picture = None;
        wait("our picture", || {
            picture = world.engine().take_own_picture();
            picture.is_some()
        });
        picture.unwrap().pixels.chunks(4).map(|p| p[0]).max()
    };
    assert!(brightest() > Some(100));
    let request = world.engine().find_devices();
    world.answer(request).unwrap();
    let devices = world.engine().take_devices(request).unwrap();
    let mut cameras = devices
        .iter()
        .filter(|(kind, _)| *kind == DeviceKind::Camera);
    choose_device(DeviceKind::Camera, &cameras.next_back().unwrap().1.id);
    wait("the darker one", || brightest() < Some(100));
    choose_device(DeviceKind::Camera, "");
    assert_eq!(state(&world).showing, Showing::On);
    let wholes = |world: &World| {
        let seen = world.server.relay().seen.lock().unwrap();
        seen.iter().filter(|picture| picture.is_whole).count()
    };
    assert_eq!(wholes(&world), 1, "each costs as much as many others");
    relay.wants_whole.store(true, SeqCst);
    wait("another whole one", || wholes(&world) == 2);

    world.engine().show_in_call(false);
    wait("the camera to be off", || {
        state(&world).showing == Showing::Off
    });
    wait("them to know", || !relay.camera_is_on.load(SeqCst));
    wait("our own to be gone", || state(&world).own_sight.is_none());
    assert_eq!(state(&world).step, CallStep::Talking);
    // It is here now.
    world.engine().show_in_call(true);
    wait("us to be seen again", || {
        state(&world).showing == Showing::On
    });
    assert_eq!(world.server.file_reads("openh264.bz2"), 1);
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
}

const SCREEN: ScreenPlace = ScreenPlace {
    index: 0,
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
};

#[test]
fn a_screen_takes_the_place_of_the_camera_and_gives_it_back() {
    let world = with_openh264();
    let account = world.sign_in(ME);
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    let sees = |world: &World, size, is_screen| {
        wait("the other picture", || {
            let state = state(world);
            state.own_sight == Some(size) && state.shows_screen == is_screen
        });
        assert_eq!(state(world).showing, Showing::On);
    };
    let told = |world: &World, times| {
        wait("them to be told", || {
            asked(world, "requestsharescreen") == times
        });
    };
    world.engine().show_in_call(true);
    sees(&world, (320, 240), false);
    world.engine().show_screen_in_call(SCREEN);
    sees(&world, (640, 360), true);
    told(&world, 1);
    world.engine().show_in_call(true);
    sees(&world, (320, 240), false);
    told(&world, 2);
    world.engine().show_screen_in_call(SCREEN);
    sees(&world, (640, 360), true);
    world.engine().show_in_call(false);
    wait("nothing to be seen", || {
        let state = state(&world);
        state.showing == Showing::Off && !state.shows_screen && state.own_sight.is_none()
    });
    told(&world, 4);
    let relay = world.server.relay();
    wait("them to know", || !relay.camera_is_on.load(SeqCst));
}

#[test]
fn a_screen_can_be_shown_without_a_camera() {
    let mut world = with_openh264();
    let account = world.sign_in(ME);
    world.sound = Output::Deaf;
    world.restart();
    world.wait_status(account, im_engine::AccountStatus::Online);
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    world.engine().show_screen_in_call(SCREEN);
    wait("the screen", || state(&world).own_sight == Some((640, 360)));
    // The screen does not stay when somebody wants to show themselves and cannot.
    world.engine().show_in_call(true);
    wait("the reason", || {
        let state = state(&world);
        state.showing == Showing::Failed(NotShown::NoCamera)
            && !state.shows_screen
            && state.own_sight.is_none()
    });
    assert_eq!(state(&world).step, CallStep::Talking);
}

#[test]
fn without_openh264_or_a_camera_the_call_goes_on() {
    let mut world = with_openh264();
    let account = world.sign_in(ME);
    world.engine().allow_openh264(false);
    let not_shown = |world: &World, why: NotShown| {
        world.engine().show_in_call(true);
        wait("a reason", || state(world).showing == Showing::Failed(why));
        assert_eq!(state(world).step, CallStep::Talking);
        world.engine().hang_up_call();
        until(world, CallStep::Over(CallEnd::HungUp));
    };
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    not_shown(&world, NotShown::NoCoder);
    assert_eq!(world.server.file_reads("openh264.bz2"), 0);
    world.sound = Output::Deaf;
    world.restart();
    world.wait_status(account, im_engine::AccountStatus::Online);
    call(&world, account);
    until(&world, CallStep::Ringing);
    picked_up(&world);
    until(&world, CallStep::Talking);
    not_shown(&world, NotShown::NoCamera);
}

#[test]
fn a_call_can_be_kept_in_files() {
    let world = with_openh264();
    world.sign_in(ME);
    let folder = tempfile::tempdir().unwrap();
    let relay = world.server.relay();
    world.server.call_with_picture(ME, ANH, 9);
    until(&world, CallStep::Ringing);
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    // Not every system has a folder for downloads from the beginning.
    let folder = folder.path().join("downloads");
    let base = folder.join("Cuộc gọi 1.2");
    world.engine().tape_call(Some(base));
    wait("it to go on", || state(&world).taping.seconds == Some(1));
    // Now there is something to see, which needs another kind of file.
    world.engine().show_in_call(true);
    wait("the first file", || state(&world).taping.file.is_some());
    let first = state(&world).taping.file.unwrap();
    assert_eq!(first.file_name().unwrap(), "Cuộc gọi 1.2.m4a");
    *relay.camera.lock().unwrap() = camera();
    wait("more of it", || state(&world).taping.seconds >= Some(3));
    world.engine().tape_call(None);
    wait("the second file", || {
        state(&world).taping.file.as_ref() != Some(&first)
    });
    let second = state(&world).taping.file.unwrap();
    assert_eq!(second.file_name().unwrap(), "Cuộc gọi 1.2 (2).mp4");
    assert_eq!(state(&world).taping.seconds, None);
    let bytes = std::fs::read(second).unwrap();
    assert!(bytes.len() > 20_000, "{}", bytes.len());

    // One that is still going on ends with the call.
    world.engine().tape_call(Some(folder.join("b")));
    wait("it to go on", || state(&world).taping.seconds == Some(1));
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
    let last = state(&world).taping;
    assert_eq!(
        (last.file, last.failed),
        (Some(folder.join("b.mp4")), false)
    );
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 3);
}

#[test]
fn a_place_that_cannot_be_written_to_is_told() {
    let world = World::new();
    world.sign_in(ME);
    world.server.call(ME, ANH, 9);
    until(&world, CallStep::Ringing);
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    let file = world.folder.path().join("a file");
    std::fs::write(&file, "").unwrap();
    let nowhere = file.join("a");
    world.engine().tape_call(Some(nowhere));
    wait("the reason", || state(&world).taping.failed);
    assert_eq!(state(&world).step, CallStep::Talking);
}

#[test]
fn openh264_is_there_before_anybody_needs_it() {
    let mut world = with_openh264();
    let reads = |world: &World| world.server.file_reads("openh264.bz2");
    wait("it to be fetched", || reads(&world) == 1);
    let here = world.folder.path().join("openh264").join("openh264.dll");
    wait("it to be kept", || here.exists());
    world.restart();
    std::thread::sleep(std::time::Duration::from_secs(9));
    assert_eq!(reads(&world), 1, "once is enough");
}

const GROUP: &str = "5000001";

fn group_calls(world: &World, call: u32) {
    world.server.call_group(ME, GROUP, [ANH, OTHER], call);
}

fn others(world: &World) -> Vec<(String, bool)> {
    let room = state(world).room.expect("a room");
    let told = |partner: CallPartner| (partner.person, partner.is_silent);
    room.others.into_iter().map(told).collect()
}

fn anh() -> (String, bool) {
    (ANH.into(), false)
}

#[test]
fn a_group_calls_and_everybody_is_heard() {
    let world = World::new();
    world.sign_in(ME);
    world.engine().take_group_calls(true);
    group_calls(&world, 31);
    until(&world, CallStep::Ringing);
    let room = state(&world).room.expect("a room");
    assert_eq!((&*room.group, &*state(&world).person), (GROUP, ANH));
    wait("whoever calls to be there", || others(&world) == [anh()]);
    wait("it to be told", || asked(&world, "group/ringring") == 1);
    let relay = world.server.relay();
    assert_eq!(
        relay.registered.load(SeqCst),
        0,
        "nobody learns where we are"
    );

    let event = |act: &str, data: serde_json::Value| world.server.tell_of_call(ME, act, &data);
    event(
        "group_answer",
        json!({"id": 31, "fromId": 33, "status": 0, "audioState": 1}),
    );
    wait("a third", || {
        others(&world) == [anh(), (OTHER.into(), true)]
    });
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    assert!(relay.is_room.load(SeqCst));
    wait("sound", || relay.sounds.load(SeqCst) > 20);
    wait("our signs", || asked(&world, "group/ping") > 1);
    assert_eq!(
        (asked(&world, "group/answer"), asked(&world, "answer")),
        (1, 0)
    );

    world.engine().mute_call(true);
    wait("the others to know", || {
        asked(&world, "group/broadcast") == 1
    });
    world.engine().mute_call(false);
    // What only two can do does nothing here.
    world.engine().hold_call(true);

    relay.tell_room(11, &[11, 33]);
    wait("the one who called to go", || {
        others(&world) == [(OTHER.into(), true)]
    });
    relay.tell_room(11, &[11, 22, 33, 44]);
    wait("somebody unknown", || {
        others(&world) == [anh(), (OTHER.into(), true), (String::new(), false)]
    });
    relay.tell_left(44, 0);
    event("group_end_call", json!({"id": 31, "fromId": 33}));
    wait("both to go", || others(&world) == [anh()]);
    let state_now = state(&world);
    assert!(!state_now.held && state_now.showing == Showing::Off);

    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
    wait("it to be told", || asked(&world, "group/endcall") == 1);
    // Whoever calls a group writes it down.
    assert_eq!(
        (asked(&world, "logendcall"), asked(&world, "endcall")),
        (0, 0)
    );
    wait("the relay to know", || relay.left.load(SeqCst) == 1);
}

#[test]
fn everybody_in_a_group_is_seen_and_more_can_come() {
    let world = with_openh264();
    world.sign_in(ME);
    world.engine().take_group_calls(true);
    *world.server.relay().camera.lock().unwrap() = camera();
    group_calls(&world, 91);
    until(&world, CallStep::Ringing);
    wait("whoever calls", || others(&world) == [anh()]);
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    let relay = world.server.relay();
    // Nothing comes unless it is asked for, and one alone is seen as large as possible.
    wait("the wish", || *relay.wanted.lock().unwrap() == [(22, 2)]);
    let partner = |world: &World| state(world).room.unwrap().others[0].clone();
    wait("a picture", || partner(&world).sight == Some((320, 240)));
    assert_eq!((partner(&world).id, state(&world).sight), (22, None));
    wait("one to show", || {
        world.engine().take_partner_picture(22).is_some()
    });
    assert!(world.engine().take_partner_picture(33).is_none());

    // They see us as well, and learn in which sizes.
    world.engine().show_in_call(true);
    wait("us to be seen", || relay.seen.lock().unwrap().len() > 5);
    wait("the sizes to be told", || relay.offered.load(SeqCst) > 0);
    assert_eq!(state(&world).showing, Showing::On);
    assert!(relay.camera_is_on.load(SeqCst));
    let told = world.server.requests();
    let told = told.iter().rfind(|r| r.path.ends_with("/group/broadcast"));
    assert_eq!(told.unwrap().body["videostate"], 0);
    assert_eq!(asked(&world, "requestaudio2video"), 0);
    let wholes = || {
        let seen = relay.seen.lock().unwrap();
        seen.iter().filter(|picture| picture.is_whole).count()
    };
    let before = wholes();

    world.engine().add_to_call(vec!["1000004".into()]);
    wait("the question", || asked(&world, "group/adduser") == 1);
    relay.tell_room(11, &[11, 22, 44]);
    let vy = ("1000004".to_owned(), false);
    wait("one more", || others(&world) == [anh(), vy.clone()]);
    wait("something to begin with for them", || wholes() > before);
    world.server.refuse_calls(ME);
    world.engine().add_to_call(vec!["1000005".into()]);
    wait("the no", || state(&world).room.unwrap().could_not_add);

    relay.tell_left(22, 0);
    wait("the picture to go with them", || {
        others(&world) == [vy.clone()] && world.engine().take_partner_picture(22).is_none()
    });
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::HungUp));
}

#[test]
fn a_call_in_a_group_ends_for_many_reasons() {
    let world = World::new();
    world.sign_in(ME);
    world.engine().take_group_calls(true);
    let event = |act: &str, data: serde_json::Value| world.server.tell_of_call(ME, act, &data);
    let ends = |end: CallEnd| {
        until(&world, CallStep::Over(end));
        world.engine().dismiss_call();
    };
    let rings = |call: u32| {
        group_calls(&world, call);
        until(&world, CallStep::Ringing);
        wait("whoever calls", || others(&world) == [anh()]);
    };
    rings(41);
    world.engine().hang_up_call();
    ends(CallEnd::Declined);
    wait("a no", || asked(&world, "group/answer") == 1);
    rings(42);
    event("group_cancel", json!({"id": 42, "fromId": 22}));
    ends(CallEnd::GivenUp);
    rings(43);
    event("group_end_call", json!({"id": 43, "fromId": 22}));
    ends(CallEnd::GivenUp);
    rings(44);
    event("group_answer", json!({"id": 44, "fromId": 11, "status": 0}));
    ends(CallEnd::Elsewhere);

    let relay = world.server.relay();
    let talks = |call: u32| {
        rings(call);
        world.engine().accept_call();
        until(&world, CallStep::Talking);
    };
    talks(45);
    relay.tell_left(22, 1);
    ends(CallEnd::HungUp);
    talks(46);
    relay.tell_left(11, 2);
    ends(CallEnd::HungUp);
    assert_eq!(asked(&world, "group/endcall"), 0);
    relay.refuses.store(true, SeqCst);
    rings(47);
    world.engine().accept_call();
    ends(CallEnd::Lost);
}

#[test]
fn groups_only_ring_for_those_who_want_it() {
    let world = World::new();
    world.sign_in(ME);
    group_calls(&world, 51);
    world.server.call(ME, ANH, 52);
    until(&world, CallStep::Ringing);
    assert_eq!(state(&world).room, None);
    assert_eq!(asked(&world, "group/ringring"), 0);
    // And a call between two is not disturbed by one.
    world.engine().take_group_calls(true);
    group_calls(&world, 53);
    world.engine().accept_call();
    until(&world, CallStep::Talking);
    assert_eq!(state(&world).room, None);
    assert_eq!(asked(&world, "group/answer"), 0);
}

#[test]
fn we_call_a_group() {
    let world = World::new();
    let account = world.sign_in(ME);
    world
        .server
        .add_group(ME, GROUP, "Nhóm", &[(ANH, "Ánh"), (OTHER, "Phượng")]);
    let both = || vec![ANH.to_owned(), OTHER.to_owned()];
    let call = |people: Vec<String>| {
        world.answer(world.engine().call_group(&account, GROUP, people, false))
    };
    assert_eq!(
        call(both()),
        Err(ErrorCode::Rejected),
        "nobody has allowed it"
    );
    world.engine().take_group_calls(true);
    assert_eq!(call(Vec::new()), Err(ErrorCode::NotFound));
    assert_eq!(call(vec![ANH.to_owned(); 5]), Err(ErrorCode::NotFound));
    let event = |act: &str, who: u32, status: i32| {
        let data = json!({"id": OURS, "fromId": who, "status": status});
        world.server.tell_of_call(ME, act, &data);
    };
    let ends = |end: CallEnd| {
        until(&world, CallStep::Over(end));
        world.engine().dismiss_call();
    };

    call(both()).unwrap();
    until(&world, CallStep::Ringing);
    let room = state(&world).room.expect("a room");
    assert_eq!((&*room.group, room.others.len()), (GROUP, 0));
    event("group_answer", 33, 3);
    event("group_answer", 22, 0);
    until(&world, CallStep::Talking);
    assert_eq!(others(&world), [anh()]);
    let relay = world.server.relay();
    wait("sound", || relay.sounds.load(SeqCst) > 20);
    world.engine().hang_up_call();
    ends(CallEnd::HungUp);
    let last = |path: &str| {
        let requests = world.server.requests();
        let path = format!("/api/voicecall/group/{path}");
        let found = requests.iter().rfind(|r| r.path == path);
        found.map(|r| r.body.clone())
    };
    wait("the report", || {
        last("finish").is_some_and(|told| told["status"] == 50)
    });
    assert!(last("finish").unwrap()["joinTime"].as_u64() > Some(1_700_000_000_000));
    assert_eq!(
        (
            asked(&world, "group/endcall"),
            asked(&world, "group/cancel")
        ),
        (1, 0)
    );

    call(both()).unwrap();
    until(&world, CallStep::Ringing);
    event("group_answer", 22, 3);
    event("group_answer", 33, 3);
    ends(CallEnd::Declined);
    wait("the report", || last("finish").unwrap()["status"] == 106);
    call(both()).unwrap();
    until(&world, CallStep::Ringing);
    world.engine().hang_up_call();
    ends(CallEnd::GivenUp);
    wait("the report", || last("finish").unwrap()["status"] == 104);
    assert_eq!(asked(&world, "group/cancel"), 2);
    assert_eq!(asked(&world, "logendcall"), 0);

    world.server.refuse_calls(ME);
    call(both()).unwrap();
    ends(CallEnd::Refused);
}
