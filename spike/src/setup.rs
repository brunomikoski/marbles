use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const SKILL: &str = include_str!("../../skills/marbles/SKILL.md");
const EVENTS: [&str; 10] = [
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "StopFailure",
];
const QUERY: &str =
    "entry=$CLAUDE_CODE_ENTRYPOINT&host=$CLAUDE_CODE_HOST_SESSION_ID&attended=$CLAUDE_CODE_SESSION_ATTENDED&pid=$CLAUDE_PID";
const ABSENT: &str = "Claude Code isn't on this PC yet. Install it, then run this setup again.";

#[derive(Debug, PartialEq, Eq)]
pub enum StatusLine {
    Ours,
    Theirs,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Already,
    Fresh,
    Backed(String),
}

pub enum Setup {
    Absent,
    Ran { skill: String, hooks: Result<(Saved, StatusLine), String> },
}

impl Setup {
    pub fn lines(&self) -> Vec<String> {
        let Setup::Ran { skill, hooks } = self else {
            return vec![ABSENT.into()];
        };
        vec![skill.clone(), said(hooks)]
    }
}

pub fn folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".claude"))
}

pub fn claude(dir: &Path, port: u16) -> Setup {
    if !dir.is_dir() {
        return Setup::Absent;
    }
    Setup::Ran { skill: skill(dir), hooks: hook(dir, port) }
}

pub fn missing(dir: &Path, port: u16) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(dir.join("settings.json")) else {
        return true;
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(settings) => !hooked(&settings, port),
        Err(_) => true,
    }
}

pub fn hooked(settings: &Value, port: u16) -> bool {
    let has = |event: &str, hook: Value| {
        let groups = settings["hooks"][event].as_array().into_iter().flatten();
        let mut commands = groups.flat_map(|group| group["hooks"].as_array().into_iter().flatten());
        commands.any(|command| command["command"] == hook["command"])
    };
    for event in EVENTS {
        if !has(event, event_hook(port)) {
            return false;
        }
    }
    has("PermissionRequest", ask_hook(port))
}

fn skill(dir: &Path) -> String {
    let folder = dir.join("skills").join("marbles");
    let file = folder.join("SKILL.md");
    let before = std::fs::read_to_string(&file).ok();
    if before.as_deref() == Some(SKILL) {
        return "Marbles skill: already up to date.".into();
    }
    if let Err(error) = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, SKILL)) {
        return format!("Marbles skill: couldn't write {}: {error}", file.display());
    }
    if before.is_some() {
        return "Marbles skill: updated, so Claude builds marbles the way this Marbles expects.".into();
    }
    "Marbles skill: installed, so Claude can build marbles for you.".into()
}

fn said(hooks: &Result<(Saved, StatusLine), String>) -> String {
    let (saved, status) = match hooks {
        Ok(done) => done,
        Err(error) => return error.clone(),
    };
    let limits = match status {
        StatusLine::Ours => "",
        StatusLine::Theirs => " Your own status line stays, so the Claude marble can't show your usage limits.",
    };
    match saved {
        Saved::Already => format!("Claude Code: already connected.{limits}"),
        Saved::Fresh => format!("Claude Code: connected, so the Claude marble follows your sessions.{limits}"),
        Saved::Backed(backup) => {
            format!("Claude Code: connected, so the Claude marble follows your sessions. Your old settings are saved as {backup}.{limits}")
        }
    }
}

fn hook(dir: &Path, port: u16) -> Result<(Saved, StatusLine), String> {
    let file = dir.join("settings.json");
    let text = std::fs::read_to_string(&file).ok();
    let mut value: Value = match text.as_deref().map(|text| serde_json::from_str(text.trim_start_matches('\u{feff}'))) {
        None => json!({}),
        Some(Ok(value)) => value,
        Some(Err(_)) => {
            return Err("Claude Code's settings.json couldn't be read, so it is left as it was and the Claude marble stays empty.".into())
        }
    };
    let original = value.clone();
    let Some(status) = connect(&mut value, port) else {
        return Err(
            "Claude Code's settings.json has an unexpected shape, so it is left as it was and the Claude marble stays empty.".into()
        );
    };
    let unsaved = |error: std::io::Error| format!("Claude Code's settings couldn't be saved to {}: {error}", file.display());
    let Some(before) = text else {
        save(&file, &value).map_err(unsaved)?;
        return Ok((Saved::Fresh, status));
    };
    if original == value {
        return Ok((Saved::Already, status));
    }
    let Some(backup) = (1..1000).map(|n| format!("settings.json.bak-smartdock{n}")).find(|name| !file.with_file_name(name).exists()) else {
        return Err("No free name was found for a backup of Claude Code's settings.json, so it is left as it was.".into());
    };
    std::fs::write(file.with_file_name(&backup), &before).and_then(|_| save(&file, &value)).map_err(unsaved)?;
    Ok((Saved::Backed(backup), status))
}

fn save(file: &Path, value: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value)? + "\n";
    let staged = file.with_extension("json.marbles");
    std::fs::write(&staged, text)?;
    std::fs::rename(&staged, file)
}

