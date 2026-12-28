//! Passes on what only two people can read. See `im_chat::encrypted`.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::Inner;

/// The keys of the computer of each user.
#[derive(Default)]
pub(crate) struct KeysThere(HashMap<String, Value>);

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

    /// `/api/e2ee/pc/message/sms`: a text for each device.
    pub(crate) fn pass_on(&mut self, uid: &str, body: &Value) -> Value {
        let list: Value = serde_json::from_str(body["listParams"].as_str().unwrap()).unwrap();
        let mut last = String::new();
        for one in list.as_array().unwrap() {
            let whom = one["toId"].as_str().unwrap();
            if one["platform"] == 2 && self.users.contains_key(whom) {
                let entry = json!({
                    "msgType": "webchat", "content": one["message"], "isE2EE": 1,
                    "paramsExt": {"platformType": 2}, "e2eeExt": one["e2eeExt"],
                });
                last = self.deliver(whom, uid, whom, entry);
            }
        }
        json!({"msgId": last})
    }
}
