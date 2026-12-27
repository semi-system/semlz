//! Puts the account's own notes into the box "Other" and takes them back, over the real service, then
//! writes the history into a file and reads it again. Everything is afterwards as it was before.
//!
//! Usage: try_boxes DATA_FOLDER SERVICE_NAME, with a copy of the data, while the application is closed.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_engine::{AccountStatus, Change, Engine, EngineConfig, RequestId, Waker};
use im_model::{AccountId, ConversationId, ErrorCode, OWN_NOTES};

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn wait<T>(what: &str, seconds: u64, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        if let Some(found) = look() {
            println!("{what}: after {:?}", start.elapsed());
            return Some(found);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{what}: not within {seconds} s");
    None
}

fn answer(engine: &Engine, what: &str, request: RequestId) -> Option<Result<(), ErrorCode>> {
    let answer = wait(what, 120, || {
        let changes = engine.take_changes();
        changes.into_iter().find_map(|change| match change {
            Change::CommandDone { request: r, result } if r == request => Some(result),
            _ => None,
        })
    });
    println!("    {answer:?}");
    answer
}

/// How many are in the other box, and whether this one is.
fn aside(engine: &Engine, account: &AccountId, of: &ConversationId) -> (usize, bool) {
    let list = engine.conversations(account);
    let aside: Vec<_> = list.iter().filter(|one| one.aside).collect();
    (aside.len(), aside.iter().any(|one| one.id == *of))
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service] = &arguments[..] else {
        println!("usage: try_boxes DATA_FOLDER SERVICE_NAME");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    let online = wait("online and complete", 60, || {
        let infos = engine.account_infos();
        let ready = |i: &&im_engine::AccountInfo| i.status == AccountStatus::Online && i.complete;
        infos.iter().find(ready).map(|info| info.id)
    });
    let Some(account) = online else { return };
    let contacts = engine.contacts(&account);
    let mut notes = contacts.iter().filter(|contact| contact.name == OWN_NOTES);
    let notes = notes.next().expect("own notes").id.clone();
    wait("two boxes", 20, || {
        engine.has_two_boxes(&account).then_some(())
    });
    let before = aside(&engine, &account, &notes);
    println!(
        "two boxes {}, aside {before:?}",
        engine.has_two_boxes(&account)
    );
    if before.1 || !engine.has_two_boxes(&account) {
        println!("the notes are left as they are");
    } else {
        for is_aside in [true, false] {
            let act = engine.set_aside(&account, &notes, is_aside);
            answer(&engine, if is_aside { "aside" } else { "back" }, act);
            println!("    aside {:?}", aside(&engine, &account, &notes));
        }
    }

    let file = Path::new(folder).join("history.semlz");
    for (what, password) in [("wrong", "sai mật khẩu"), ("right", "mật khẩu để thử")] {
        if what == "wrong" {
            let write = engine.back_up(&account, &file, "mật khẩu để thử");
            answer(&engine, "write", write);
            let size = std::fs::metadata(&file).map_or(0, |file| file.len());
            println!("    {:?} messages, {size} bytes", engine.take_size(write));
        }
        let read = engine.take_in(&account, &file, password);
        answer(&engine, what, read);
        println!("    {:?} messages", engine.take_size(read));
    }
}
