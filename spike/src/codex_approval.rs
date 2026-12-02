use std::collections::BTreeMap;

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub thread: String,
    pub turn: String,
    pub request_id: Value,
    pub command: String,
    pub reason: Option<String>,
    pub allow: bool,
    pub deny: bool,
    sent: bool,
}

#[derive(Default)]
pub struct Approvals {
    pending: BTreeMap<String, Prompt>,
}

fn id_key(id: &Value) -> Option<String> {
    if id.is_string() || id.as_i64().is_some() || id.as_u64().is_some() {
        return Some(id.to_string());
    }
    None
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().filter(|s| !s.trim().is_empty())
}

impl Approvals {
    pub fn receive(&mut self, message: &Value) {
        let params = &message["params"];
        match message["method"].as_str() {
            Some("item/commandExecution/requestApproval") => {
                let Some(key) = id_key(&message["id"]) else {
                    return;
                };
                let Some(thread) = text(params, "threadId") else {
                    return;
                };
                let Some(turn) = text(params, "turnId") else {
                    return;
                };
                let Some(command) = text(params, "command") else {
                    return;
                };
                if !params["networkApprovalContext"].is_null()
                    || !params["additionalPermissions"].is_null()
                {
                    return;
                }
                if !params["availableDecisions"].is_null()
                    && !params["availableDecisions"].is_array()
                {
                    return;
                }
                let decisions = params["availableDecisions"].as_array();
                let supports = |decision| {
                    decisions.is_none_or(|list| list.iter().any(|v| v.as_str() == Some(decision)))
                };
                let prompt = Prompt {
                    thread: thread.to_owned(),
                    turn: turn.to_owned(),
                    request_id: message["id"].clone(),
                    command: command.to_owned(),
                    reason: text(params, "reason").map(str::to_owned),
                    allow: supports("accept"),
                    deny: supports("decline"),
                    sent: false,
                };
                self.pending.entry(key).or_insert(prompt);
            }
            Some("serverRequest/resolved") => {
                let Some(key) = id_key(&params["requestId"]) else {
                    return;
                };
                if self
                    .pending
                    .get(&key)
                    .is_some_and(|p| Some(p.thread.as_str()) == text(params, "threadId"))
                {
                    self.pending.remove(&key);
                }
            }
            Some("turn/completed") => {
                let Some(thread) = text(params, "threadId") else {
                    return;
                };
                let Some(turn) = text(&params["turn"], "id") else {
                    return;
                };
                self.pending
                    .retain(|_, p| p.thread != thread || p.turn != turn);
            }
            _ => {}
        }
    }

    pub fn prompts(&self) -> impl Iterator<Item = &Prompt> {
        self.pending.values().filter(|p| !p.sent)
    }

    pub fn decide(&mut self, thread: &str, request_id: &Value, allow: bool) -> Option<Value> {
        let prompt = self.pending.get_mut(&id_key(request_id)?)?;
        if prompt.thread != thread
            || prompt.sent
            || (allow && !prompt.allow)
            || (!allow && !prompt.deny)
        {
            return None;
        }
        prompt.sent = true;
        Some(
            json!({"id": prompt.request_id, "result": {"decision": if allow { "accept" } else { "decline" }}}),
        )
    }

    pub fn disconnected(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: Value, thread: &str) -> Value {
        json!({"id":id,"method":"item/commandExecution/requestApproval","params":{"threadId":thread,"turnId":"turn-1","command":"cargo test","availableDecisions":["accept","decline"]}})
    }

    #[test]
    fn preserves_request_identity_and_sends_only_once() {
        let mut state = Approvals::default();
        state.receive(&request(json!(5), "chat"));
        assert_eq!(state.prompts().count(), 1);
        assert!(state.decide("other", &json!(5), true).is_none());
        assert_eq!(
            state.decide("chat", &json!(5), true),
            Some(json!({"id":5,"result":{"decision":"accept"}}))
        );
        assert!(state.decide("chat", &json!(5), false).is_none());
        state.receive(&request(json!(5), "chat"));
        assert_eq!(state.prompts().count(), 0);
    }

    #[test]
    fn respects_offered_choices_and_clears_on_resolution_or_disconnect() {
        let mut state = Approvals::default();
        let mut message = request(json!("r"), "chat");
        message["params"]["availableDecisions"] = json!(["decline"]);
        state.receive(&message);
        assert!(state.decide("chat", &json!("r"), true).is_none());
        state.receive(&json!({"method":"serverRequest/resolved","params":{"threadId":"other","requestId":"r"}}));
        assert_eq!(state.prompts().count(), 1);
        state.receive(&json!({"method":"serverRequest/resolved","params":{"threadId":"chat","requestId":"r"}}));
        assert!(state.decide("chat", &json!("r"), false).is_none());
        state.receive(&message);
        state.disconnected();
        assert_eq!(state.prompts().count(), 0);
    }

    #[test]
    fn ignores_requests_that_need_different_presentation() {
        let mut state = Approvals::default();
        let mut message = request(json!(1), "chat");
        message["params"]["networkApprovalContext"] = json!({"host":"example.com"});
        state.receive(&message);
        message["params"]["networkApprovalContext"] = Value::Null;
        message["params"]["additionalPermissions"] = json!({"file_system":{}});
        state.receive(&message);
        message["params"]["additionalPermissions"] = Value::Null;
        message["params"]["availableDecisions"] = json!("accept");
        state.receive(&message);
        assert_eq!(state.prompts().count(), 0);
    }

    #[test]
    fn finishing_a_turn_clears_only_its_requests() {
        let mut state = Approvals::default();
        state.receive(&request(json!(1), "one"));
        state.receive(&request(json!(2), "two"));
        state.receive(
            &json!({"method":"turn/completed","params":{"threadId":"one","turn":{"id":"turn-1"}}}),
        );
        assert_eq!(
            state
                .prompts()
                .map(|p| p.thread.as_str())
                .collect::<Vec<_>>(),
            ["two"]
        );
    }
}
