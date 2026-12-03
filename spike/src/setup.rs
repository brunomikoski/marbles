use std::path::Path;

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

#[derive(Debug, PartialEq, Eq)]
pub enum StatusLine {
    Ours,
    Theirs,
}

pub fn claude(home: &Path, port: u16) -> Vec<String> {
    let dir = home.join(".claude");
    if !dir.is_dir() {
        return vec!["Claude Code isn't on this PC yet. Install it, then run this setup again.".into()];
    }
    vec![skill(&dir), settings(&dir, port)]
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

fn settings(dir: &Path, port: u16) -> String {
    let file = dir.join("settings.json");
    let text = std::fs::read_to_string(&file).ok();
    let mut value: Value = match text.as_deref().map(|text| serde_json::from_str(text.trim_start_matches('\u{feff}'))) {
        None => json!({}),
        Some(Ok(value)) => value,
        Some(Err(_)) => {
            return "Claude Code: couldn't read its settings.json, so it is left as it was and the Claude marble stays empty.".into()
        }
    };
    let original = value.clone();
    let Some(status) = connect(&mut value, port) else {
        return "Claude Code: its settings.json has an unexpected shape, so it is left as it was and the Claude marble stays empty.".into();
    };
    let limits = match status {
        StatusLine::Ours => "",
        StatusLine::Theirs => " Your own status line stays, so the Claude marble can't show your usage limits.",
    };
    let Some(before) = text else {
        if let Err(error) = save(&file, &value) {
            return format!("Claude Code: couldn't save {}: {error}", file.display());
        }
        return format!("Claude Code: connected, so the Claude marble follows your sessions.{limits}");
    };
    if original == value {
        return format!("Claude Code: already connected.{limits}");
    }
    let Some(backup) = (1..1000).map(|n| format!("settings.json.bak-smartdock{n}")).find(|name| !file.with_file_name(name).exists()) else {
        return "Claude Code: found no free name for a backup of settings.json, so it is left as it was.".into();
    };
    if let Err(error) = std::fs::write(file.with_file_name(&backup), &before).and_then(|_| save(&file, &value)) {
        return format!("Claude Code: couldn't save {}: {error}", file.display());
    }
    format!("Claude Code: connected, so the Claude marble follows your sessions. Your old settings are saved as {backup}.{limits}")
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

    fn home(name: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("marbles-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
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
        let home = home("files");
        let dir = home.join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "\u{feff}{ \"model\": \"opus\" }").unwrap();
        let first = claude(&home, PORT);
        assert!(first[0].starts_with("Marbles skill: installed"), "{first:?}");
        assert!(first[1].contains("settings.json.bak-smartdock1"), "{first:?}");
        assert_eq!(std::fs::read_to_string(dir.join("skills").join("marbles").join("SKILL.md")).unwrap(), SKILL);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(saved["model"], "opus");
        assert_eq!(commands(&saved, "Stop"), [BADA_EVENT]);
        let second = claude(&home, PORT);
        assert_eq!(second, ["Marbles skill: already up to date.", "Claude Code: already connected."]);
        assert!(!dir.join("settings.json.bak-smartdock2").exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn setup_without_claude_code_says_so_and_writes_nothing() {
        let home = home("none");
        assert!(claude(&home, PORT)[0].starts_with("Claude Code isn't on this PC yet"));
        assert!(!home.join(".claude").exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
