use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::setup::{self, Saved};

pub type Post<'a> = &'a dyn Fn(&str, &[u8]) -> Result<String, String>;

const LATEST: &str = "2025-06-18";
const KNOWN: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
const ID_LIMIT: usize = 32;
const SCRIPT_LIMIT: usize = 64;
const SCRIPTS: [&str; 3] = ["ps1", "cmd", "bat"];
const BOM: [u8; 3] = [0xef, 0xbb, 0xbf];
const NAME: &str = "marbles";
const CONFIG: &str = "claude_desktop_config.json";
const DEFAULT_PORT: u16 = 47821;
const RESTART: &str = "Quit Claude Desktop from its icon in the notification area, then open it again to use it.";
const INSTRUCTIONS: &str = "Marbles shows small live widgets, called marbles or islands, in the empty space of the Windows taskbar. \
Before you make one, call read_guide with section \"Build an island\", then \"Pick a card shape\". \
Use show_island for something that matters while the dock runs, such as a job's progress. \
Use save_package for a marble that stays after a restart or updates itself with a refresh script. \
The dock checks every marble and says why it refuses one: fix it and try again.";

pub fn serve(guide: &str, post: Post) -> Result<String, String> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(reply) = answer(&line, guide, post) else {
            continue;
        };
        writeln!(out, "{reply}").and_then(|_| out.flush()).map_err(|e| e.to_string())?;
    }
    Ok(String::new())
}

pub fn register(exe: &Path, port: u16) -> String {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return "Claude Desktop: APPDATA is not set, so it was skipped.".into();
    };
    register_in(&PathBuf::from(appdata).join("Claude"), exe, port)
}

fn register_in(dir: &Path, exe: &Path, port: u16) -> String {
    if !dir.is_dir() {
        return "Claude Desktop isn't on this PC, so it was skipped.".into();
    }
    let saved = setup::rewrite(dir, CONFIG, "Claude Desktop", "Claude Desktop can't make marbles yet", |config| add(config, exe, port));
    match saved {
        Err(why) => why,
        Ok((Saved::Already, _)) => "Claude Desktop: already connected.".into(),
        Ok((Saved::Fresh, _)) => format!("Claude Desktop: connected, so it can make marbles for you. {RESTART}"),
        Ok((Saved::Backed(backup), _)) => {
            format!("Claude Desktop: connected, so it can make marbles for you. Your old settings are saved as {backup}. {RESTART}")
        }
    }
}

fn add(config: &mut Value, exe: &Path, port: u16) -> Option<()> {
    let servers = config.as_object_mut()?.entry("mcpServers").or_insert_with(|| json!({})).as_object_mut()?;
    let mut entry = json!({ "command": exe.display().to_string(), "args": ["mcp"] });
    if port != DEFAULT_PORT {
        entry["env"] = json!({ "SMART_DOCK_PORT": port.to_string() });
    }
    servers.insert(NAME.into(), entry);
    Some(())
}

