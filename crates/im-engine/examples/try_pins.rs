//! Writes a text into the account's own notes and into a group, pins it, reads the pins, finds the text
//! again and undoes everything, over the real service. Members of the group see it, so only use one made
//! for testing. Only touches what it has made itself.
//!
//! Usage: try_pins DATA_FOLDER SERVICE_NAME NAME_OF_THE_GROUP, while the application is closed.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_engine::{AccountStatus, BoardAct, Change, Engine, EngineConfig, Pin, RequestId, Waker};
use im_model::{AccountId, ConversationId, ConversationKind, MessageState, OWN_NOTES};

const TEXT: &str = "Semlz: thử ghim, sẽ tự gỡ";

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn wait<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if let Some(found) = look() {
            println!("{what}: after {:?}", start.elapsed());
            return Some(found);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{what}: not within 30 s");
    None
}

struct Trial {
    engine: Engine,
    account: AccountId,
}

impl Trial {
    fn answer(&self, what: &str, request: RequestId) -> bool {
        let answer = wait(what, || {
            let changes = self.engine.take_changes();
            changes.into_iter().find_map(|change| match change {
                Change::CommandDone { request: r, result } if r == request => Some(result),
                _ => None,
            })
        });
        println!("    {answer:?}");
        answer == Some(Ok(()))
    }

    fn pins(&self, what: &str, request: RequestId) -> Vec<Pin> {
        let answered = self.answer(what, request);
        let pins = answered.then(|| self.engine.take_pins(request)).flatten();
        pins.unwrap_or_default()
    }

    fn go(&self, of: &ConversationId) {
        let (engine, account) = (&self.engine, &self.account);
        if !self.answer("open", engine.open_conversation(account, of)) {
            return;
        }
        let before = self.pins("pins before", engine.load_pins(account, of));
        println!("    {} pins", before.len());
        let known = engine
            .message_window(account, of)
            .last()
            .map(|r| r.local_id);
        self.answer(
            "text",
            engine.send_text(account, of, TEXT.into(), None, vec![]),
        );
        let ours = wait("sent", || {
            let rows = engine.message_window(account, of);
            let ours = rows
                .iter()
                .rev()
                .find(|row| row.outgoing && row.body == TEXT);
            let ours = ours.filter(|row| Some(row.local_id) != known);
            ours.filter(|row| row.state == MessageState::Sent).cloned()
        });
        let Some(ours) = ours else { return };
        let id = ours.id_at_server().unwrap_or_default();
        engine.take_changes();
        let pins = self.pins("pin", engine.pin_message(account, of, ours.local_id, TEXT));
        let is_ours = |pin: &&Pin| pin.message.server_id == id && pin.message.text == TEXT;
        let ours_there = pins.iter().find(is_ours);
        println!("    {} pins, ours {}", pins.len(), ours_there.is_some());
        let told = wait("told of the pin", || {
            let changes = engine.take_changes();
            changes.contains(&Change::Reminders(*account)).then_some(())
        });
        println!("    {}", told.is_some());
        if let Some(pin) = ours_there {
            let message = &pin.message;
            let find = engine.find_original(account, of, &message.server_id, &message.client_id);
            self.answer("find", find);
            println!(
                "    found {}",
                engine.take_place(find) == Some(ours.local_id)
            );
            let left = self.pins("release", engine.release_pin(account, of, &pin.id));
            println!("    {} pins", left.len());
            wait("told of the release", || {
                let changes = engine.take_changes();
                changes.contains(&Change::Reminders(*account)).then_some(())
            });
            if of.kind == ConversationKind::Group {
                let remove = BoardAct::RemoveNote(pin.id.clone());
                let remove = engine.board_act(account, &of.remote_id, remove);
                self.answer("remove from the board", remove);
            }
        }
        self.answer("recall", engine.recall(account, vec![ours.local_id]));
    }
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, group] = &arguments[..] else {
        println!("usage: try_pins DATA_FOLDER SERVICE_NAME NAME_OF_THE_GROUP");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    let online = wait("online", || {
        let infos = engine.account_infos();
        let online = infos.iter().find(|i| i.status == AccountStatus::Online);
        online.map(|info| info.id)
    });
    let Some(account) = online else { return };
    let contacts = engine.contacts(&account);
    let mut places = Vec::new();
    for name in [OWN_NOTES, group] {
        let mut named = contacts.iter().filter(|contact| contact.name == name);
        let place = named.next().expect("a conversation with that name");
        assert!(named.next().is_none(), "several have that name");
        places.push(place.id.clone());
    }
    let trial = Trial { engine, account };
    for (kind, place) in ["notes", "group"].iter().zip(&places) {
        println!("== {kind}");
        trial.go(place);
    }
}
