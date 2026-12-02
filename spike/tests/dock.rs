use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const PORT: &str = "47831";
const IDLE_PORT: &str = "47899";
const DESKTOP: &str = "claude/event?entry=claude-desktop&host=local_test&attended=1&pid=";
const ASK: &str = "claude/ask?entry=claude-desktop&host=local_test&attended=1&pid=";
const CLI_ASK: &str = "claude/ask?entry=cli&host=&attended=1&pid=";

static ONE_DOCK: Mutex<()> = Mutex::new(());

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn dock(port: &str, args: &[&str], input: Option<&str>) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dock"))
        .args(args)
        .env("SMART_DOCK_PORT", port)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start dock.exe");
    let stdin = child.stdin.take();
    if let (Some(mut stdin), Some(text)) = (stdin, input) {
        stdin.write_all(text.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

struct Dock {
    island: Child,
    _turn: MutexGuard<'static, ()>,
}

fn app_data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_island-spike")).with_file_name(format!("island-spike.{PORT}.appdata"))
}

fn desktop_sessions() -> std::path::PathBuf {
    app_data().join("Claude").join("claude-code-sessions").join("account").join("org")
}

fn settings_file() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_island-spike")).with_file_name(format!("island-spike.{PORT}.settings.json"))
}

impl Dock {
    fn start() -> Self {
        Self::launch(true)
    }

    fn again() -> Self {
        Self::launch(false)
    }

    fn launch(clean: bool) -> Self {
        let turn = ONE_DOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if clean {
            let _ = std::fs::remove_file(settings_file());
        }
        std::fs::create_dir_all(desktop_sessions()).expect("make the stand-in Claude Desktop folder");
        let island = Command::new(env!("CARGO_BIN_EXE_island-spike"))
            .env("SMART_DOCK_PORT", PORT)
            .env("APPDATA", app_data())
            .spawn()
            .expect("start the island");
        let dock = Dock { island, _turn: turn };
        let deadline = Instant::now() + Duration::from_secs(10);
        while dock.run(&["state"]).code != 0 {
            assert!(Instant::now() < deadline, "the test dock did not answer within 10 s");
            thread::sleep(Duration::from_millis(100));
        }
        dock
    }

    fn run(&self, args: &[&str]) -> Run {
        dock(PORT, args, None)
    }

    fn state(&self) -> Value {
        serde_json::from_str(&self.run(&["state"]).out).expect("state is JSON")
    }

    fn send(&self, route: &str, body: Value) -> Run {
        dock(PORT, &["send", route], Some(&body.to_string()))
    }

