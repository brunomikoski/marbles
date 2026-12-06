use std::time::Instant;

use serde_json::{json, Map, Value};

use crate::status::Integration;
use crate::App;

const FILE: &str = "settings.json";
pub const DOCK: &str = "dock";
const LINK_LIMIT: usize = 2048;
const LINKS_LIMIT: usize = 8;
const TEXT_LIMIT: usize = 256;

#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: Kind,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Toggle,
    Pick { choices: Vec<Choice>, many: bool },
    Link { help: String },
    Links { help: String, names: Vec<String> },
    Text { placeholder: String, secret: bool },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub group: String,
}

impl Choice {
    pub fn new(value: &str, label: &str, group: &str) -> Self {
        Self { value: value.into(), label: label.into(), group: group.into() }
    }
}

impl Field {
    pub fn new(key: &str, label: &str, kind: Kind) -> Self {
        Self { key: key.into(), label: label.into(), description: String::new(), kind }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn describe(&self) -> Value {
        let mut out = json!({ "key": self.key, "label": self.label });
        if !self.description.is_empty() {
            out["description"] = json!(self.description);
        }
        match &self.kind {
            Kind::Toggle => out["kind"] = json!("toggle"),
            Kind::Pick { choices, many } => {
                out["kind"] = json!("pick");
                out["many"] = json!(many);
                let list: Vec<Value> = choices.iter().map(|c| json!({ "value": c.value, "label": c.label, "group": c.group })).collect();
                out["choices"] = Value::Array(list);
            }
            Kind::Link { help } => {
                out["kind"] = json!("link");
                out["help"] = json!(help);
            }
            Kind::Links { help, names } => {
                out["kind"] = json!("links");
                out["help"] = json!(help);
                out["names"] = json!(names);
            }
            Kind::Text { placeholder, secret } => {
                out["kind"] = json!("text");
                out["placeholder"] = json!(placeholder);
                out["secret"] = json!(secret);
            }
        }
        out
    }

    pub fn flip(&self, current: &Value, value: Option<&str>) -> Option<Value> {
        match (&self.kind, value) {
            (Kind::Toggle, None) => Some(json!(!current.as_bool().unwrap_or(false))),
            (Kind::Pick { many: false, .. }, Some(value)) => Some(json!(value)),
            (Kind::Pick { many: true, .. }, Some(value)) => {
                let mut list: Vec<Value> = current.as_array().cloned().unwrap_or_default();
                match list.iter().position(|v| v.as_str() == Some(value)) {
                    Some(index) => {
                        list.remove(index);
                    }
                    None => list.push(json!(value)),
                }
                Some(Value::Array(list))
            }
            _ => None,
        }
    }

    pub fn check(&self, value: &Value) -> Result<Value, String> {
        match &self.kind {
            Kind::Toggle => toggle(value).map(Value::Bool),
            Kind::Pick { choices, many: false } => one(&values(choices), value).map(|choice| json!(choice)),
            Kind::Pick { choices, many: true } => many(&values(choices), value).map(|list| json!(list)),
            Kind::Link { .. } => link(value).map(|link| json!(link)),
            Kind::Links { .. } => links(value).map(|links| json!(links)),
            Kind::Text { .. } => text(value).map(|text| json!(text)),
        }
    }

    pub fn pasted(&self, current: &Value, text: String) -> Value {
        if !matches!(self.kind, Kind::Links { .. }) {
            return json!(text);
        }
        let mut list: Vec<Value> = current.as_array().cloned().unwrap_or_default();
        list.push(json!(text));
        Value::Array(list)
    }

    pub fn dropped(&self, current: &Value, at: usize) -> Option<Value> {
        if !matches!(self.kind, Kind::Links { .. }) {
            return None;
        }
        let mut list: Vec<Value> = current.as_array().cloned().unwrap_or_default();
        if at >= list.len() {
            return None;
        }
        list.remove(at);
        Some(Value::Array(list))
    }
}

fn values(choices: &[Choice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.value.as_str()).collect()
}

pub fn toggle(value: &Value) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| "expected true or false".to_string())
}

pub fn one<'a>(allowed: &[&'a str], value: &Value) -> Result<&'a str, String> {
    let Some(text) = value.as_str() else {
        return Err("expected one choice as text".into());
    };
    find(allowed, text)
}

