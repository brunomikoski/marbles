use crate::inbox::Post;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use windows::core::{Result, HSTRING};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

const BUFFER: usize = 64 << 10;
const TAIL: u64 = 1024 * 1024;

#[derive(Default)]
struct FileState {
    offset: u64,
    pending: Vec<u8>,
    id: String,
    cwd: String,
    desktop: bool,
    excluded: bool,
}

pub fn watch(post: Post) {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")));
    let Some(root) = home.map(|p| p.join("sessions")) else {
        return;
    };
    std::thread::spawn(move || {
        if let Err(e) = run(&root, &post) {
            note!("codex activity watch off: {e:?}");
        }
    });
}

fn run(root: &Path, post: &Post) -> Result<()> {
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
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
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
            for event in read_new(&path, state) {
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
        state.desktop = p["originator"]
            .as_str()
            .is_some_and(|s| s.contains("desktop"));
        state.excluded = p["source"].is_object();
    }
    state
}

fn read_new(path: &Path, state: &mut FileState) -> Vec<Value> {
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
    let events: Vec<Value> = complete
        .split(|b| *b == b'\n')
        .filter_map(|line| {
            let v: Value = serde_json::from_slice(line).ok()?;
            if v["type"] != "event_msg" {
                return None;
            }
            let kind = v["payload"]["type"].as_str()?;
            if kind == "token_count" {
                let limits = &v["payload"]["rate_limits"];
                if limits["limit_id"] != "codex" {
                    return None;
                }
                return Some(
                    json!({"event":"limits", "timestamp":v["timestamp"], "limits":limits}),
                );
            }
            if !matches!(kind, "task_started" | "task_complete" | "turn_aborted") {
                return None;
            }
            Some(json!({"id":state.id, "cwd":state.cwd, "desktop":state.desktop, "event":kind}))
        })
        .collect();
    let mut turn = None;
    let mut limits = None;
    for event in events {
        if event["event"] == "limits" {
            limits = Some(event);
        } else {
            turn = Some(event);
        }
    }
    [turn, limits].into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn follows_appends_and_ignores_partial_lines_and_subagents() {
        let path = std::env::temp_dir().join(format!("marbles-codex-{}.jsonl", std::process::id()));
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(file, "{}", json!({"type":"session_meta", "payload":{"id":"abc", "cwd":"D:/project", "originator":"codex_work_desktop", "source":"vscode"}})).unwrap();
        write!(
            file,
            "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_"
        )
        .unwrap();
        let mut state = initial(&path);
        assert!(read_new(&path, &mut state).is_empty());
        writeln!(file, "started\"}}}}").unwrap();
        assert_eq!(read_new(&path, &mut state)[0]["event"], "task_started");
        writeln!(
            file,
            "{}",
            json!({"type":"event_msg", "payload":{"type":"task_complete"}})
        )
        .unwrap();
        assert_eq!(read_new(&path, &mut state)[0]["event"], "task_complete");
        assert!(read_new(&path, &mut state).is_empty());
        writeln!(file, "{}", json!({"timestamp":"2026-12-02T12:00:00Z", "type":"event_msg", "payload":{"type":"token_count", "rate_limits":{"limit_id":"codex", "primary":{"used_percent":42,"window_minutes":300,"resets_at":2000000000}}}})).unwrap();
        let limits = read_new(&path, &mut state);
        assert_eq!(limits[0]["event"], "limits");
        assert_eq!(limits[0]["limits"]["primary"]["used_percent"], 42);
        drop(file);
        std::fs::remove_file(path).unwrap();
    }
}
