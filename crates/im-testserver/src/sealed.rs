//! Passes on what only two people can read. See `im_chat::encrypted`.

use std::collections::HashMap;

use serde_json::{Value, json};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::KeyPair;
use im_crypto::signal::{Identity, PreKey, sign_pre_key};

use crate::{Inner, TestServer};

/// The keys of the computer of each user.
#[derive(Default)]
pub(crate) struct KeysThere(HashMap<String, Value>);

impl TestServer {
    /// This person has a computer that can read what is sealed, although nobody looks at it.
    pub fn give_keys(&self, uid: &str) {
        let pair = || KeyPair::random().unwrap();
        let us = Identity {
            keys: pair(),
            registration: 5,
        };
        let signed = PreKey {
            id: 6,
            keys: pair(),
        };
        let signature = BASE64.encode(sign_pre_key(&us, &signed).unwrap());
        let key = |id: u32, keys: &KeyPair| json!({"id": id, "key": BASE64.encode(keys.public())});
        let keys = json!({
            "deviceId": 2, "opKeys": [key(7, &pair())],
            "preKey": {"iKey": key(5, &us.keys), "spKey": key(6, &signed.keys), "signature": signature},
        });
        self.shared.lock().keys.0.insert(uid.into(), keys);
    }
}

impl Inner {
    /// A command over the connection of this user.
    pub(crate) fn hear_of_secrets(&mut self, uid: &str, cmd: u16, request: &Value) {
        let data = &request["data"];
        let mut answer = json!({"err": 0});
        match cmd {
            540 => {
                self.keys.0.insert(uid.into(), data["key"].clone());
            }
            541 => {
                let whom = data["uids"][0]["uid"].as_str().unwrap();
                answer = match self.keys.0.get_mut(whom) {
                    None => json!({"err": -9}),
                    Some(keys) => {
                        // One of them for each who asks.
                        let mut given = keys.clone();
                        let once = keys["opKeys"].as_array_mut().unwrap();
                        given["opKeys"] = Value::from_iter(once.pop());
                        json!({whom: [given]})
                    }
                };
            }
            542 => {
                let keys = self.keys.0.get_mut(uid).unwrap();
                let more = data["opKeys"].as_array().unwrap().clone();
                keys["opKeys"].as_array_mut().unwrap().extend(more);
            }
            543 | 544 => {
                self.next_id += 1;
                let whom = data["uidTo"].as_str().unwrap();
                for one in data["data"].as_array().unwrap() {
                    let event = json!({"eesession": [{
                        "msgId": self.next_id.to_string(), "uidFrom": uid, "deviceId": 2, "ts": self.next_id,
                        "data": one["data"], "type": data["type"],
                    }]});
                    if let Some(user) = self.users.get_mut(whom) {
                        user.tell(cmd, &event);
                    }
                }
            }
            _ => {}
        }
        let user = self.users.get_mut(uid).unwrap();
        user.tell(cmd, &json!({"reqId": request["reqId"], "data": answer}));
    }

    /// `/api/e2ee/pc/message/…`: everything once for each device.
    pub(crate) fn pass_on(&mut self, uid: &str, kind: &str, body: &Value) -> Value {
        let list: Value = serde_json::from_str(body["listParams"].as_str().unwrap()).unwrap();
        let mut last = String::new();
        for one in list.as_array().unwrap() {
            let whom = one["toId"].as_str().unwrap();
            if one["platform"] == 2 && self.users.contains_key(whom) {
                let inside: Value = one["msgInfo"]
                    .as_str()
                    .map_or(Value::Null, |info| serde_json::from_str(info).unwrap());
                let params = &one["prmE2EE"];
                let (what, content) = match kind {
                    "photo" => (
                        "chat.photo",
                        json!({"title": one["desc"], "href": one["normalUrl"], "thumb": one["thumbUrl"], "params": params}),
                    ),
                    "file" => (
                        "share.file",
                        json!({"title": one["fileName"], "href": one["fileUrl"], "params": params}),
                    ),
                    "sticker" => (
                        "chat.sticker",
                        json!({"id": one["stickerId"], "catId": one["cateId"], "type": one["type"]}),
                    ),
                    "gif" => (
                        "chat.gif",
                        json!({"href": one["href"], "thumb": one["thumb"], "params": params}),
                    ),
                    "link" => (
                        "chat.recommended",
                        json!({"action": "recommened.link", "title": one["msg"], "href": one["href"],
                        "thumb": one["thumb"], "params": params}),
                    ),
                    "forward" if one["msgType"] == 3 => (
                        "chat.voice",
                        json!({"href": inside["voiceUrl"], "params": inside["prmE2EE"]}),
                    ),
                    "forward" if one["msgType"] == 6 => (
                        "chat.recommended",
                        json!({"action": inside["action"], "title": inside["title"], "thumb": inside["thumb"],
                        "description": inside["desc"], "href": inside["href"]}),
                    ),
                    "forward" => (
                        "chat.video.msg",
                        json!({"title": inside["title"], "href": inside["videoUrl"], "thumb": inside["thumbUrl"],
                        "params": inside["prmE2EE"]}),
                    ),
                    _ => ("webchat", one["message"].clone()),
                };
                let mut entry = json!({
                    "msgType": what, "content": content, "isE2EE": 1, "cliMsgId": one["clientId"],
                    "paramsExt": {"platformType": 2}, "e2eeExt": one["e2eeExt"],
                });
                if !one["textProperties"].is_null() {
                    entry["content"] = json!({"action": "rtf", "title": one["message"], "params": one["textProperties"]});
                }
                if !one["qmsgId"].is_null() {
                    entry["quote"] = json!({
                        "globalMsgId": one["qmsgId"], "cliMsgId": one["qmsgCliId"], "cliMsgType": one["qmsgType"], "ts": one["qmsgTs"],
                        "msg": one["qmsg"], "fromD": one["qmsgOwnerDName"], "gOwnerId": one["qmsgOwner"], "attach": one["qmsgAttach"],
                    });
                }
                last = self.deliver(whom, uid, whom, entry);
            }
        }
        json!({"minGlobalMsgId": last})
    }
}
