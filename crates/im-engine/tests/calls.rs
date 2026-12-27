//! Calls from the first ring to the end.

mod common;

use std::sync::atomic::Ordering::SeqCst;

use common::{ANH, World, wait};
use im_engine::{CallEnd, CallState, CallStep, Output};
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
    world.answer(world.engine().call(&account, ANH)).unwrap();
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
    assert!(state(&world).level > 0);
    world.engine().mute_call(true);
    wait("silence", || {
        state(&world).muted && state(&world).level == 0
    });
    assert_eq!(asked(&world, "answerack"), 1);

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
        world.answer(world.engine().call(&account, OTHER)),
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
    // Somebody else is told that we are busy, and the first one goes on ringing.
    world.server.call(ME, OTHER, 12);
    wait("the second one to be declined", || {
        answers() == [(json!(12), json!(3))]
    });
    assert_eq!(
        (&*state(&world).person, state(&world).step),
        (ANH, CallStep::Ringing)
    );
    world.engine().hang_up_call();
    until(&world, CallStep::Over(CallEnd::Declined));
    assert_eq!(answers()[1], (json!(11), json!(3)));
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