    fn wait_for(&self, what: &str, test: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let state = self.state();
            if test(&state) {
                return state;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {state}");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        let _ = self.run(&["quit"]);
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.island.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.island.kill();
        let _ = self.island.wait();
    }
}

fn hook(name: &str, extra: Value) -> Value {
    let mut body = json!({ "session_id": "e2e", "cwd": "D:/Projects/Personal/match-defense", "hook_event_name": name });
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    body
}

#[test]
fn bad_usage_exits_2() {
    let run = dock(IDLE_PORT, &["bogus"], None);
    assert_eq!(run.code, 2);
    assert!(run.err.contains("usage:"));
}

#[test]
fn a_closed_dock_exits_1() {
    let run = dock(IDLE_PORT, &["state"], None);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("not running"), "{}", run.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_session_row_shows_its_name_and_activity() {
    let dock = Dock::start();
    let transcript = std::env::temp_dir().join(format!("smart-dock-e2e-{}.jsonl", std::process::id()));
    std::fs::write(&transcript, "{\"type\":\"custom-title\",\"customTitle\":\"Tower balance pass\"}\n").unwrap();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({ "transcript_path": transcript.to_string_lossy() })));
    let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "dotnet test", "description": "Run the balance tests" } });
    dock.send(DESKTOP, hook("PreToolUse", bash));
    let state = dock.wait_for("the session row", |s| s["items"][0]["activity"] == "Run the balance tests");
    let item = &state["items"][0];
    assert_eq!(item["name"], "Tower balance pass");
    assert_eq!(item["source"], "Desktop");
    assert_eq!(item["status"]["texts"], json!(["Tower balance pass", "working"]));
    let _ = std::fs::remove_file(&transcript);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_desktop_question_is_answered_from_the_cli() {
    let dock = Dock::start();
    let question = hook(
        "PermissionRequest",
        json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Ship tonight?",
            "multiSelect": false, "options": [{ "label": "Ship it" }, { "label": "Wait" }] }] } }),
    );
    let held = thread::spawn(move || dock_send_blocking(question));
    let state = dock.wait_for("the question", |s| s["items"][0]["ask"]["options"] == json!(["Ship it", "Wait"]));
    assert_eq!(state["card"]["open"], true, "a new question opens the card");
    let after: Value = serde_json::from_str(&dock.run(&["press", "e2e", "0"]).out).unwrap();
    assert_eq!(after["card"]["result"], "Ship it", "the card confirms the answer");
    dock.wait_for("the card to sink after the answer", |s| s["card"]["open"] == false);
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]["Ship tonight?"], "Ship it");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_desktop_permission_shows_its_command_and_can_be_denied() {
    let dock = Dock::start();
    let permission = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build --release" } }));
    let held = thread::spawn(move || dock_send_blocking(permission));
    let state = dock.wait_for("the permission", |s| s["items"][0]["ask"]["code"] == "cargo build --release");
    assert_eq!(state["items"][0]["ask"]["text"], "Claude wants to run");
    assert_eq!(state["items"][0]["ask"]["options"], json!(["Allow once", "Deny"]));
    assert_eq!(state["card"]["open"], true, "a new permission opens the card");
    assert_eq!(state["card"]["question"], "claude|e2e", "the card rises as the permission alone");
    dock.run(&["card", "close"]);
    let hovered: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(hovered["card"]["question"], "claude|e2e", "the card stays the permission while Claude waits on it");
    let answered: Value = serde_json::from_str(&dock.run(&["press", "e2e", "1"]).out).unwrap();
    assert_eq!(answered["card"]["result"], "Denied");
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "deny");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_cli_permission_is_allowed_from_the_island() {
    let dock = Dock::start();
    let permission = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo fmt" } }));
    let held = thread::spawn(move || crate::dock(PORT, &["send", CLI_ASK], Some(&permission.to_string())).out);
    let state = dock.wait_for("the CLI permission", |s| s["items"][0]["ask"]["code"] == "cargo fmt");
    assert_eq!(state["items"][0]["source"], "CLI");
    assert_eq!(state["items"][0]["ask"]["options"], json!(["Allow once", "Deny"]), "a CLI prompt gets the same buttons");
    let answered: Value = serde_json::from_str(&dock.run(&["press", "e2e", "0"]).out).unwrap();
    assert_eq!(answered["card"]["result"], "Allowed");
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_permission_card_sinks_after_7_s_and_a_hover_brings_it_back() {
    let dock = Dock::start();
    let permission = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo test" } }));
    let held = thread::spawn(move || dock_send_blocking(permission));
    dock.wait_for("the permission card", |s| s["card"]["question"] == "claude|e2e");
    thread::sleep(Duration::from_millis(6000));
    assert_eq!(dock.state()["card"]["open"], true, "the card holds for 7 s");
    let state = dock.wait_for("the card to sink", |s| s["card"]["open"] == false);
    assert_eq!(state["items"][0]["status"]["tone"], "Attention", "Claude still waits on the island");
    let hovered: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(hovered["card"]["question"], "claude|e2e");
    dock.run(&["press", "e2e", "0"]);
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_finished_session_is_still_there_after_a_restart() {
    let live = format!("{DESKTOP}{}", std::process::id());
    let done = |s: &Value| s["items"][0]["status"]["texts"][1].as_str().is_some_and(|t| t.starts_with("done"));
    {
        let dock = Dock::start();
        dock.send(&live, hook("UserPromptSubmit", json!({})));
        dock.send(&live, hook("Stop", json!({})));
        dock.wait_for("the finished session", done);
    }
    let dock = Dock::start();
    let state = dock.state();
    assert!(done(&state), "the session is back after a restart: {state}");
    assert_eq!(state["items"][0]["source"], "Desktop");
    dock.send(&live, hook("SessionEnd", json!({})));
    dock.wait_for("the session to end", |s| s["items"].as_array().is_some_and(Vec::is_empty));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_closing_question_waits_until_the_next_prompt() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.send(DESKTOP, hook("Stop", json!({ "last_assistant_message": "All green.\n\nCommit both fixes?" })));
    let state = dock.wait_for("the waiting row", |s| s["items"][0]["status"]["tone"] == "Attention");
    assert_eq!(state["items"][0]["status"]["texts"], json!(["match-defense", "waiting for you"]));
    assert_eq!(state["items"][0]["ask"]["text"], "Commit both fixes?");
    let state = dock.wait_for("the question card", |s| s["card"]["question"] == "claude|e2e");
    assert_eq!(state["card"]["open"], true, "a new closing question rises as its own card");
    dock.run(&["card", "close"]);
    let hovered: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(hovered["card"]["question"], Value::Null, "later, hovering shows the session list again");
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.wait_for("the row to work again", |s| s["items"][0]["busy"] == true);
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn claude_desktop_s_answer_box_puts_its_buttons_on_the_closing_question() {
    let file = desktop_sessions().join("local_e2e.json");
    let _ = std::fs::remove_file(&file);
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.send(DESKTOP, hook("Stop", json!({ "last_assistant_message": "Commit the fix to `main`?" })));
    dock.wait_for("the waiting row", |s| s["items"][0]["status"]["tone"] == "Attention");
    let session = json!({ "cliSessionId": "e2e", "lastAssistantUuid": "m1",
        "answerBox": { "afterUuid": "m1", "ask": "Commit the fix to main?", "actions": [{ "action": "commit" }, { "label": "Not yet" }] } });
    std::fs::write(&file, session.to_string()).expect("write the stand-in session file");
    let state = dock.wait_for("the app's buttons", |s| s["items"][0]["ask"]["options"] == json!(["Commit changes", "Not yet"]));
    assert_eq!(state["items"][0]["ask"]["text"], "Commit the fix to main?");
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let _ = std::fs::remove_file(&file);
}

fn dock_send_blocking(body: Value) -> String {
    dock(PORT, &["send", ASK], Some(&body.to_string())).out
}

fn hook_for(session: &str, name: &str, extra: Value) -> Value {
    let mut body = hook(name, extra);
    body["session_id"] = json!(session);
    body
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn decisions_queue_up_and_the_card_stays_on_the_next_one() {
    let dock = Dock::start();
    let run = |session: &str, command: &str| {
        hook_for(session, "PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": command } }))
    };
    let first = run("e2e", "cargo build");
    let one = thread::spawn(move || dock_send_blocking(first));
    dock.wait_for("the first decision", |s| s["queue"] == json!(["claude|e2e"]));
    let second = run("e2e-two", "cargo test");
    let two = thread::spawn(move || dock_send_blocking(second));
    let state = dock.wait_for("both decisions", |s| s["queue"] == json!(["claude|e2e", "claude|e2e-two"]));
    assert_eq!(state["items"][0]["key"], "claude|e2e", "the first to arrive is answered first");
    assert_eq!(state["card"]["open"], true);
    let after: Value = serde_json::from_str(&dock.run(&["press", "claude|e2e", "0"]).out).unwrap();
    assert_eq!(after["card"]["open"], true, "the card stays open on the next decision");
    assert_eq!(after["queue"], json!(["claude|e2e-two"]));
    let after: Value = serde_json::from_str(&dock.run(&["press", "claude|e2e-two", "1"]).out).unwrap();
    assert_eq!(after["card"]["result"], "Denied", "the last answer shows what it did");
    assert_eq!(after["card"]["open"], true);
    dock.wait_for("the card to sink after the answer", |s| s["card"]["open"] == false);
    let reply: Value = serde_json::from_str(&one.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
    let reply: Value = serde_json::from_str(&two.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "deny");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_claude_card_keeps_usage_under_the_sessions() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let status = "claude/status?entry=claude-desktop&host=local_test&attended=1&pid=";
    dock.send(
        status,
        json!({ "session_id": "e2e",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 },
                             "seven_day": { "used_percentage": 84.0, "resets_at": 4102444800u64 } } }),
    );
    let state = dock.wait_for("the usage meters", |s| s["sections"][1]["meters"].is_array());
    assert_eq!(state["sections"][0]["rows"], json!(["claude|e2e"]));
    assert_eq!(state["sections"][1]["meters"][0]["label"], "5-hour");
    assert_eq!(state["sections"][1]["meters"][1]["value"], "84%");
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(opened["card"]["open"], true);
    let file = std::env::temp_dir().join(format!("smart-dock-e2e-usage-{}.png", std::process::id()));
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    let _ = std::fs::remove_file(&file);
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
}