pub fn many<'a>(allowed: &[&'a str], value: &Value) -> Result<Vec<&'a str>, String> {
    let Some(list) = value.as_array() else {
        return Err("expected a list of choices".into());
    };
    let mut out = Vec::new();
    for entry in list {
        let Some(text) = entry.as_str() else {
            return Err("expected a list of choices as text".into());
        };
        let found = find(allowed, text)?;
        if !out.contains(&found) {
            out.push(found);
        }
    }
    Ok(out)
}

pub fn text(value: &Value) -> Result<Option<String>, String> {
    let raw = match value {
        Value::Null => return Ok(None),
        Value::String(text) => text.trim(),
        _ => return Err("expected text".into()),
    };
    if raw.is_empty() {
        return Ok(None);
    }
    if raw.chars().count() > TEXT_LIMIT || raw.chars().any(char::is_control) {
        return Err("that text is too long or invalid".into());
    }
    Ok(Some(raw.to_string()))
}

pub fn link(value: &Value) -> Result<Option<String>, String> {
    let text = match value {
        Value::Null => return Ok(None),
        Value::String(text) => text.trim(),
        _ => return Err("expected a link as text".into()),
    };
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() > LINK_LIMIT || text.chars().any(char::is_whitespace) {
        return Err("that is not a link".into());
    }
    if let Some(rest) = text.strip_prefix("webcal://") {
        return Ok(Some(format!("https://{rest}")));
    }
    if text.starts_with("https://") || text.starts_with("http://") {
        return Ok(Some(text.to_string()));
    }
    Err("the link must start with https://, http:// or webcal://".into())
}

pub fn links(value: &Value) -> Result<Vec<String>, String> {
    let list = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) => list,
        _ => return Err("expected a list of links".into()),
    };
    let mut out: Vec<String> = Vec::new();
    for entry in list {
        let Some(found) = link(entry)? else {
            continue;
        };
        if !out.contains(&found) {
            out.push(found);
        }
    }
    if out.len() > LINKS_LIMIT {
        return Err(format!("at most {LINKS_LIMIT} links: remove one first"));
    }
    Ok(out)
}

fn find<'a>(allowed: &[&'a str], text: &str) -> Result<&'a str, String> {
    allowed.iter().find(|value| **value == text).copied().ok_or_else(|| format!("\"{text}\" is not one of the choices"))
}

pub fn apply<'a>(sources: impl Iterator<Item = &'a mut Box<dyn Integration>>, saved: &Value) {
    for source in sources {
        let Some(values) = saved[source.id()].as_object() else {
            continue;
        };
        for (key, value) in values {
            if let Err(e) = source.set(key, value) {
                note!("{}: saved setting {key} ignored: {e}", source.id());
            }
        }
    }
}

impl App {
    pub(crate) fn recall(&mut self, before: &[String]) {
        let fresh = |id: &str| !before.iter().any(|old| old == id);
        if !self.sources.iter().any(|source| fresh(source.id())) {
            return;
        }
        let saved = load();
        apply(self.sources.iter_mut().filter(|source| fresh(source.id())), &saved);
    }

    pub(crate) fn settings_reply(&mut self, island: &str, body: &[u8]) -> String {
        let Some(index) = self.index(island) else {
            return json!({ "error": format!("there is no island \"{island}\"") }).to_string();
        };
        if !body.is_empty() {
            let Ok(Value::Object(values)) = serde_json::from_slice::<Value>(body) else {
                return json!({ "error": "send a JSON object such as {\"hour24\": false}" }).to_string();
            };
            let before = self.sources[index].fetches();
            for (key, value) in &values {
                if let Err(e) = self.sources[index].set(key, value) {
                    return json!({ "error": format!("{key}: {e}") }).to_string();
                }
            }
            let after = self.sources[index].fetches();
            self.fetcher.schedule.retry_added(&before, &after, Instant::now());
            note!("{island}: settings changed from the inbox");
            self.keep();
        }
        let source = &self.sources[index];
        let fields: Vec<Value> = source.fields().iter().map(Field::describe).collect();
        json!({ "island": island, "fields": fields, "values": source.settings() }).to_string()
    }
}

pub fn load() -> Value {
    let Some(path) = crate::data_path(FILE) else {
        return Value::Null;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Value::Null;
    };
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => {
            note!("settings file unreadable, using defaults");
            Value::Null
        }
    }
}

