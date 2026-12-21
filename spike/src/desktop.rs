use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::inbox::Post;

const SESSIONS: &str = "claude-code-sessions";
const PREFIX: &str = "local_";
const USAGE: &str = "plan-usage-history.json";
const BUFFER: usize = 64 << 10;
const TRIES: usize = 4;
const RETRY: Duration = Duration::from_millis(60);

pub fn watch(post: Post) {
    let Some(claude) = crate::setup::desktop_data() else {
        note!("claude desktop off: no Claude Desktop folder");
        return;
    };
    let root = claude.join(SESSIONS);
    let usage_post = post.clone();
    std::thread::spawn(move || {
        if let Err(e) = run(&root, &post) {
            note!("claude desktop answers off: {e:?}");
        }
    });
    std::thread::spawn(move || {
        if let Err(e) = usage(&claude, &usage_post) {
            note!("claude desktop usage off: {e:?}");
        }
    });
}

fn open(folder: &Path) -> Result<HANDLE> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let name = HSTRING::from(folder.as_os_str());
    unsafe { CreateFileW(&name, FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }
}

fn usage(folder: &Path, post: &Post) -> Result<()> {
    let dir = open(folder)?;
    note!("claude desktop usage: watching {}", folder.display());
    let file = folder.join(USAGE);
    let mut sent = String::new();
    let mut buffer = vec![0u32; BUFFER / 4];
    let changes = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
    send_usage(&file, post, &mut sent);
    loop {
        let mut bytes = 0;
        unsafe { ReadDirectoryChangesW(dir, buffer.as_mut_ptr().cast(), BUFFER as u32, false, changes, Some(&mut bytes), None, None)? };
        if !names(&buffer, bytes as usize).iter().any(|name| name == USAGE) {
            continue;
        }
        send_usage(&file, post, &mut sent);
    }
}

fn send_usage(file: &Path, post: &Post, sent: &mut String) {
    let Some(sample) = read(file).as_ref().and_then(latest) else {
        return;
    };
    let text = sample.to_string();
    if *sent == text {
        return;
    }
    sent.clone_from(&text);
    post.send("claude", "usage", text.into_bytes());
}

fn latest(history: &Value) -> Option<Value> {
    history["samples"].as_array()?.iter().max_by_key(|sample| sample["t"].as_u64().unwrap_or(0)).cloned()
}

fn run(root: &Path, post: &Post) -> Result<()> {
    let dir = open(root)?;
    note!("claude desktop answers: watching {}", root.display());
    let mut sent: HashMap<PathBuf, String> = HashMap::new();
    let mut routines: HashSet<PathBuf> = HashSet::new();
    let mut looks: HashMap<PathBuf, Value> = HashMap::new();
    let mut buffer = vec![0u32; BUFFER / 4];
    let changes = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
    loop {
        let mut bytes = 0;
        unsafe { ReadDirectoryChangesW(dir, buffer.as_mut_ptr().cast(), BUFFER as u32, true, changes, Some(&mut bytes), None, None)? };
        for name in names(&buffer, bytes as usize) {
            let path = root.join(name);
            if !watched(&path) {
                continue;
            }
            let Some(session) = read(&path) else {
                continue;
            };
            if let Some(run) = routine(&session).filter(|_| !routines.contains(&path)) {
                routines.insert(path.clone());
                post.send("claude", "routine", run.to_string().into_bytes());
            }
            if let Some(look) = looked(&session).filter(|look| looks.get(&path) != Some(look)) {
                looks.insert(path.clone(), look.clone());
                post.send("claude", "looked", look.to_string().into_bytes());
            }
            let Some(answer) = answer(&session) else {
                continue;
            };
            let text = answer.to_string();
            if sent.get(&path) == Some(&text) {
                continue;
            }
            sent.insert(path, text.clone());
            post.send("claude", "box", text.into_bytes());
        }
    }
}

pub(crate) fn names(buffer: &[u32], bytes: usize) -> Vec<String> {
    let mut names = Vec::new();
    let base = buffer.as_ptr().cast::<u8>();
    let head = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    let mut offset = 0;
    while offset + head <= bytes {
        let info = unsafe { &*base.add(offset).cast::<FILE_NOTIFY_INFORMATION>() };
        let length = info.FileNameLength as usize;
        if offset + head + length > bytes {
            break;
        }
        let name = unsafe { std::slice::from_raw_parts(base.add(offset + head).cast::<u16>(), length / 2) };
        names.push(String::from_utf16_lossy(name));
        if info.NextEntryOffset == 0 {
            break;
        }
        offset += info.NextEntryOffset as usize;
    }
    names
}