fn labels(state: &Value, at: usize) -> Vec<String> {
    let tiles = state["sections"][at]["tiles"].as_array().cloned().unwrap_or_default();
    tiles.iter().filter_map(|tile| tile["label"].as_str()).map(str::to_string).collect()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widgets_show_tiles_alone_and_stacked_in_one_merged_card() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon","tokyo"],"hour24":true}"#]);
    dock.run(&["pick", "show:clocks"]);
    dock.run(&["pick", "show:markets"]);
    let alone: Value = serde_json::from_str(&dock.run(&["card", "open", "clocks"]).out).unwrap();
    assert_eq!(alone["source"], "clocks");
    assert_eq!(labels(&alone, 0), ["Lisbon", "Tokyo"]);
    dock.run(&["card", "open", "markets"]);
    let handed = dock.wait_for("the markets card", |s| s["source"] == "markets" && s["card"]["open"] == true);
    assert_eq!(handed["sections"][0]["tiles"][0]["key"], "markets|btc");
    dock.run(&["pick", "merge:clocks:markets"]);
    dock.wait_for("the merged island", |s| s["lanes"].as_array().is_some_and(|l| l.contains(&json!(["clocks", "markets"]))));
    let merged: Value = serde_json::from_str(&dock.run(&["card", "open", "clocks"]).out).unwrap();
    assert_eq!(labels(&merged, 0), ["Lisbon", "Tokyo"]);
    assert_eq!(merged["sections"][1]["tiles"][0]["key"], "markets|btc");
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "open", "clocks"]).out).unwrap();
    assert_eq!(gear["settings"]["open"], true);
    assert_eq!(gear["settings"]["mode"], "island");
    assert_eq!(gear["card"]["open"], true, "the card stays open under its settings");
    dock.run(&["settings", "close"]);
    let app: Value = serde_json::from_str(&dock.run(&["settings", "open", "integrations"]).out).unwrap();
    assert_eq!(app["settings"]["open"], true);
    assert_eq!(app["settings"]["mode"], "app");
    assert_eq!(app["settings"]["target"], "integrations");
    dock.run(&["settings", "close"]);
}