pub fn answer(line: &str, guide: &str, post: Post) -> Option<Value> {
    if line.trim().is_empty() {
        return None;
    }
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(failure(Value::Null, -32700, "the line is not JSON"));
    };
    let method = message.get("method")?.as_str()?;
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match method {
        "initialize" => hello(params),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => match call(params, guide, post) {
            Some(result) => result,
            None => return Some(failure(id, -32602, &format!("Marbles has no tool named {}", params["name"]))),
        },
        _ => return Some(failure(id, -32601, &format!("Marbles has no method {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn failure(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn hello(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or(LATEST);
    let mut version = LATEST;
    if KNOWN.contains(&asked) {
        version = asked;
    }
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": NAME, "title": "Marbles", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tools() -> Value {
    let id = json!({ "type": "string", "description": "The island's id: up to 32 characters of a-z, 0-9 and -, such as \"render\"." });
    json!([
        {
            "name": "read_guide",
            "title": "Read the Marbles guide",
            "description": "Read how to build a marble: its kinds, its body, card shapes, settings, packages and the rules the dock enforces. Read \"Build an island\" and \"Pick a card shape\" before your first marble.",
            "inputSchema": {
                "type": "object",
                "properties": { "section": { "type": "string", "description": "A heading of the guide, such as \"Build an island\", \"Body\" or \"Packages\". Leave it out for the whole guide." } },
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "show_island",
            "title": "Show a marble",
            "description": "Show or update a marble on the taskbar. Each call replaces the island's whole state. It stays while the dock runs; use save_package for one that must survive a restart. A widget is put on the taskbar at once.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": id,
                    "island": { "type": "object", "description": "The island's body, as the guide's \"Body\" section describes: kind, title, parts and the card sections." },
                },
                "required": ["id", "island"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "save_package",
            "title": "Save a marble as a package",
            "description": "Save a marble as a file in the dock's packages folder, so it stays after a restart, and check it with the dock. A refused package leaves the files as they were. Give a script to keep it up to date: the package's refresh names it, and the dock runs it only once the user turns on \"Keep up to date\" in the marble's gear. See the guide's \"Packages\" and \"Let the dock run your refresher\".",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": id,
                    "package": { "type": "object", "description": "The package file: the body fields, and optionally version, author and refresh ({\"script\": \"rate.ps1\", \"every\": 60}). kind is widget when left out." },
                    "script": {
                        "type": "object",
                        "description": "Optional. The script that rewrites the package, saved beside it.",
                        "properties": {
                            "file": { "type": "string", "description": "Its file name, with no folder: a .ps1, .cmd or .bat, such as rate.ps1." },
                            "text": { "type": "string", "description": "The script itself. A .ps1 is saved as UTF-8 with a byte order mark, so Windows PowerShell reads its symbols right." },
                        },
                        "required": ["file", "text"],
                    },
                },
                "required": ["id", "package"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "remove_island",
            "title": "Remove a marble",
            "description": "Remove a marble made with show_island or save_package: clears it from the dock and deletes its package file. Its script stays.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "island_settings",
            "title": "Read or change a marble's settings",
            "description": "Read the settings a marble declared in fields, with the user's values. With values, change them first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": id,
                    "values": { "type": "object", "description": "Optional. Setting keys and their new values, such as {\"quality\": \"final\"}." },
                },
                "required": ["id"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "get_state",
            "title": "See what the dock shows",
            "description": "What the dock shows, as JSON: islands lists every marble on the taskbar (round: true means the taskbar is short of room), bars the free stretches of each taskbar.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
    ])
}

fn call(params: &Value, guide: &str, post: Post) -> Option<Value> {
    let args = &params["arguments"];
    let done = match params["name"].as_str()? {
        "read_guide" => read_guide(guide, args),
        "show_island" => show_island(args, post),
        "save_package" => save_package(args, post),
        "remove_island" => remove_island(args, post),
        "island_settings" => island_settings(args, post),
        "get_state" => post("dock/state", b""),
        _ => return None,
    };
    let (text, failed) = match done {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    Some(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
}

fn read_guide(guide: &str, args: &Value) -> Result<String, String> {
    let Some(wanted) = args["section"].as_str().map(str::trim).filter(|wanted| !wanted.is_empty()) else {
        return Ok(guide.to_string());
    };
    let outline = outline(guide);
    let Some(index) = outline.iter().position(|(_, _, title)| title.eq_ignore_ascii_case(wanted)) else {
        let titles: Vec<&str> = outline.iter().filter(|(_, depth, _)| *depth > 1).map(|(_, _, title)| *title).collect();
        return Err(format!("The guide has no section \"{wanted}\". Its sections: {}", titles.join(", ")));
    };
    let (start, depth, _) = outline[index];
    let lines: Vec<&str> = guide.lines().collect();
    let end = outline[index + 1..].iter().find(|(_, level, _)| *level <= depth).map_or(lines.len(), |(at, _, _)| *at);
    Ok(lines[start..end].join("\n"))
}

fn outline(guide: &str) -> Vec<(usize, usize, &str)> {
    let mut fenced = false;
    let mut found = Vec::new();
    for (at, line) in guide.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let depth = line.chars().take_while(|c| *c == '#').count();
        if depth == 0 {
            continue;
        }
        let Some(title) = line[depth..].strip_prefix(' ') else {
            continue;
        };
        found.push((at, depth, title.trim()));
    }
    found
}

fn show_island(args: &Value, post: Post) -> Result<String, String> {
    let id = island_id(args)?;
    let Some(island) = args.get("island").filter(|island| island.is_object()) else {
        return Err("island must be a JSON object: the island's body, as the guide's \"Body\" section describes".into());
    };
    post(&format!("island/{id}"), island.to_string().as_bytes())?;
    arrived(id, island["kind"].as_str() == Some("widget"), post)
}

fn save_package(args: &Value, post: Post) -> Result<String, String> {
    let id = island_id(args)?;
    let Some(package) = args.get("package").filter(|package| package.is_object()) else {
        return Err("package must be a JSON object: the package file, as the guide's \"Packages\" section describes".into());
    };
    let mut script = None;
    if let Some(given) = args.get("script").filter(|given| !given.is_null()) {
        script = Some(script_file(given)?);
    }
    let folder = packages_folder(post)?;
    let mut files = Vec::new();
    if let Some((file, bytes)) = script {
        files.push((folder.join(file), bytes));
    }
    let text = serde_json::to_string_pretty(package).map_err(|e| e.to_string())? + "\n";
    files.push((folder.join(format!("{id}.json")), text.into_bytes()));
    std::fs::create_dir_all(&folder).map_err(|e| format!("couldn't make the packages folder {}: {e}", folder.display()))?;
    let mut written = Vec::new();
    for (file, bytes) in &files {
        match write(file, bytes) {
            Ok(undo) => written.push(undo),
            Err(why) => return Err(undone(&written, why)),
        }
    }
    if let Err(why) = post(&format!("package/{id}"), b"{}") {
        return Err(undone(&written, format!("The dock refused the package: {why}")));
    }
    let mut said = arrived(id, package["kind"].as_str().unwrap_or("widget") == "widget", post)?;
    if package.get("refresh").is_some() {
        said.push_str(" Its script runs only once the user turns on \"Keep up to date\" in the marble's gear: tell them.");
    }
    Ok(said)
}

fn remove_island(args: &Value, post: Post) -> Result<String, String> {
    let id = island_id(args)?;
    let file = packages_folder(post)?.join(format!("{id}.json"));
    let packaged = file.exists();
    if packaged {
        std::fs::remove_file(&file).map_err(|e| format!("couldn't delete {}: {e}", file.display()))?;
    }
    post(&format!("island/{id}/clear"), b"")?;
    if packaged {
        return Ok(format!("Removed island/{id} and deleted its package file."));
    }
    Ok(format!("Removed island/{id}."))
}

fn island_settings(args: &Value, post: Post) -> Result<String, String> {
    let id = island_id(args)?;
    let body = match args.get("values") {
        None | Some(Value::Null) => String::new(),
        Some(values) if values.is_object() => values.to_string(),
        Some(_) => return Err("values must be a JSON object of setting keys and their values".into()),
    };
    post(&format!("settings/island/{id}"), body.as_bytes())
}

fn island_id(args: &Value) -> Result<&str, String> {
    let Some(id) = args["id"].as_str() else {
        return Err("id must name the island: up to 32 characters of a-z, 0-9 and -, such as render".into());
    };
    let id = id.strip_prefix("island/").unwrap_or(id);
    if id.is_empty() {
        return Err("id must name the island, such as render".into());
    }
    if id.chars().count() > ID_LIMIT {
        return Err(format!("island id \"{id}\" is over {ID_LIMIT} characters"));
    }
    if !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("island id \"{id}\" may use only a-z, 0-9 and -"));
    }
    Ok(id)
}

fn script_file(script: &Value) -> Result<(&str, Vec<u8>), String> {
    let Some(file) = script["file"].as_str() else {
        return Err("script.file must name the script, such as rate.ps1".into());
    };
    let Some(text) = script["text"].as_str() else {
        return Err("script.text must hold the script itself".into());
    };
    if file.len() > SCRIPT_LIMIT {
        return Err(format!("script.file is over {SCRIPT_LIMIT} characters"));
    }
    if file.starts_with('.') {
        return Err("script.file must not start with a dot".into());
    }
    if !file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return Err(format!("script.file \"{file}\" may use only letters, digits, -, _ and ., with no folder"));
    }
    let extension = file.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    if !SCRIPTS.contains(&extension.as_str()) {
        return Err(format!("script.file \"{file}\" must end in .ps1, .cmd or .bat"));
    }
    let mut bytes = Vec::new();
    if extension == "ps1" && !text.starts_with('\u{feff}') {
        bytes.extend_from_slice(&BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    Ok((file, bytes))
}

fn packages_folder(post: Post) -> Result<PathBuf, String> {
    let state = dock_state(post)?;
    let Some(folder) = state["packages_folder"].as_str() else {
        return Err("this Marbles has no packages folder".into());
    };
    Ok(PathBuf::from(folder))
}

fn dock_state(post: Post) -> Result<Value, String> {
    serde_json::from_str(&post("dock/state", b"")?).map_err(|e| format!("the dock's state is not JSON: {e}"))
}

fn arrived(id: &str, widget: bool, post: Post) -> Result<String, String> {
    let name = format!("island/{id}");
    let mut state = dock_state(post)?;
    if widget && !listed(&state, &name) {
        state = serde_json::from_str(&post(&format!("dock/pick?id=show:{name}"), b"")?).map_err(|e| e.to_string())?;
    }
    let mut said = format!("{name} is on the taskbar.");
    if !listed(&state, &name) {
        said = format!("The dock took {name}, but it is not on the taskbar yet.");
    }
    let round = state["islands"].as_array().is_some_and(|islands| islands.iter().any(|island| island["round"] == true));
    if round {
        said.push_str(
            " The taskbar is short of room, so every marble shows only its icon: tell the user, and offer a shorter text for this one.",
        );
    }
    Ok(said)
}

fn listed(state: &Value, name: &str) -> bool {
    let Some(islands) = state["islands"].as_array() else {
        return false;
    };
    islands.iter().any(|island| island["ids"].as_array().is_some_and(|ids| ids.iter().any(|id| id == name)))
}

struct Undo {
    file: PathBuf,
    before: Option<Vec<u8>>,
}

fn write(file: &Path, bytes: &[u8]) -> Result<Undo, String> {
    let before = std::fs::read(file).ok();
    put(file, bytes).map_err(|e| format!("couldn't write {}: {e}", file.display()))?;
    Ok(Undo { file: file.to_path_buf(), before })
}

fn put(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut staged = file.as_os_str().to_owned();
    staged.push(".tmp");
    std::fs::write(&staged, bytes)?;
    std::fs::rename(&staged, file)
}

fn undone(written: &[Undo], why: String) -> String {
    for undo in written.iter().rev() {
        let _ = match &undo.before {
            Some(bytes) => put(&undo.file, bytes),
            None => std::fs::remove_file(&undo.file),
        };
    }
    format!("{why} (the packages folder is as it was)")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const GUIDE: &str = "# Guide\n\n## Build an island\n\nPost JSON.\n\n```powershell\n# not a heading\n```\n\n### Route\n\nThe route.\n\n## Packages\n\nFiles.\n";

    struct Fake {
        folder: PathBuf,
        posts: RefCell<Vec<(String, String)>>,
        shown: RefCell<Vec<String>>,
        refuse: &'static str,
    }

    impl Fake {
        fn new(folder: &Path) -> Self {
            Fake { folder: folder.to_path_buf(), posts: RefCell::new(Vec::new()), shown: RefCell::new(Vec::new()), refuse: "" }
        }

        fn post(&self, route: &str, body: &[u8]) -> Result<String, String> {
            self.posts.borrow_mut().push((route.to_string(), String::from_utf8_lossy(body).into_owned()));
            if !self.refuse.is_empty() && route.starts_with(self.refuse) {
                return Err("parts: at most four".into());
            }
            if let Some(name) = route.strip_prefix("dock/pick?id=show:") {
                self.shown.borrow_mut().push(name.to_string());
            }
            if route.starts_with("dock/") {
                let islands: Vec<Value> = self.shown.borrow().iter().map(|name| json!({ "ids": [name], "round": false })).collect();
                return Ok(json!({ "packages_folder": self.folder, "islands": islands }).to_string());
            }
            Ok("ok".into())
        }

        fn routes(&self) -> Vec<String> {
            self.posts.borrow().iter().map(|(route, _)| route.clone()).collect()
        }
    }

    fn ask(fake: &Fake, message: Value) -> Option<Value> {
        answer(&message.to_string(), GUIDE, &|route: &str, body: &[u8]| fake.post(route, body))
    }

    fn tool(fake: &Fake, name: &str, arguments: Value) -> (String, bool) {
        let reply =
            ask(fake, json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": arguments } }));
        let result = reply.expect("a call is answered")["result"].clone();
        (result["content"][0]["text"].as_str().unwrap_or_default().to_string(), result["isError"] == true)
    }

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn initialize_agrees_on_a_version_the_client_knows() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        for asked in KNOWN {
            let reply = ask(&fake, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": asked } }));
            assert_eq!(reply.unwrap()["result"]["protocolVersion"], asked);
        }
        let reply = ask(&fake, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2099-01-01" } }));
        let result = reply.unwrap()["result"].clone();
        assert_eq!(result["protocolVersion"], LATEST);
        assert_eq!(result["capabilities"], json!({ "tools": {} }));
    }

    #[test]
    fn notifications_and_responses_get_no_reply_and_bad_lines_an_error() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        assert_eq!(ask(&fake, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })), None);
        assert_eq!(ask(&fake, json!({ "jsonrpc": "2.0", "id": 3, "result": {} })), None);
        let post = |route: &str, body: &[u8]| fake.post(route, body);
        assert_eq!(answer("  ", GUIDE, &post), None);
        assert_eq!(answer("{not json", GUIDE, &post).unwrap()["error"]["code"], -32700);
        let unknown = ask(&fake, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" })).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        assert_eq!(unknown["id"], 4);
        let ping = ask(&fake, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" })).unwrap();
        assert_eq!(ping["result"], json!({}));
    }

    #[test]
    fn every_listed_tool_answers_and_an_unknown_one_is_a_protocol_error() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        let list = ask(&fake, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        let names: Vec<String> =
            list["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["read_guide", "show_island", "save_package", "remove_island", "island_settings", "get_state"]);
        for name in &names {
            let reply =
                ask(&fake, json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": name, "arguments": {} } }));
            assert!(reply.unwrap().get("result").is_some(), "{name} answers with a result");
        }
        let reply = ask(&fake, json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "draw", "arguments": {} } }));
        assert_eq!(reply.unwrap()["error"]["code"], -32602);
    }

    #[test]
    fn the_guide_comes_whole_or_by_section_and_code_is_never_a_heading() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        assert_eq!(tool(&fake, "read_guide", json!({})).0, GUIDE);
        let (build, failed) = tool(&fake, "read_guide", json!({ "section": "build an island" }));
        assert!(!failed);
        assert!(build.starts_with("## Build an island"));
        assert!(build.contains("# not a heading") && build.contains("The route."));
        assert!(!build.contains("Files."), "a section ends at the next heading of its level");
        assert_eq!(tool(&fake, "read_guide", json!({ "section": "Route" })).0, "### Route\n\nThe route.\n");
        let (missing, failed) = tool(&fake, "read_guide", json!({ "section": "Payments" }));
        assert!(failed);
        assert!(missing.contains("Build an island, Route, Packages"), "{missing}");
    }

    #[test]
    fn show_island_posts_the_body_and_puts_only_a_widget_on_the_taskbar() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        let job = json!({ "kind": "activity", "title": "Blender", "parts": [["progress", 0.4]] });
        let (said, failed) = tool(&fake, "show_island", json!({ "id": "render", "island": job }));
        assert!(!failed, "{said}");
        assert_eq!(fake.posts.borrow()[0], ("island/render".to_string(), job.to_string()));
        assert!(!fake.routes().iter().any(|route| route.starts_with("dock/pick")), "an activity joins by itself");
        let rate = json!({ "kind": "widget", "title": "Dollar", "parts": [["title", "R$ 5.42"]] });
        let (said, failed) = tool(&fake, "show_island", json!({ "id": "island/dollar", "island": rate }));
        assert!(!failed, "{said}");
        assert!(fake.routes().contains(&"dock/pick?id=show:island/dollar".to_string()));
        tool(&fake, "show_island", json!({ "id": "dollar", "island": rate }));
        let picks = fake.routes().iter().filter(|route| route.starts_with("dock/pick")).count();
        assert_eq!(picks, 1, "a widget already on the taskbar is never toggled off");
    }

    #[test]
    fn ids_and_script_names_never_reach_outside_the_packages_folder() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        let long = "x".repeat(33);
        for id in ["", "../evil", "Render", "a/b", "c:", long.as_str()] {
            let (_, failed) = tool(&fake, "save_package", json!({ "id": id, "package": { "title": "X" } }));
            assert!(failed, "id {id:?} is refused");
        }
        for file in ["../evil.ps1", "..\\evil.ps1", "C:evil.ps1", ".hidden.ps1", "rate.exe", "rate.json", "rate", "sub/rate.ps1"] {
            let script = json!({ "file": file, "text": "exit 0" });
            let (_, failed) = tool(&fake, "save_package", json!({ "id": "rate", "package": { "title": "X" }, "script": script }));
            assert!(failed, "script file {file:?} is refused");
        }
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0, "nothing was written");
        assert!(fake.routes().iter().all(|route| !route.starts_with("package/")));
    }

    #[test]
    fn a_package_is_written_with_its_script_checked_and_ticked() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        let package = json!({ "title": "Dollar", "refresh": { "script": "rate.ps1", "every": 60 }, "parts": [["title", "R$ 5.42"]] });
        let script = json!({ "file": "rate.ps1", "text": "'▲'" });
        let (said, failed) = tool(&fake, "save_package", json!({ "id": "dollar", "package": package, "script": script }));
        assert!(!failed, "{said}");
        assert!(said.contains("Keep up to date"), "{said}");
        let saved: Value = serde_json::from_slice(&std::fs::read(temp.path().join("dollar.json")).unwrap()).unwrap();
        assert_eq!(saved, package);
        let bytes = std::fs::read(temp.path().join("rate.ps1")).unwrap();
        assert!(bytes.starts_with(&BOM), "Windows PowerShell reads a .ps1 as UTF-8 only with a byte order mark");
        assert_eq!(&bytes[3..], "'▲'".as_bytes());
        let routes = fake.routes();
        assert!(routes.contains(&"package/dollar".to_string()));
        assert!(routes.contains(&"dock/pick?id=show:island/dollar".to_string()), "a package is a widget unless it says otherwise");
    }

    #[test]
    fn a_refused_package_puts_the_folder_back_as_it_was() {
        let temp = folder();
        let mut fake = Fake::new(temp.path());
        fake.refuse = "package/";
        std::fs::write(temp.path().join("dollar.json"), "{\"title\":\"Old\"}").unwrap();
        let script = json!({ "file": "rate.ps1", "text": "exit 0" });
        let (said, failed) = tool(&fake, "save_package", json!({ "id": "dollar", "package": { "title": "New" }, "script": script }));
        assert!(failed);
        assert!(said.contains("at most four"), "the dock's reason reaches the client: {said}");
        assert_eq!(std::fs::read_to_string(temp.path().join("dollar.json")).unwrap(), "{\"title\":\"Old\"}");
        assert!(!temp.path().join("rate.ps1").exists(), "a new script goes with the refused package");
        let left: Vec<String> =
            std::fs::read_dir(temp.path()).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["dollar.json"]);
    }

    #[test]
    fn remove_island_clears_it_and_deletes_only_its_package() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        std::fs::write(temp.path().join("dollar.json"), "{}").unwrap();
        std::fs::write(temp.path().join("rate.ps1"), "exit 0").unwrap();
        let (said, failed) = tool(&fake, "remove_island", json!({ "id": "dollar" }));
        assert!(!failed, "{said}");
        assert!(!temp.path().join("dollar.json").exists());
        assert!(temp.path().join("rate.ps1").exists(), "a script may serve other packages");
        assert!(fake.routes().contains(&"island/dollar/clear".to_string()));
    }

    #[test]
    fn settings_are_read_with_an_empty_body_and_changed_with_values() {
        let temp = folder();
        let fake = Fake::new(temp.path());
        tool(&fake, "island_settings", json!({ "id": "render" }));
        tool(&fake, "island_settings", json!({ "id": "render", "values": { "quality": "final" } }));
        let posts = fake.posts.borrow();
        assert_eq!(posts[0], ("settings/island/render".to_string(), String::new()));
        assert_eq!(posts[1], ("settings/island/render".to_string(), "{\"quality\":\"final\"}".to_string()));
        drop(posts);
        let (_, failed) = tool(&fake, "island_settings", json!({ "id": "render", "values": ["final"] }));
        assert!(failed);
    }

    #[test]
    fn claude_desktop_gets_the_server_and_keeps_its_own() {
        let temp = folder();
        let exe = Path::new(r"C:\Users\me\AppData\Local\Marbles\current\marbles-cli.exe");
        assert!(register_in(&temp.path().join("Claude"), exe, DEFAULT_PORT).contains("isn't on this PC"));
        let dir = temp.path().join("Claude");
        std::fs::create_dir(&dir).unwrap();
        let theirs = json!({ "mcpServers": { "tavily": { "command": "npx" } }, "preferences": { "sidebarMode": "chat" } });
        std::fs::write(dir.join(CONFIG), theirs.to_string()).unwrap();
        let said = register_in(&dir, exe, DEFAULT_PORT);
        assert!(said.contains("connected") && said.contains(".bak-smartdock1"), "{said}");
        let config: Value = serde_json::from_slice(&std::fs::read(dir.join(CONFIG)).unwrap()).unwrap();
        assert_eq!(config["mcpServers"]["tavily"], theirs["mcpServers"]["tavily"]);
        assert_eq!(config["preferences"], theirs["preferences"]);
        assert_eq!(config["mcpServers"][NAME], json!({ "command": exe.display().to_string(), "args": ["mcp"] }));
        assert_eq!(register_in(&dir, exe, DEFAULT_PORT), "Claude Desktop: already connected.");
        register_in(&dir, exe, 47831);
        let config: Value = serde_json::from_slice(&std::fs::read(dir.join(CONFIG)).unwrap()).unwrap();
        assert_eq!(config["mcpServers"][NAME]["env"], json!({ "SMART_DOCK_PORT": "47831" }), "a test dock's port goes with it");
    }

    #[test]
    fn an_unreadable_claude_desktop_config_is_left_alone() {
        let temp = folder();
        std::fs::write(temp.path().join(CONFIG), "{ broken").unwrap();
        let said = register_in(temp.path(), Path::new("marbles-cli.exe"), DEFAULT_PORT);
        assert!(said.contains("left as it was"), "{said}");
        assert_eq!(std::fs::read_to_string(temp.path().join(CONFIG)).unwrap(), "{ broken");
    }
}