fn watched(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !name.starts_with(PREFIX) {
        return false;
    }
    path.extension().is_some_and(|e| e == "json")
}

// The app rewrites the file in place, so a read can land mid-write and fail to parse.
fn read(path: &Path) -> Option<Value> {
    for attempt in 0..TRIES {
        if attempt > 0 {
            std::thread::sleep(RETRY);
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => continue,
        };
        if let Ok(session) = serde_json::from_slice::<Value>(&bytes) {
            return Some(session);
        }
    }
    None
}

fn routine(session: &Value) -> Option<Value> {
    let id = session["cliSessionId"].as_str()?;
    let task = session["scheduledTaskId"].as_str().filter(|task| !task.is_empty())?;
    Some(json!({ "session_id": id, "routine": task, "host": session["sessionId"] }))
}

fn answer(session: &Value) -> Option<Value> {
    let id = session["cliSessionId"].as_str()?;
    let answer = &session["answerBox"];
    let after = answer["afterUuid"].as_str()?;
    if session["lastAssistantUuid"].as_str() != Some(after) {
        return None;
    }
    if looked(session).is_some() {
        return None;
    }
    Some(json!({ "session_id": id, "after": after, "ask": answer["ask"], "actions": answer["actions"] }))
}

fn looked(session: &Value) -> Option<Value> {
    let id = session["cliSessionId"].as_str()?;
    let focused = session["lastFocusedAt"].as_u64()?;
    let ended = session["lastTurnEdgeAt"].as_u64()?;
    (focused > ended).then(|| json!({ "session_id": id, "at": focused }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(last: &str) -> Value {
        json!({
            "cliSessionId": "s1",
            "lastAssistantUuid": last,
            "answerBox": { "afterUuid": "m1", "recap": "Done.", "ask": "Commit it?", "actions": [{ "action": "commit" }, { "label": "Not yet" }] },
        })
    }

    #[test]
    fn the_newest_usage_sample_is_sent() {
        let history =
            json!({ "version": 2, "samples": [{ "t": 3, "u": { "fh": 9 } }, { "t": 5, "u": { "fh": 19 } }, { "t": 4, "u": { "fh": 1 } }] });
        assert_eq!(latest(&history).map(|sample| sample["u"]["fh"].clone()), Some(json!(19)));
        assert!(latest(&json!({ "version": 2 })).is_none());
    }

    #[test]
    fn the_box_after_the_last_message_is_sent() {
        let sent = answer(&session("m1")).expect("the box belongs to the last message");
        assert_eq!(sent["session_id"], "s1");
        assert_eq!(sent["ask"], "Commit it?");
        assert_eq!(sent["actions"][1]["label"], "Not yet");
    }

    #[test]
    fn a_box_left_from_an_earlier_turn_is_not_sent() {
        assert!(answer(&session("m2")).is_none());
        assert!(answer(&json!({ "cliSessionId": "s1", "lastAssistantUuid": "m1" })).is_none());
    }

    #[test]
    fn the_same_box_in_a_later_turn_is_sent_again() {
        let mut later = session("m2");
        later["answerBox"]["afterUuid"] = json!("m2");
        assert_ne!(answer(&later), answer(&session("m1")), "the same question and buttons a turn later are a new box");
    }

    #[test]
    fn opening_the_session_after_its_turn_ended_is_told_and_its_box_is_no_longer_sent() {
        let mut opened = session("m1");
        opened["lastTurnEdgeAt"] = json!(2000);
        opened["lastFocusedAt"] = json!(1000);
        assert!(looked(&opened).is_none(), "a look before the turn ended did not see its question");
        assert!(answer(&opened).is_some());
        opened["lastFocusedAt"] = json!(3000);
        assert_eq!(looked(&opened).map(|look| look["session_id"].clone()), Some(json!("s1")));
        assert!(answer(&opened).is_none(), "a box already seen in the app is not sent");
    }

    #[test]
    fn a_scheduled_run_is_told_apart_with_its_host() {
        let run = json!({ "cliSessionId": "9f7f", "sessionId": "local_151a", "scheduledTaskId": "dream", "title": "Dream" });
        let told = routine(&run).expect("a routine run");
        assert_eq!(told["session_id"], "9f7f");
        assert_eq!(told["routine"], "dream");
        assert_eq!(told["host"], "local_151a");
        assert!(routine(&session("m1")).is_none());
    }

    #[test]
    fn only_the_app_s_session_files_are_read() {
        assert!(watched(Path::new("a/b/local_48f9.json")));
        assert!(!watched(Path::new("a/b/local_48f9.json.tmp")));
        assert!(!watched(Path::new("a/b/settings.json")));
    }
}