pub fn store(value: &Map<String, Value>) {
    let Some(path) = crate::data_path(FILE) else {
        return;
    };
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    if let Err(e) = std::fs::write(path, text) {
        note!("settings not saved: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> Vec<Choice> {
        vec![Choice::new("a", "A", ""), Choice::new("b", "B", "")]
    }

    #[test]
    fn many_keeps_known_choices_once() {
        assert_eq!(many(&["a", "b"], &json!(["b", "a", "b"])), Ok(vec!["b", "a"]));
        assert!(many(&["a", "b"], &json!(["c"])).is_err());
        assert!(many(&["a", "b"], &json!("a")).is_err());
    }

    #[test]
    fn check_holds_a_value_to_its_field() {
        let one = Field::new("k", "K", Kind::Pick { choices: choices(), many: false });
        assert_eq!(one.check(&json!("b")), Ok(json!("b")));
        assert!(one.check(&json!(["b"])).is_err());
        let list = Field::new("k", "K", Kind::Pick { choices: choices(), many: true });
        assert_eq!(list.check(&json!(["b", "b"])), Ok(json!(["b"])));
        let toggle = Field::new("t", "T", Kind::Toggle);
        assert!(toggle.check(&json!("yes")).is_err());
        let link = Field::new("l", "L", Kind::Link { help: String::new() });
        assert_eq!(link.check(&json!("webcal://x.example/a.ics")), Ok(json!("https://x.example/a.ics")));
        assert_eq!(link.check(&Value::Null), Ok(Value::Null));
    }

    #[test]
    fn links_must_be_web_links() {
        assert_eq!(link(&json!("webcal://x.example/cal.ics")), Ok(Some("https://x.example/cal.ics".into())));
        assert_eq!(link(&json!(" https://x.example/a.ics ")), Ok(Some("https://x.example/a.ics".into())));
        assert_eq!(link(&json!("")), Ok(None));
        assert_eq!(link(&Value::Null), Ok(None));
        assert!(link(&json!("file:///c:/secret")).is_err());
        assert!(link(&json!("https://x.example/a b")).is_err());
    }

    #[test]
    fn a_links_field_keeps_each_web_link_once_and_takes_pastes_and_removals() {
        let field = Field::new("l", "L", Kind::Links { help: String::new(), names: Vec::new() });
        let two = json!(["webcal://x.example/a.ics", "https://y.example/b.ics", "https://x.example/a.ics", ""]);
        assert_eq!(field.check(&two), Ok(json!(["https://x.example/a.ics", "https://y.example/b.ics"])));
        assert_eq!(field.check(&Value::Null), Ok(json!([])));
        assert!(field.check(&json!(["file:///c:/secret.ics"])).is_err());
        assert!(field.check(&json!("https://x.example/a.ics")).is_err());
        let many: Vec<String> = (0..9).map(|n| format!("https://x.example/{n}.ics")).collect();
        assert!(links(&json!(many)).is_err());
        assert_eq!(field.pasted(&json!(["https://a"]), "https://b".into()), json!(["https://a", "https://b"]));
        assert_eq!(field.dropped(&json!(["https://a", "https://b"]), 0), Some(json!(["https://b"])));
        assert_eq!(field.dropped(&json!(["https://a"]), 3), None);
        let single = Field::new("l", "L", Kind::Link { help: String::new() });
        assert_eq!(single.pasted(&json!("https://a"), "https://b".into()), json!("https://b"));
    }

    #[test]
    fn flip_toggles_a_choice_in_a_list() {
        let field = Field::new("k", "K", Kind::Pick { choices: choices(), many: true });
        assert_eq!(field.flip(&json!(["a"]), Some("b")), Some(json!(["a", "b"])));
        assert_eq!(field.flip(&json!(["a", "b"]), Some("a")), Some(json!(["b"])));
        let toggle = Field::new("t", "T", Kind::Toggle);
        assert_eq!(toggle.flip(&json!(true), None), Some(json!(false)));
    }

    #[test]
    fn text_field_trims_allows_null_and_rejects_control_chars() {
        let field = Field::new("k", "K", Kind::Text { placeholder: "City".into(), secret: false });
        assert_eq!(field.check(&json!("  Lisbon  ")), Ok(json!("Lisbon")));
        assert_eq!(field.check(&json!("   ")), Ok(Value::Null));
        assert_eq!(field.check(&Value::Null), Ok(Value::Null));
        assert!(field.check(&json!("bad\nline")).is_err());
        assert_eq!(field.pasted(&Value::Null, "abc".into()), json!("abc"));
    }
}
