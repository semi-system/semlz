//! Writes down what is exchanged with the service, for `contract/`: the names and forms, with
//! everything that could tell who or what replaced before it leaves the memory. Does something
//! only with the feature `record`, which the application never enables.

use std::path::Path;

use serde_json::Value;

/// Starts recording into this folder.
pub fn keep_in(folder: &Path) {
    #[cfg(feature = "record")]
    on::keep_in(folder);
    #[cfg(not(feature = "record"))]
    let _ = folder;
}

/// `name` becomes the name of the file. Of the request, `params` and `body` are masked. The answer is what was in the envelopes, or a code.
pub fn exchange(name: &str, request: impl FnOnce() -> Value, response: Result<&Value, i64>) {
    #[cfg(feature = "record")]
    on::exchange(name, request, response);
    #[cfg(not(feature = "record"))]
    let _ = (name, request, response);
}

#[cfg(feature = "record")]
pub use on::{Masker, merge};

#[cfg(feature = "record")]
mod on {
    use std::collections::{BTreeMap, HashMap};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use serde_json::{Map, Value, json};
    use url::Url;

    /// Fields whose value belongs to the protocol and says nothing about anybody.
    const KEPT: &[&str] = &[
        "act", "act_type", "action", "language", "lang", "msgType", "mt", "rIcon", "reqId",
        "source", "type",
    ];
    /// Fields that tell different kinds of entries of one list apart.
    const KINDS: &[&str] = &["msgType", "act_type", "act", "action", "cmd", "type"];
    const SERVICE_DOMAINS: &[&str] = &[
        "zalo.me",
        "zaloapp.com",
        "zdn.vn",
        "zadn.vn",
        "dlfl.vn",
        "dlmd.me",
    ];
    const KINDS_MAX: usize = 12;

    struct Recorder {
        folder: PathBuf,
        masker: Masker,
        exchanges: BTreeMap<String, Value>,
    }

    static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

