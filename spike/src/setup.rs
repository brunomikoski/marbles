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
const VARIABLES: [&str; 4] = ["CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_HOST_SESSION_ID", "CLAUDE_CODE_SESSION_ATTENDED", "CLAUDE_PID"];
const QUERY: &str =
    "entry={{CLAUDE_CODE_ENTRYPOINT}}&host={{CLAUDE_CODE_HOST_SESSION_ID}}&attended={{CLAUDE_CODE_SESSION_ATTENDED}}&pid={{CLAUDE_PID}}";
const ABSENT: &str = "Claude Code isn't on this PC yet. Install it, then run this setup again.";
const DESKTOP_CONFIG: &str = "claude_desktop_config.json";
const DESKTOP_SERVER: &str = "marbles";
const DESKTOP_PACKAGE: &str = "Claude_";
const DEFAULT_PORT: u16 = 47821;
const ANTIGRAVITY: &str = "marbles";
const ANTIGRAVITY_EVENTS: [&str; 6] = ["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "PostInvocation", "Stop"];
const ANTIGRAVITY_PRE_MATCHER: &str =
    "^(default_api:)?(ask_question|ask_user_question|notify_user|update_steps|update_focus|task_boundary|exit_plan_mode|invoke_subagent|swarm)$";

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
    unhooked(&dir.join("settings.json"), |settings| hooked(settings, port))
}

pub fn refresh_skill(dir: &Path, port: u16) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    if missing(dir, port) {
        return None;
    }
    Some(skill(dir))
}

pub fn desktop_data() -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from);
    desktop_data_in(env("APPDATA"), env("LOCALAPPDATA"))
}

fn desktop_data_in(appdata: Option<PathBuf>, local: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(store) = local.and_then(|local| store_data(&local.join("Packages"))) {
        return Some(store);
    }
    let roaming = appdata?.join("Claude");
    if !roaming.is_dir() {
        return None;
    }
    Some(roaming)
}

// The Microsoft Store build keeps a folder it created in the package's own copy of AppData, but writes in place to one that was there before it.
fn store_data(packages: &Path) -> Option<PathBuf> {
    std::fs::read_dir(packages)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(DESKTOP_PACKAGE))
        .map(|entry| entry.path().join("LocalCache").join("Roaming").join("Claude"))
        .find(|dir| dir.is_dir())
}

pub fn desktop_folder() -> Option<PathBuf> {
    let dir = desktop_data()?;
    if std::env::var_os("SMART_DOCK_PORT").is_none() {
        return Some(dir);
    }
    // A test dock or test run never writes its throwaway port into Claude Desktop's settings unless it asks to.
    std::env::var_os("SMART_DOCK_DESKTOP").map(|_| dir)
}

pub fn desktop_missing(dir: &Path, port: u16) -> bool {
    if !dir.is_dir() {
        return false;
    }
    unhooked(&dir.join(DESKTOP_CONFIG), |config| config["mcpServers"][DESKTOP_SERVER] == desktop_entry(port))
}

pub fn desktop(dir: &Path, port: u16) -> Result<Saved, String> {
    let (saved, _) = rewrite(dir, DESKTOP_CONFIG, "Claude Desktop", "Claude Desktop can't make marbles yet", |config| {
        let servers = config.as_object_mut()?.entry("mcpServers").or_insert_with(|| json!({})).as_object_mut()?;
        servers.insert(DESKTOP_SERVER.into(), desktop_entry(port));
        Some(())
    })?;
    Ok(saved)
}

fn desktop_entry(port: u16) -> Value {
    let cli = std::env::current_exe().map(|exe| exe.with_file_name("marbles-cli.exe")).unwrap_or_else(|_| "marbles-cli.exe".into());
    let mut entry = json!({ "command": cli.display().to_string(), "args": ["mcp"] });
    if port != DEFAULT_PORT {
        entry["env"] = json!({ "SMART_DOCK_PORT": port.to_string() });
    }
    entry
}

pub fn antigravity_folder() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".gemini").join("config"))
}

fn antigravity_cli_folder(dir: &Path) -> Option<PathBuf> {
    dir.parent().map(|parent| parent.join("antigravity-cli")).filter(|cli| cli.is_dir())
}

pub fn antigravity(dir: &Path, port: u16) -> Result<Saved, String> {
    let (hooks_saved, _) =
        rewrite(dir, "hooks.json", "Antigravity", "the Antigravity marble stays empty", |hooks| antigravity_connect(hooks, port))?;
    if let Some(cli) = antigravity_cli_folder(dir) {
        let (cli_saved, _) = rewrite(&cli, "settings.json", "Antigravity CLI", "the Antigravity marble stays empty", |settings| {
            antigravity_status_connect(settings, port)
        })?;
        if hooks_saved == Saved::Already {
            return Ok(cli_saved);
        }
    }
    Ok(hooks_saved)
}

pub fn antigravity_missing(dir: &Path, port: u16) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if unhooked(&dir.join("hooks.json"), |hooks| antigravity_hooked(hooks, port)) {
        return true;
    }
    let Some(cli) = antigravity_cli_folder(dir) else {
        return false;
    };
    unhooked(&cli.join("settings.json"), |settings| antigravity_status_ok(settings, port))
}

