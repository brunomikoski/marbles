use crate::inbox::Post;
use crate::process;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{Result, HSTRING};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

const BUFFER: usize = 64 << 10;
const TAIL: u64 = 1024 * 1024;
const INDEX_TAIL: u64 = 64 << 10;
const TURNS: [&str; 3] = ["task_started", "task_complete", "turn_aborted"];
const ITEMS: [&str; 5] = ["CommandExecution", "FileChange", "McpToolCall", "WebSearch", "ImageView"];
const HEAVY: [&str; 5] = ["aggregated_output", "result", "stdout", "stderr", "content"];
const WRITER: &str = "codex.exe";

#[derive(Default)]
struct FileState {
    offset: u64,
    pending: Vec<u8>,
    id: String,
    cwd: String,
    desktop: bool,
    excluded: bool,
    pid: u32,
    pid_checked: Option<Instant>,
}

pub fn watch(post: Post) {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")));
    let Some(home) = home else {
        return;
    };
    std::thread::spawn(move || {
        if let Err(e) = run(&home, &post) {
            note!("codex activity watch off: {e:?}");
        }
    });
}

fn run(home: &Path, post: &Post) -> Result<()> {
    let root = home.join("sessions");
    let index = home.join("session_index.jsonl");
    let dir = unsafe {
        CreateFileW(
            &HSTRING::from(root.as_os_str()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?
    };
    let mut files = HashMap::new();
    let mut buffer = vec![0u32; BUFFER / 4];
    loop {
        let mut bytes = 0;
        unsafe {
            ReadDirectoryChangesW(
                dir,
                buffer.as_mut_ptr().cast(),
                BUFFER as u32,
                true,
                // Codex keeps its rollout open for the whole session: Windows reports each append as a size change, never as a last-write change.
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME,
                Some(&mut bytes),
                None,
                None,
            )?
        };
        for name in crate::desktop::names(&buffer, bytes as usize) {
            let path = root.join(name);
            if path.extension().is_none_or(|x| x != "jsonl") {
                continue;
            }
            let state = files.entry(path.clone()).or_insert_with(|| initial(&path));
            for event in read_new(&path, &index, state) {
                post.send("codex", "event", event.to_string().into_bytes());
            }
        }
    }
}

fn initial(path: &Path) -> FileState {
    let mut state = FileState::default();
    let Ok(file) = std::fs::File::open(path) else {
        return state;
    };
    let mut line = String::new();
    if BufReader::new(file).read_line(&mut line).is_err() {
        return state;
    }
    if let Ok(meta) = serde_json::from_str::<Value>(&line) {
        let p = &meta["payload"];
        state.id = p["id"].as_str().unwrap_or("").to_string();
        state.cwd = p["cwd"].as_str().unwrap_or("").to_string();
        state.desktop = p["originator"].as_str().is_some_and(|s| s.contains("desktop"));
        state.excluded = p["source"].is_object();
    }
    state
}

fn read_new(path: &Path, index: &Path, state: &mut FileState) -> Vec<Value> {
    if state.id.is_empty() {
        *state = initial(path);
    }
    if state.id.is_empty() || state.excluded {
        return Vec::new();
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return Vec::new();
    };
    if len < state.offset {
        state.offset = 0;
        state.pending.clear();
    }
    if state.offset == 0 && len > TAIL {
        state.offset = len - TAIL;
        state.pending.clear();
    }
    if file.seek(SeekFrom::Start(state.offset)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    state.offset += bytes.len() as u64;
    state.pending.extend(bytes);
    let Some(end) = state.pending.iter().rposition(|b| *b == b'\n') else {
        return Vec::new();
    };
    let complete: Vec<u8> = state.pending.drain(..=end).collect();
    let mut events: Vec<Value> = Vec::new();
    let mut limits = None;
    for line in complete.split(|b| *b == b'\n') {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["type"] != "event_msg" {
            continue;
        }
        let payload = &row["payload"];
        let kind = payload["type"].as_str().unwrap_or("");
        if kind == "token_count" && payload["rate_limits"]["limit_id"] == "codex" {
            limits = Some(json!({"event":"limits", "timestamp":row["timestamp"], "limits":payload["rate_limits"]}));
            continue;
        }
        if TURNS.contains(&kind) {
            events.push(turn(state, kind, payload.clone()));
            continue;
        }
        if kind != "item_completed" {
            continue;
        }
        if !ITEMS.contains(&payload["item"]["type"].as_str().unwrap_or("")) {
            continue;
        }
        if events.last().is_some_and(|event| event["event"] == "item") {
            events.pop();
        }
        events.push(turn(state, "item", slim(&payload["item"])));
    }
    if !events.is_empty()
        && ((state.pid == 0 && state.pid_checked.is_none_or(|at| at.elapsed() >= Duration::from_secs(10)))
            || (state.pid != 0 && !process::alive(state.pid)))
    {
        state.pid_checked = Some(Instant::now());
        state.pid = writer(path).unwrap_or(0);
    }
    if state.pid != 0 {
        for event in &mut events {
            event["pid"] = json!(state.pid);
        }
    }
    if events.iter().any(|event| event["event"] != "item") {
        if let Some(title) = title(index, &state.id) {
            for event in &mut events {
                event["title"] = json!(title);
            }
        }
    }
    events.extend(limits);
    events
}

fn turn(state: &FileState, kind: &str, msg: Value) -> Value {
    json!({"id":state.id, "cwd":state.cwd, "desktop":state.desktop, "event":kind, "msg":msg})
}

fn writer(path: &Path) -> Option<u32> {
    let ours = std::process::id();
    process::holders(path).into_iter().filter(|pid| *pid != ours).find(|pid| process::image(*pid).as_deref() == Some(WRITER))
}

fn slim(item: &Value) -> Value {
    let mut item = item.clone();
    let Some(fields) = item.as_object_mut() else {
        return item;
    };
    for key in HEAVY {
        fields.remove(key);
    }
    if let Some(changes) = fields.get_mut("changes").and_then(Value::as_object_mut) {
        for change in changes.values_mut() {
            *change = Value::Null;
        }
    }
    item
}

fn title(index: &Path, id: &str) -> Option<String> {
    let mut file = std::fs::File::open(index).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(INDEX_TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let rows = bytes.split(|b| *b == b'\n').rev();
    let row = rows.filter_map(|line| serde_json::from_slice::<Value>(line).ok()).find(|row| row["id"] == id)?;
    row["thread_name"].as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn follows_appends_and_ignores_partial_lines_and_subagents() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("codex.jsonl");
        let index = dir.path().join("codex-index.jsonl");
        std::fs::write(&index, "{\"id\":\"abc\",\"thread_name\":\"Old name\"}\n{\"id\":\"abc\",\"thread_name\":\"Fix the dock\"}\n")
            .unwrap();
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(
            file,
            "{}",
            json!({"type":"session_meta", "payload":{"id":"abc", "cwd":"D:/project", "originator":"codex_work_desktop", "source":"vscode"}})
        )
        .unwrap();
        write!(file, "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_").unwrap();
        let mut state = initial(&path);
        assert!(read_new(&path, &index, &mut state).is_empty());
        writeln!(file, "started\"}}}}").unwrap();
        let started = read_new(&path, &index, &mut state);
        assert_eq!(started[0]["event"], "task_started");
        assert_eq!(started[0]["title"], "Fix the dock", "the newest name in the index wins");
        let command = json!({"type":"event_msg", "payload":{"type":"item_completed", "item":{"type":"CommandExecution", "parsed_cmd":[{"type":"unknown","cmd":"cargo build"}], "aggregated_output":"a lot of output"}}});
        let thinking = json!({"type":"event_msg", "payload":{"type":"item_completed", "item":{"type":"Reasoning"}}});
        let edit = json!({"type":"event_msg", "payload":{"type":"item_completed", "item":{"type":"FileChange", "changes":{"D:/project/src/main.rs":{"type":"update","content":"fn main() {}"}}}}});
        writeln!(file, "{command}\n{thinking}\n{edit}").unwrap();
        let items = read_new(&path, &index, &mut state);
        assert_eq!(items.len(), 1, "only the newest step of a burst is sent");
        assert_eq!(items[0]["event"], "item");
        assert_eq!(items[0]["msg"]["changes"]["D:/project/src/main.rs"], Value::Null, "file contents never leave the watcher");
        assert!(items[0].get("title").is_none(), "a step alone does not read the index");
        writeln!(file, "{command}").unwrap();
        assert_eq!(read_new(&path, &index, &mut state)[0]["msg"].get("aggregated_output"), None, "nor does command output");
        writeln!(file, "{}", json!({"type":"event_msg", "payload":{"type":"task_complete", "last_agent_message":"Ship it?"}})).unwrap();
        let complete = read_new(&path, &index, &mut state);
        assert_eq!(complete[0]["event"], "task_complete");
        assert_eq!(complete[0]["msg"]["last_agent_message"], "Ship it?");
        assert!(read_new(&path, &index, &mut state).is_empty());
        writeln!(file, "{}", json!({"timestamp":"2026-12-02T12:00:00Z", "type":"event_msg", "payload":{"type":"token_count", "rate_limits":{"limit_id":"codex", "primary":{"used_percent":42,"window_minutes":300,"resets_at":2000000000}}}})).unwrap();
        let limits = read_new(&path, &index, &mut state);
        assert_eq!(limits[0]["event"], "limits");
        assert_eq!(limits[0]["limits"]["primary"]["used_percent"], 42);
    }
}
