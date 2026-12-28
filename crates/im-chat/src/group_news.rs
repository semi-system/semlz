//! What happens to a group, as lines between its messages. See `contract/socket/0601-0.json`.

use std::collections::HashMap;

use im_model::{ConversationId, ConversationKind, MessageKind, ONLY_NUMBERED_HERE, clean_name};
use im_store::IncomingMessage;
use serde_json::Value;

use crate::parse::{id, number};

/// Stands for ourselves among names.
const YOU: &str = "\u{1}you";
/// Those that are told. Whatever else is changed is seen where it is set.
const TOLD: [&str; 8] = [
    "join",
    "leave",
    "remove_member",
    "block_member",
    "add_admin",
    "remove_admin",
    "update",
    "update_avatar",
];
/// More names than that are only counted.
const NAMED: usize = 3;

pub(crate) struct GroupNews {
    act: &'static str,
    group: String,
    time_ms: i64,
    /// Who did it, or empty.
    who: String,
    /// Id and name.
    people: Vec<(String, String)>,
    /// The new one of the group.
    name: String,
}

/// `content` is what a control holds.
pub(crate) fn group_news(content: &Value, own_id: &str) -> Option<GroupNews> {
    if content["act_type"] != "group" {
        return None;
    }
    let act = *TOLD.iter().find(|act| content["act"] == **act)?;
    let data = crate::content::unfold(&content["data"]);
    if data["hideGroupInfo"].as_bool() == Some(true) || data["hideGroupInfo"] == 1 {
        return None;
    }
    let members = data["updateMembers"].as_array().into_iter().flatten();
    let people: Vec<_> = members
        .filter_map(|one| {
            let name = clean_name(one["dName"].as_str().unwrap_or_default());
            Some((id(&one["id"])?, name))
        })
        .collect();
    let who = id(&data["sourceId"]).unwrap_or_default();
    let name = clean_name(data["groupName"].as_str().unwrap_or_default());
    let is_said = match act {
        // Whoever makes a group is not told of having joined it.
        "join" => match &people[..] {
            [] => false,
            [(one, _)] if *one == who => id(&data["creatorId"]).as_ref() != Some(one),
            _ => true,
        },
        // We are not there any more.
        "leave" | "remove_member" | "block_member" => {
            !people.is_empty() && people.iter().all(|(one, _)| one != own_id)
        }
        "update" => !name.is_empty(),
        "update_avatar" => true,
        _ => !people.is_empty(),
    };
    is_said.then_some(GroupNews {
        act,
        group: id(&data["groupId"])?,
        time_ms: number(&data["time"]).filter(|time| *time > 0)?,
        who,
        people,
        name,
    })
}

impl GroupNews {
    /// Those whose names have to be looked up.
    pub(crate) fn nameless(&self) -> impl Iterator<Item = &String> {
        let people = self.people.iter().filter(|(_, name)| name.is_empty());
        let who = (self.people.iter()).all(|(one, name)| *one != self.who || name.is_empty());
        people
            .map(|(one, _)| one)
            .chain(who.then_some(&self.who))
            .filter(|one| !one.is_empty())
    }

    /// The application puts it into words: what happened, who did it, to whom, how many others there are, and the new
    /// name, with tabs between them.
    pub(crate) fn into_message(
        mut self,
        own_id: &str,
        names: &HashMap<String, String>,
    ) -> IncomingMessage {
        let known = |one: &str, name: &str| match one {
            _ if one == own_id => YOU.to_owned(),
            _ if name.is_empty() => names.get(one).cloned().unwrap_or_default(),
            _ => name.to_owned(),
        };
        // Ourselves first, as others would say it to us.
        self.people.sort_by_key(|(one, _)| one != own_id);
        let named = self.people.iter().find(|(one, _)| *one == self.who);
        let who = known(&self.who, named.map_or("", |(_, name)| name));
        let is_own_doing = self.act == "join" && self.people.len() == 1 && named.is_some();
        let people = self.people.iter().map(|(one, name)| known(one, name));
        let people: Vec<_> = people.filter(|name| !name.is_empty()).collect();
        let shown = people.iter().take(NAMED).cloned().collect::<Vec<_>>();
        let body = [
            if is_own_doing { "join_self" } else { self.act },
            &who,
            &shown.join("\u{2}"),
            &(self.people.len() - shown.len()).to_string(),
            &self.name,
        ]
        .join("\t");
        IncomingMessage {
            conversation: ConversationId {
                kind: ConversationKind::Group,
                remote_id: self.group,
            },
            // It is no message at the service, and comes again with the next connection.
            server_id: format!("{ONLY_NUMBERED_HERE}{}-{}", self.time_ms, self.act),
            client_id: None,
            sender_id: self.who,
            sender_name: String::new(),
            body: format!("\u{1}group\t{body}"),
            kind: MessageKind::Notice,
            attachment: None,
            quote: None,
            mentions: Vec::new(),
            styles: Vec::new(),
            ts_ms: self.time_ms,
            outgoing: false,
            raw: None,
            live: false,
            recalls: None,
            lifetime_ms: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(act: &str, more: Value) -> Option<String> {
        let mut data = json!({"groupId": "9", "sourceId": "2", "creatorId": "1", "time": 1_700_000_000_000_i64});
        let all = data.as_object_mut().unwrap();
        all.extend(more.as_object().unwrap().clone());
        // It comes as text.
        let content = json!({"act_type": "group", "act": act, "data": data.to_string()});
        let names = HashMap::from([("2".to_owned(), "An".to_owned())]);
        let message = group_news(&content, "1")?.into_message("1", &names);
        assert_eq!(message.server_id, format!("c1700000000000-{act}"));
        assert!(!message.live && !message.outgoing);
        Some(message.body.replace('\t', "|").replace('\u{2}', ","))
    }

    #[test]
    fn what_happens_to_a_group_is_told() {
        let people = |ids: &[&str]| {
            let list = ids
                .iter()
                .map(|one| json!({"id": one, "dName": format!("N{one}")}));
            json!({"updateMembers": Vec::from_iter(list)})
        };
        let body = |text: &str| Some(format!("\u{1}group|{text}"));
        assert_eq!(
            told("update_avatar", json!({})),
            body("update_avatar|An||0|")
        );
        assert_eq!(
            told("update", json!({"groupName": "Đi biển"})),
            body("update|An||0|Đi biển")
        );
        assert_eq!(told("join", people(&["2"])), body("join_self|N2|N2|0|"));
        assert_eq!(
            told("join", people(&["3", "1", "4", "5"])),
            body("join|An|\u{1}you,N3,N4|1|")
        );
        assert_eq!(told("leave", people(&["3"])), body("leave|An|N3|0|"));
        assert_eq!(
            told("add_admin", people(&["1"])),
            body("add_admin|An|\u{1}you|0|")
        );
    }

    #[test]
    fn what_nobody_needs_is_not_told() {
        let one = |id: &str| json!([{"id": id, "dName": "X"}]);
        assert_eq!(told("leave", json!({"updateMembers": one("1")})), None);
        assert_eq!(told("update_avatar", json!({"hideGroupInfo": true})), None);
        assert_eq!(told("update_avatar", json!({"time": 0})), None);
        assert_eq!(told("update_setting", json!({})), None);
        assert_eq!(told("remove_member", json!({})), None);
        // Who made the group.
        let made = json!({"sourceId": "1", "updateMembers": one("1")});
        assert_eq!(told("join", made), None);
    }
}