fn antigravity_status_command(port: u16) -> String {
    // Antigravity CLI disables statusLine after 30 consecutive non-zero exits; swallow dock-closed failures.
    format!("curl.exe -s --connect-timeout 1 -m 1 -H \"Expect:\" --data-binary @- \"http://127.0.0.1:{port}/antigravity/status\" 2>NUL & exit /b 0")
}

fn antigravity_status_line(port: u16) -> Value {
    json!({ "type": "command", "command": antigravity_status_command(port), "enabled": true })
}

fn antigravity_status_connect(settings: &mut Value, port: u16) -> Option<StatusLine> {
    let inbox = format!("127.0.0.1:{port}/antigravity/");
    let settings = settings.as_object_mut()?;
    let theirs = settings.get("statusLine").and_then(|line| line["command"].as_str()).is_some_and(|command| !command.contains(&inbox));
    if theirs {
        return Some(StatusLine::Theirs);
    }
    settings.insert("statusLine".into(), antigravity_status_line(port));
    Some(StatusLine::Ours)
}

fn antigravity_status_ok(settings: &Value, port: u16) -> bool {
    let Some(line) = settings.get("statusLine").filter(|value| !value.is_null()) else {
        return false;
    };
    let Some(command) = line["command"].as_str() else {
        return false;
    };
    let inbox = format!("127.0.0.1:{port}/antigravity/");
    if !command.contains(&inbox) {
        return true;
    }
    command == antigravity_status_command(port) && line["enabled"] != false
}

fn unhooked(file: &Path, hooked: impl Fn(&Value) -> bool) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return true;
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(settings) => !hooked(&settings),
        Err(_) => true,
    }
}

fn antigravity_hooked(hooks: &Value, port: u16) -> bool {
    let ours = &hooks[ANTIGRAVITY];
    if ours["enabled"] == false {
        return false;
    }
    ANTIGRAVITY_EVENTS.iter().all(|event| {
        let command = antigravity_command(event, port);
        match *event {
            "PreToolUse" => matches_tool_hook(&ours[*event], ANTIGRAVITY_PRE_MATCHER, &command),
            "PostToolUse" => matches_tool_hook(&ours[*event], "*", &command),
            _ => commands_of(&ours[*event]).any(|said| said == command),
        }
    })
}

fn matches_tool_hook(handlers: &Value, matcher: &str, command: &str) -> bool {
    handlers.as_array().into_iter().flatten().any(|group| {
        group["matcher"].as_str() == Some(matcher)
            && group["hooks"].as_array().into_iter().flatten().any(|hook| hook["command"].as_str() == Some(command))
    })
}

fn antigravity_connect(hooks: &mut Value, port: u16) -> Option<()> {
    let inbox = format!("127.0.0.1:{port}/antigravity/");
    let named = hooks.as_object_mut()?;
    named.retain(|_, spec| !only_ours(spec, &inbox));
    named.insert(ANTIGRAVITY.into(), antigravity_spec(port));
    Some(())
}

fn only_ours(spec: &Value, inbox: &str) -> bool {
    let said: Vec<&str> = spec.as_object().into_iter().flat_map(|events| events.values()).flat_map(commands_of).collect();
    if said.is_empty() {
        return false;
    }
    said.iter().all(|command| command.contains(inbox))
}

fn commands_of(handlers: &Value) -> impl Iterator<Item = &str> {
    let handlers = handlers.as_array().into_iter().flatten();
    let hooks = handlers.flat_map(|handler| handler["hooks"].as_array().map_or(std::slice::from_ref(handler), Vec::as_slice));
    hooks.filter_map(|hook| hook["command"].as_str())
}

fn antigravity_spec(port: u16) -> Value {
    let mut spec = serde_json::Map::new();
    for event in ANTIGRAVITY_EVENTS {
        let hook = json!({ "type": "command", "command": antigravity_command(event, port), "timeout": 5 });
        let handlers = match event {
            "PreToolUse" => json!([{ "matcher": ANTIGRAVITY_PRE_MATCHER, "hooks": [hook] }]),
            "PostToolUse" => json!([{ "matcher": "*", "hooks": [hook] }]),
            _ => json!([hook]),
        };
        spec.insert(event.into(), handlers);
    }
    Value::Object(spec)
}

fn antigravity_command(event: &str, port: u16) -> String {
    // Antigravity denies on {}, forces prompts over Auto mode on "ask", and auto-allows on "allow"; PreToolUse matches only UI/question tools.
    let answer = match event {
        "PreToolUse" => r#"{"decision":"allow"}"#,
        _ => "{}",
    };
    format!("curl.exe -s --connect-timeout 1 -m 1 -H \"Expect:\" --data-binary @- \"http://127.0.0.1:{port}/antigravity/event\" >NUL 2>NUL & echo {answer}")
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
    rewrite(dir, "settings.json", "Claude Code", "the Claude marble stays empty", |settings| connect(settings, port))
}

