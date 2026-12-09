use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::inbox::{self, Post};
use crate::integrations::custom;
use crate::refresh::{self, Refresh};
use crate::status::Integration;

pub const ROUTE: &str = "package";
const BUFFER: usize = 16 << 10;
const SETTLE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Verified,
    Package,
    Custom,
    Developer,
    Internal,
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
        "claude" | "antigravity" | "codex" => "AI agents",
        "clocks" | "calendar" | "weather" => "Productivity",
        "markets" => "Finance",
        "media" => "Media",
        "hardware" => "System",
        "demo" | "sim" => "Developer",
        _ if id.starts_with("island/") => "Yours",
        _ => "Other",
    }
}

pub fn origin_of(id: &str, packages: &[String]) -> Origin {
    match id {
        "claude" | "antigravity" | "codex" | "clocks" | "calendar" | "weather" | "markets" | "media" | "hardware" => Origin::Verified,
        "demo" | "sim" => Origin::Developer,
        "feedback" | "welcome" | "news" | "report" => Origin::Internal,
        _ if packages.iter().any(|p| p == id) => Origin::Package,
        _ => Origin::Custom,
    }
}

pub fn user_facing(origin: Origin) -> bool {
    !matches!(origin, Origin::Developer | Origin::Internal)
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

pub const STARTER: [&str; 4] = ["calendar", "media", "feedback", "welcome"];

pub fn starter(detected: &[String]) -> Vec<String> {
    detected.iter().cloned().chain(STARTER.map(str::to_string)).collect()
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

const PACKAGE_ONLY: [&str; 4] = ["id", "version", "author", "refresh"];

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
    let mut paths: Vec<PathBuf> =
        entries.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| package_id(path).is_some()).collect();
    paths.sort();
    paths.iter().filter_map(|path| load_package(path, sources, now).ok()).collect()
}

pub fn watch(post: Post) {
    let Some(dir) = packages_dir() else {
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        note!("packages watch off: {e}");
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = follow(&dir, &post) {
            note!("packages watch off: {e:?}");
        }
    });
}

