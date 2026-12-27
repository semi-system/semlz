//! Sends one message to the signed-in account's own notes over the real service and tells how it
//! went. For checking by hand, never for automatic tests. Writes to nobody else.
//!
//! Usage: note_to_self DATA_FOLDER SERVICE_NAME TEXT, while the application is closed.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_engine::{AccountStatus, Engine, EngineConfig, Waker};
use im_model::MessageState;

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn wait(what: &str, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > Duration::from_secs(20) {
            println!("{what}: not within 20 s");
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("{what}: after {:?}", start.elapsed());
    true
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, text] = &arguments[..] else {
        println!("usage: note_to_self DATA_FOLDER SERVICE_NAME TEXT");
        return;
    };
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    let info = || {
        engine
            .account_infos()
            .into_iter()
            .next()
            .expect("an account")
    };
    if !wait("online", || info().status == AccountStatus::Online) {
        println!("{:?}", info().status);
        return;
    }
    let account = info().id;
    let mut notes = None;
    wait("one's own notes", || {
        let contacts = engine.contacts(&account);
        let found = contacts.iter().find(|c| c.name == "Tài liệu của tôi");
        notes = found.map(|contact| contact.id.clone());
        notes.is_some()
    });
    let Some(notes) = notes else { return };
    engine.open_conversation(&account, &notes);
    engine.send_text(&account, &notes, text.clone(), None);
    let newest = || {
        let rows = engine.message_window(&account, &notes);
        rows.last().map(|row| (row.state, row.server_id.is_some()))
    };
    wait("shown", || newest().is_some());
    wait("answered", || {
        newest().is_some_and(|(state, _)| state != MessageState::Sending)
    });
    // The server's copy would become a second row if it were not recognised.
    std::thread::sleep(Duration::from_secs(3));
    let rows = engine.message_window(&account, &notes);
    let copies = rows.iter().filter(|row| row.body == *text).count();
    println!("state {:?}, rows with this text: {copies}", newest());
}