pub fn rewrite<T>(
    dir: &Path,
    name: &str,
    tool: &str,
    otherwise: &str,
    change: impl FnOnce(&mut Value) -> Option<T>,
) -> Result<(Saved, T), String> {
    let file = dir.join(name);
    let text = std::fs::read_to_string(&file).ok();
    let mut value: Value = match text.as_deref().map(|text| serde_json::from_str(text.trim_start_matches('\u{feff}'))) {
        None => json!({}),
        Some(Ok(value)) => value,
        Some(Err(_)) => return Err(format!("{tool}'s {name} couldn't be read, so it is left as it was and {otherwise}.")),
    };
    let original = value.clone();
    let Some(changed) = change(&mut value) else {
        return Err(format!("{tool}'s {name} has an unexpected shape, so it is left as it was and {otherwise}."));
    };
    let unsaved = |error: std::io::Error| format!("{tool}'s settings couldn't be saved to {}: {error}", file.display());
    let Some(before) = text else {
        save(&file, &value).map_err(unsaved)?;
        return Ok((Saved::Fresh, changed));
    };
    if original == value {
        return Ok((Saved::Already, changed));
    }
    let Some(backup) = (1..1000).map(|n| format!("{name}.bak-smartdock{n}")).find(|backup| !file.with_file_name(backup).exists()) else {
        return Err(format!("No free name was found for a backup of {tool}'s {name}, so it is left as it was."));
    };
    std::fs::write(file.with_file_name(&backup), &before).and_then(|_| save(&file, &value)).map_err(unsaved)?;
    Ok((Saved::Backed(backup), changed))
}

fn save(file: &Path, value: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value)? + "\n";
    let staged = file.with_extension("json.marbles");
    std::fs::write(&staged, text)?;
    std::fs::rename(&staged, file)
}

fn strip(hooks: &mut serde_json::Map<String, Value>, inbox: &str) -> Option<()> {
    for groups in hooks.values_mut() {
        let list = groups.as_array_mut()?;
        for group in list.iter_mut() {
            if let Some(commands) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                commands.retain(|hook| !hook["command"].as_str().is_some_and(|command| command.contains(inbox)));
            }
        }
        list.retain(|group| !group.get("hooks").and_then(Value::as_array).is_some_and(Vec::is_empty));
    }
    hooks.retain(|_, groups| groups.as_array().is_some_and(|list| !list.is_empty()));
    Some(())
}

fn drop_status_line(settings: &mut serde_json::Map<String, Value>, inbox: &str) {
    let ours = settings.get("statusLine").and_then(|line| line["command"].as_str()).is_some_and(|command| command.contains(inbox));
    if ours {
        settings.remove("statusLine");
    }
}

fn disconnect(settings: &mut Value, port: u16) -> Option<()> {
    let inbox = format!("127.0.0.1:{port}/claude/");
    let settings = settings.as_object_mut()?;
    if let Some(hooks) = settings.get_mut("hooks") {
        let before = hooks.clone();
        strip(hooks.as_object_mut()?, &inbox)?;
        if *hooks != before && hooks.as_object().is_some_and(serde_json::Map::is_empty) {
            settings.remove("hooks");
        }
    }
    drop_status_line(settings, &inbox);
    Some(())
}

fn undo(dir: &Path, name: &str, tool: &str, change: impl FnOnce(&mut Value) -> Option<()>) -> Result<Saved, String> {
    if !dir.join(name).is_file() {
        return Ok(Saved::Already);
    }
    rewrite(dir, name, tool, "Marbles stays connected to it", change).map(|(saved, _)| saved)
}

pub fn claude_disconnect(dir: &Path, port: u16) -> Result<(Saved, bool), String> {
    let saved = undo(dir, "settings.json", "Claude Code", |settings| disconnect(settings, port))?;
    let folder = dir.join("skills").join("marbles");
    let unskilled = std::fs::remove_file(folder.join("SKILL.md")).is_ok();
    let _ = std::fs::remove_dir(&folder);
    let _ = std::fs::remove_dir(dir.join("skills"));
    Ok((saved, unskilled))
}

pub fn desktop_disconnect(dir: &Path) -> Result<Saved, String> {
    undo(dir, DESKTOP_CONFIG, "Claude Desktop", |config| {
        let config = config.as_object_mut()?;
        let Some(servers) = config.get_mut("mcpServers").and_then(Value::as_object_mut) else {
            return Some(());
        };
        let ours = servers.get(DESKTOP_SERVER).is_some_and(|entry| {
            entry["args"] == json!(["mcp"]) && entry["command"].as_str().is_some_and(|command| command.ends_with("marbles-cli.exe"))
        });
        if !ours {
            return Some(());
        }
        servers.remove(DESKTOP_SERVER);
        if servers.is_empty() {
            config.remove("mcpServers");
        }
        Some(())
    })
}