pub fn connect(settings: &mut Value, port: u16) -> Option<StatusLine> {
    let inbox = format!("127.0.0.1:{port}/claude/");
    let settings = settings.as_object_mut()?;
    let hooks = settings.entry("hooks").or_insert_with(|| json!({})).as_object_mut()?;
    for groups in hooks.values_mut() {
        let list = groups.as_array_mut()?;
        for group in list.iter_mut() {
            if let Some(commands) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                commands.retain(|hook| !hook["command"].as_str().is_some_and(|command| command.contains(&inbox)));
            }
        }
        list.retain(|group| !group.get("hooks").and_then(Value::as_array).is_some_and(Vec::is_empty));
    }
    hooks.retain(|_, groups| groups.as_array().is_some_and(|list| !list.is_empty()));
    for event in EVENTS {
        let list = hooks.entry(event).or_insert_with(|| json!([])).as_array_mut()?;
        if event == "PreToolUse" {
            list.push(json!({ "matcher": "", "hooks": [event_hook(port)] }));
        } else {
            list.push(json!({ "hooks": [event_hook(port)] }));
        }
        if event == "PermissionRequest" {
            list.push(json!({ "hooks": [ask_hook(port)] }));
        }
    }
    let theirs = settings.get("statusLine").is_some_and(|line| !line["command"].as_str().is_some_and(|command| command.contains(&inbox)));
    if theirs {
        return Some(StatusLine::Theirs);
    }
    settings.insert("statusLine".into(), status_line(port));
    Some(StatusLine::Ours)
}

fn event_hook(port: u16) -> Value {
    let command = format!("curl -s -m 2 --data-binary @- \"http://127.0.0.1:{port}/claude/event?{QUERY}\" >/dev/null 2>&1 || true");
    json!({ "type": "command", "command": command, "async": true, "timeout": 5 })
}

fn ask_hook(port: u16) -> Value {
    let command = format!("curl -s -m 590 --data-binary @- \"http://127.0.0.1:{port}/claude/ask?{QUERY}\" 2>/dev/null || true");
    json!({ "type": "command", "command": command, "timeout": 600 })
}

