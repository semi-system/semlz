//! Hands the messages of one account to its phone, over the real service. Somebody has to agree on the phone.
//!
//! Usage: try_phone_backup DATA_FOLDER SERVICE_NAME ACCOUNT_NAME [give], with a copy of the data, while the application
//! is closed. Without `give` it only tells whether this is the account. Any other account is left alone.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_engine::{AccountStatus, Change, Engine, EngineConfig, Waker};
use im_model::AccountId;

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

/// What the account is called by others.
fn name_of(engine: &Engine, account: &AccountId) -> Option<String> {
    let request = engine.load_me(account);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if let Some(person) = engine.take_person(request) {
            return person.map(|person| person.own_name);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, name, rest @ ..] = &arguments[..] else {
        println!("usage: try_phone_backup DATA_FOLDER SERVICE_NAME ACCOUNT_NAME [give]");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    let start = Instant::now();
    let account = loop {
        let infos = engine.account_infos();
        let online = infos
            .iter()
            .find(|info| info.status == AccountStatus::Online);
        if let Some(one) = online {
            break one.id;
        }
        if start.elapsed() > Duration::from_secs(60) {
            println!("no account is online");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let is_called = name_of(&engine, &account).unwrap_or_default();
    if is_called != *name {
        println!("this is another account: {is_called:?}");
        return;
    }
    println!(
        "the account is online, with {} conversations",
        engine.conversations(&account).len()
    );
    if rest != ["give"] {
        return;
    }
    let request = engine.back_up_for_phone(&account);
    let mut told = None;
    while start.elapsed() < Duration::from_secs(600) {
        for change in engine.take_changes() {
            match change {
                Change::CommandDone { request: r, result } if r == request => {
                    let count = engine.take_size(request);
                    println!("{result:?} after {:?}: {count:?} messages", start.elapsed());
                    return;
                }
                _ => {}
            }
        }
        let progress = engine.progress(request);
        if progress != told {
            println!("  {progress:?}");
            told = progress;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("no answer");
}