pub fn antigravity_disconnect(dir: &Path, port: u16) -> Result<Saved, String> {
    let inbox = format!("127.0.0.1:{port}/antigravity/");
    let hooks_saved = undo(dir, "hooks.json", "Antigravity", |hooks| {
        hooks.as_object_mut()?.retain(|_, spec| !only_ours(spec, &inbox));
        Some(())
    })?;
    let Some(cli) = antigravity_cli_folder(dir) else {
        return Ok(hooks_saved);
    };
    let cli_saved = undo(&cli, "settings.json", "Antigravity CLI", |settings| {
        drop_status_line(settings.as_object_mut()?, &inbox);
        Some(())
    })?;
    if hooks_saved == Saved::Already {
        return Ok(cli_saved);
    }
    Ok(hooks_saved)
}

pub fn disconnect_all(port: u16) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(dir) = folder().filter(|dir| dir.is_dir()) {
        lines.push(match claude_disconnect(&dir, port) {
            Err(why) => why,
            Ok((saved, true)) => undone("Claude Code", saved, " The Marbles skill is removed."),
            Ok((saved, false)) => undone("Claude Code", saved, ""),
        });
    }
    if let Some(dir) = desktop_folder() {
        lines.push(desktop_disconnect(&dir).map_or_else(|why| why, |saved| undone("Claude Desktop", saved, "")));
    }
    if let Some(dir) = antigravity_folder().filter(|dir| dir.is_dir()) {
        lines.push(antigravity_disconnect(&dir, port).map_or_else(|why| why, |saved| undone("Antigravity", saved, "")));
    }
    lines
}

fn undone(tool: &str, saved: Saved, more: &str) -> String {
    match saved {
        Saved::Already if more.is_empty() => format!("{tool}: nothing of Marbles' was left to remove."),
        Saved::Already => format!("{tool}:{more}"),
        Saved::Fresh => format!("{tool}: disconnected.{more}"),
        Saved::Backed(backup) => format!("{tool}: disconnected. Its settings from before are saved as {backup}.{more}"),
    }
}

