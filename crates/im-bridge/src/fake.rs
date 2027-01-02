//! A real engine with a server of its own, for tests of the interface.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use im_engine::{Engine, EngineConfig, FileSecrets, Waker};
use im_model::ErrorCode;
use im_testserver::{PhoneSays, TestServer};
use serde_json::json;

use crate::Core;

/// The person who signs in, and the one who writes to them.
const ME: &str = "1000001";
const FRIEND: &str = "1000002";
/// Someone else who uses the same computer.
const OTHER: &str = "2000001";

pub(crate) fn start(waker: Arc<dyn Waker>, data_dir: &Path) -> Result<Core, ErrorCode> {
    let server = TestServer::start();
    let friends = [
        (FRIEND, "Đỗ Ngọc Ánh"),
        ("1000003", "Lê Phượng"),
        ("1000004", "Võ Tường Vy"),
    ];
    server.add_user(ME, "Minh Hà", &friends);
    server.add_group(
        ME,
        "9000001",
        "Nhóm Dự án",
        &[
            (FRIEND, "Đỗ Ngọc Ánh"),
            ("1000005", "Trần Quang"),
            ("1000006", "Lê Phúc"),
        ],
    );
    server.set_password(ME, "0900000001", "đúng rồi");
    server.add_user(OTHER, "Shop Hoa Cúc", &friends);
    let (config, _) = EngineConfig::standard(data_dir, "semlz-test");
    let config = EngineConfig {
        auth_url: server.url(),
        http: server.client(),
        secrets: Arc::new(FileSecrets::new(data_dir)),
        sound: match std::env::var_os("SEMLZ_TEST_DEAF") {
            None => im_engine::Output::Nowhere,
            Some(_) => im_engine::Output::Deaf,
        },
        updates: server.updates(),
        // Only the tests of the interface that need it have it.
        openh264: std::env::var_os("SEMLZ_TEST_OPENH264").map(|_| server.openh264()),
        relay: server.relay_address(),
        ..config
    };
    let mut core = Core::new(Engine::new(config, waker)?, false);
    core.server = Some(server);
    Ok(core)
}