fn status_line(port: u16) -> Value {
    let command = format!("curl -s -m 1 --data-binary @- \"http://127.0.0.1:{port}/claude/status?{QUERY}\"");
    json!({ "type": "command", "command": command })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT: u16 = 47821;
    const BADA_EVENT: &str = "curl -s -m 2 --data-binary @- \"http://127.0.0.1:47821/claude/event?entry=$CLAUDE_CODE_ENTRYPOINT&host=$CLAUDE_CODE_HOST_SESSION_ID&attended=$CLAUDE_CODE_SESSION_ATTENDED&pid=$CLAUDE_PID\" >/dev/null 2>&1 || true";
    const BADA_ASK: &str = "curl -s -m 590 --data-binary @- \"http://127.0.0.1:47821/claude/ask?entry=$CLAUDE_CODE_ENTRYPOINT&host=$CLAUDE_CODE_HOST_SESSION_ID&attended=$CLAUDE_CODE_SESSION_ATTENDED&pid=$CLAUDE_PID\" 2>/dev/null || true";
    const GALLEON: &str = "curl -s http://127.0.0.1:39113/hook";

    fn commands(settings: &Value, event: &str) -> Vec<String> {
        let groups = settings["hooks"][event].as_array().cloned().unwrap_or_default();
        groups
            .iter()
            .flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default())
            .map(|hook| hook["command"].as_str().unwrap().to_string())
            .collect()
    }

    fn home() -> tempfile::TempDir {
        tempfile::TempDir::new().unwrap()
    }

    #[test]
    fn a_fresh_claude_gets_every_hook_and_the_status_line() {
        let mut settings = json!({});
        assert_eq!(connect(&mut settings, PORT), Some(StatusLine::Ours));
        for event in EVENTS {
            assert!(commands(&settings, event).contains(&BADA_EVENT.to_string()), "{event}");
        }
        assert_eq!(commands(&settings, "PermissionRequest"), [BADA_EVENT, BADA_ASK]);
        assert_eq!(settings["hooks"]["PreToolUse"][0]["matcher"], "");
        assert!(settings["statusLine"]["command"].as_str().unwrap().contains("127.0.0.1:47821/claude/status?"));
    }

    #[test]
    fn connecting_twice_changes_nothing() {
        let mut once = json!({ "model": "opus" });
        connect(&mut once, PORT);
        let mut twice = once.clone();
        connect(&mut twice, PORT);
        assert_eq!(once, twice);
    }

    #[test]
    fn other_hooks_and_a_status_line_of_their_own_stay() {
        let mut settings = json!({
            "statusLine": { "type": "command", "command": "my-status" },
            "hooks": {
                "Stop": [{ "hooks": [{ "type": "command", "command": GALLEON }] }],
                "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "tavola" }] }],
                "SubagentStop": [{ "hooks": [{ "type": "command", "command": "curl http://127.0.0.1:47821/claude/event" }] }]
            }
        });
        assert_eq!(connect(&mut settings, PORT), Some(StatusLine::Theirs));
        assert_eq!(commands(&settings, "Stop"), [GALLEON, BADA_EVENT]);
        assert_eq!(commands(&settings, "PreToolUse"), ["tavola", BADA_EVENT]);
        assert_eq!(settings["hooks"]["PreToolUse"][0]["matcher"], "Bash");
        assert!(settings["hooks"].get("SubagentStop").is_none(), "an old hook of ours is taken out");
        assert_eq!(settings["statusLine"]["command"], "my-status");
    }

    #[test]
    fn an_older_version_of_our_hooks_is_replaced_in_place() {
        let old = "curl -s -m 2 --data-binary @- http://127.0.0.1:47821/claude/event >/dev/null 2>&1 || true";
        let mut settings = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": old, "async": true }] }] } });
        connect(&mut settings, PORT);
        assert_eq!(commands(&settings, "Stop"), [BADA_EVENT]);
    }

    #[test]
    fn a_settings_file_that_is_not_an_object_is_left_alone() {
        assert_eq!(connect(&mut json!([]), PORT), None);
        assert_eq!(connect(&mut json!({ "hooks": [] }), PORT), None);
    }

    #[test]
    fn setup_backs_up_settings_once_and_installs_the_skill() {
        let temp = home();
        let dir = temp.path().join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "\u{feff}{ \"model\": \"opus\" }").unwrap();
        let first = claude(&dir, PORT).lines();
        assert!(first[0].starts_with("Marbles skill: installed"), "{first:?}");
        assert!(first[1].contains("settings.json.bak-smartdock1"), "{first:?}");
        assert_eq!(std::fs::read_to_string(dir.join("skills").join("marbles").join("SKILL.md")).unwrap(), SKILL);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(saved["model"], "opus");
        assert_eq!(commands(&saved, "Stop"), [BADA_EVENT]);
        let second = claude(&dir, PORT).lines();
        assert_eq!(second, ["Marbles skill: already up to date.", "Claude Code: already connected."]);
        assert!(!dir.join("settings.json.bak-smartdock2").exists());
    }

    #[test]
    fn setup_without_claude_code_says_so_and_writes_nothing() {
        let temp = home();
        let dir = temp.path().join(".claude");
        assert!(claude(&dir, PORT).lines()[0].starts_with("Claude Code isn't on this PC yet"));
        assert!(!dir.exists());
    }

    #[test]
    fn hooks_count_as_connected_only_when_every_one_for_this_port_is_there() {
        let mut settings = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": GALLEON }] }] } });
        assert!(!hooked(&settings, PORT));
        connect(&mut settings, PORT);
        assert!(hooked(&settings, PORT));
        assert!(!hooked(&settings, 47831), "hooks for another dock's port don't count");
        let mut without_ask = settings.clone();
        without_ask["hooks"]["PermissionRequest"].as_array_mut().unwrap().pop();
        assert!(!hooked(&without_ask, PORT));
        let mut without_stop = settings.clone();
        without_stop["hooks"].as_object_mut().unwrap().remove("Stop");
        assert!(!hooked(&without_stop, PORT));
    }

    #[test]
    fn an_older_version_of_our_hooks_counts_as_missing() {
        let old = "curl -s -m 2 --data-binary @- http://127.0.0.1:47821/claude/event >/dev/null 2>&1 || true";
        let mut settings = json!({});
        connect(&mut settings, PORT);
        for groups in settings["hooks"].as_object_mut().unwrap().values_mut() {
            for group in groups.as_array_mut().unwrap() {
                group["hooks"][0]["command"] = json!(old);
            }
        }
        assert!(!hooked(&settings, PORT));
    }

    #[test]
    fn settings_of_any_shape_never_count_as_connected() {
        for settings in [json!(null), json!([]), json!({ "hooks": [] }), json!({ "hooks": { "Stop": "curl" } })] {
            assert!(!hooked(&settings, PORT), "{settings}");
        }
    }

    #[test]
    fn hooks_are_missing_only_where_claude_code_is_installed() {
        let temp = home();
        let dir = temp.path().join(".claude");
        assert!(!missing(&dir, PORT), "no Claude Code, nothing to connect");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(missing(&dir, PORT), "Claude Code with no settings yet");
        std::fs::write(dir.join("settings.json"), "{ not json").unwrap();
        assert!(missing(&dir, PORT), "an unreadable file is offered too, so the card can say why it can't connect");
        std::fs::write(dir.join("settings.json"), "\u{feff}{ \"model\": \"opus\" }").unwrap();
        assert!(missing(&dir, PORT));
        claude(&dir, PORT);
        assert!(!missing(&dir, PORT));
    }

    #[test]
    fn a_failed_setup_says_why_and_leaves_the_settings_as_they_were() {
        let temp = home();
        let dir = temp.path().join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{ not json").unwrap();
        let Setup::Ran { hooks: Err(why), .. } = claude(&dir, PORT) else {
            panic!("an unreadable settings.json is not connected");
        };
        assert!(why.contains("left as it was"), "{why}");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), "{ not json");
        assert!(!dir.join("settings.json.bak-smartdock1").exists());
    }
}