    pub fn keep_in(folder: &Path) {
        *RECORDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Recorder {
            folder: folder.to_owned(),
            masker: Masker::default(),
            exchanges: BTreeMap::new(),
        });
    }

    pub fn exchange(name: &str, request: impl FnOnce() -> Value, response: Result<&Value, i64>) {
        let mut recorder = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(recorder) = recorder.as_mut() else {
            return;
        };
        // Where it goes is part of the protocol. What it carries may be about somebody.
        let mut request = request();
        for part in ["params", "body"] {
            if let Some(value) = request.get_mut(part) {
                *value = recorder.masker.mask(value);
            }
        }
        let mut new = json!({"request": request});
        match response {
            Ok(response) => new["response"] = recorder.masker.mask(response),
            Err(code) => new["errors"] = json!([code]),
        }
        let old = recorder.exchanges.remove(name);
        let all = old.map_or(new.clone(), |old| merge(old, new));
        let file = recorder.folder.join(format!("{name}.json"));
        let written = std::fs::create_dir_all(&recorder.folder)
            .and_then(|()| std::fs::write(file, format!("{all:#}\n")));
        if written.is_err() {
            log::info!("an exchange could not be recorded");
        }
        recorder.exchanges.insert(name.to_owned(), all);
    }

    /// Replaces values, each by the same one wherever it appears.
    #[derive(Default)]
    pub struct Masker {
        numbers: HashMap<String, String>,
    }

    impl Masker {
        pub fn mask(&mut self, value: &Value) -> Value {
            self.any("", value)
        }

        fn any(&mut self, field: &str, value: &Value) -> Value {
            match value {
                Value::Null | Value::Bool(_) => value.clone(),
                Value::String(text) => self.text(field, text).into(),
                Value::Array(list) => {
                    let list: Vec<_> = list.iter().map(|value| self.any(field, value)).collect();
                    one_of_each(list).into()
                }
                Value::Object(map) => self.map(map),
                Value::Number(number) => match (number.as_u64(), number.as_i64()) {
                    (Some(number), _) => {
                        let masked = self.digits(&number.to_string());
                        masked.parse::<u64>().map_or(Value::Null, Value::from)
                    }
                    (None, Some(number)) => {
                        let masked = self.digits(&number.unsigned_abs().to_string());
                        masked.parse::<i64>().map_or(Value::Null, |n| (-n).into())
                    }
                    _ => json!(0.5),
                },
            }
        }

        fn map(&mut self, map: &Map<String, Value>) -> Value {
            // Entries of a directory are all alike.
            if map.len() > 1 && map.keys().all(|key| key.len() > 3 && is_digits(key)) {
                let first = map
                    .keys()
                    .next()
                    .map_or(String::new(), |key| self.digits(key));
                let values = map.values().map(|value| self.any("", value));
                let whole = values.reduce(merge).unwrap_or_default();
                return Value::Object(Map::from_iter([(first, whole)]));
            }
            let mut masked = Map::new();
            for (key, value) in map {
                let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                let name = match has_long_number(key) {
                    false if key.chars().all(word) => key.clone(),
                    _ => self.text("", key),
                };
                masked.insert(name, self.any(key, value));
            }
            Value::Object(masked)
        }

        fn text(&mut self, field: &str, text: &str) -> String {
            let short = text.len() <= 40 && text.is_ascii() && !text.contains(' ');
            if text.is_empty() || (KEPT.contains(&field) && short && !has_long_number(text)) {
                return text.to_owned();
            }
            if let Ok(inner @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(text) {
                return self.any(field, &inner).to_string();
            }
            if is_digits(text) {
                return self.digits(text);
            }
            // A letter that tells what kind of id follows.
            if let Some((letter @ ("u" | "g"), id)) = text.split_at_checked(1)
                && is_digits(id)
            {
                return format!("{letter}{}", self.digits(id));
            }
            if let Ok(url) = Url::parse(text)
                && let Some(host) = url.host_str()
            {
                return masked_url(&url, host);
            }
            format!("<text {}>", text.chars().count())
        }

        /// As many digits as before. Times stay times.
        fn digits(&mut self, digits: &str) -> String {
            if digits.len() <= 3 {
                return digits.to_owned();
            }
            if let Some(known) = self.numbers.get(digits) {
                return known.clone();
            }
            let count = (self.numbers.len() + 1) % 1000;
            let masked = match digits.parse() {
                Ok(1_400_000_000_000..2_000_000_000_000_u64) => {
                    (1_700_000_000_000 + count).to_string()
                }
                Ok(1_400_000_000..2_000_000_000) => (1_700_000_000 + count).to_string(),
                _ => format!("1{count:0>width$}", width = digits.len() - 1),
            };
            self.numbers.insert(digits.to_owned(), masked.clone());
            masked
        }
    }

    fn has_long_number(text: &str) -> bool {
        let mut runs = text.split(|c: char| !c.is_ascii_digit());
        runs.any(|run| run.len() > 3)
    }

    fn is_digits(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
    }

    fn masked_url(url: &Url, host: &str) -> String {
        let ours = SERVICE_DOMAINS
            .iter()
            .find(|domain| host.ends_with(*domain));
        let host = ours.map_or("example.com".to_owned(), |domain| format!("x.{domain}"));
        let ending = url.path().rsplit_once('.').map(|(_, ending)| ending);
        let ending = ending.filter(|e| e.len() <= 5 && e.bytes().all(|b| b.is_ascii_alphabetic()));
        let ending = ending.map_or(String::new(), |ending| format!(".{ending}"));
        format!("{}://{host}/x{ending}", url.scheme())
    }

    fn one_of_each(list: Vec<Value>) -> Vec<Value> {
        if !list.iter().any(Value::is_object) {
            return list.into_iter().take(2).collect();
        }
        let mut kinds: Vec<(String, Value)> = Vec::new();
        for entry in list {
            let kind = kind(&entry);
            if let Some((_, known)) = kinds.iter_mut().find(|(other, _)| *other == kind) {
                *known = merge(known.take(), entry);
            } else if kinds.len() < KINDS_MAX {
                kinds.push((kind, entry));
            }
        }
        kinds.into_iter().map(|(_, entry)| entry).collect()
    }

    fn kind(entry: &Value) -> String {
        let of = |entry: &Value| {
            let names = KINDS.iter().map(|name| match &entry[*name] {
                Value::Null => String::new(),
                value => value.to_string(),
            });
            names.collect::<Vec<_>>().join("|")
        };
        let content = match &entry["content"] {
            Value::String(text) => serde_json::from_str(text).unwrap_or_default(),
            content => content.clone(),
        };
        format!("{} {}", of(entry), of(&content))
    }

    /// Both together. What the first one says wins, unless it says nothing.
    pub fn merge(first: Value, second: Value) -> Value {
        match (first, second) {
            (Value::Object(mut first), Value::Object(second)) => {
                for (key, value) in second {
                    let whole = match first.remove(&key) {
                        Some(known) => merge(known, value),
                        None => value,
                    };
                    first.insert(key, whole);
                }
                Value::Object(first)
            }
            (Value::Array(mut first), Value::Array(second)) => {
                first.extend(second);
                let mut list = one_of_each(first);
                let mut seen = Vec::new();
                list.retain(|entry| {
                    let new = !seen.contains(entry);
                    seen.push(entry.clone());
                    new
                });
                Value::Array(list)
            }
            (Value::String(first), Value::String(second)) => {
                let inner = |text: &str| serde_json::from_str(text).ok().filter(Value::is_object);
                match (inner(&first), inner(&second)) {
                    (Some(a), Some(b)) => merge(a, b).to_string().into(),
                    _ if first.is_empty() => second.into(),
                    _ => first.into(),
                }
            }
            (Value::Null, second) => second,
            (first, _) => first,
        }
    }
}
