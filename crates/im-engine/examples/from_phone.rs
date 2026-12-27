//! Asks the phone of the signed-in account for older messages, and tells how it goes, without what they
//! say. Somebody has to agree on the phone. For checking by hand, on a copy of the data, while the
//! application is closed.
//!
//! Usage: from_phone DATA_FOLDER SERVICE_NAME DAYS SECONDS_TO_WAIT

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use im_engine::{AccountStatus, Change, Engine, EngineConfig, Waker};

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, days, seconds] = &arguments[..] else {
        println!("usage: from_phone DATA_FOLDER SERVICE_NAME DAYS SECONDS_TO_WAIT");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (days, seconds): (u64, u64) = (days.parse().expect("days"), seconds.parse().expect("s"));
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("an engine");
    let account = engine.accounts()[0];
    let start = Instant::now();
    while engine.account_infos()[0].status != AccountStatus::Online {
        assert!(start.elapsed() < Duration::from_secs(30), "not online");
        std::thread::sleep(Duration::from_millis(50));
    }
    let now = SystemTime::UNIX_EPOCH.elapsed().expect("a clock");
    let from = now.saturating_sub(Duration::from_secs(days * 24 * 3600));
    let request = engine.bring_history(&account, from.as_millis() as i64);
    let (start, mut last) = (Instant::now(), None);
    loop {
        let step = engine.history_step(&account);
        if step != last {
            println!("{:>4} s: {step:?}", start.elapsed().as_secs());
            last = step;
        }
        for change in engine.take_changes() {
            if let Change::CommandDone { request: r, result } = change
                && r == request
            {
                let count = engine.take_size(request);
                println!("{result:?}, {count:?} messages");
                let conversations = engine.conversations(&account);
                println!("{} conversations", conversations.len());
                let (mut kinds, mut nameless) = (BTreeMap::new(), 0);
                for conversation in conversations.iter() {
                    let open = engine.open_conversation(&account, &conversation.id);
                    std::thread::sleep(Duration::from_millis(60));
                    let _ = open;
                    for row in engine.message_window(&account, &conversation.id).iter() {
                        *kinds.entry(format!("{:?}", row.kind)).or_insert(0) += 1;
                        nameless += i32::from(row.sender_name.is_empty() && !row.outgoing);
                    }
                }
                println!("{kinds:?}, {nameless} without a name");
                return;
            }
        }
        if start.elapsed() > Duration::from_secs(seconds) {
            println!("given up");
            engine.cancel_history(&account);
            std::thread::sleep(Duration::from_secs(1));
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