pub fn connect(settings: &mut Value, port: u16) -> Option<StatusLine> {
    let inbox = format!("127.0.0.1:{port}/claude/");
    let settings = settings.as_object_mut()?;
    let hooks = settings.entry("hooks").or_insert_with(|| json!({})).as_object_mut()?;
    strip(hooks, &inbox)?;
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

// Claude Code runs these in Git Bash, or in PowerShell where Git Bash is missing. One command works in both:
// curl reads the variables itself, and single quotes, `-o NUL` and `exit 0` mean the same in either shell.
fn post(port: u16, route: &str, seconds: u32, output: &str) -> String {
    let variables: String = VARIABLES.iter().map(|name| format!(" --variable '%{name}='")).collect();
    format!(
        "curl.exe -s{output} -m {seconds}{variables} --expand-url 'http://127.0.0.1:{port}/claude/{route}?{QUERY}' --data-binary '@-'; exit 0"
    )
}

fn event_hook(port: u16) -> Value {
    json!({ "type": "command", "command": post(port, "event", 2, " -o NUL"), "async": true, "timeout": 5 })
}

fn ask_hook(port: u16) -> Value {
    json!({ "type": "command", "command": post(port, "ask", 590, ""), "timeout": 600 })
}

fn status_line(port: u16) -> Value {
    json!({ "type": "command", "command": post(port, "status", 1, "") })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT: u16 = 47821;
    const BADA_EVENT: &str = "curl.exe -s -o NUL -m 2 --variable '%CLAUDE_CODE_ENTRYPOINT=' --variable '%CLAUDE_CODE_HOST_SESSION_ID=' --variable '%CLAUDE_CODE_SESSION_ATTENDED=' --variable '%CLAUDE_PID=' --expand-url 'http://127.0.0.1:47821/claude/event?entry={{CLAUDE_CODE_ENTRYPOINT}}&host={{CLAUDE_CODE_HOST_SESSION_ID}}&attended={{CLAUDE_CODE_SESSION_ATTENDED}}&pid={{CLAUDE_PID}}' --data-binary '@-'; exit 0";
    const BADA_ASK: &str = "curl.exe -s -m 590 --variable '%CLAUDE_CODE_ENTRYPOINT=' --variable '%CLAUDE_CODE_HOST_SESSION_ID=' --variable '%CLAUDE_CODE_SESSION_ATTENDED=' --variable '%CLAUDE_PID=' --expand-url 'http://127.0.0.1:47821/claude/ask?entry={{CLAUDE_CODE_ENTRYPOINT}}&host={{CLAUDE_CODE_HOST_SESSION_ID}}&attended={{CLAUDE_CODE_SESSION_ATTENDED}}&pid={{CLAUDE_PID}}' --data-binary '@-'; exit 0";
    const POSIX_EVENT: &str = "curl -s -m 2 --data-binary @- \"http://127.0.0.1:47821/claude/event?entry=$CLAUDE_CODE_ENTRYPOINT&host=$CLAUDE_CODE_HOST_SESSION_ID&attended=$CLAUDE_CODE_SESSION_ATTENDED&pid=$CLAUDE_PID\" >/dev/null 2>&1 || true";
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
        for old in [old, POSIX_EVENT] {
            let mut settings = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": old, "async": true }] }] } });
            connect(&mut settings, PORT);
            assert_eq!(commands(&settings, "Stop"), [BADA_EVENT], "{old}");
        }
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
        for old in [old, POSIX_EVENT] {
            let mut settings = json!({});
            connect(&mut settings, PORT);
            for groups in settings["hooks"].as_object_mut().unwrap().values_mut() {
                for group in groups.as_array_mut().unwrap() {
                    group["hooks"][0]["command"] = json!(old);
                }
            }
            assert!(!hooked(&settings, PORT), "{old}");
        }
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
    fn a_connected_claude_code_gets_a_missing_or_stale_skill_and_its_settings_stay_as_they_were() {
        let temp = home();
        let dir = temp.path().join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = json!({ "model": "opus" });
        connect(&mut settings, PORT);
        let text = serde_json::to_string(&settings).unwrap();
        std::fs::write(dir.join("settings.json"), &text).unwrap();
        let file = dir.join("skills").join("marbles").join("SKILL.md");
        let installed = refresh_skill(&dir, PORT).unwrap();
        assert!(installed.starts_with("Marbles skill: installed"), "{installed}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), SKILL);
        std::fs::write(&file, "an older skill").unwrap();
        let updated = refresh_skill(&dir, PORT).unwrap();
        assert!(updated.starts_with("Marbles skill: updated"), "{updated}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), SKILL);
        let kept = refresh_skill(&dir, PORT).unwrap();
        assert!(kept.starts_with("Marbles skill: already up to date"), "{kept}");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), text);
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["settings.json", "skills"], "no backup and nothing else is written");
    }

    #[test]
    fn the_skill_waits_for_the_connect_click_where_claude_code_is_not_connected() {
        let temp = home();
        let dir = temp.path().join(".claude");
        assert_eq!(refresh_skill(&dir, PORT), None);
        assert!(!dir.exists(), "no Claude Code, no folder made for it");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{ \"model\": \"opus\" }").unwrap();
        assert_eq!(refresh_skill(&dir, PORT), None);
        let mut other = json!({});
        connect(&mut other, 47831);
        std::fs::write(dir.join("settings.json"), other.to_string()).unwrap();
        assert_eq!(refresh_skill(&dir, PORT), None, "hooks for another dock's port don't count");
        assert!(!dir.join("skills").exists());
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

    const AGY_EVENT: &str =
        "curl.exe -s --connect-timeout 1 -m 1 -H \"Expect:\" --data-binary @- \"http://127.0.0.1:47821/antigravity/event\" >NUL 2>NUL & echo {}";
    const AGY_PRE: &str = "curl.exe -s --connect-timeout 1 -m 1 -H \"Expect:\" --data-binary @- \"http://127.0.0.1:47821/antigravity/event\" >NUL 2>NUL & echo {\"decision\":\"allow\"}";
    const AGY_ASK: &str = "curl.exe -s --connect-timeout 1 -m 1 -H \"Expect:\" --data-binary @- \"http://127.0.0.1:47821/antigravity/event\" >NUL 2>NUL & echo {\"decision\":\"ask\"}";

    fn antigravity_commands(hooks: &Value, name: &str, event: &str) -> Vec<String> {
        commands_of(&hooks[name][event]).map(str::to_string).collect()
    }

    #[test]
    fn a_fresh_antigravity_gets_every_event_under_one_name_and_never_decides_a_tool_for_the_user() {
        let mut hooks = json!({});
        assert_eq!(antigravity_connect(&mut hooks, PORT), Some(()));
        assert_eq!(hooks.as_object().unwrap().keys().collect::<Vec<_>>(), [ANTIGRAVITY]);
        for event in ANTIGRAVITY_EVENTS {
            let expected = match event {
                "PreToolUse" => AGY_PRE,
                _ => AGY_EVENT,
            };
            assert_eq!(antigravity_commands(&hooks, ANTIGRAVITY, event), [expected], "{event}");
        }
        assert_eq!(hooks[ANTIGRAVITY]["PreToolUse"][0]["matcher"], ANTIGRAVITY_PRE_MATCHER);
        assert_eq!(hooks[ANTIGRAVITY]["PostToolUse"][0]["matcher"], "*");
        assert!(hooks[ANTIGRAVITY]["Stop"][0]["matcher"].is_null(), "lifecycle events take handlers directly");
        assert!(antigravity_hooked(&hooks, PORT));
    }

    #[test]
    fn connecting_antigravity_twice_changes_nothing() {
        let mut once = json!({ "lint-checker": { "PostToolUse": [{ "matcher": "run_command", "hooks": [{ "command": "./lint.sh" }] }] } });
        antigravity_connect(&mut once, PORT);
        let mut twice = once.clone();
        antigravity_connect(&mut twice, PORT);
        assert_eq!(once, twice);
    }

    #[test]
    fn other_antigravity_hooks_stay_and_an_old_one_of_ours_that_approved_every_tool_goes() {
        let mut hooks = json!({
            "smart-dock": {
                "Stop": [{ "type": "command", "command": AGY_EVENT, "timeout": 5 }],
                "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": AGY_ASK, "timeout": 5 }] }]
            },
            "lint-checker": { "PostToolUse": [{ "matcher": "run_command", "hooks": [{ "command": "./lint.sh" }] }] },
            "test-dock": { "Stop": [{ "command": "curl.exe --data-binary @- http://127.0.0.1:47831/antigravity/event & echo {}" }] },
            "mixed": { "Stop": [{ "command": AGY_EVENT }, { "command": "notify.cmd" }] }
        });
        antigravity_connect(&mut hooks, PORT);
        assert!(hooks.get("smart-dock").is_none(), "an old hook of ours is taken out");
        assert_eq!(antigravity_commands(&hooks, "lint-checker", "PostToolUse"), ["./lint.sh"]);
        assert_eq!(hooks["test-dock"]["Stop"].as_array().map(Vec::len), Some(1), "another dock's port is not ours");
        assert_eq!(antigravity_commands(&hooks, "mixed", "Stop"), [AGY_EVENT, "notify.cmd"], "a hook of the user's own is never cut");
        assert_ne!(hooks[ANTIGRAVITY]["PreToolUse"][0]["matcher"], "*");
        let every: Vec<&str> =
            hooks.as_object().unwrap().values().flat_map(|spec| spec.as_object().unwrap().values()).flat_map(commands_of).collect();
        assert!(!every.contains(&AGY_ASK), "no hook of ours forces prompts over Auto mode");
    }

    #[test]
    fn antigravity_counts_as_connected_only_with_every_event_of_ours_turned_on() {
        let old = json!({ "smart-dock": { "Stop": [{ "command": AGY_EVENT }], "PreToolUse": [{ "matcher": "*", "hooks": [{ "command": AGY_PRE }] }] } });
        assert!(!antigravity_hooked(&old, PORT), "the hand-written hooks that matched every tool count as missing");
        let old_ask = json!({
            "marbles": {
                "SessionStart": [{ "command": AGY_EVENT }],
                "PreInvocation": [{ "command": AGY_EVENT }],
                "PreToolUse": [{ "matcher": "*", "hooks": [{ "command": AGY_ASK }] }],
                "PostToolUse": [{ "matcher": "*", "hooks": [{ "command": AGY_EVENT }] }],
                "PostInvocation": [{ "command": AGY_EVENT }],
                "Stop": [{ "command": AGY_EVENT }]
            }
        });
        assert!(!antigravity_hooked(&old_ask, PORT), "old PreToolUse matcher * / ask hooks count as missing");
        for hooks in [json!(null), json!([]), json!({}), json!({ "marbles": [] })] {
            assert!(!antigravity_hooked(&hooks, PORT), "{hooks}");
        }
        let mut hooks = json!({});
        antigravity_connect(&mut hooks, PORT);
        assert!(!antigravity_hooked(&hooks, 47831), "hooks for another dock's port don't count");
        let mut off = hooks.clone();
        off[ANTIGRAVITY]["enabled"] = json!(false);
        assert!(!antigravity_hooked(&off, PORT), "a hook turned off in Antigravity hears nothing");
        let mut without_stop = hooks.clone();
        without_stop[ANTIGRAVITY].as_object_mut().unwrap().remove("Stop");
        assert!(!antigravity_hooked(&without_stop, PORT));
        antigravity_connect(&mut off, PORT);
        assert!(antigravity_hooked(&off, PORT), "connecting turns it back on");
    }

    #[test]
    fn antigravity_setup_backs_up_once_and_leaves_a_file_it_cannot_read_as_it_was() {
        let temp = home();
        let dir = temp.path().join(".gemini").join("config");
        assert!(!antigravity_missing(&dir, PORT), "no Antigravity, nothing to connect");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(antigravity_missing(&dir, PORT), "Antigravity with no hooks yet");
        let mine = "\u{feff}{ \"lint-checker\": { \"Stop\": [{ \"command\": \"./lint.sh\" }] } }";
        std::fs::write(dir.join("hooks.json"), mine).unwrap();
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Backed("hooks.json.bak-smartdock1".into())));
        assert_eq!(std::fs::read_to_string(dir.join("hooks.json.bak-smartdock1")).unwrap(), mine);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("hooks.json")).unwrap()).unwrap();
        assert_eq!(antigravity_commands(&saved, "lint-checker", "Stop"), ["./lint.sh"]);
        assert!(!antigravity_missing(&dir, PORT));
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Already));
        assert!(!dir.join("hooks.json.bak-smartdock2").exists());
        std::fs::remove_file(dir.join("hooks.json")).unwrap();
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Fresh));
        for broken in ["{ not json", "[]"] {
            std::fs::write(dir.join("hooks.json"), broken).unwrap();
            let why = antigravity(&dir, PORT).unwrap_err();
            assert!(why.contains("left as it was"), "{why}");
            assert_eq!(std::fs::read_to_string(dir.join("hooks.json")).unwrap(), broken);
            assert!(!dir.join("hooks.json.bak-smartdock2").exists());
        }
    }

    #[test]
    fn antigravity_connects_cli_status_line_when_cli_folder_exists_and_keeps_user_status_line() {
        let temp = home();
        let dir = temp.path().join(".gemini").join("config");
        let cli = temp.path().join(".gemini").join("antigravity-cli");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&cli).unwrap();
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Fresh));
        assert!(!antigravity_missing(&dir, PORT));

        let settings: Value = serde_json::from_str(&std::fs::read_to_string(cli.join("settings.json")).unwrap()).unwrap();
        let command = settings["statusLine"]["command"].as_str().unwrap();
        assert!(command.contains("127.0.0.1:47821/antigravity/status"), "{command}");
        assert!(command.ends_with("2>NUL & exit /b 0"), "{command}");
        assert_eq!(settings["statusLine"]["enabled"], true);
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Already));

        let mut disabled = settings.clone();
        disabled["statusLine"]["enabled"] = json!(false);
        std::fs::write(cli.join("settings.json"), disabled.to_string()).unwrap();
        assert!(antigravity_missing(&dir, PORT));
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Backed("settings.json.bak-smartdock1".into())));
        assert!(!antigravity_missing(&dir, PORT));

        std::fs::write(cli.join("settings.json"), r#"{"statusLine":{"command":"my-status"}}"#).unwrap();
        assert!(!antigravity_missing(&dir, PORT), "a user's own statusLine counts as connected");
        assert_eq!(antigravity(&dir, PORT), Ok(Saved::Already));
    }

    #[test]
    fn claude_desktop_gets_the_marbles_server_and_keeps_its_own() {
        let temp = home();
        assert!(!desktop_missing(&temp.path().join("Claude"), PORT), "no Claude Desktop, nothing to connect");
        let dir = temp.path().join("Claude");
        std::fs::create_dir(&dir).unwrap();
        assert!(desktop_missing(&dir, PORT), "a Claude Desktop that never saved its settings is not connected yet");
        let theirs = json!({ "mcpServers": { "tavily": { "command": "npx" } }, "preferences": { "sidebarMode": "chat" } });
        std::fs::write(dir.join(DESKTOP_CONFIG), theirs.to_string()).unwrap();
        assert_eq!(desktop(&dir, PORT), Ok(Saved::Backed(format!("{DESKTOP_CONFIG}.bak-smartdock1"))));
        assert!(!desktop_missing(&dir, PORT));
        let config: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(DESKTOP_CONFIG)).unwrap()).unwrap();
        assert_eq!(config["mcpServers"]["tavily"], theirs["mcpServers"]["tavily"]);
        assert_eq!(config["preferences"], theirs["preferences"]);
        assert_eq!(config["mcpServers"][DESKTOP_SERVER]["args"], json!(["mcp"]));
        assert!(config["mcpServers"][DESKTOP_SERVER]["command"].as_str().unwrap().ends_with("marbles-cli.exe"));
        assert!(config["mcpServers"][DESKTOP_SERVER].get("env").is_none(), "the real dock's port needs no setting");
        assert_eq!(desktop(&dir, PORT), Ok(Saved::Already));
        assert!(desktop_missing(&dir, 47831), "a dock on another port is not connected yet");
        desktop(&dir, 47831).unwrap();
        let config: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(DESKTOP_CONFIG)).unwrap()).unwrap();
        assert_eq!(config["mcpServers"][DESKTOP_SERVER]["env"], json!({ "SMART_DOCK_PORT": "47831" }));
    }

    fn saved(file: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    #[test]
    fn disconnecting_claude_code_takes_out_only_what_marbles_added() {
        let temp = home();
        let dir = temp.path().join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        let theirs = json!({ "model": "opus", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": GALLEON }] }] } });
        std::fs::write(dir.join("settings.json"), theirs.to_string()).unwrap();
        claude(&dir, PORT);
        assert!(!missing(&dir, PORT));
        assert_eq!(claude_disconnect(&dir, PORT), Ok((Saved::Backed("settings.json.bak-smartdock2".into()), true)));
        assert_eq!(saved(&dir.join("settings.json")), theirs, "the settings are as they were before Marbles connected");
        assert!(!dir.join("skills").join("marbles").exists(), "the skill goes too");
        assert!(missing(&dir, PORT));
        assert_eq!(claude_disconnect(&dir, PORT), Ok((Saved::Already, false)), "a second disconnect changes nothing");
    }

    #[test]
    fn disconnecting_claude_code_keeps_a_status_line_of_their_own_and_writes_nothing_it_does_not_need() {
        let temp = home();
        let dir = temp.path().join(".claude");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(claude_disconnect(&dir, PORT), Ok((Saved::Already, false)));
        assert!(!dir.join("settings.json").exists(), "nothing to undo writes no file");
        let theirs = json!({ "statusLine": { "type": "command", "command": "my-status" }, "hooks": {} });
        std::fs::write(dir.join("settings.json"), theirs.to_string()).unwrap();
        assert_eq!(claude_disconnect(&dir, PORT), Ok((Saved::Already, false)), "an empty hooks list of their own stays");
        claude(&dir, PORT);
        claude_disconnect(&dir, PORT).unwrap();
        assert_eq!(saved(&dir.join("settings.json"))["statusLine"], theirs["statusLine"]);
        std::fs::write(dir.join("settings.json"), "{ broken").unwrap();
        let failed = claude_disconnect(&dir, PORT).unwrap_err();
        assert!(failed.contains("left as it was"), "{failed}");
    }

    #[test]
    fn disconnecting_claude_desktop_takes_out_the_marbles_server_and_keeps_its_own() {
        let temp = home();
        let dir = temp.path().join("Claude");
        std::fs::create_dir(&dir).unwrap();
        let theirs = json!({ "mcpServers": { "tavily": { "command": "npx" } }, "preferences": { "sidebarMode": "chat" } });
        std::fs::write(dir.join(DESKTOP_CONFIG), theirs.to_string()).unwrap();
        desktop(&dir, PORT).unwrap();
        assert_eq!(desktop_disconnect(&dir), Ok(Saved::Backed(format!("{DESKTOP_CONFIG}.bak-smartdock2"))));
        assert_eq!(saved(&dir.join(DESKTOP_CONFIG)), theirs);
        assert!(desktop_missing(&dir, PORT));
        assert_eq!(desktop_disconnect(&dir), Ok(Saved::Already));

        let alone = json!({ "preferences": {} });
        std::fs::write(dir.join(DESKTOP_CONFIG), alone.to_string()).unwrap();
        desktop(&dir, 47831).unwrap();
        desktop_disconnect(&dir).unwrap();
        assert_eq!(saved(&dir.join(DESKTOP_CONFIG)), alone, "the server list Marbles started goes with it, whatever its port");

        let other = json!({ "mcpServers": { "marbles": { "command": "node", "args": ["server.js"] } } });
        std::fs::write(dir.join(DESKTOP_CONFIG), other.to_string()).unwrap();
        assert_eq!(desktop_disconnect(&dir), Ok(Saved::Already), "another server that happens to be named marbles stays");
    }

    #[test]
    fn disconnecting_antigravity_takes_out_its_hooks_and_status_line_and_keeps_theirs() {
        let temp = home();
        let dir = temp.path().join(".gemini").join("config");
        let cli = temp.path().join(".gemini").join("antigravity-cli");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&cli).unwrap();
        let theirs = json!({ "tavola": { "Stop": [{ "type": "command", "command": "tavola" }] } });
        std::fs::write(dir.join("hooks.json"), theirs.to_string()).unwrap();
        antigravity(&dir, PORT).unwrap();
        assert!(!antigravity_missing(&dir, PORT));
        assert_eq!(antigravity_disconnect(&dir, PORT), Ok(Saved::Backed("hooks.json.bak-smartdock2".into())));
        assert_eq!(saved(&dir.join("hooks.json")), theirs);
        assert_eq!(saved(&cli.join("settings.json")), json!({}));
        assert!(antigravity_missing(&dir, PORT));
        assert_eq!(antigravity_disconnect(&dir, PORT), Ok(Saved::Already));
        std::fs::write(cli.join("settings.json"), r#"{"statusLine":{"command":"my-status"}}"#).unwrap();
        assert_eq!(antigravity_disconnect(&dir, PORT), Ok(Saved::Already), "a status line of their own stays");
    }

    #[test]
    fn claude_desktop_from_the_store_is_found_in_its_package() {
        let temp = home();
        let appdata = temp.path().join("Roaming");
        let local = temp.path().join("Local");
        let packages = local.join("Packages");
        std::fs::create_dir_all(packages.join("Claude-3p_x1").join("LocalCache").join("Roaming").join("Claude")).unwrap();
        assert_eq!(desktop_data_in(Some(appdata.clone()), Some(local.clone())), None, "no Claude Desktop, nothing found");

        std::fs::create_dir_all(appdata.join("Claude")).unwrap();
        assert_eq!(desktop_data_in(Some(appdata.clone()), Some(local.clone())), Some(appdata.join("Claude")));

        let store = packages.join("Claude_pzs8sxrjxfjjc").join("LocalCache").join("Roaming").join("Claude");
        std::fs::create_dir_all(&store).unwrap();
        assert_eq!(desktop_data_in(Some(appdata.clone()), Some(local.clone())), Some(store.clone()), "the Store's own copy wins");
        assert_eq!(desktop_data_in(None, Some(local)), Some(store));
    }

    #[test]
    fn an_unreadable_claude_desktop_config_is_left_alone_and_still_offered() {
        let temp = home();
        std::fs::write(temp.path().join(DESKTOP_CONFIG), "{ broken").unwrap();
        assert!(desktop_missing(temp.path(), PORT));
        let failed = desktop(temp.path(), PORT).unwrap_err();
        assert!(failed.contains("left as it was"), "{failed}");
        assert_eq!(std::fs::read_to_string(temp.path().join(DESKTOP_CONFIG)).unwrap(), "{ broken");
    }
}