fn shown(state: &Value, id: &str) -> bool {
    state["visible"].as_array().is_some_and(|lanes| lanes.iter().any(|lane| lane.as_array().is_some_and(|ids| ids.contains(&json!(id)))))
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_app_island_waits_for_its_app_unless_kept() {
    let dock = Dock::start();
    let island = json!({ "kind": "own", "title": "Ghost", "app": "smart-dock-e2e-none.exe",
        "tone": "calm", "parts": [["glyph", "spark"], ["title", "Ghost"]] });
    let run = dock.send("island/ghost", island);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the ghost in the row", |s| s["lanes"].as_array().is_some_and(|l| l.contains(&json!(["island/ghost"]))));
    assert!(!shown(&state, "island/ghost"), "its app is not running");
    let menu: Value = serde_json::from_str(&dock.run(&["menu"]).out).unwrap();
    assert_eq!(entry(&menu, "show:island/ghost").unwrap()["label"], "Ghost (shows when open)");
    let refused = dock.run(&["gear", "island/ghost"]);
    assert_eq!(refused.code, 1);
    dock.run(&["pick", "show:island/ghost"]);
    let state = dock.wait_for("the kept ghost", |s| shown(s, "island/ghost"));
    assert_eq!(state["pinned"], json!(["island/ghost"]));
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "island/ghost"]).out).unwrap();
    assert_eq!(entry(&gear, "pin:island/ghost").unwrap()["checked"], true);
    dock.run(&["pick", "pin:island/ghost"]);
    dock.wait_for("the ghost to hide again", |s| !shown(s, "island/ghost"));
    let run = dock.send("island/ghost", json!({ "kind": "own", "title": "Ghost", "app": "Ghost" }));
    assert_eq!(run.code, 1);
    assert!(run.err.contains("blender.exe"), "{}", run.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_card_opens_closes_and_shoots() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(opened["card"]["open"], true);
    let file = std::env::temp_dir().join(format!("smart-dock-e2e-{}.png", std::process::id()));
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let _ = std::fs::remove_file(&file);
    let closed: Value = serde_json::from_str(&dock.run(&["card", "close"]).out).unwrap();
    assert_eq!(closed["card"]["open"], false);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn refraction_turns_off_and_stays_off_after_a_restart() {
    {
        let dock = Dock::start();
        let on: Value = serde_json::from_str(&dock.run(&["refraction", "on"]).out).unwrap();
        assert_eq!(on["refraction"], true);
        let off: Value = serde_json::from_str(&dock.run(&["refraction", "off"]).out).unwrap();
        assert_eq!(off["refraction"], false);
    }
    let dock = Dock::again();
    assert_eq!(dock.state()["refraction"], false, "the choice is kept after a restart");
    let file = std::env::temp_dir().join(format!("smart-dock-e2e-flat-{}.png", std::process::id()));
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    let _ = std::fs::remove_file(&file);
    let on: Value = serde_json::from_str(&dock.run(&["refraction", "on"]).out).unwrap();
    assert_eq!(on["refraction"], true);
}

fn render(tone: &str, fraction: f64, detail: &str) -> Value {
    json!({
        "kind": "activity",
        "title": "Blender",
        "accent": "#e87d0d",
        "tone": tone,
        "parts": [["glyph", "spark"], ["progress", fraction], ["title", "Shot 12"], ["detail", detail]],
    })
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_render_shows_beside_claude_then_succeeds_then_leaves() {
    let dock = Dock::start();
    let run = dock.send("island/render", render("calm", 0.4, "40%"));
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the render island", |s| texts_of(s, "island/render") == ["Shot 12", "40%"]);
    assert_eq!(state["lanes"], json!([["claude"], ["island/render"]]));
    assert_eq!(island(&state, "island/render")["status"]["tone"], "Calm");
    let run = dock.send("island/render", render("success", 1.0, "done"));
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the finished render", |s| island(s, "island/render")["status"]["tone"] == "Success");
    let file = std::env::temp_dir().join(format!("smart-dock-e2e-render-{}.png", std::process::id()));
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    assert_eq!(&std::fs::read(&file).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    let _ = std::fs::remove_file(&file);
    let run = dock.send("island/render/clear", json!({}));
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the render to leave", |s| s["lanes"] == json!([["claude"]]));
    assert!(!state["sources"].as_array().unwrap().contains(&json!("island/render")));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_island_that_breaks_the_rules_is_refused() {
    let dock = Dock::start();
    let five = json!({ "kind": "activity", "title": "Blender",
        "parts": [["progress", 0.4], ["title", "Shot 12"], ["detail", "40%"], ["beacon"], ["title", "again"]] });
    let run = dock.send("island/render", five);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("at most four"), "{}", run.err);
    let run = dock.send("island/render", json!({ "kind": "activity", "title": "Blender", "tone": "attention",
        "parts": [["glyph", "spark"], ["beacon"]] }));
    assert_eq!(run.code, 1);
    assert!(run.err.contains("use kind \"own\""), "{}", run.err);
    let state = dock.state();
    assert_eq!(state["source"], "claude");
    assert!(!state["sources"].as_array().unwrap().contains(&json!("island/render")));
}

fn values(dock: &Dock, island: &str) -> Value {
    let run = dock.run(&["settings", island]);
    assert_eq!(run.code, 0, "{}", run.err);
    serde_json::from_str::<Value>(&run.out).unwrap()["values"].clone()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_island_s_toggle_flips_in_its_gear_and_reads_back() {
    let blender = json!({ "kind": "own", "title": "Blender", "parts": [["glyph", "spark"], ["title", "Blender"]],
        "fields": [{ "key": "notify", "label": "Tell me when a render ends", "kind": "toggle", "default": true }] });
    {
        let dock = Dock::start();
        let run = dock.send("island/blender", blender.clone());
        assert_eq!(run.code, 0, "{}", run.err);
        dock.wait_for("the blender island", |s| shown(s, "island/blender"));
        let gear: Value = serde_json::from_str(&dock.run(&["gear", "island/blender"]).out).unwrap();
        assert_eq!(entry(&gear, "set:island/blender:notify").unwrap()["checked"], true);
        let run = dock.run(&["pick", "set:island/blender:notify"]);
        assert_eq!(run.code, 0, "{}", run.err);
        assert_eq!(values(&dock, "island/blender"), json!({ "notify": false }));
        dock.send("island/blender", blender.clone());
        assert_eq!(values(&dock, "island/blender"), json!({ "notify": false }), "a new post keeps the user's value");
    }
    let dock = Dock::again();
    let run = dock.send("island/blender", blender);
    assert_eq!(run.code, 0, "{}", run.err);
    assert_eq!(values(&dock, "island/blender"), json!({ "notify": false }), "the value comes back after a restart");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_unknown_dock_command_fails() {
    let dock = Dock::start();
    let run = dock.run(&["send", "dock/nope"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("unknown command"), "{}", run.err);
}

fn entry(menu: &Value, id: &str) -> Option<Value> {
    for each in menu.as_array()? {
        if each["id"] == id {
            return Some(each.clone());
        }
        if let Some(found) = entry(&each["entries"], id) {
            return Some(found);
        }
    }
    None
}

fn island(state: &Value, id: &str) -> Value {
    let list = state["islands"].as_array().cloned().unwrap_or_default();
    let found = list.into_iter().find(|island| island["ids"].as_array().is_some_and(|ids| ids.contains(&json!(id))));
    found.unwrap_or(Value::Null)
}

fn texts_of(state: &Value, id: &str) -> Vec<String> {
    let list = island(state, id)["status"]["texts"].as_array().cloned().unwrap_or_default();
    list.iter().filter_map(Value::as_str).map(str::to_string).collect()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_world_clock_shows_the_cities_picked_from_the_cli() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let run = dock.run(&["settings", "clocks", r#"{"cities":["lisbon","tokyo"],"hour24":true}"#]);
    assert_eq!(run.code, 0, "{}", run.err);
    let reply: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(reply["values"]["cities"], json!(["lisbon", "tokyo"]));
    assert!(reply["fields"].as_array().unwrap().iter().any(|field| field["key"] == "hour24"));
    let run = dock.run(&["pick", "show:clocks"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the world clock", |s| texts_of(s, "clocks").first().is_some_and(|t| t == "Lisbon"));
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"]]));
    assert_eq!(texts_of(&state, "clocks")[2], "Tokyo");
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "clocks"]).out).unwrap();
    assert_eq!(entry(&gear, "set:clocks:cities:lisbon").unwrap()["checked"], true);
    assert_eq!(entry(&gear, "set:clocks:cities:paris").unwrap()["checked"], false);
    let menu: Value = serde_json::from_str(&dock.run(&["menu", "clocks"]).out).unwrap();
    assert!(entry(&menu, "set:clocks:cities:lisbon").is_none(), "settings live behind the gear");
    assert!(entry(&menu, "gear").is_some());
    assert_eq!(entry(&menu, "show:clocks").unwrap()["checked"], true);
    assert_eq!(entry(&menu, "show:markets").unwrap()["checked"], false);
    dock.run(&["pick", "set:clocks:cities:lisbon"]);
    let state = dock.wait_for("Lisbon to leave", |s| texts_of(s, "clocks").first().is_some_and(|t| t == "Tokyo"));
    assert_eq!(texts_of(&state, "clocks").len(), 2);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn islands_sit_side_by_side_merge_with_a_divider_and_split_apart() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon"]}"#]);
    dock.run(&["settings", "calendar", r#"{"link":""}"#]);
    dock.run(&["pick", "show:clocks"]);
    dock.run(&["pick", "show:calendar"]);
    let state = dock.wait_for("three islands", |s| texts_of(s, "calendar").last().is_some_and(|t| t == "Add your calendar"));
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]));
    let file = std::env::temp_dir().join(format!("smart-dock-e2e-row-{}.png", std::process::id()));
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    let _ = std::fs::remove_file(&file);
    let run = dock.run(&["pick", "merge:clocks:calendar"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the merged island", |s| texts_of(s, "clocks").last().is_some_and(|t| t == "Add your calendar"));
    assert_eq!(state["lanes"], json!([["claude"], ["clocks", "calendar"]]));
    assert_eq!(texts_of(&state, "clocks")[0], "Lisbon");
    let menu: Value = serde_json::from_str(&dock.run(&["menu", "clocks"]).out).unwrap();
    assert!(entry(&menu, "split:clocks").is_some());
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "clocks"]).out).unwrap();
    assert!(entry(&gear, "paste:calendar:link").is_some());
    assert!(entry(&menu, "merge:clocks:calendar").is_none());
    assert!(entry(&menu, "merge:clocks:claude").is_some());
    let run = dock.run(&["pick", "merge:clocks:claude"]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("Claude in the merged island", |s| s["lanes"] == json!([["clocks", "calendar", "claude"]]));
    dock.run(&["pick", "split:clocks"]);
    dock.wait_for("the split", |s| s["lanes"] == json!([["clocks"], ["calendar"], ["claude"]]));
    let refused = dock.run(&["menu", "markets"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("not on the dock"), "{}", refused.err);
    dock.run(&["pick", "show:clocks"]);
    dock.run(&["pick", "show:calendar"]);
    dock.wait_for("Claude alone", |s| s["lanes"] == json!([["claude"]]));
    let refused = dock.run(&["pick", "show:claude"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("Keep one island"), "{}", refused.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_setting_that_breaks_the_rules_is_refused() {
    let dock = Dock::start();
    let run = dock.run(&["settings", "clocks", r#"{"cities":["atlantis"]}"#]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("atlantis"), "{}", run.err);
    let run = dock.run(&["settings", "calendar", r#"{"link":"file:///c:/secret.ics"}"#]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("https://"), "{}", run.err);
    let run = dock.run(&["settings", "nowhere"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("no island"), "{}", run.err);
    let run = dock.run(&["pick", "set:clocks:volume"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("no setting"), "{}", run.err);
}

fn menu_after(dock: &Dock, key: &str) -> Value {
    let run = dock.run(&["menu", "key", key]);
    assert_eq!(run.code, 0, "{}", run.err);
    serde_json::from_str::<Value>(&run.out).expect("state is JSON")["menu"].clone()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_glass_menu_walks_into_a_submenu_by_keyboard_and_picks() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let run = dock.run(&["menu", "open"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let menu = dock.state()["menu"].clone();
    assert_eq!(menu["open"], true);
    assert_eq!(menu["panels"].as_array().unwrap().len(), 1);
    let mut menu = menu_after(&dock, "end");
    assert_eq!(menu["panels"][0]["hot"], "Quit");
    for _ in 0..20 {
        if menu["panels"][0]["hot"] == "Show" {
            break;
        }
        menu = menu_after(&dock, "up");
    }
    assert_eq!(menu["panels"][0]["hot"], "Show");
    let menu = menu_after(&dock, "right");
    assert_eq!(menu["panels"].as_array().unwrap().len(), 2);
    assert_eq!(menu["panels"][1]["hot"], "Claude Code");
    let file = std::env::temp_dir().join("smart-dock-e2e-menu.png");
    let shot = dock.run(&["shot", &file.to_string_lossy()]);
    assert_eq!(shot.code, 0, "{}", shot.err);
    let menu = menu_after(&dock, "esc");
    assert_eq!(menu["panels"].as_array().unwrap().len(), 1);
    assert_eq!(menu["panels"][0]["hot"], "Show");
    menu_after(&dock, "right");
    let menu = menu_after(&dock, "down");
    let second = menu["panels"][1]["hot"].as_str().unwrap().to_string();
    let menu = menu_after(&dock, "enter");
    assert_eq!(menu["open"], false);
    let state = dock.state();
    assert_eq!(state["lanes"][1], json!([state["sources"][1]]));
    assert_ne!(second, "Claude Code");
    let refused = dock.run(&["menu", "key", "sideways"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("unknown key"), "{}", refused.err);
}

fn status_of(headers: &str) -> String {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{PORT}")).unwrap();
    let request = format!("POST /dock/state HTTP/1.1\r\n{headers}Content-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response.lines().next().unwrap_or_default().to_string()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn web_pages_cannot_reach_the_inbox() {
    let _dock = Dock::start();
    let host = format!("Host: 127.0.0.1:{PORT}\r\n");
    assert_eq!(status_of(&host), "HTTP/1.1 200 OK");
    assert_eq!(status_of(&format!("{host}Origin: http://127.0.0.1:{PORT}\r\n")), "HTTP/1.1 200 OK");
    assert_eq!(status_of("Host: evil.example\r\n"), "HTTP/1.1 403 Forbidden");
    assert_eq!(status_of(&format!("{host}Origin: https://evil.example\r\n")), "HTTP/1.1 403 Forbidden");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn antigravity_events_drive_its_own_island() {
    let dock = Dock::start();
    assert_eq!(dock.run(&["pick", "show:antigravity"]).code, 0);
    let reply = dock.send(
        "antigravity/event",
        json!({
            "conversationId": "agy-e2e-1",
            "title": "Antigravity Status",
            "workspacePaths": ["d:\\Projects\\Personal\\Smart Dock"],
            "transcriptPath": "C:/Users/test/.gemini/antigravity/brain/agy-e2e-1/transcript.jsonl",
            "hookEventName": "PreInvocation"
        }),
    );
    assert_eq!(reply.code, 0, "{}", reply.err);
    assert_eq!(reply.out.trim(), "ok");
    dock.send(
        "antigravity/event",
        json!({
            "conversationId": "agy-e2e-1",
            "hookEventName": "PreToolUse",
            "toolCall": {
                "name": "update_steps",
                "args": { "steps": [{ "title": "Build island", "status": "in_progress" }] }
            }
        }),
    );
    assert_eq!(dock.run(&["card", "open", "antigravity"]).code, 0);
    let state = dock.state();
    assert_eq!(state["source"], "antigravity");
    assert_eq!(state["items"][0]["name"], "Antigravity Status");
    assert_eq!(state["items"][0]["activity"], "1/1 \u{b7} Build island");
    assert_eq!(state["items"][0]["status"]["texts"], json!(["Antigravity Status", "1/1 \u{b7} Build island"]));

    dock.send(
        "antigravity/event",
        json!({
            "conversationId": "agy-e2e-1",
            "hookEventName": "Stop",
            "terminationReason": "NO_TOOL_CALL"
        }),
    );
    let state = dock.state();
    assert_eq!(state["items"][0]["status"]["tone"], "Success");
}
