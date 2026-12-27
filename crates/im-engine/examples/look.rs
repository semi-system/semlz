//! Fetches what is new over the real service and tells what kinds of messages there are, without
//! what they say or who wrote them. Only reads: nobody learns that anything was seen. For
//! checking by hand, on a copy of the data.
//!
//! Usage: look DATA_FOLDER SERVICE_NAME SECONDS

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use im_auth::{Vault, best_secret_store};
use im_engine::{Change, Engine, EngineConfig, Frame, RequestId, Waker};
use im_store::Store;

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn answer(engine: &Engine, request: RequestId) -> String {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        for change in engine.take_changes() {
            match change {
                Change::CommandDone { request: r, result } if r == request => {
                    return format!("{result:?}");
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    "no answer".into()
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, seconds] = &arguments[..] else {
        println!("usage: look DATA_FOLDER SERVICE_NAME SECONDS");
        return;
    };
    let folder = Path::new(folder);
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        im_transport::record::keep_in(Path::new(&place));
    }
    let (config, _) = EngineConfig::standard(folder, service);
    im_engine::keep_log(&folder.join("log.txt"));
    let engine = Engine::new(config, Arc::new(NoWaker)).expect("the data can be opened");
    std::thread::sleep(Duration::from_secs(seconds.parse().expect("seconds")));
    let mut unknown = Vec::new();
    let accounts = engine.accounts();
    for account in &accounts {
        for (n, conversation) in engine.conversations(account).iter().enumerate() {
            println!(
                "conversation {n}: {:?}, named {}, picture {}, unread {}, latest {:?}",
                conversation.id.kind,
                !conversation.title.is_empty(),
                !conversation.avatar.is_empty(),
                conversation.unread,
                conversation.preview_kind,
            );
            answer(&engine, engine.open_conversation(account, &conversation.id));
            for row in engine.message_window(account, &conversation.id).iter() {
                let file = row.attachment.as_ref();
                let host = |url: &str| url.split('/').nth(2).unwrap_or_default().to_owned();
                println!(
                    "  {} {:?} {} letters{}{}, ids {}{}, reactions {:?}, mentions {}",
                    if row.outgoing { "->" } else { "<-" },
                    row.kind,
                    row.body.chars().count(),
                    if row.recalled { ", recalled" } else { "" },
                    if row.quote.is_some() {
                        ", answers one"
                    } else {
                        ""
                    },
                    if row.server_id.is_some() { "s" } else { "-" },
                    if row.client_id.is_some() { "c" } else { "-" },
                    row.reactions
                        .iter()
                        .map(|r| (&*r.icon, r.count, r.mine))
                        .collect::<Vec<_>>(),
                    row.mentions.len(),
                );
                if let Some(file) = file {
                    println!(
                        "     from {} small {}, {} bytes, {}x{}, {} ms, album {} {}/{}, sticker {:?}",
                        host(&file.url),
                        host(&file.thumb),
                        file.size,
                        file.width,
                        file.height,
                        file.duration_ms,
                        !file.album.is_empty(),
                        file.album_place,
                        file.album_count,
                        file.sticker,
                    );
                    let small = if file.thumb.is_empty() {
                        &file.url
                    } else {
                        &file.thumb
                    };
                    let request = engine.load_picture(account, small, Frame::default());
                    let result = answer(&engine, request);
                    let size = engine.take_picture(request).map(|p| (p.width, p.height));
                    println!("     its picture: {result} {size:?}");
                    if row.kind == im_model::MessageKind::File {
                        let place = folder.join("saved");
                        let request = engine.save_file(account, &file.url, &place, "tep");
                        let result = answer(&engine, request);
                        let saved = engine.take_path(request);
                        let size = saved.and_then(|path| Some(std::fs::metadata(path).ok()?.len()));
                        println!("     saved: {result}, whole: {}", size == Some(file.size));
                    }
                }
                if row.kind == im_model::MessageKind::Unsupported {
                    unknown.push(row.local_id);
                }
            }
        }
    }
    drop(engine);
    // The originals of what could not be shown, by their form alone.
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    for account in accounts {
        let place = folder.join("accounts").join(account.to_string());
        let vault = Vault::new(&place, account, best_secret_store(service, folder).0);
        let key = vault.db_key().expect("the key");
        let store = Store::open(&place.join("store.db"), &key).expect("the database");
        for local_id in &unknown {
            let raw = runtime.block_on(store.raw(*local_id)).ok().flatten();
            let Some(raw) =
                raw.and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            else {
                continue;
            };
            let content = match raw["content"].as_str() {
                Some(text) => serde_json::from_str(text).unwrap_or_default(),
                None => raw["content"].clone(),
            };
            println!("unknown: {} {}", raw["msgType"], raw["content"]["action"]);
            println!("  whole: {}", im_transport::shape(&raw));
            println!("  content: {}", im_transport::shape(&content));
        }
    }
}