pub(crate) fn tell(server: &TestServer, action: &str, argument: &str) {
    match action {
        "scan" => server.scan_as(ME),
        "hesitate" => server.hesitate(argument == "yes"),
        "scan as other" => server.scan_as(OTHER),
        "write to other" => {
            server.push(OTHER, FRIEND, argument);
        }
        "change code" => server.change_code(),
        "decline" => server.decline_codes(argument == "yes"),
        // `<sender>:<text>`, or only a text from the usual friend.
        "keys" => server.give_keys(argument),
        "letters" => server.ask_for_letters(argument),
        "write" => {
            let (from, text) = argument.split_once(':').unwrap_or((FRIEND, argument));
            server.push(ME, from, text);
        }
        "write for a day" => server.push_passing(ME, FRIEND, argument, 86_400_000),
        // `<id>:<phone number>:<name>`: known from the next question on.
        "stranger" => {
            let mut parts = argument.splitn(3, ':');
            let mut part = || parts.next().expect("three parts");
            let (id, phone, name) = (part(), part(), part());
            server.add_stranger(ME, id, name, phone);
        }
        // `<id of a stranger>`
        "suggest" => server.suggest(ME, argument),
        // `<id of a stranger>:<words>`
        "ask to be friends" => {
            let (id, words) = argument.split_once(':').expect("words");
            server.ask_friend(ME, id, words);
        }
        // `<id>:<name>`: someone wants to join the group.
        "knock" => {
            let (id, name) = argument.split_once(':').expect("a name");
            server.knock(ME, "9000001", id, name);
        }
        // `<id of the owner>[,<id of a deputy>...]` of the group
        "hand over" => {
            let mut people = argument.split(',');
            let owner = people.next().expect("an owner");
            server.set_owner(ME, "9000001", owner, &people.collect::<Vec<_>>());
        }
        // `<last part of a link>:<name>`; whoever wants to join has to wait if the part begins with "wait".
        "offer group" => {
            let (part, name) = argument.split_once(':').expect("a name");
            let link = format!("https://zalo.me/g/{part}");
            server.offer_group(ME, &link, "9000007", name, part.starts_with("wait"));
        }
        // `<id of a group>:<its name>`: a friend wants the user there.
        "invite" => {
            let (group, name) = argument.split_once(':').expect("a name");
            server.invite(ME, group, name, "Đỗ Ngọc Ánh", group.starts_with("91"));
        }
        // Somebody calls: `<id of a friend>`, and what happens to the call: `<act>:<number>:<status>`.
        "call" => server.call(ME, argument, 9),
        // Another one at the same time: `<account that is called>:<who calls>:<number of the call>`
        "call at" => {
            let parts: Vec<_> = argument.split(':').collect();
            server.call(parts[0], parts[1], parts[2].parse().expect("a number"));
        }
        // Whoever is named calls the group, where a third one can come in as well.
        "group call" => server.call_group(ME, "9000001", [argument, "1000005"], 9),
        // `<act>:<short id of who it is about>:<status>`, and which call if it is another one.
        "group call act" => {
            let parts: Vec<_> = argument.split(':').collect();
            let number = |n: usize| parts[n].parse::<i64>().expect("a number");
            let call = if parts.len() > 3 { number(3) } else { 9 };
            let about = serde_json::json!({"id": call, "fromId": number(1), "status": number(2), "audioState": 1});
            server.tell_of_call(ME, parts[0], &about);
        }
        // The same as "call", and they show themselves.
        // From now on whoever is in a call shows themselves.
        "camera on" => {
            let film = include_bytes!("../../im-codec/tests/data/camera.h264");
            let begins = |at: &usize| film[*at..].starts_with(&[0, 0, 0, 1, 9]);
            let mut starts: Vec<_> = (0..film.len()).filter(begins).collect();
            starts.push(film.len());
            let pictures = starts.windows(2).map(|two| film[two[0]..two[1]].to_vec());
            *server.relay().camera.lock().unwrap() = pictures.collect();
        }
        "video call" => {
            tell(server, "camera on", "");
            server.call_with_picture(ME, argument, 9);
        }
        "camera off" => server.relay().camera.lock().unwrap().clear(),
        "call act" => {
            let mut parts = argument.split(':');
            let act = parts.next().expect("an act");
            let mut number = || {
                parts
                    .next()
                    .and_then(|part| part.parse::<i64>().ok())
                    .unwrap_or(0)
            };
            let (call, status) = (number(), number());
            server.tell_of_call(
                ME,
                act,
                &serde_json::json!({"callId": call, "status": status, "type": status}),
            );
        }
        // `<version>`, with something that calls itself an installer
        "publish" => {
            let name = format!("Semlz-{argument}-test-setup");
            server.publish(argument, &name, b"an installer");
        }
        // Whether the phone of the user hands its messages over: `yes`, `no`, or `asking` for ever.
        "phone" => {
            let says = match argument {
                "yes" => PhoneSays::Yes,
                "no" => PhoneSays::No,
                _ => PhoneSays::Asking,
            };
            let old = 1_700_000_000_000;
            let written = [
                (FRIEND, FRIEND, old, "Tin từ năm trước"),
                (FRIEND, ME, old + 1, "Mình cũng vậy"),
                ("1000003", "1000003", old + 2, "Ảnh đẹp quá"),
            ];
            server.set_phone(ME, says, &written);
        }
        // `<type>:<content as JSON>`
        "send other" => {
            let (kind, content) = argument.split_once(':').expect("a type");
            let content = serde_json::from_str(content).expect("JSON");
            server.push_other(ME, FRIEND, kind, content);
        }
        // `link:<name>:<address>` or `file:<name>:<path on this machine>`, sent to the usual group before this computer knew it.
        "shelve" => {
            let mut parts = argument.splitn(3, ':');
            let mut part = || parts.next().expect("three parts");
            let (kind, name, url) = (part(), part(), part());
            let url = match kind {
                "file" => server.put_file("shelved", std::fs::read(url).expect("a file")),
                _ => url.to_owned(),
            };
            server.shelve(ME, "9000001", kind, name, &url);
        }
        // `<name>:<path of a file on this machine>`; the address is <server>/files/<name>.
        "offer file" => {
            let (name, path) = argument.split_once(':').expect("a name");
            server.put_file(name, std::fs::read(path).expect("a file"));
        }
        // `<name>[,<name>...]`: pictures that were sent together.
        "send pictures" => {
            let names: Vec<_> = argument.split(',').collect();
            for (place, name) in names.iter().enumerate() {
                let (name, size) = name.split_once('@').unwrap_or((name, "0x0"));
                let (width, height) = size.split_once('x').expect("a size");
                let url = server
                    .url()
                    .join(&format!("files/{name}"))
                    .expect("an address");
                let params = json!({"width": width, "height": height, "is_group_layout": 1,
                    "group_layout_id": "77", "id_in_group": place, "total_item_in_group": names.len()});
                server.push_other(
                    ME,
                    FRIEND,
                    "chat.photo",
                    json!({"href": url.as_str(), "params": params}),
                );
            }
        }
        // `<name>`: a friend shows a picture in the group.
        "show group" => {
            let place = format!("files/{argument}");
            let url = server.url().join(&place).expect("an address");
            let params = json!({"width": 400, "height": 300}).to_string();
            let content = json!({"href": url.as_str(), "thumb": url.as_str(), "params": params});
            server.push_to_group(ME, "9000001", FRIEND, "chat.photo", content);
        }
        // `<path of a file>`: from the next sign-in on, all friends have this picture.
        // `<id>:<file>`
        "own picture" => {
            let (id, file) = argument.split_once(':').expect("an id");
            let bytes = std::fs::read(file).expect("a file");
            let url = server.put_file(&format!("own-{id}"), bytes);
            server.add_own_picture(ME, id, &url);
        }
        // `<id of a friend>:<minutes ago>`
        "last seen" => {
            let (id, minutes) = argument.split_once(':').expect("an id");
            let now = std::time::UNIX_EPOCH
                .elapsed()
                .expect("a clock")
                .as_millis();
            let ago = minutes.parse::<i64>().expect("minutes") * 60_000;
            server.see_last(ME, id, i64::try_from(now).expect("a time") - ago);
        }
        "drop words" => server.drop_words(ME),
        "large avatar" => server.set_large_avatar(ME, argument),
        "avatar" => {
            let url = server.put_file("avatar", std::fs::read(argument).expect("a file"));
            server.set_avatar(ME, &url);
        }
        // As in contract/http/label/convlabel.get.json. Known from the next sign-in on.
        "labels" => {
            let labels = serde_json::from_str(argument).expect("JSON");
            server.set_labels(ME, &labels);
        }
        // `<path of a page>`
        "send bank card" => {
            let url = server.put_file("bank-card", std::fs::read(argument).expect("a page"));
            let params = json!({"pcItem": {"data_url": url}}).to_string();
            let content = json!({"action": "zinstant.bankcard", "params": params});
            server.push_other(ME, FRIEND, "chat.webcontent", content);
        }
        // `<when, in ms>:<what>`
        "send reminder" => {
            let (start, title) = argument.split_once(':').expect("a time");
            let start: i64 = start.parse().expect("a number");
            let data = json!({"startTime": start, "params": {"title": title}}).to_string();
            let action = json!({"act": "create_reminder11", "act_type": "oneone", "data": data});
            let params = json!({"actions": [{"data": action.to_string()}]}).to_string();
            server.push_other(
                ME,
                FRIEND,
                "chat.ecard",
                json!({"title": "x", "params": params}),
            );
        }
        // `<when, in ms>:<what>`, in the conversation with the usual friend.
        "remind" => {
            let (start, title) = argument.split_once(':').expect("a time");
            server.remind_elsewhere(ME, FRIEND, title, start.parse().expect("a number"));
        }
        // `<path of a recording>`
        "send film" | "send film from" => {
            // `<id of whoever sends it>:<path>` for the second one.
            let (from, argument) = if action == "send film" {
                (FRIEND, argument)
            } else {
                argument.split_once(':').expect("an id")
            };
            let bytes = std::fs::read(argument).expect("the film");
            // What was at an address before is kept, so every film needs its own.
            let name = argument.rsplit('/').next().unwrap_or_default();
            let url = server.put_file(name, bytes);
            let params = json!({"duration": 2000, "width": 160, "height": 90}).to_string();
            let content = json!({"href": url, "thumb": "", "params": params});
            let moves = argument.ends_with(".gif");
            let kind = if moves { "chat.gif" } else { "chat.video.msg" };
            server.push_other(ME, from, kind, content);
        }
        "send voice" => {
            let bytes = std::fs::read(argument).expect("a recording");
            let url = server.put_file("voice.aac", bytes);
            let params = json!({"m4a": url, "duration": 6000}).to_string();
            let content = json!({"href": url, "params": params});
            server.push_other(ME, FRIEND, "chat.voice", content);
        }
        // What the service makes out in recordings; `!` if it cannot.
        "say" => server.say(ME, (argument != "!").then_some(argument)),
        "hold files" => server.hold_files(ME, argument == "yes"),
        "react" => server.react(ME, FRIEND, &server.last_message(), argument),
        "recall" => server.recall(ME, FRIEND, &server.last_message()),
        // Someone writes in the group, whose id starts with a 9.
        "write in group" => server.push_in_group(ME, "9000001", FRIEND, argument),
        "see" => server.see(ME, FRIEND, &server.last_message()),
        // Ids with commas.
        "see in group" => {
            let people: Vec<_> = argument.split(',').collect();
            server.see_in_group(ME, "9000001", &people, &server.last_message());
        }
        "write slowly" => server.write_slowly(ME, FRIEND, None),
        "write slowly in group" => server.write_slowly(ME, argument, Some("9000001")),
        "expire" => server.expire(ME),
        "renew" => server.renew(ME),
        "refuse" => server.refuse_messages(ME, argument.parse().ok()),
        "swallow" => server.swallow_messages(ME, argument == "yes"),
        "lose replies" => server.lose_replies(ME, argument == "yes"),
        "delay" => {
            let ms = argument.parse().expect("milliseconds");
            server.delay_replies(ME, Duration::from_millis(ms));
        }
        _ => panic!("unknown action"),
    }
}
