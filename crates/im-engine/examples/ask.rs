//! Asks the real service single questions and shows the form of the answers, with everything that
//! could tell who or what replaced. For finding out how something not yet supported works.
//! It sends what it is told to: only ask for things that change nothing, or in a group made for testing.
//! `$group` stands for the group whose name is in SEMLZ_GROUP.
//!
//! Usage: ask DATA_FOLDER SERVICE_NAME QUESTIONS.json
//! with `[{"service": "conversation", "method": "GET", "path": "/api/…", "params": {…}}]`, where
//! `$imei`, `$uid`, `$notes`, `$friend`, `$group`, `$voice`, `$photo` and `$file` in the parameters stand for real ones. `$nowms` is the time in ms, `"$now"`
//! becomes the time in seconds, `"$soon"` one hour from now in ms, `"$answer/a/0"` a part of the answer
//! before, and `{"$text": …}` a text that contains the JSON. With `"file": "PATH", "type": 2` the file is
//! uploaded in one piece, and `$size` is its size.

use std::path::Path;

use im_auth::{Vault, best_secret_store, refresh};
use im_model::{ConversationKind, MessageKind};
use im_store::Store;
use im_transport::{HttpClient, Method, Service, record};
use serde_json::Value;

fn fill(value: &mut Value, last: &Value) {
    if let Some(path) = value.as_str().and_then(|text| text.strip_prefix("$answer")) {
        *value = last.pointer(path).cloned().unwrap_or_default();
        return;
    }
    match value {
        Value::Array(list) => list.iter_mut().for_each(|value| fill(value, last)),
        Value::Object(map) => map.values_mut().for_each(|value| fill(value, last)),
        _ => {}
    }
    if let Some(inner) = value.get("$text") {
        *value = inner.to_string().into();
    }
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, questions] = &arguments[..] else {
        println!("usage: ask DATA_FOLDER SERVICE_NAME QUESTIONS.json");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        record::keep_in(Path::new(&place));
    }
    let folder = Path::new(folder);
    let questions = std::fs::read_to_string(questions).expect("the questions");
    let questions: Vec<Value> = serde_json::from_str(&questions).expect("a list");
    let id = std::fs::read_dir(folder.join("accounts"))
        .expect("accounts")
        .find_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .expect("an account");
    let place = folder.join("accounts").join(format!("{id}"));
    let vault = Vault::new(&place, id, best_secret_store(service, folder).0);
    let mut session = vault.load().expect("the key").expect("a session");
    let store = Store::open(&place.join("store.db"), &vault.db_key().expect("the key"));
    let store = store.expect("the database");
    let http = HttpClient::new(&session.profile.user_agent);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    runtime.block_on(async {
        refresh(&http, &mut session)
            .await
            .expect("a session that is still good");
        let known = store.conversations().await.expect("conversations");
        let one = |kind| {
            let mut of_kind = known.iter().filter(|c| c.id.kind == kind);
            of_kind
                .next()
                .map(|c| c.id.remote_id.clone())
                .unwrap_or_default()
        };
        let friend = one(ConversationKind::Direct);
        // Never just any group: others would see what happens there.
        let group = std::env::var("SEMLZ_GROUP").map_or(String::new(), |name| {
            let named = |c: &&im_model::ConversationSummary| {
                c.id.kind == ConversationKind::Group && c.title == name
            };
            let mut found = known.iter().filter(named);
            let group = found.next().expect("a group with that name");
            assert!(found.next().is_none(), "several groups have that name");
            group.id.remote_id.clone()
        });
        let now = std::time::UNIX_EPOCH.elapsed().expect("a clock").as_secs();
        let kinds = [MessageKind::Voice, MessageKind::Photo, MessageKind::File];
        let mut found = [const { String::new() }; 3];
        for conversation in &known {
            let rows = store.window(&conversation.id, None, 200).await;
            for row in rows.into_iter().flatten() {
                let place = kinds.iter().position(|kind| *kind == row.kind);
                let url = row.attachment.map(|file| file.url).unwrap_or_default();
                if let Some(place) = place.filter(|_| url.starts_with("https:")) {
                    found[place] = url;
                }
            }
        }
        let [voice, photo, file] = found;
        let mut last = Value::Null;
        for question in questions {
            let text = |name: &str| question[name].as_str().unwrap_or_default().to_owned();
            let service = Service::ALL
                .into_iter()
                .chain([Service::Account])
                .find(|s| s.name() == text("service"));
            let service = service.expect("a known service");
            let method = if text("method") == "GET" {
                Method::Get
            } else {
                Method::Post
            };
            let size = question["file"]
                .as_str()
                .and_then(|file| std::fs::metadata(file).ok());
            let size = size.map_or(0, |data| data.len());
            let params = question["params"]
                .to_string()
                .replace("$imei", &session.identity.device_id)
                .replace("$uid", &session.remote_uid)
                .replace("$notes", session.notes_id.as_deref().unwrap_or_default())
                .replace("$nowms", &(now * 1000).to_string())
                .replace("\"$now\"", &now.to_string())
                .replace("\"$soon\"", &((now + 3600) * 1000).to_string())
                .replace("\"$size\"", &size.to_string())
                .replace("$friend", &friend)
                .replace("$voice", &voice)
                .replace("$photo", &photo)
                .replace("$file", &file)
                .replace("$group", &group);
            let mut params: Value = serde_json::from_str(&params).expect("parameters");
            fill(&mut params, &last);
            let path = text("path");
            let answer = if let Some(file) = question["file"].as_str() {
                let bytes = std::fs::read(file).expect("the file");
                let kind = question["type"].as_u64().map(|kind| kind as u32);
                let sent = http.upload(&session, &path, kind, &params, "voice.aac", bytes.into());
                sent.await
            } else {
                let sent = http.call(&session, service, method, &path, Some(&params));
                sent.await
            };
            match answer {
                Ok(answer) => {
                    println!("{}: {}", text("path"), im_transport::shape(&answer));
                    last = answer;
                }
                Err(error) => println!("{}: {error}", text("path")),
            }
        }
    });
}