fn follow(dir: &Path, post: &Post) -> windows::core::Result<()> {
    let folder = unsafe {
        CreateFileW(
            &HSTRING::from(dir.as_os_str()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?
    };
    let mut buffer = vec![0u32; BUFFER / 4];
    loop {
        let mut bytes = 0;
        unsafe {
            ReadDirectoryChangesW(
                folder,
                buffer.as_mut_ptr().cast(),
                BUFFER as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                Some(&mut bytes),
                None,
                None,
            )?
        };
        let mut changed: Vec<String> = Vec::new();
        for name in crate::desktop::names(&buffer, bytes as usize) {
            let Some(id) = package_id(Path::new(&name)) else {
                continue;
            };
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
        if changed.is_empty() {
            continue;
        }
        // Move-Item -Force deletes the old file before it moves the new one in: let a replace finish before reading the folder.
        std::thread::sleep(SETTLE);
        for id in changed {
            post.send(ROUTE, &id, Vec::new());
        }
    }
}

pub fn sync_package(
    dir: &Path,
    name: &str,
    sources: &mut Vec<Box<dyn Integration>>,
    packages: &mut Vec<String>,
    now: Instant,
) -> Result<(), String> {
    if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        let reason = format!("package {name}.json: the file name is the island id, so it may use only a-z, 0-9 and -");
        note!("{reason}");
        return Err(reason);
    }
    let id = format!("island/{name}");
    let path = dir.join(format!("{name}.json"));
    if path.exists() {
        let loaded = load_package(&path, sources, now)?;
        if !packages.contains(&loaded) {
            packages.push(loaded);
        }
        return Ok(());
    }
    if !packages.contains(&id) {
        return Err(format!("there is no {name}.json in {}", dir.display()));
    }
    packages.retain(|package| package != &id);
    let (reply, _) = inbox::capture();
    custom::deliver(sources, &format!("{name}/clear"), b"", reply, now);
    note!("package removed: {id}");
    Ok(())
}

pub fn refresh_of(island: &str) -> Option<(Refresh, Duration)> {
    let name = island.strip_prefix("island/")?;
    let dir = packages_dir()?;
    let path = dir.join(format!("{name}.json"));
    let written = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let manifest = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()?;
    let mut declared = refresh::read(manifest.get("refresh")?).ok()?;
    declared.script = dir.join(&declared.script);
    Some((declared, SystemTime::now().duration_since(written).unwrap_or_default()))
}

fn package_id(path: &Path) -> Option<String> {
    let json = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !json {
        return None;
    }
    path.file_stem().and_then(|stem| stem.to_str()).map(str::to_string)
}

fn load_package(path: &Path, sources: &mut Vec<Box<dyn Integration>>, now: Instant) -> Result<String, String> {
    let refused = |reason: String| {
        note!("package {} refused: {reason}", path.display());
        reason
    };
    let Some(id) = package_id(path) else {
        return Err(refused("a package is a .json file".into()));
    };
    let written = std::fs::metadata(path).and_then(|meta| meta.modified()).map_err(|e| refused(e.to_string()))?;
    let text = std::fs::read_to_string(path).map_err(|e| refused(e.to_string()))?;
    let text = text.trim_start_matches('\u{feff}');
    let manifest = serde_json::from_str::<Value>(text).map_err(|e| refused(format!("the file is not JSON: {e}")))?;
    let body = package_body(&id, &manifest).map_err(refused)?;
    let (reply, rx) = inbox::capture();
    custom::deliver(sources, &id, body.to_string().as_bytes(), reply, now);
    let outcome = rx.recv().unwrap_or_default();
    if outcome != "ok" {
        let error = serde_json::from_str::<Value>(&outcome).ok().and_then(|reply| reply["error"].as_str().map(str::to_string));
        return Err(refused(error.unwrap_or(outcome)));
    }
    let loaded = format!("island/{id}");
    let age = SystemTime::now().duration_since(written).unwrap_or_default();
    if let Some(source) = sources.iter_mut().find(|source| source.id() == loaded) {
        source.backdate(age, now);
    }
    note!("package loaded: {loaded}");
    Ok(loaded)
}

fn package_body(id: &str, manifest: &Value) -> Result<Value, String> {
    let Some(map) = manifest.as_object() else {
        return Err("a package is one JSON object, such as {\"title\": \"Site visitors\", \"parts\": [...]}".into());
    };
    let fields: Vec<&str> = custom::ISLAND_FIELDS.iter().chain(PACKAGE_ONLY.iter()).copied().collect();
    custom::known(map, &fields, "the package")?;
    if let Some(named) = map.get("id") {
        let named = named.as_str().unwrap_or_default();
        if named != id {
            return Err(format!("id \"{named}\" does not match the file name; name the file {named}.json, or leave id out"));
        }
    }
    if let Some(declared) = map.get("refresh") {
        refresh::read(declared)?;
    }
    let mut body = map.clone();
    for key in PACKAGE_ONLY {
        body.remove(key);
    }
    if !body.contains_key("kind") {
        body.insert("kind".to_string(), json!("widget"));
    }
    Ok(Value::Object(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Part;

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
        let temp = tempfile::TempDir::new().unwrap();
        let dir = temp.path();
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
        let loaded = load_packages_from(dir, &mut sources, now);
        assert_eq!(loaded, ["island/focus-timer"], "a package with an unknown field is refused, as a post is");
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].title(), "Focus Timer");
        assert_eq!(sources[0].summary(), "Pomodoro timer in your taskbar");
        assert_eq!(sources[0].fields().len(), 1);
        let sections = sources[0].sections(now);
        assert!(matches!(&sections[..], [crate::status::Section::Tiles(tiles)] if tiles[0].value == "4 rounds"));
    }

    #[test]
    fn a_package_s_unknown_field_is_named_with_the_fields_a_package_takes() {
        let typo = json!({ "title": "Visitors", "parts": [["glyph", "chart"]], "colour": "#ff0000" });
        let refused = package_body("visitors", &typo).unwrap_err();
        assert!(refused.starts_with("the package: unknown field \"colour\""), "{refused}");
        for field in ["show_for", "id", "version", "author", "refresh"] {
            assert!(refused.contains(field), "{field} is missing from {refused}");
        }
    }

    #[test]
    fn a_package_file_older_than_its_fresh_for_loads_old() {
        let temp = tempfile::TempDir::new().unwrap();
        let dir = temp.path();
        let file = dir.join("uptime.json");
        let body = json!({ "title": "Uptime", "fresh_for": 90, "parts": [["glyph", "chart"], ["title", "All 3 up"]] });
        std::fs::write(&file, body.to_string()).unwrap();
        let two_hours = Duration::from_secs(2 * 60 * 60);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - two_hours).unwrap();
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let now = Instant::now();
        assert_eq!(load_packages_from(dir, &mut sources, now), ["island/uptime"]);
        assert!(sources[0].idle(now).is_old(0), "the file's own write time counts, also across a restart");
        assert_eq!(sources[0].wake(now), None);
    }

    #[test]
    fn a_package_file_shows_updates_and_leaves_with_its_file() {
        let temp = tempfile::TempDir::new().unwrap();
        let dir = temp.path();
        let file = dir.join("visitors.json");
        let visitors = |count: &str| json!({ "title": "Site visitors", "parts": [["glyph", "chart"], ["title", count]] });
        let shows =
            |sources: &[Box<dyn Integration>], count: &str| sources[0].idle(Instant::now()).parts.contains(&Part::Title(count.into()));
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let mut packages = Vec::new();
        let now = Instant::now();

        std::fs::write(&file, format!("\u{feff}{}", visitors("37 now"))).unwrap();
        assert_eq!(sync_package(dir, "visitors", &mut sources, &mut packages, now), Ok(()));
        assert_eq!(packages, ["island/visitors"]);
        assert!(shows(&sources, "37 now"));

        std::fs::write(&file, visitors("52 now").to_string()).unwrap();
        assert_eq!(sync_package(dir, "visitors", &mut sources, &mut packages, now), Ok(()));
        assert!(shows(&sources, "52 now"));

        std::fs::write(&file, "{ \"title\": \"Site vis").unwrap();
        let half = sync_package(dir, "visitors", &mut sources, &mut packages, now).unwrap_err();
        assert!(half.contains("not JSON"), "{half}");
        let mut renamed = visitors("60 now");
        renamed["id"] = json!("sites");
        std::fs::write(&file, renamed.to_string()).unwrap();
        let mismatch = sync_package(dir, "visitors", &mut sources, &mut packages, now).unwrap_err();
        assert!(mismatch.contains("does not match the file name"), "{mismatch}");
        let mut alert = visitors("60 now");
        alert["tone"] = json!("alert");
        std::fs::write(&file, alert.to_string()).unwrap();
        let rule = sync_package(dir, "visitors", &mut sources, &mut packages, now).unwrap_err();
        assert!(rule.starts_with("the status: a widget is always calm"), "{rule}");
        assert!(shows(&sources, "52 now"), "a file the dock refuses leaves the island as it was");

        let (reply, _) = inbox::capture();
        let mut pushed = visitors("1");
        pushed["kind"] = json!("widget");
        custom::deliver(&mut sources, "pushed", pushed.to_string().as_bytes(), reply, now);
        assert!(sync_package(dir, "pushed", &mut sources, &mut packages, now).unwrap_err().contains("there is no pushed.json"));
        assert!(sync_package(dir, "Bad Name", &mut sources, &mut packages, now).unwrap_err().contains("only a-z, 0-9 and -"));
        assert!(!sources[1].gone(now), "only an island that came from a package leaves with a file");

        std::fs::remove_file(&file).unwrap();
        assert_eq!(sync_package(dir, "visitors", &mut sources, &mut packages, now), Ok(()));
        assert!(packages.is_empty());
        assert!(sources[0].gone(now));
    }
}
