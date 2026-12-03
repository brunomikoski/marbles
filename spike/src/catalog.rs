use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};

use crate::inbox;
use crate::integrations::custom;
use crate::status::Integration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Verified,
    Package,
    Custom,
    Developer,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CatalogEntry {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub category: String,
    pub origin: Origin,
    pub detected: bool,
    pub running: bool,
    pub shown: bool,
    pub enabled: bool,
    pub has_settings: bool,
}

pub fn category_of(id: &str) -> &'static str {
    match id {
        "claude" | "antigravity" | "codex" => "AI & Agents",
        "clocks" | "calendar" => "Productivity",
        "markets" => "Finance",
        "media" => "Media",
        "demo" | "sim" => "Developer",
        _ if id.starts_with("island/") => "Custom & Packages",
        _ => "Other",
    }
}

pub fn origin_of(id: &str, packages: &[String]) -> Origin {
    match id {
        "claude" | "antigravity" | "codex" | "clocks" | "calendar" | "markets" | "media" => Origin::Verified,
        "demo" | "sim" => Origin::Developer,
        _ if packages.iter().any(|p| p == id) => Origin::Package,
        _ => Origin::Custom,
    }
}

pub fn detect_installed(running: impl Fn(&str) -> bool) -> Vec<String> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from);
    detect_with(env("USERPROFILE"), env("APPDATA"), env("LOCALAPPDATA"), |p| p.exists(), running)
}

pub fn detect_with(
    home: Option<PathBuf>,
    appdata: Option<PathBuf>,
    local: Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    running: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut found = Vec::new();
    let has = |base: &Option<PathBuf>, tail: &[&str]| {
        let Some(mut path) = base.clone() else {
            return false;
        };
        for part in tail {
            path.push(part);
        }
        exists(&path)
    };
    let claude = running("claude.exe") || has(&appdata, &["Claude"]) || has(&local, &["AnthropicClaude"]) || has(&home, &[".claude"]);
    if claude {
        found.push("claude".to_string());
    }
    let antigravity = running("antigravity.exe")
        || has(&home, &[".gemini", "antigravity"])
        || has(&appdata, &["Antigravity"])
        || has(&local, &["Programs", "Antigravity"]);
    if antigravity {
        found.push("antigravity".to_string());
    }
    if running("codex.exe") || has(&home, &[".codex", "sessions"]) {
        found.push("codex".to_string());
    }
    found
}

pub fn auto_setup(detected: &[String], lanes: &mut Vec<Vec<String>>) -> Vec<String> {
    let mut added = Vec::new();
    for id in detected {
        let present = lanes.iter().any(|lane| lane.iter().any(|member| member == id));
        if present {
            continue;
        }
        lanes.push(vec![id.clone()]);
        added.push(id.clone());
    }
    added
}

const PACKAGE_ONLY: [&str; 3] = ["id", "version", "author"];

pub fn packages_dir() -> Option<PathBuf> {
    let folder = match std::env::var("SMART_DOCK_PORT") {
        Ok(port) => format!("marbles.{port}.packages"),
        Err(_) => "packages".to_string(),
    };
    crate::update::home().map(|dir| dir.join(folder))
}

pub fn load_packages(sources: &mut Vec<Box<dyn Integration>>, now: Instant) -> Vec<String> {
    let Some(dir) = packages_dir() else {
        return Vec::new();
    };
    load_packages_from(&dir, sources, now)
}

pub fn load_packages_from(dir: &Path, sources: &mut Vec<Box<dyn Integration>>, now: Instant) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
            note!("package {}: unreadable JSON", path.display());
            continue;
        };
        let Some((id, body)) = manifest_payload(&manifest) else {
            note!("package {}: missing id or body", path.display());
            continue;
        };
        let (reply, rx) = inbox::capture();
        custom::deliver(sources, &id, body.to_string().as_bytes(), reply, now);
        let outcome = rx.recv().unwrap_or_default();
        if outcome == "ok" {
            let full_id = format!("island/{id}");
            note!("package loaded: {full_id}");
            loaded.push(full_id);
        } else {
            note!("package {} refused: {outcome}", path.display());
        }
    }
    loaded
}

fn manifest_payload(manifest: &Value) -> Option<(String, Value)> {
    let map = manifest.as_object()?;
    let id = map.get("id")?.as_str()?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    let mut body = map.clone();
    for key in PACKAGE_ONLY {
        body.remove(key);
    }
    if !body.contains_key("kind") {
        body.insert("kind".to_string(), json!("widget"));
    }
    Some((id, Value::Object(body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_finds_installed_and_running_known_apps() {
        let home = Some(PathBuf::from("C:/Users/dev"));
        let appdata = Some(PathBuf::from("C:/Users/dev/AppData/Roaming"));
        let local = Some(PathBuf::from("C:/Users/dev/AppData/Local"));
        let found =
            detect_with(home.clone(), appdata.clone(), local.clone(), |p| p.ends_with(".claude") || p.ends_with("antigravity"), |_| false);
        assert_eq!(found, ["claude", "antigravity"]);

        let none = detect_with(home.clone(), appdata.clone(), local.clone(), |_| false, |_| false);
        assert!(none.is_empty());

        let running_only = detect_with(home, appdata, local, |_| false, |exe| exe == "antigravity.exe");
        assert_eq!(running_only, ["antigravity"]);
    }

    #[test]
    fn auto_setup_adds_detected_integrations_without_duplicates() {
        let mut lanes = vec![vec!["claude".to_string()]];
        let added = auto_setup(&["claude".into(), "antigravity".into()], &mut lanes);
        assert_eq!(added, ["antigravity"]);
        assert_eq!(lanes, vec![vec!["claude"], vec!["antigravity"]]);
    }

    #[test]
    fn manifest_loads_package_into_sources_with_fields() {
        let dir = std::env::temp_dir().join(format!("smart-dock-pkg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pkg = json!({
            "id": "focus-timer",
            "title": "Focus Timer",
            "summary": "Pomodoro timer in your taskbar",
            "version": "1.0.0",
            "author": "Test",
            "kind": "widget",
            "icon": "M2 2H22V22H2Z",
            "parts": [["glyph", "icon"], ["detail", "Focus"], ["title", "25:00"]],
            "tiles": [{ "key": "today", "label": "Today", "value": "4 rounds" }],
            "fields": [{ "key": "sound", "label": "Play chime", "kind": "toggle", "default": true }]
        });
        std::fs::write(dir.join("focus-timer.json"), pkg.to_string()).unwrap();
        let typo = json!({ "id": "typo", "kind": "widget", "parts": [["glyph", "clock"]], "colour": "#ff0000" });
        std::fs::write(dir.join("typo.json"), typo.to_string()).unwrap();
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let now = Instant::now();
        let loaded = load_packages_from(&dir, &mut sources, now);
        assert_eq!(loaded, ["island/focus-timer"], "a package with an unknown field is refused, as a post is");
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].title(), "Focus Timer");
        assert_eq!(sources[0].summary(), "Pomodoro timer in your taskbar");
        assert_eq!(sources[0].fields().len(), 1);
        let sections = sources[0].sections(now);
        assert!(matches!(&sections[..], [crate::status::Section::Tiles(tiles)] if tiles[0].value == "4 rounds"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
