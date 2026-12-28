//! Goes through what can be done with messages in the signed-in account's own notes, over the
//! real service, and tells how each step went. For checking by hand, never for automatic tests.
//! Writes to nobody else.
//!
//! Usage: try_out DATA_FOLDER SERVICE_NAME TEXT [FILE...], while the application is closed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_engine::{
    AccountStatus, Change, Engine, EngineConfig, Frame, RequestId, StickerChoice, Waker,
};
use im_model::{AccountId, ConversationId, MessageRow, MessageState};

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

struct Tour {
    engine: Engine,
    account: AccountId,
    notes: ConversationId,
}

fn wait(what: &str, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > Duration::from_secs(40) {
            println!("{what}: not within 40 s");
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{what}: after {:?}", start.elapsed());
    true
}

impl Tour {
    fn rows(&self) -> Vec<MessageRow> {
        self.engine
            .message_window(&self.account, &self.notes)
            .to_vec()
    }

    fn answer(&self, what: &str, request: RequestId) -> bool {
        let mut answer = None;
        let answered = wait(what, || {
            answer = answer.or(self
                .engine
                .take_changes()
                .into_iter()
                .find_map(|c| match c {
                    Change::CommandDone { request: r, result } if r == request => Some(result),
                    _ => None,
                }));
            answer.is_some()
        });
        println!("    {answer:?}");
        answered && answer == Some(Ok(()))
    }

    /// Waits until nothing is on its way any more, and shows what is new.
    fn settle(&self, known: usize) {
        let sending = |row: &MessageRow| row.state == MessageState::Sending;
        wait("    settled", || !self.rows().iter().any(sending));
        // The server's copies would become rows of their own if they were not recognized.
        std::thread::sleep(Duration::from_secs(2));
        for row in self.rows().iter().skip(known) {
            let file = row.attachment.as_ref();
            println!(
                "    {:?} {:?}, at the server {}, quote {}, reactions {}, {:?}",
                row.kind,
                row.state,
                row.server_id.is_some() && row.client_id.is_some(),
                row.quote.is_some(),
                row.reactions.len(),
                file.map(|f| (
                    f.url.split('/').nth(2).map(str::to_owned),
                    f.size,
                    f.width,
                    f.height
                )),
            );
        }
    }

    fn stickers(&self) {
        let (engine, account) = (&self.engine, &self.account);
        let packs = engine.load_sticker_packs(account);
        if !self.answer("sticker packs", packs) {
            return;
        }
        let packs = engine.take_sticker_packs(packs).unwrap_or_default();
        println!(
            "    {} packs, first: {:?}",
            packs.len(),
            packs.first().map(|p| &p.name)
        );
        let icon = packs
            .first()
            .map(|pack| pack.icon.clone())
            .unwrap_or_default();
        self.answer(
            "icon",
            engine.load_picture(account, &icon, Frame::default()),
        );
        let words = engine.load_stickers(account, StickerChoice::Words("vui".into()));
        self.answer("search", words);
        println!(
            "    {} found",
            engine.take_stickers(words).unwrap_or_default().len()
        );
        let Some(pack) = packs.first() else { return };
        let stickers = engine.load_stickers(account, StickerChoice::Pack(pack.id));
        self.answer("pack", stickers);
        let stickers = engine.take_stickers(stickers).unwrap_or_default();
        println!("    {} stickers", stickers.len());
        let Some(sticker) = stickers.first() else {
            return;
        };
        let known = self.rows().len();
        self.answer(
            "sticker",
            engine.send_sticker(account, &self.notes, *sticker),
        );
        self.settle(known);
        let url = im_engine::sticker_url(sticker.id);
        self.answer(
            "its picture",
            engine.load_picture(account, &url, Frame::default()),
        );
    }

    fn go(&self, text: &str, files: Vec<PathBuf>) {
        let (engine, account, notes) = (&self.engine, &self.account, &self.notes);
        self.answer("open", engine.open_conversation(account, notes));
        let known = self.rows().len();
        self.answer(
            "text",
            engine.send_text(account, notes, text.into(), None, vec![]),
        );
        self.settle(known);
        let Some(first) = self.rows().last().map(|row| row.local_id) else {
            return;
        };
        let reply = format!("{text}, trả lời");
        self.answer(
            "reply",
            engine.send_text(account, notes, reply, Some(first), vec![]),
        );
        self.settle(known + 1);
        self.answer("reaction", engine.react(account, first, "/-heart"));
        self.settle(known);
        self.answer("no reaction", engine.react(account, first, ""));
        self.settle(known);
        self.answer("recall", engine.recall(account, vec![first]));
        let recalled = self
            .rows()
            .iter()
            .any(|row| row.local_id == first && row.recalled);
        println!("    marked: {recalled}");
        if !files.is_empty() {
            let before = self.rows().len();
            self.answer(
                "files",
                engine.send_files(account, notes, files, text.into()),
            );
            self.settle(before);
            for row in self.rows().iter().skip(before) {
                let Some(file) = &row.attachment else {
                    continue;
                };
                if self.answer(
                    "fetch it again",
                    engine.load_picture(account, &file.url, Frame::default()),
                ) {
                    println!("    a picture");
                }
            }
        }
        self.stickers();
        if let Some(last) = self.rows().last() {
            let gone = last.local_id;
            self.answer("hide", engine.hide(account, vec![gone]));
            println!(
                "    gone: {}",
                !self.rows().iter().any(|row| row.local_id == gone)
            );
        }
    }
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, text, files @ ..] = &arguments[..] else {
        println!("usage: try_out DATA_FOLDER SERVICE_NAME TEXT [FILE...]");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (config, _) = EngineConfig::standard(Path::new(folder), service);
    im_engine::keep_log(&Path::new(folder).join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    let info = || engine.account_infos().into_iter().next();
    let online = || info().is_some_and(|info| info.status == AccountStatus::Online);
    if !wait("online", online) {
        println!("{:?}", info().map(|info| info.status));
        return;
    }
    let account = info().expect("an account").id;
    let mut notes = None;
    wait("one's own notes", || {
        let contacts = engine.contacts(&account);
        let found = contacts.iter().find(|c| c.name == im_model::OWN_NOTES);
        notes = found.map(|contact| contact.id.clone());
        notes.is_some()
    });
    let Some(notes) = notes else { return };
    let tour = Tour {
        engine,
        account,
        notes,
    };
    tour.go(text, files.iter().map(PathBuf::from).collect());
}
