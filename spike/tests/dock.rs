use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{WaitForInputIdle, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SetWindowPos,
    ShowWindow, GW_HWNDPREV, PBT_APMRESUMEAUTOMATIC, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWMINNOACTIVE, WM_APP, WM_DISPLAYCHANGE,
    WM_POWERBROADCAST,
};

const PORTS: std::ops::RangeInclusive<u16> = 47831..=47850;
const IDLE_PORT: &str = "47899";
const LINGER: Duration = Duration::from_secs(30);
const DESKTOP: &str = "claude/event?entry=claude-desktop&host=local_test&attended=1&pid=";
const ASK: &str = "claude/ask?entry=claude-desktop&host=local_test&attended=1&pid=";
const CLI_ASK: &str = "claude/ask?entry=cli&host=&attended=1&pid=";
const CLI: &str = "claude/event?entry=cli&host=&attended=1&pid=";
const ONLINE_MSG: u32 = WM_APP + 9;

static ONE_DOCK: Mutex<()> = Mutex::new(());
static PORT: Port = Port(OnceLock::new());

struct Port(OnceLock<Claimed>);

struct Claimed {
    port: String,
    _lock: File,
}

impl Port {
    fn as_str(&self) -> &str {
        &self.0.get_or_init(claim_port).port
    }
}

impl fmt::Display for Port {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn claim_port() -> Claimed {
    for port in PORTS {
        let lock = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{port}.lock"));
        let Ok(file) = OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(&lock) else {
            continue;
        };
        if TcpListener::bind(("127.0.0.1", port)).is_err() {
            continue;
        }
        return Claimed { port: port.to_string(), _lock: file };
    }
    panic!("every test port from {} to {} is taken by another test run", PORTS.start(), PORTS.end());
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn dock(port: &str, args: &[&str], input: Option<&str>) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_marbles-cli"))
        .args(args)
        .env("SMART_DOCK_PORT", port)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start marbles-cli.exe");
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

fn exited_cleanly(child: &mut Child) -> bool {
    let result = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 5000) };
    if result != WAIT_OBJECT_0 {
        let _ = child.kill();
    }
    child.wait().is_ok_and(|status| status.success()) && result == WAIT_OBJECT_0
}

fn app_data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.appdata"))
}

fn widget_feeds() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let days = (0..18).map(|day| (now - day * 86_400, day));
    let coins: Vec<_> = days.clone().map(|(at, day)| json!([at * 1000, 67000 - day * 37])).collect();
    let pairs: Vec<_> = days.map(|(at, day)| json!({"timestamp": at, "bid": 5.85 + day as f64 * 0.01})).collect();
    json!({
        "https://api.coingecko.com/api/v3/simple/price?": {"bitcoin":{"usd":67000,"usd_24h_change":0.61}, "ethereum":{"usd":2100}},
        "https://api.coingecko.com/api/v3/coins/": {"prices":coins},
        "https://economia.awesomeapi.com.br/json/last/": {"EURBRL":{"bid":"5.85","pctChange":"-0.21"}},
        "https://economia.awesomeapi.com.br/json/daily/": pairs,
        "https://get.geojs.io/": {"city":"Lisbon","latitude":38.72,"longitude":-9.13},
        "https://geocoding-api.open-meteo.com/": {"results":[{"name":"Goiânia","latitude":-16.68,"longitude":-49.25}]},
        "https://api.open-meteo.com/": {"current":{"temperature_2m":18,"weather_code":3,"is_day":1}}
    })
    .to_string()
}

fn island_command(real_codex: bool) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_Marbles"));
    command.env("SMART_DOCK_PORT", PORT.as_str()).env("APPDATA", app_data()).env("LOCALAPPDATA", app_data());
    command.env("SMART_DOCK_TEST_FEEDS", widget_feeds());
    if !real_codex {
        let home = app_data().join("codex");
        std::fs::create_dir_all(home.join("sessions")).expect("make the stand-in Codex sessions folder");
        command.env("CODEX_HOME", home);
    }
    command
}

fn desktop_sessions() -> std::path::PathBuf {
    app_data().join("Claude").join("claude-code-sessions").join("account").join("org")
}

fn settings_file() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.settings.json"))
}

fn version_file() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.version"))
}

fn state_file() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.state.json"))
}

fn beside(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.{name}"))
}

#[derive(Default)]
struct Launch<'a> {
    from: Option<&'a str>,
    layout: Option<Value>,
    claude: Option<&'a std::path::Path>,
    phases: Option<&'a str>,
    desktop: bool,
    crashed: bool,
    real_codex: bool,
}

impl Dock {
    fn start() -> Self {
        Self::launch(Launch::default())
    }

    fn legacy() -> Self {
        Self::launch(Launch { phases: Some("none"), ..Launch::default() })
    }

    fn again(mut self) -> Self {
        let quit = self.run(&["quit"]);
        assert_eq!(quit.code, 0, "{}", quit.err);
        assert!(exited_cleanly(&mut self.island), "the test dock did not shut down cleanly before the restart");
        self.island = island_command(false).spawn().expect("start the island");
        self.ready();
        self
    }

    fn laid_out(dock: Value) -> Self {
        Self::launch(Launch { layout: Some(dock), ..Launch::default() })
    }

    fn legacy_laid_out(dock: Value) -> Self {
        Self::launch(Launch { layout: Some(dock), phases: Some("none"), ..Launch::default() })
    }

    fn with_desktop(dock: Value) -> Self {
        Self::launch(Launch { layout: Some(dock), desktop: true, ..Launch::default() })
    }

    fn with_claude(dock: Value, claude: &std::path::Path) -> Self {
        Self::launch(Launch { layout: Some(dock), claude: Some(claude), ..Launch::default() })
    }

    fn launch(launch: Launch<'_>) -> Self {
        let Launch { from, layout, claude, phases, desktop, crashed, real_codex } = launch;
        let turn = ONE_DOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = std::fs::remove_file(version_file());
        let _ = std::fs::remove_file(state_file());
        let _ = std::fs::remove_file(beside("crash.dmp"));
        let _ = std::fs::remove_file(beside("crash.log"));
        if crashed {
            std::fs::write(beside("crash.dmp"), b"stand-in snapshot").expect("write a stand-in crash snapshot");
            std::fs::write(beside("crash.log"), b"stand-in log").expect("write a stand-in crash log");
        }
        if let Some(from) = from {
            std::fs::write(version_file(), from).expect("write the last version that ran");
        }
        let saved = layout.map(|dock| json!({ "dock": dock })).unwrap_or_else(|| json!({}));
        std::fs::write(settings_file(), saved.to_string()).expect("write the saved settings");
        std::fs::create_dir_all(desktop_sessions()).expect("make the stand-in Claude Desktop folder");
        let _ = std::fs::remove_file(app_data().join("Claude/plan-usage-history.json"));
        let mut command = island_command(real_codex);
        if let Some(phases) = phases {
            command.env("MARBLES_PHASES", phases);
        }
        if desktop {
            command.env("SMART_DOCK_DESKTOP", "1");
        }
        if let Some(claude) = claude {
            command.env("CLAUDE_CONFIG_DIR", claude);
        }
        let island = command.spawn().expect("start the island");
        let dock = Dock { island, _turn: turn };
        dock.ready();
        dock
    }

    fn ready(&self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let port = PORT.as_str().parse().unwrap();
        while marbles::post(port, "dock/state", b"", Duration::from_millis(150)).is_err() {
            assert!(Instant::now() < deadline, "the test dock did not answer within 10 s");
            thread::sleep(Duration::from_millis(20));
        }
        let read = |s: &Value| s["bars"].as_array().is_some_and(|bars| bars.iter().all(|bar| !bar["free"].is_null()));
        self.wait_for("every taskbar's first reading", read);
    }

    fn run(&self, args: &[&str]) -> Run {
        dock(PORT.as_str(), args, None)
    }

    #[track_caller]
    fn assert_shot(&self) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("dock.png");
        let shot = self.run(&["shot", &file.to_string_lossy()]);
        assert_eq!(shot.code, 0, "{}", shot.err);
        let mut header = [0u8; 24];
        File::open(file).unwrap().read_exact(&mut header).unwrap();
        assert_eq!(&header[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&header[12..16], b"IHDR");
        assert_ne!(&header[16..20], &[0; 4], "zero width");
        assert_ne!(&header[20..24], &[0; 4], "zero height");
    }

    #[track_caller]
    fn ui(&self, args: &[&str]) -> Value {
        let run = self.run(args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
        serde_json::from_str(&run.out).unwrap()
    }

    #[track_caller]
    fn state(&self) -> Value {
        let reply = marbles::post(PORT.as_str().parse().unwrap(), "dock/state", b"", Duration::from_secs(5)).expect("read dock state");
        serde_json::from_str(&reply).expect("state is JSON")
    }

    #[track_caller]
    fn event(&self, route: &str, body: Value) {
        marbles::post(PORT.as_str().parse().unwrap(), route, &serde_json::to_vec(&body).unwrap(), Duration::from_secs(5))
            .unwrap_or_else(|why| panic!("posting {route} failed: {why}"));
    }

    fn send(&self, route: &str, body: Value) -> Run {
        dock(PORT.as_str(), &["send", route], Some(&body.to_string()))
    }

    #[track_caller]
    fn wait_for(&self, what: &str, test: impl Fn(&Value) -> bool) -> Value {
        self.within(what, Duration::from_secs(5), test)
    }

    #[track_caller]
    fn within(&self, what: &str, time: Duration, test: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + time;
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
        let _ = marbles::post(PORT.as_str().parse().unwrap(), "dock/quit", b"", Duration::from_secs(2));
        let clean = exited_cleanly(&mut self.island);
        if !thread::panicking() {
            assert!(clean, "the test dock crashed or did not shut down in 5 s");
        }
    }
}

struct App(Child);

impl App {
    fn start(exe: &str) -> Self {
        let child = Command::new(exe).spawn().unwrap_or_else(|error| panic!("start {exe}: {error}"));
        unsafe { WaitForInputIdle(HANDLE(child.as_raw_handle()), 5000) };
        Self(child)
    }

    fn id(&self) -> u32 {
        self.0.id()
    }

    fn close(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.close();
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
fn update_from_the_build_folder_says_not_installed() {
    let run = dock(IDLE_PORT, &["update"], None);
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(run.out.contains("not installed"), "{}", run.out);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_startup_shows_news_once_keeps_the_guide_and_discards_a_local_crash() {
    let dock = Dock::launch(Launch {
        from: Some("0.0.1"),
        layout: Some(json!({ "lanes": [["clocks"], ["welcome"]], "auto_detect": false })),
        crashed: true,
        ..Launch::default()
    });
    let state = dock.wait_for("the What's new marble", |s| shown(s, "news"));
    let mut title = format!("Updated to {}", env!("CARGO_PKG_VERSION"));
    if title.chars().count() > 18 {
        title = "Updated".into();
    }
    assert_eq!(texts_of(&state, "news"), [title, "What's new".into()]);
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "news"]).out).unwrap();
    assert_eq!(open["source"], "news");
    assert!(open["sections"][0]["notes"].as_array().is_some_and(|notes| !notes.is_empty()), "{open}");
    dock.run(&["card", "close"]);
    let closed = Instant::now();
    check_welcome(&dock);
    check_crash(&dock);
    thread::sleep(Duration::from_secs(3).saturating_sub(closed.elapsed()));
    assert!(shown(&dock.state(), "news"), "seen, it stays a while in case the user looks again");
    let again = dock.again();
    assert!(!shown(&again.state(), "news"), "What's new shows once");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_first_run_starts_straight_into_its_marbles_with_no_account() {
    let _ = std::fs::remove_file(beside("account"));
    let _ = std::fs::remove_file(beside("google"));
    let dock = Dock::start();
    let state = dock.wait_for("a marble on the taskbar", |s| s["visible"].as_array().is_some_and(|lanes| !lanes.is_empty()));
    let cli = dock.run(&["state"]);
    assert_eq!(cli.code, 0, "{}", cli.err);
    assert_eq!(serde_json::from_str::<Value>(&cli.out).unwrap()["visible"], state["visible"]);
    assert!(!shown(&state, "account"), "there is no account marble: {state}");
    let pushed = dock
        .send("island/welcome-in", json!({ "kind": "own", "title": "Welcome in", "parts": [["glyph", "spark"], ["title", "Welcome in"]] }));
    assert_eq!(pushed.code, 0, "an island is taken on the first run: {}", pushed.err);
    let menu: Value = serde_json::from_str(&dock.run(&["menu", "tray"]).out).unwrap();
    assert!(entry(&menu, "signout").is_none(), "nothing to sign out of: {menu}");
    assert!(!beside("account").exists() && !beside("google").exists(), "no account file is written");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_saved_layout_naming_removed_marbles_loads_the_rest() {
    let dock = Dock::laid_out(json!({ "lanes": [["account"], ["feedback"], ["clocks"]], "auto_detect": false }));
    let state = dock.wait_for("the clocks", |s| shown(s, "clocks"));
    assert_eq!(state["visible"], json!([["clocks"]]), "{state}");
    assert_eq!(state["lanes"], json!([["clocks"]]), "the names of removed marbles are dropped: {state}");
}

fn check_crash(dock: &Dock) {
    let state = dock.wait_for("the crash marble", |s| shown(s, "report"));
    assert_eq!(texts_of(&state, "report"), ["Marbles crashed", "report it?"]);
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "report"]).out).unwrap();
    assert_eq!(open["sections"][0]["rows"], json!(["report|github", "report|log", "report|dismiss"]), "{open}");
    assert_eq!(open["items"][0]["status"]["texts"], json!(["Report on GitHub"]), "{open}");
    assert_eq!(open["items"][1]["status"]["texts"], json!(["Open log folder"]), "{open}");
    dock.run(&["press", "report|dismiss"]);
    dock.run(&["card", "close"]);
    dock.wait_for("the crash marble gone", |s| !shown(s, "report"));
    assert!(!beside("crash.dmp").exists(), "dismissed, the crash is forgotten");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn starting_marbles_again_shows_the_running_dock_instead_of_a_second_copy() {
    let dock = Dock::laid_out(json!({ "lanes": [["clocks"]] }));
    dock.wait_for("the clock marble", |s| shown(s, "clocks"));
    dock.run(&["card", "close"]);
    let mut again = island_command(false).spawn().expect("start Marbles a second time");
    assert!(exited_cleanly(&mut again), "the second Marbles failed or kept running beside the first");
    let state = dock.wait_for("the running dock's card", |s| s["card"]["open"] == true);
    assert_eq!(state["source"], "clocks");
}

fn check_welcome(dock: &Dock) {
    let state = dock.wait_for("the Make it yours marble", |s| shown(s, "welcome"));
    assert_eq!(texts_of(&state, "welcome"), ["Make it yours"]);
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "welcome"]).out).unwrap();
    assert_eq!(open["source"], "welcome");
    assert_eq!(open["sections"][0]["rows"], json!(["welcome|copy", "welcome|guide"]), "{open}");
    assert_eq!(open["items"][0]["status"]["texts"], json!(["Copy a prompt", "for your AI"]), "{open}");
    assert_eq!(open["items"][1]["status"]["texts"], json!(["Open the guide", "Examples"]), "{open}");
    dock.run(&["card", "close"]);
    assert!(shown(&dock.state(), "welcome"), "seen, it stays a while in case the user looks again");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_tracks_the_title_step_background_work_and_completion() {
    let dock = Dock::start();
    let dir = tempfile::TempDir::new().unwrap();
    let transcript = dir.path().join("run.jsonl");
    std::fs::write(&transcript, "{\"type\":\"custom-title\",\"customTitle\":\"Tower balance pass\"}\n").unwrap();
    dock.event(DESKTOP, hook("UserPromptSubmit", json!({ "transcript_path": transcript.to_string_lossy() })));
    let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "dotnet test", "description": "Run the balance tests" } });
    dock.event(DESKTOP, hook("PreToolUse", bash));
    let state = dock.wait_for("the session row", |s| s["items"][0]["activity"] == "Run the balance tests");
    let item = &state["items"][0];
    assert_eq!(item["name"], "Tower balance pass");
    assert_eq!(item["source"], "Desktop");
    let texts = item["status"]["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert_eq!(texts[0], "Tower balance pass");
    let step = texts[1].as_str().unwrap().trim_end_matches('…');
    assert!(!step.is_empty() && "Run the balance tests".starts_with(step), "the row shows the step it is on: {texts:?}");

    let watch = json!({ "tool_name": "Bash", "tool_input": { "command": "gh run watch", "description": "Wait for the release build", "run_in_background": true },
        "tool_response": { "backgroundTaskId": "b1" } });
    dock.event(DESKTOP, hook("PostToolUse", watch));
    dock.event(DESKTOP, hook("Stop", json!({ "last_assistant_message": "I'll be told when the build finishes." })));
    let state = dock.wait_for("the marble to say work runs in the background", |s| {
        texts_of(s, "claude").last().is_some_and(|t| t.contains("background"))
    });
    assert_eq!(state["items"][0]["busy"], true, "the marble still shows work: {state}");
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    let row = &opened["items"][0];
    assert_eq!(row["busy"], true, "{opened}");
    assert_eq!(row["activity"], "Wait for the release build", "the row names the work: {opened}");
    dock.assert_shot();
    dock.run(&["card", "close"]);

    let notice = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>";
    std::fs::write(&transcript, format!("{}\n", json!({ "type": "queue-operation", "operation": "enqueue", "content": notice }))).unwrap();
    dock.event(DESKTOP, hook("Stop", json!({ "last_assistant_message": "The build passed." })));
    let state =
        dock.wait_for("the marble to settle once the work ends", |s| texts_of(s, "claude").last().is_some_and(|t| t.starts_with("done")));
    assert_eq!(state["items"][0]["busy"], false, "{state}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_answers_a_single_question_then_confirms_multiple_selections() {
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

    let platforms = json!({ "question": "Which platforms?", "multiSelect": true,
        "options": [{ "label": "Windows" }, { "label": "Mac" }, { "label": "Linux" }] });
    let question = hook(
        "PermissionRequest",
        json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Ship tonight?",
            "multiSelect": false, "options": [{ "label": "Ship it" }, { "label": "Wait" }] }, platforms] } }),
    );
    let held = thread::spawn(move || dock_send_blocking(question));
    let state = dock.wait_for("the first question", |s| s["items"][0]["ask"]["step"] == json!([1, 2]));
    assert_eq!(state["items"][0]["ask"]["options"], json!(["Ship it", "Wait"]));
    assert_eq!(state["card"]["question"], "claude|e2e", "the card rises as the question");
    let next: Value = serde_json::from_str(&dock.run(&["press", "e2e", "0"]).out).unwrap();
    assert_eq!(next["card"]["open"], true, "the card stays for the next question");
    let ask = &next["items"][0]["ask"];
    assert_eq!((&ask["text"], &ask["step"]), (&json!("Which platforms?"), &json!([2, 2])));
    assert!(ask["confirm"].is_string(), "a multi-select has a button that sends the picks: {ask}");
    dock.run(&["press", "e2e", "0"]);
    let picked: Value = serde_json::from_str(&dock.run(&["press", "e2e", "2"]).out).unwrap();
    assert_eq!(picked["items"][0]["ask"]["picked"], json!([0, 2]), "each press toggles one platform");
    assert_eq!(picked["card"]["open"], true, "toggling keeps the card up");
    dock.assert_shot();
    let sent: Value = serde_json::from_str(&dock.run(&["press", "e2e", "3"]).out).unwrap();
    assert!(sent["card"]["result"].is_string(), "the card confirms the answers: {sent}");
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    let answers = &reply["hookSpecificOutput"]["decision"]["updatedInput"]["answers"];
    assert_eq!(answers, &json!({ "Ship tonight?": "Ship it", "Which platforms?": "Windows, Linux" }));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_protects_live_permissions_then_denies_desktop_and_allows_cli() {
    let dock = Dock::start();
    let permission = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build --release" } }));
    let held = thread::spawn(move || dock_send_blocking(permission));
    let state = dock.wait_for("the permission", |s| s["items"][0]["ask"]["code"] == "cargo build --release");
    assert_eq!(state["items"][0]["ask"]["text"], "Claude wants to run");
    assert_eq!(state["items"][0]["ask"]["options"], json!(["Allow once", "Deny"]));
    assert_eq!(state["card"]["open"], true, "a new permission opens the card");
    assert_eq!(state["card"]["question"], "claude|e2e", "the card rises as the permission alone");
    assert_eq!(state["items"][0]["dismissible"], false);
    assert_eq!(dock.run(&["press", "claude|e2e", "dismiss"]).code, 0);
    assert_eq!(dock.state()["card"]["question"], "claude|e2e", "dismiss never answers or hides a permission");
    assert!(!held.is_finished());
    dock.run(&["card", "close"]);
    let hovered: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(hovered["card"]["question"], "claude|e2e", "the card stays the permission while Claude waits on it");
    let answered: Value = serde_json::from_str(&dock.run(&["press", "e2e", "1"]).out).unwrap();
    assert_eq!(answered["card"]["result"], "Denied");
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "deny");
    dock.run(&["card", "close"]);
    dock.event(DESKTOP, hook("SessionEnd", json!({})));

    let permission = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo fmt" } }));
    let held = thread::spawn(move || crate::dock(PORT.as_str(), &["send", CLI_ASK], Some(&permission.to_string())).out);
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
fn agent_card_keeps_unseen_results_across_restart_and_clears_seen_ones() {
    let live = format!("{DESKTOP}{}", std::process::id());
    let done = |s: &Value| s["items"][0]["status"]["texts"][1].as_str().is_some_and(|t| t.starts_with("done"));
    let dock = Dock::start();
    dock.event(&live, hook("UserPromptSubmit", json!({})));
    dock.event(&live, hook("Stop", json!({})));
    dock.wait_for("the finished session", done);
    let dock = dock.again();
    let state = dock.state();
    assert!(done(&state), "the session is back after a restart: {state}");
    assert_eq!(state["items"][0]["source"], "Desktop");
    dock.event(&live, hook("SessionEnd", json!({})));
    dock.wait_for("the session to end", |s| s["items"].as_array().is_some_and(Vec::is_empty));

    dock.event(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.event(DESKTOP, hook("Stop", json!({})));
    let done = |s: &Value| s["island"]["status"]["texts"][1].as_str().is_some_and(|t| t.starts_with("done"));
    dock.wait_for("the finished session on the island", done);
    let open: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(open["card"]["open"], true);
    assert_eq!(open["items"][0]["key"], "claude|e2e", "the card shows the finished row");
    dock.run(&["card", "close"]);
    let state = dock.wait_for("the island to go back to idle", |s| !done(s));
    assert_eq!(state["items"], json!([]), "the finished row has left the card");
    assert_eq!(state["island"]["status"]["tone"], "Calm");
    dock.event(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.wait_for("the next prompt to bring the session back", |s| s["items"][0]["busy"] == true);
    dock.event(DESKTOP, hook("SessionEnd", json!({})));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_success_leaves_once_the_card_has_shown_it() {
    let dock = Dock::start();
    dock.send("island/render", render("success", 1.0, "done"));
    dock.wait_for("the finished render", |s| island(s, "island/render")["status"]["tone"] == "Success");
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "island/render"]).out).unwrap();
    assert_eq!(open["source"], "island/render");
    dock.run(&["card", "close"]);
    let state = dock.wait_for("the render to leave", |s| s["lanes"] == json!([["claude"]]));
    assert!(!state["sources"].as_array().unwrap().contains(&json!("island/render")));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn opening_the_card_of_a_marble_off_the_taskbar_is_refused() {
    let dock = Dock::start();
    dock.send("island/dollar", json!({ "kind": "widget", "title": "Dollar", "parts": [["glyph", "chart"], ["title", "R$ 5.40"]] }));
    dock.wait_for("the waiting widget", |s| s["sources"].as_array().is_some_and(|ids| ids.contains(&json!("island/dollar"))));
    let waiting = dock.run(&["card", "open", "island/dollar"]);
    assert_eq!(waiting.code, 1);
    assert!(waiting.err.contains("pick show:island/dollar"), "{}", waiting.err);
    let state: Value = serde_json::from_str(&dock.run(&["state"]).out).unwrap();
    assert_eq!(state["card"]["open"], false, "no other marble's card opens in its place");
    let unknown = dock.run(&["card", "open", "island/nothing"]);
    assert_eq!(unknown.code, 1);
    assert!(unknown.err.contains("no island"), "{}", unknown.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_keeps_a_follow_up_until_the_next_prompt() {
    let dock = Dock::start();
    dock.event(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.event(DESKTOP, hook("Stop", json!({ "last_assistant_message": "All green.\n\nCommit both fixes?" })));
    let state = dock.wait_for("the waiting row", |s| s["items"][0]["status"]["tone"] == "Attention");
    assert_eq!(state["items"][0]["status"]["texts"], json!(["match-defense", "follow-up"]));
    assert_eq!(state["items"][0]["ask"]["text"], "Commit both fixes?");
    let state = dock.wait_for("the question card", |s| s["card"]["question"] == "claude|e2e");
    assert_eq!(state["card"]["open"], true, "a new closing question rises as its own card");
    dock.run(&["card", "close"]);
    let hovered: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(hovered["card"]["question"], Value::Null, "later, hovering shows the session list again");
    dock.event(DESKTOP, hook("UserPromptSubmit", json!({})));
    dock.wait_for("the row to work again", |s| s["items"][0]["busy"] == true);
    dock.event(DESKTOP, hook("SessionEnd", json!({})));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_keeps_unopened_rows_amber_and_only_resurfaces_new_questions() {
    let dock = Dock::start();
    let amber = |s: &Value| s["island"]["status"]["tone"] == "Attention";
    dock.event(CLI, hook("UserPromptSubmit", json!({})));
    dock.event(CLI, hook("Stop", json!({ "last_assistant_message": "Commit both fixes?" })));
    dock.wait_for("the question card", |s| amber(s) && s["card"]["open"] == true);
    dock.run(&["card", "close"]);
    dock.run(&["card", "open"]);
    dock.run(&["card", "close"]);
    assert!(amber(&dock.state()), "a look without a click leaves the marble amber");
    dock.run(&["press", "claude|e2e"]);
    let state = dock.wait_for("the calm marble", |s| !amber(s));
    assert_eq!(state["items"][0]["status"]["tone"], "Attention", "the row keeps its amber dot: {state}");
    dock.event(CLI, hook("UserPromptSubmit", json!({})));
    dock.wait_for("the row to work again", |s| s["items"][0]["busy"] == true);
    dock.event(CLI, hook("Stop", json!({ "last_assistant_message": "Push them?" })));
    dock.wait_for("the next question to call again", amber);
    dock.wait_for("the first question card", |s| s["card"]["question"] == "claude|e2e");
    dock.run(&["press", "claude|e2e"]);
    dock.run(&["card", "close"]);
    dock.event(CLI, hook_for("e2e-two", "UserPromptSubmit", json!({})));
    dock.event(CLI, hook_for("e2e-two", "Stop", json!({ "last_assistant_message": "Push them?" })));
    let state = dock.wait_for("the second question card", |s| s["card"]["open"] == true && !s["card"]["question"].is_null());
    assert_eq!(state["card"]["question"], "claude|e2e-two", "the dismissed question must not come back: {state}");
    dock.event(CLI, hook("SessionEnd", json!({})));
    dock.event(CLI, hook_for("e2e-two", "SessionEnd", json!({})));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_refreshes_desktop_buttons_per_turn_and_clears_them_on_focus() {
    let file = desktop_sessions().join("local_e2e.json");
    let _ = std::fs::remove_file(&file);
    let dock = Dock::start();
    let session = |last: &str| {
        let mut data = json!({ "cliSessionId": "e2e", "lastAssistantUuid": last,
            "answerBox": { "afterUuid": last, "ask": "Commit the fix to main?", "actions": [{ "action": "commit" }, { "label": "Not yet" }] } });
        if last == "m2" {
            data["lastTurnEdgeAt"] = json!(2000);
            data["lastFocusedAt"] = json!(1000);
        }
        data
    };
    let buttons = |s: &Value| s["items"][0]["ask"]["options"] == json!(["Commit changes", "Not yet"]);
    for turn in ["m1", "m2"] {
        dock.event(DESKTOP, hook("UserPromptSubmit", json!({})));
        dock.wait_for("the turn to run", |s| s["items"][0]["ask"].is_null() && s["items"][0]["status"]["tone"] != "Attention");
        dock.event(DESKTOP, hook("Stop", json!({ "last_assistant_message": "Commit the fix to `main`?" })));
        dock.wait_for("the waiting row", |s| s["items"][0]["status"]["tone"] == "Attention");
        std::fs::write(&file, session(turn).to_string()).expect("write the stand-in session file");
        let state = dock.wait_for(&format!("the app's buttons after turn {turn}"), buttons);
        assert_eq!(state["items"][0]["ask"]["text"], "Commit the fix to main?");
    }
    let mut on_disk = session("m2");
    dock.wait_for("the app's buttons", buttons);
    on_disk["lastFocusedAt"] = json!(3000);
    std::fs::write(&file, on_disk.to_string()).expect("open the session in the stand-in app");
    let state = dock.wait_for("the question to leave", |s| s["items"][0]["ask"].is_null());
    assert_ne!(state["items"][0]["status"]["tone"], "Attention", "opened in the app, it no longer waits: {state}");
    dock.event(DESKTOP, hook("SessionEnd", json!({})));
    let _ = std::fs::remove_file(&file);
}

fn dock_send_blocking(body: Value) -> String {
    dock(PORT.as_str(), &["send", ASK], Some(&body.to_string())).out
}

fn hook_for(session: &str, name: &str, extra: Value) -> Value {
    let mut body = hook(name, extra);
    body["session_id"] = json!(session);
    body
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_queues_decisions_and_stays_open_on_the_next_one() {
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
fn agent_card_switches_from_saved_desktop_usage_to_live_meters_under_the_session() {
    let dock = Dock::start();
    let folder = app_data().join("Claude");
    let taken = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let history = json!({ "version": 2, "samples": [{ "t": taken, "org": "o1", "u": { "fh": 19, "sd": 36 } }] });
    let writing = folder.join("plan-usage-history.json.tmp");
    std::fs::write(&writing, history.to_string()).unwrap();
    std::fs::rename(&writing, folder.join("plan-usage-history.json")).unwrap();
    let state = dock.wait_for("Desktop's usage on the Claude marble", |s| island(s, "claude")["status"]["texts"] == json!(["5h", "19%"]));
    assert_eq!(island(&state, "claude")["status"]["old"], false, "{state}");
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    let meters = opened["sections"].as_array().into_iter().flatten().find_map(|section| section["meters"].as_array().cloned());
    let notes: Vec<String> = meters.into_iter().flatten().filter_map(|meter| meter["note"].as_str().map(str::to_string)).collect();
    assert_eq!(notes.len(), 2, "{opened}");
    assert!(notes.iter().all(|note| note.starts_with("as of ")), "{notes:?}");
    let _ = std::fs::remove_file(folder.join("plan-usage-history.json"));
    dock.run(&["card", "close"]);

    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let status = "claude/status?entry=claude-desktop&host=local_test&attended=1&pid=";
    dock.send(
        status,
        json!({ "session_id": "e2e",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 },
                             "seven_day": { "used_percentage": 84.0, "resets_at": 4102444800u64 } } }),
    );
    let state = dock.wait_for("the live usage meters", |s| s["sections"][1]["meters"][0]["value"] == "62%");
    assert!(state["sections"][1]["meters"].is_array());
    assert_eq!(state["sections"][0]["rows"], json!(["claude|e2e"]));
    assert_eq!(state["sections"][1]["meters"][0]["label"], "5-hour");
    assert_eq!(state["sections"][1]["meters"][1]["value"], "84%");
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(opened["card"]["open"], true);
    dock.assert_shot();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
}

fn labels(state: &Value, at: usize) -> Vec<String> {
    let tiles = state["sections"][at]["tiles"].as_array().cloned().unwrap_or_default();
    tiles.iter().filter_map(|tile| tile["label"].as_str()).map(str::to_string).collect()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_shows_tiles_and_opens_the_correct_settings_from_merged_empty_states() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon","tokyo"]}"#]);
    dock.run(&["pick", "show:clocks"]);
    dock.run(&["pick", "show:markets"]);
    let alone: Value = serde_json::from_str(&dock.run(&["card", "open", "clocks"]).out).unwrap();
    assert_eq!(alone["source"], "clocks");
    assert_eq!(labels(&alone, 0), ["Lisbon", "Tokyo"]);
    dock.run(&["card", "open", "markets"]);
    let handed = dock.wait_for("the markets card", |s| s["source"] == "markets" && s["card"]["open"] == true);
    assert_eq!(handed["sections"][0]["hero"]["key"], "markets|btc");
    check_weekly_prices(&dock);
    dock.run(&["pick", "merge:clocks:markets"]);
    dock.wait_for("the merged island", |s| s["lanes"].as_array().is_some_and(|l| l.contains(&json!(["clocks", "markets"]))));
    let merged: Value = serde_json::from_str(&dock.run(&["card", "open", "clocks"]).out).unwrap();
    assert_eq!(labels(&merged, 0), ["Lisbon", "Tokyo"]);
    assert_eq!(merged["sections"][1]["hero"]["key"], "markets|btc");
    let market_page = dock.ui(&["card", "down"]);
    assert_eq!(market_page["sections"][0]["hero"]["key"], "markets|btc");
    assert_eq!(market_page["card"]["page"], handed["card"]["page"]);
    assert_ne!(dock.ui(&["card", "prev"])["card"]["page"], market_page["card"]["page"]);
    assert_eq!(labels(&dock.ui(&["card", "first"]), 0), labels(&merged, 0));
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
    dock.ui(&["settings", "clocks", r#"{"cities":[]}"#]);
    dock.ui(&["settings", "markets", r#"{"watch":[]}"#]);
    for (island, row, field) in [("clocks", "add", "cities"), ("markets", "watch", "watch")] {
        let card = dock.ui(&["card", "open", "clocks"]);
        let key = format!("{island}|{row}");
        assert!(card["sections"].as_array().unwrap().iter().any(|s| s["rows"][0] == key), "{key}");
        let sheet = dock.ui(&["press", &key]);
        assert_eq!(sheet["settings"]["target"], island);
        assert_eq!(sheet["settings"]["picker"], field);
        dock.ui(&["settings", "close"]);
    }
    dock.ui(&["card", "close"]);
    dock.ui(&["pick", "show:calendar"]);
    let calendar = dock.ui(&["card", "open", "calendar"]);
    assert!(calendar["sections"][0]["rows"].as_array().unwrap().contains(&json!("calendar|help")));
    let links = dock.ui(&["press", "calendar|help"]);
    assert_eq!(links["settings"]["picker"], "links");
    assert_eq!(links["settings"]["target"], "calendar");
    dock.ui(&["settings", "close"]);
    dock.ui(&["card", "close"]);
    dock.ui(&["settings", "hardware", r#"{"metrics":[]}"#]);
    dock.ui(&["pick", "show:hardware"]);
    dock.wait_for("a first hardware sample", |s| texts_of(s, "hardware").first().is_some_and(|t| t == "Pick metrics"));
    let empty = dock.ui(&["card", "open", "hardware"]);
    assert_eq!(empty["sections"][0]["rows"][0], "hardware|metrics");
    assert_eq!(dock.ui(&["press", "hardware|metrics"])["settings"]["picker"], "metrics");
    dock.ui(&["settings", "close"]);
    dock.ui(&["settings", "hardware", r#"{"metrics":["cpu"]}"#]);
    let history = dock.ui(&["card", "next"]);
    assert!(history["sections"][0]["hero"].is_object());
    assert_ne!(history["card"]["page"]["title"], empty["card"]["page"]["title"]);
}

fn days_charted(state: &Value, at: usize) -> usize {
    state["sections"][at]["hero"]["series"].as_array().map_or(0, Vec::len)
}

fn check_weekly_prices(dock: &Dock) {
    let week = dock.wait_for("the last 7 days charted", |s| {
        s["card"]["page"]["title"] == "Last 7 days" && days_charted(s, 0) == 7 && days_charted(s, 1) == 7
    });
    assert_eq!(week["sections"][0]["hero"]["key"], "markets|btc");
    assert_eq!(week["card"]["page"]["forward"], false);
    assert_eq!(week["card"]["page"]["back"], true);
    let before: Value = serde_json::from_str(&dock.run(&["card", "prev"]).out).unwrap();
    assert_ne!(before["card"]["page"]["title"], "Last 7 days");
    assert_eq!(before["card"]["page"]["forward"], true);
    assert_eq!(days_charted(&before, 0), 7);
    assert_ne!(before["sections"][0]["hero"]["value"], week["sections"][0]["hero"]["value"]);
    dock.run(&["card", "close"]);
    dock.wait_for("the card closed", |s| s["card"]["open"] == false);
    let again: Value = serde_json::from_str(&dock.run(&["card", "open", "markets"]).out).unwrap();
    assert_eq!(again["card"]["page"]["title"], "Last 7 days");
}

fn scroll_of(state: &Value) -> f64 {
    state["settings"]["scroll"]["y"].as_f64().unwrap_or(-1.0)
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_settings_drags_pages_searches_and_keeps_context_on_back() {
    let dock = Dock::legacy();
    let opened: Value = serde_json::from_str(&dock.run(&["settings", "open", "browse"]).out).unwrap();
    let scroll = opened["settings"]["scroll"].clone();
    assert!(scroll.is_object(), "Browse is long enough to scroll: {opened}");
    let (max, view) = (scroll["max"].as_f64().unwrap(), scroll["view"].as_f64().unwrap());
    let thumb = numbers(&scroll["thumb"]);
    let track = numbers(&scroll["track"]);
    assert!(thumb[2] - thumb[0] >= 12, "the bar takes the pointer wider than it draws: {scroll}");
    let (x, y) = ((thumb[0] + thumb[2]) / 2, (thumb[1] + thumb[3]) / 2);

    pointer(&dock, "down", Some((x, y)));
    let held = pointer(&dock, "move", Some((x, y + 60)));
    assert_eq!(held["settings"]["scroll"]["held"], true, "{held}");
    let followed = numbers(&held["settings"]["scroll"]["thumb"]);
    assert!((followed[1] - thumb[1] - 60).abs() <= 1, "the thumb follows the pointer: {thumb:?} to {followed:?}");
    assert!(scroll_of(&held) > 0.0, "{held}");
    assert_eq!(scroll_of(&pointer(&dock, "move", Some((x, y + 2000)))), max, "dragged past the end, it stops at the end");
    assert_eq!(scroll_of(&pointer(&dock, "move", Some((x, y - 2000)))), 0.0, "dragged past the start, it stops at the start");
    pointer(&dock, "move", Some((x, y + 60)));
    let released = pointer(&dock, "up", Some((x, y + 60)));
    assert_eq!(released["settings"]["scroll"]["held"], false, "{released}");
    let kept = scroll_of(&released);
    assert_eq!(scroll_of(&pointer(&dock, "move", Some((x, y + 200)))), kept, "once let go, the pointer no longer drags");
    assert_eq!(scroll_of(&pointer(&dock, "move", Some((x, y - 2000)))), kept);

    let now = numbers(&released["settings"]["scroll"]["thumb"]);
    pointer(&dock, "down", Some((x, (now[1] + now[3]) / 2)));
    pointer(&dock, "move", Some((x, y - 2000)));
    assert_eq!(scroll_of(&pointer(&dock, "up", Some((x, y - 2000)))), 0.0);
    let paged = pointer(&dock, "down", Some((x, track[3] - 2)));
    pointer(&dock, "up", Some((x, track[3] - 2)));
    assert_eq!(scroll_of(&paged), view.min(max), "a press below the thumb turns one page down: {paged}");
    let back = pointer(&dock, "down", Some((x, track[1] + 2)));
    pointer(&dock, "up", Some((x, track[1] + 2)));
    assert_eq!(scroll_of(&back), 0.0, "a press above it turns a page back: {back}");

    let rect = numbers(&opened["settings"]["rect"]);
    let general = (rect[0] + (rect[2] - rect[0]) * 5 / 6, rect[1] + (thumb[1] - rect[1]) * 2 / 3);
    pointer(&dock, "down", Some(general));
    let missed = pointer(&dock, "up", Some((rect[0] + (rect[2] - rect[0]) / 6, general.1)));
    assert_eq!(missed["settings"]["target"], "integrations", "a release over another tab cancels the press");
    pointer(&dock, "down", Some(general));
    let tab = pointer(&dock, "up", Some(general));
    assert_eq!(tab["settings"]["target"], "general", "a press on a tab still opens it: {tab}");
    assert_ne!(dock.run(&["settings", "search", "clock"]).code, 0, "general has no search field");
    let key = |name: &str| dock.ui(&["settings", "key", name])["settings"].clone();
    assert_eq!(key("down")["focus"], "pause");
    let pause = dock.state()["paused"].clone();
    key("enter");
    assert_ne!(dock.state()["paused"], pause);
    key("enter");
    assert_eq!(dock.state()["paused"], pause);
    dock.ui(&["settings", "open", "browse"]);
    dock.ui(&["settings", "search", "zzzzzz"]);
    assert_eq!(key("enter")["target"], "integrations");
    assert_eq!(key("esc")["search"], "");
    dock.ui(&["settings", "search", "clock"]);
    assert_eq!(key("down")["focus"], "settings:clocks");
    assert_eq!(key("right")["focus"], "show:clocks");
    assert_eq!(key("left")["focus"], "settings:clocks");
    assert_eq!(key("enter")["target"], "clocks");
    assert_eq!(key("down")["focus"], "picker:cities");
    assert_eq!(key("enter")["picker"], "cities");
    dock.ui(&["settings", "search", "sao paulo"]);
    key("enter");
    let clocks = dock.ui(&["settings", "clocks"]);
    assert!(clocks["values"]["cities"].as_array().unwrap().contains(&json!("sao-paulo")));
    assert_eq!(key("esc")["search"], "");
    assert!(key("esc")["picker"].is_null());
    let catalog = key("esc");
    assert_eq!(catalog["target"], "integrations");
    assert_eq!(catalog["search"], "clock");
    assert_eq!(key("esc")["open"], true);
    assert_eq!(key("esc")["open"], false);
    let custom = json!({"kind":"widget", "title":"Build queue", "parts":[["glyph","star"],["title","Running"]]});
    assert_eq!(dock.send("island/build", custom).code, 0);
    dock.ui(&["settings", "open", "browse"]);
    dock.ui(&["settings", "search", "build queue"]);
    assert_eq!(key("down")["focus"], "show:island/build");
    key("enter");
    dock.wait_for("a custom result with no settings switches on", |s| shown(s, "island/build"));
}

fn nothing_linked(text: &str) -> bool {
    text == "Connect calendar" || text == "Add your calendar"
}

fn shown(state: &Value, id: &str) -> bool {
    state["visible"].as_array().is_some_and(|lanes| lanes.iter().any(|lane| lane.as_array().is_some_and(|ids| ids.contains(&json!(id)))))
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_dock_with_nothing_on_it_shows_the_first_marble_added() {
    let dock = Dock::laid_out(json!({ "lanes": [["clocks"]], "auto_detect": false }));
    let ghost = json!({ "kind": "own", "title": "Ghost", "app": "smart-dock-e2e-none.exe",
        "tone": "calm", "parts": [["glyph", "spark"], ["title", "Ghost"]] });
    let run = dock.send("island/ghost", ghost);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the ghost in the row", |s| s["lanes"].as_array().is_some_and(|l| l.contains(&json!(["island/ghost"]))));
    dock.run(&["pick", "show:clocks"]);
    dock.wait_for("nothing left on the dock but the ghost waiting for its app", |s| {
        s["lanes"] == json!([["island/ghost"]]) && s["visible"].as_array().is_some_and(|lanes| lanes.is_empty())
    });
    dock.run(&["pick", "show:clocks"]);
    let state = dock.wait_for("the clocks on the taskbar", |s| s["islands"][0]["rect"].is_array());
    assert_eq!(state["islands"][0]["ids"], json!(["clocks"]));
    assert_eq!(state["island"]["shown"], true, "{state}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_app_island_waits_for_its_app_unless_kept() {
    let dock = Dock::legacy();
    let island = json!({ "kind": "own", "title": "Ghost", "app": "smart-dock-e2e-none.exe",
        "tone": "calm", "parts": [["glyph", "spark"], ["title", "Ghost"]] });
    let run = dock.send("island/ghost", island);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the ghost in the row", |s| s["lanes"].as_array().is_some_and(|l| l.contains(&json!(["island/ghost"]))));
    assert!(!shown(&state, "island/ghost"), "its app is not running");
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
fn a_click_on_a_resting_app_island_brings_its_app_forward_instead_of_the_card() {
    let dock = Dock::start();
    let mut app = App::start("charmap.exe");
    let body = json!({ "kind": "own", "title": "Map", "app": "charmap.exe",
        "tone": "calm", "parts": [["glyph", "spark"], ["title", "Map"]] });
    let run = dock.send("island/map", body);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the map island on the taskbar", |s| !island(s, "island/map")["rect"].is_null());
    let rect = rect_of(&state, "island/map");
    pointer(&dock, "down", Some(((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2)));
    let state = pointer(&dock, "up", None);
    app.close();
    assert_eq!(state["card"]["open"], false, "the click went to Character Map, not the card: {state}");
    let log = std::fs::read_to_string(std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.log")));
    assert!(log.unwrap_or_default().contains(&format!("resting click: pid {} raised=true", app.id())));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_click_on_either_side_of_a_merged_island_goes_to_that_side_and_its_card_is_as_wide() {
    let dock = Dock::start();
    let mut map = App::start("charmap.exe");
    let mut about = App::start("winver.exe");
    for (id, title, app) in [("map", "Map", "charmap.exe"), ("about", "About", "winver.exe")] {
        let body = json!({ "kind": "own", "title": title, "app": app, "tone": "calm",
            "parts": [["glyph", "spark"], ["title", title], ["detail", "a longer note"]] });
        let run = dock.send(&format!("island/{id}"), body);
        assert_eq!(run.code, 0, "{}", run.err);
    }
    dock.wait_for("both islands on the taskbar", |s| {
        !island(s, "island/map")["rect"].is_null() && !island(s, "island/about")["rect"].is_null()
    });
    let run = dock.run(&["pick", "merge:island/map:island/about"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state =
        dock.wait_for("one divider between them", |s| island(s, "island/map")["seams"].as_array().is_some_and(|seams| seams.len() == 1));
    let rect = rect_of(&state, "island/map");
    let seam = island(&state, "island/map")["seams"][0][0].as_i64().unwrap();
    let y = (rect[1] + rect[3]) / 2;
    let log = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.log"));
    for (x, pid) in [((rect[0] + seam) / 2, map.id()), ((seam + rect[2]) / 2, about.id())] {
        pointer(&dock, "down", Some((x, y)));
        let state = pointer(&dock, "up", None);
        assert_eq!(state["card"]["open"], false, "the click at {x} went to an app, not the card: {state}");
        let raised = format!("resting click: pid {pid} raised=true");
        assert!(std::fs::read_to_string(&log).unwrap_or_default().contains(&raised), "the click at {x} raised pid {pid}");
    }
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    let card = numbers(&opened["card"]["rect"]);
    map.close();
    about.close();
    assert!(card[2] - card[0] >= rect[2] - rect[0], "the card {card:?} is narrower than its marble {rect:?}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_card_opens_closes_and_shoots() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open"]).out).unwrap();
    assert_eq!(opened["card"]["open"], true);
    dock.assert_shot();
    let closed: Value = serde_json::from_str(&dock.run(&["card", "close"]).out).unwrap();
    assert_eq!(closed["card"]["open"], false);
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
    dock.assert_shot();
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
    let run = dock.send(
        "island/render",
        json!({ "kind": "activity", "title": "Blender", "tone": "attention",
        "parts": [["glyph", "spark"], ["beacon"]] }),
    );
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
    let dock = dock.again();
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

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_claude_card_connects_after_a_backup_and_the_gear_restores_the_original_settings() {
    let config = tempfile::TempDir::new().unwrap();
    let folder = config.path();
    std::fs::write(folder.join("settings.json"), "{ \"model\": \"opus\" }").unwrap();
    let dock = Dock::with_claude(json!({ "lanes": [["claude"]] }), folder);
    dock.wait_for("the Claude marble asking to connect", |s| texts_of(s, "claude") == ["Connect"]);
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    assert_eq!(open["sections"][0]["rows"], json!(["claude|connect"]), "{open}");
    let offer = &open["items"][0];
    assert_eq!(offer["ask"]["options"], json!(["Connect Claude Code"]), "{open}");
    assert!(offer["ask"]["text"].as_str().unwrap_or_default().contains("backs them up first"), "{open}");
    assert!(!folder.join("skills").exists(), "nothing changes before the click");
    let before = folder.join("offer.png");
    let offered = dock.run(&["shot", &before.to_string_lossy(), "3", "250"]);
    assert_eq!(offered.code, 0, "{}", offered.err);
    let frames = folder.join("connect.png");
    let pressed: Value = serde_json::from_str(&dock.run(&["press", "claude|connect", "0"]).out).unwrap();
    assert_eq!(pressed["card"]["result"], "Claude Code connected", "{pressed}");
    assert_eq!(pressed["card"]["open"], true);
    let connected = dock.run(&["shot", &frames.to_string_lossy(), "6", "100"]);
    assert_eq!(connected.code, 0, "{}", connected.err);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["model"], "opus");
    let stop = saved["hooks"]["Stop"][0]["hooks"][0]["command"].as_str().unwrap_or_default();
    assert!(stop.contains(&format!("127.0.0.1:{PORT}/claude/event?")), "{saved}");
    assert_eq!(std::fs::read_to_string(folder.join("settings.json.bak-smartdock1")).unwrap(), "{ \"model\": \"opus\" }");
    assert!(folder.join("skills").join("marbles").join("SKILL.md").exists());
    let state = dock.within("the card to close on its own", Duration::from_secs(5), |s| s["card"]["open"] == false);
    assert!(texts_of(&state, "claude").is_empty(), "the marble is back to its logo: {state}");
    let reopened: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    assert_eq!(reopened["sections"][0]["rows"], json!([]), "{reopened}");

    dock.run(&["card", "close"]);
    let picked = dock.run(&["pick", "do:claude:disconnect"]);
    assert_eq!(picked.code, 0, "{}", picked.err);
    dock.wait_for("the Claude marble asking to connect again", |s| texts_of(s, "claude") == ["Connect"]);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved, json!({ "model": "opus" }), "the settings are as they were before Marbles connected");
    assert!(!folder.join("skills").join("marbles").exists(), "the Marbles skill goes too");
    assert!(folder.join("settings.json.bak-smartdock2").exists(), "the connected settings are backed up first");
}

#[test]
fn marbles_cli_disconnect_undoes_setup_without_a_running_dock() {
    let home = tempfile::TempDir::new().unwrap();
    let config = home.path().join(".claude");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.json"), "{ \"model\": \"opus\" }").unwrap();
    let cli = |verb: &str| {
        Command::new(env!("CARGO_BIN_EXE_marbles-cli"))
            .arg(verb)
            .env("SMART_DOCK_PORT", IDLE_PORT)
            .env("CLAUDE_CONFIG_DIR", &config)
            .env("USERPROFILE", home.path())
            .env("APPDATA", home.path())
            .env("LOCALAPPDATA", home.path())
            .output()
            .unwrap()
    };
    assert!(cli("setup").status.success());
    let ran = cli("disconnect");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success(), "{said}");
    assert!(said.contains("Claude Code: disconnected") && said.contains("skill is removed"), "{said}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(config.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved, json!({ "model": "opus" }));
    assert!(!config.join("skills").join("marbles").exists());
    let again = cli("disconnect");
    assert!(String::from_utf8_lossy(&again.stdout).contains("Claude Code: nothing of Marbles' was left to remove."));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_connected_claude_code_gets_the_marbles_skill_back_when_the_dock_starts() {
    let config = tempfile::TempDir::new().unwrap();
    let folder = config.path();
    let setup = Command::new(env!("CARGO_BIN_EXE_marbles-cli"))
        .arg("setup")
        .env("SMART_DOCK_PORT", PORT.as_str())
        .env("CLAUDE_CONFIG_DIR", folder)
        .env("APPDATA", folder)
        .env("LOCALAPPDATA", folder)
        .output()
        .expect("run marbles-cli setup");
    assert!(setup.status.success(), "{}", String::from_utf8_lossy(&setup.stderr));
    let skill = folder.join("skills").join("marbles").join("SKILL.md");
    std::fs::remove_dir_all(folder.join("skills")).unwrap();
    let settings = std::fs::read_to_string(folder.join("settings.json")).unwrap();
    let dock = Dock::with_claude(json!({ "lanes": [["claude"]] }), folder);
    assert!(skill.exists(), "the skill is back before the dock answers");
    assert_eq!(std::fs::read_to_string(folder.join("settings.json")).unwrap(), settings, "settings.json is left alone");
    assert!(!folder.join("settings.json.bak-smartdock1").exists());
    let state = dock.state();
    assert!(texts_of(&state, "claude").is_empty(), "Claude Code stays connected: {state}");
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
fn widget_ui_cities_and_prices_page_without_changing_the_week() {
    let dock = Dock::legacy();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let run = dock.run(&["settings", "clocks", r#"{"cities":["lisbon","tokyo"]}"#]);
    assert_eq!(run.code, 0, "{}", run.err);
    let reply: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(reply["values"]["cities"], json!(["lisbon", "tokyo"]));
    assert!(
        !reply["fields"].as_array().unwrap().iter().any(|field| field["key"] == "hour24"),
        "the clock follows Windows for 12 or 24 hours"
    );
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
    assert!(entry(&menu, "show:clocks").is_none(), "showing and hiding live in Marbles Settings");
    let tray: Value = serde_json::from_str(&dock.run(&["menu", "tray"]).out).unwrap();
    assert!(entry(&tray, "gear").is_none(), "the tray icon's menu never opens the last marble pointed at");
    assert!(entry(&tray, "merge:clocks:claude").is_none());
    assert!(entry(&tray, "app-settings").is_some());
    assert!(entry(&tray, "show:clocks").is_none());
    dock.run(&["pick", "set:clocks:cities:lisbon"]);
    let state = dock.wait_for("Lisbon to leave", |s| texts_of(s, "clocks").first().is_some_and(|t| t == "Tokyo"));
    assert_eq!(texts_of(&state, "clocks").len(), 2);
    let cities = ["honolulu", "anchorage", "denver", "chicago", "toronto", "lima", "rio", "lisbon", "berlin", "rome", "tokyo"];
    dock.ui(&["settings", "clocks", &json!({"cities":cities}).to_string()]);
    let first = dock.ui(&["card", "open", "clocks"]);
    assert_eq!(first["card"]["list"]["back"], false);
    let last = dock.ui(&["card", "next"]);
    let names: Vec<_> = labels(&first, 0).into_iter().chain(labels(&last, 0)).collect();
    assert_eq!(
        names,
        ["Honolulu", "Anchorage", "Denver", "Chicago", "Toronto", "Lima", "Rio de Janeiro", "Lisbon", "Berlin", "Rome", "Tokyo"]
    );
    assert_eq!(last["card"]["list"]["forward"], false);
    assert_eq!(labels(&dock.ui(&["card", "first"]), 0), labels(&first, 0));
    dock.ui(&["card", "close"]);
    let prices = ["btc", "eth", "eur-brl", "usd-brl", "gbp-brl", "usd-jpy"];
    dock.ui(&["settings", "markets", &json!({"watch":prices}).to_string()]);
    dock.ui(&["pick", "show:markets"]);
    let week = dock.ui(&["card", "open", "markets"]);
    let rest = dock.ui(&["card", "down"]);
    assert_eq!(rest["card"]["page"], week["card"]["page"]);
    let assets =
        |s: &Value| s["sections"].as_array().unwrap().iter().map(|o| o["hero"]["key"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(assets(&week).into_iter().chain(assets(&rest)).collect::<Vec<_>>(), prices.map(|id| format!("markets|{id}")));
    let older = dock.ui(&["card", "prev"]);
    assert_ne!(older["card"]["page"], rest["card"]["page"]);
    assert_eq!(assets(&older), assets(&rest));
    assert_eq!(assets(&dock.ui(&["card", "up"])), assets(&week));
    dock.ui(&["card", "close"]);
    dock.ui(&["pick", "merge:clocks:markets"]);
    let merged = dock.ui(&["card", "open", "clocks"]);
    assert_eq!(labels(&merged, 0), labels(&first, 0));
    assert_eq!(merged["sections"].as_array().unwrap().len(), 1);
    assert_eq!(labels(&dock.ui(&["card", "down"]), 0), labels(&last, 0));
    assert_eq!(assets(&dock.ui(&["card", "down"])), assets(&week));
    let end = dock.ui(&["card", "down"]);
    assert_eq!(assets(&end), assets(&rest));
    assert_eq!(end["card"]["list"]["forward"], false);
    assert_eq!(end["card"]["page"], week["card"]["page"]);
    let past = dock.ui(&["card", "prev"]);
    assert_eq!(past["card"]["page"], older["card"]["page"]);
    assert_eq!(assets(&past), assets(&rest));
    let settings = dock.ui(&["gear", "open", "clocks"]);
    assert_eq!(settings["settings"]["target"], "markets", "the gear follows the member on screen");
    dock.ui(&["settings", "close"]);
    assert_eq!(labels(&dock.ui(&["card", "first"]), 0), labels(&first, 0));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn islands_sit_side_by_side_merge_with_a_divider_and_split_apart() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon"]}"#]);
    dock.run(&["settings", "calendar", r#"{"links":[]}"#]);
    dock.run(&["pick", "show:clocks"]);
    dock.run(&["pick", "show:calendar"]);
    let state = dock.wait_for("three islands", |s| texts_of(s, "calendar").last().is_some_and(|t| nothing_linked(t)));
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]));
    dock.assert_shot();
    let run = dock.run(&["pick", "merge:clocks:calendar"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the merged island", |s| texts_of(s, "clocks").last().is_some_and(|t| nothing_linked(t)));
    assert_eq!(state["lanes"], json!([["claude"], ["clocks", "calendar"]]));
    assert_eq!(texts_of(&state, "clocks")[0], "Lisbon");
    let menu: Value = serde_json::from_str(&dock.run(&["menu", "clocks"]).out).unwrap();
    assert!(entry(&menu, "split:clocks").is_some());
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "clocks"]).out).unwrap();
    assert!(entry(&gear, "paste:calendar:links").is_some());
    assert!(entry(&menu, "merge:clocks:claude").is_none(), "merging is a drop, not a menu entry");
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
    assert!(refused.err.contains("one has to stay"), "{}", refused.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_setting_that_breaks_the_rules_is_refused() {
    let dock = Dock::start();
    let run = dock.run(&["settings", "clocks", r#"{"cities":["atlantis"]}"#]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("atlantis"), "{}", run.err);
    let run = dock.run(&["settings", "calendar", r#"{"links":["file:///c:/secret.ics"]}"#]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("https://"), "{}", run.err);
    let run = dock.run(&["settings", "nowhere"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("no island"), "{}", run.err);
    let run = dock.run(&["pick", "set:clocks:volume"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("no setting"), "{}", run.err);
}

fn stamp(at: u64) -> String {
    let days = (at / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let rest = at % 86_400;
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

fn agenda(state: &Value) -> &Value {
    let sections = state["sections"].as_array().unwrap();
    sections.iter().find(|section| !section["agenda"].is_null()).map_or(&Value::Null, |section| &section["agenda"])
}

const MEETING_LENGTH: u64 = 1800;

fn serve_calendar(events: &[(&str, u64, &str)]) -> String {
    let mut text = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Work\r\n");
    for (name, start, extra) in events {
        let (from, to) = (stamp(*start), stamp(*start + MEETING_LENGTH));
        text.push_str(&format!("BEGIN:VEVENT\r\nUID:{name}\r\nSUMMARY:{name}\r\nDTSTART:{from}\r\nDTEND:{to}\r\n{extra}END:VEVENT\r\n"));
    }
    text.push_str("END:VCALENDAR\r\n");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in calendar");
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/calendar\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(text.as_bytes());
        }
    });
    format!("http://127.0.0.1:{port}/day.ics")
}

fn serve_failing() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the failing stand-in");
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            counter.fetch_add(1, Ordering::SeqCst);
            let _ = stream.write_all(
                b"HTTP/1.1 503 Service Unavailable
Content-Length: 0
Connection: close

",
            );
        }
    });
    (format!("http://127.0.0.1:{port}/day.ics"), asked)
}

fn main_window(pid: u32) -> HWND {
    let mut after = None;
    loop {
        let hwnd = unsafe { FindWindowExW(None, after, w!("IslandSpike"), PCWSTR::null()) }.expect("the dock's own window");
        after = Some(hwnd);
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        if owner == pid {
            return hwnd;
        }
    }
}

fn asked_again(asked: &AtomicUsize, before: usize, what: &str) -> usize {
    let deadline = Instant::now() + Duration::from_secs(5);
    while asked.load(Ordering::SeqCst) <= before {
        assert!(Instant::now() < deadline, "no fetch within 5 s of {what}");
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(Duration::from_millis(500));
    asked.load(Ordering::SeqCst)
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_failed_fetch_is_tried_again_when_the_pc_wakes_or_gets_back_online() {
    let dock = Dock::start();
    let (link, asked) = serve_failing();
    let run = dock.run(&["settings", "calendar", &json!({ "links": [link] }).to_string()]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:calendar"]);
    let failed = asked_again(&asked, 0, "the calendar showing");
    let window = main_window(dock.island.id());
    unsafe { PostMessageW(Some(window), ONLINE_MSG, WPARAM(0), LPARAM(0)) }.unwrap();
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(asked.load(Ordering::SeqCst), failed, "losing the network fetches nothing");
    unsafe { PostMessageW(Some(window), ONLINE_MSG, WPARAM(1), LPARAM(0)) }.unwrap();
    let failed = asked_again(&asked, failed, "the PC getting back online");
    unsafe { PostMessageW(Some(window), WM_POWERBROADCAST, WPARAM(PBT_APMRESUMEAUTOMATIC as usize), LPARAM(0)) }.unwrap();
    asked_again(&asked, failed, "the PC waking from sleep");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn display_changes_that_keep_coming_never_hold_back_the_layout() {
    let dock = Dock::start();
    let log = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.log"));
    let layouts = || {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        text.lines().filter(|line| line.trim_start().split_once(' ').is_some_and(|(_, note)| note.starts_with("layout "))).count()
    };
    let before = layouts();
    let window = main_window(dock.island.id());
    let flood = Instant::now();
    while flood.elapsed() < Duration::from_secs(2) {
        unsafe { PostMessageW(Some(window), WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)) }.unwrap();
        thread::sleep(Duration::from_millis(50));
    }
    assert!(layouts() > before, "the dock lays itself out while display changes keep coming");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_calendar_rises_before_a_meeting_and_pages_through_days_and_events() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let local = unsafe { GetLocalTime() };
    let elapsed = u64::from(local.wHour) * 3600 + u64::from(local.wMinute) * 60 + u64::from(local.wSecond);
    let midnight = now + 86_400 - elapsed;
    let tomorrow = midnight + 12 * 3600;
    let start = now + 100;
    let meet = "X-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nATTENDEE:mailto:a@x.example\r\nATTENDEE:mailto:b@x.example\r\n";
    let busy_day = ["Budget", "Design", "Intro", "Lunch", "Planning", "Review", "Standup"];
    let mut events = vec![("Standup", start, meet), ("Planning", tomorrow, "LOCATION:Room 4\r\n")];
    events.extend(busy_day.map(|name| (name, tomorrow + 86_400, "")));
    let link = serve_calendar(&events);
    let run = dock.run(&["settings", "calendar", &json!({ "links": [link] }).to_string()]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:calendar"]);
    let state = dock.wait_for("the heads-up card", |s| !s["card"]["notice"].is_null() && s["card"]["open"] == true);
    assert_eq!(state["source"], "calendar");
    assert_eq!(state["card"]["notice"]["chip"], "in 2 min");
    assert_eq!(state["card"]["notice"]["text"], "Google Meet \u{b7} 2 people");
    assert_eq!(state["card"]["notice"]["join"], true, "an online meeting's heads-up says it joins");
    dock.assert_shot();
    assert_eq!(island(&state, "calendar")["status"]["tone"], "Attention", "five minutes out, a meeting tints the island");
    assert_eq!(texts_of(&state, "calendar"), ["Standup", "in 2m"]);
    let next: Value = serde_json::from_str(&dock.run(&["card", "next"]).out).unwrap();
    assert!(next["card"]["notice"].is_null(), "stepping to a day leaves the heads-up");
    assert_eq!(next["card"]["page"]["title"], "Tomorrow");
    let overnight = start + MEETING_LENGTH > midnight;
    let slots = agenda(&next).as_array().unwrap();
    assert_eq!(slots.len(), 1 + usize::from(overnight));
    if overnight {
        assert_eq!(slots[0]["name"], "Standup");
        assert_eq!(slots[0]["clickable"], true);
        assert_eq!(slots[0]["hot"], false);
    }
    let planning = slots.last().unwrap();
    assert_eq!(planning["name"], "Planning");
    assert_eq!(planning["note"], "Room 4");
    assert_eq!(planning["clickable"], false);
    let full = dock.ui(&["card", "next"]);
    assert_eq!(full["card"]["list"]["forward"], true);
    let rest = dock.ui(&["card", "down"]);
    assert_eq!(rest["card"]["list"]["forward"], false);
    assert_eq!(rest["card"]["page"], full["card"]["page"]);
    let mut names: Vec<_> =
        [&full, &rest].into_iter().flat_map(|s| agenda(s).as_array().unwrap()).map(|e| e["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, busy_day);
    assert_eq!(agenda(&dock.ui(&["card", "prev"])), agenda(&next));
    let today: Value = serde_json::from_str(&dock.run(&["card", "today"]).out).unwrap();
    assert_eq!(today["card"]["page"]["title"], "Today");
    if start < midnight {
        let first = &agenda(&today)[0];
        assert_eq!((first["name"].as_str(), first["hot"].as_bool()), (Some("Standup"), Some(true)));
        assert_eq!(first["clickable"], true);
    } else {
        assert!(agenda(&today).is_null(), "a reminder for tomorrow does not add a row today");
    }
    let before: Value = serde_json::from_str(&dock.run(&["card", "prev"]).out).unwrap();
    assert_eq!(before["card"]["page"]["title"], "Yesterday");
    assert!(agenda(&before).is_null(), "a day with nothing says so in one row");
    dock.run(&["card", "close"]);
    let again: Value = serde_json::from_str(&dock.run(&["card", "open", "calendar"]).out).unwrap();
    assert_eq!(again["card"]["page"]["title"], "Today", "a closed card comes back on today");
    dock.ui(&["card", "close"]);
    dock.ui(&["pick", "show:clocks"]);
    dock.ui(&["pick", "merge:calendar:clocks"]);
    dock.ui(&["card", "open", "calendar"]);
    let member = dock.ui(&["card", "down"]);
    assert_eq!(member["card"]["page"], again["card"]["page"]);
    assert_eq!(agenda(&dock.ui(&["card", "next"])), agenda(&next));
    let busy = dock.ui(&["card", "next"]);
    assert_eq!(agenda(&busy), agenda(&full));
    assert_eq!(agenda(&dock.ui(&["card", "down"])), agenda(&rest));
    assert_eq!(agenda(&dock.ui(&["card", "prev"])), agenda(&next));
    dock.ui(&["card", "close"]);
    dock.ui(&["pick", "split:calendar"]);
    let gear: Value = serde_json::from_str(&dock.run(&["gear", "calendar"]).out).unwrap();
    assert!(entry(&gear, "drop:calendar:links:0").is_some());
    let run = dock.run(&["pick", "drop:calendar:links:0"]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the calendar without a link", |s| texts_of(s, "calendar").last().is_some_and(|t| nothing_linked(t)));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_online_meeting_that_started_asks_to_be_joined() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let start = now - 90;
    let link = serve_calendar(&[("Standup", start, "X-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\n")]);
    let run = dock.run(&["settings", "calendar", &json!({ "links": [link] }).to_string()]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:calendar"]);
    let key = format!("calendar|meet-{start}");
    let state = dock.wait_for("the join prompt", |s| s["card"]["question"] == key.as_str() && s["card"]["open"] == true);
    assert_eq!(island(&state, "calendar")["status"]["tone"], "Attention");
    assert_eq!(texts_of(&state, "calendar"), ["Standup", "now"]);
    assert_eq!(state["items"][0]["ask"]["options"], json!(["Join", "Dismiss"]));
    let answered: Value = serde_json::from_str(&dock.run(&["press", &key, "1"]).out).unwrap();
    assert_eq!(answered["card"]["question"], Value::Null, "dismissed, the prompt is gone");
    dock.wait_for("the calm island", |s| island(s, "calendar")["status"]["tone"] == "Calm");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_yellow_meeting_without_a_link_is_dismissed_from_its_card() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let start = now - 90;
    let link = serve_calendar(&[("Gira", start, "LOCATION:Room 4\r\n")]);
    let run = dock.run(&["settings", "calendar", &json!({ "links": [link] }).to_string()]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:calendar"]);
    let state = dock.wait_for("the yellow island", |s| island(s, "calendar")["status"]["tone"] == "Attention");
    assert_eq!(texts_of(&state, "calendar"), ["Gira", "now"]);
    assert_eq!(state["card"]["open"], false, "a meeting with no link does not raise the card");
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "calendar"]).out).unwrap();
    assert_eq!(opened["card"]["open"], true);
    assert_eq!(opened["items"][0]["ask"]["options"], json!(["Dismiss"]));
    let key = format!("calendar|meet-{start}");
    dock.assert_shot();
    dock.run(&["press", &key, "0"]);
    let calm = dock.wait_for("the calm island", |s| island(s, "calendar")["status"]["tone"] == "Calm");
    assert!(calm["items"].as_array().unwrap().iter().all(|item| item["ask"].is_null()), "dismissed, the prompt is gone");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_widget_shows_its_agenda_and_rises_once_with_a_calm_heads_up() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let shifts = json!({
        "kind": "widget", "title": "Shifts",
        "parts": [["glyph", "calendar"], ["title", "Standup"], ["detail", "in 2m"]],
        "agenda": [
            { "key": "standup", "when": "14:00", "name": "Standup", "note": "in 2m", "hot": true, "open": "https://meet.example/abc" },
            { "key": "review", "when": "16:30", "name": "Design review", "note": "Room 4" },
        ],
        "notice": { "key": "standup-1400", "name": "Standup", "chip": "in 2 min", "text": "Meet \u{b7} 4 people",
                    "open": "https://meet.example/abc" },
    });
    let run = dock.send("island/shifts", shifts.clone());
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:island/shifts"]);
    let state = dock.wait_for("the heads-up card", |s| !s["card"]["notice"].is_null() && s["card"]["open"] == true);
    assert_eq!(state["source"], "island/shifts");
    assert_eq!(state["card"]["notice"]["key"], "island/shifts|standup-1400");
    assert_eq!(state["card"]["notice"]["chip"], "in 2 min");
    assert_eq!(state["card"]["notice"]["text"], "Meet \u{b7} 4 people");
    assert_eq!(island(&state, "island/shifts")["status"]["tone"], "Calm", "a heads-up never tints the island");
    let agenda = &state["sections"][0]["agenda"];
    assert_eq!(agenda[0]["key"], "island/shifts|standup");
    assert_eq!(
        (agenda[0]["when"].as_str(), agenda[0]["name"].as_str(), agenda[0]["hot"].as_bool()),
        (Some("14:00"), Some("Standup"), Some(true))
    );
    assert_eq!((agenda[1]["name"].as_str(), agenda[1]["note"].as_str()), (Some("Design review"), Some("Room 4")));
    dock.run(&["card", "close"]);
    let run = dock.send("island/shifts", shifts);
    assert_eq!(run.code, 0, "{}", run.err);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(dock.state()["card"]["open"], false, "the same heads-up rises once");
    let run = dock.send(
        "island/shifts",
        json!({ "kind": "widget", "title": "Shifts", "parts": [["glyph", "calendar"]],
        "notice": { "key": "late", "name": "Late shift", "chip": "now", "text": "Bay 2", "tone": "attention" } }),
    );
    assert_eq!(run.code, 1);
    assert!(run.err.contains("always calm"), "{}", run.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_pushed_widget_shows_its_tiles_and_a_refusal_is_a_bad_request() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let visitors = json!({
        "kind": "widget", "title": "Site visitors",
        "parts": [["glyph", "chart"], ["detail", "shop"], ["title", "37 now"], ["divider"], ["detail", "blog"], ["title", "9 now"]],
        "tiles": [
            { "key": "shop", "label": "shop.example.com", "value": "1,284", "note": "today \u{25b2} 12.5%",
              "open": "https://shop.example.com/stats" },
            { "key": "blog", "label": "blog.example.com", "value": "311", "note": "today \u{25bc} 4.1%" },
        ],
    });
    let run = dock.send("island/visitors", visitors);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:island/visitors"]);
    dock.wait_for("the visitors marble", |s| {
        s["islands"].as_array().is_some_and(|l| l.iter().any(|i| i["ids"] == json!(["island/visitors"])))
    });
    let card: Value = serde_json::from_str(&dock.run(&["card", "open", "island/visitors"]).out).unwrap();
    assert_eq!(card["source"], "island/visitors");
    assert_eq!(labels(&card, 0), ["shop.example.com", "blog.example.com"]);
    let tile = &card["sections"][0]["tiles"][0];
    assert_eq!((tile["key"].as_str(), tile["value"].as_str()), (Some("island/visitors|shop"), Some("1,284")));
    dock.run(&["card", "close"]);
    let mut stream = TcpStream::connect(format!("127.0.0.1:{PORT}")).unwrap();
    let body = r#"{"kind":"widget","title":"Site visitors","parts":[["glyph","chart"]],"tone":"alert"}"#;
    let request = format!("POST /island/visitors HTTP/1.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    assert!(response.contains("always calm"), "{response}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_own_island_s_alert_tile_carries_its_tone_and_a_widget_s_is_refused() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let uptime = json!({
        "kind": "own", "title": "Uptime", "tone": "alert",
        "parts": [["glyph", "chart"], ["title", "blog is down"]],
        "tiles": [
            { "key": "shop", "label": "shop.example.com", "value": "Up", "note": "212 ms", "tone": "calm" },
            { "key": "blog", "label": "blog.example.com", "value": "Down", "note": "since 10:42", "tone": "alert",
              "open": "https://blog.example.com" },
            { "key": "docs", "label": "docs.example.com", "value": "Up" },
        ],
    });
    let run = dock.send("island/uptime", uptime);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the uptime marble", |s| !island(s, "island/uptime").is_null());
    let card: Value = serde_json::from_str(&dock.run(&["card", "open", "island/uptime"]).out).unwrap();
    let tiles = card["sections"][0]["tiles"].as_array().cloned().unwrap_or_default();
    let tones: Vec<&str> = tiles.iter().filter_map(|tile| tile["tone"].as_str()).collect();
    assert_eq!(tones, ["Calm", "Alert", "Calm"], "{card}");
    dock.assert_shot();
    dock.run(&["card", "close"]);
    let price = json!({
        "kind": "widget", "title": "Price", "parts": [["glyph", "chart"], ["title", "R$ 312"]],
        "tiles": [{ "key": "boi", "label": "Arroba do boi", "value": "R$ 312", "tone": "alert" }],
    });
    let refused = dock.send("island/price", price);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("tile 1 (boi): a widget is always calm"), "{}", refused.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn state_says_which_marbles_went_round_for_lack_of_room() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let alone =
        dock.send("island/wide-0", json!({ "kind": "activity", "title": "Wide", "parts": [["glyph", "spark"], ["title", "Rendering"]] }));
    assert_eq!(alone.code, 0, "{}", alone.err);
    let roomy = dock.wait_for("one marble", |s| !island(s, "island/wide-0").is_null());
    assert_eq!(island(&roomy, "island/wide-0")["round"], false);
    for n in 1..14 {
        let body = json!({ "kind": "activity", "title": "Wide",
            "parts": [["glyph", "spark"], ["title", "Rendering shot twelve"], ["detail", "frame 96 of 240"]] });
        let run = dock.send(&format!("island/wide-{n}"), body);
        assert_eq!(run.code, 0, "{}", run.err);
    }
    let round = |s: &Value| {
        let working = |island: &&Value| island["ids"][0].as_str().is_some_and(|id| id.starts_with("island/wide-"));
        s["islands"].as_array().into_iter().flatten().filter(working).find(|island| island["round"] == true).cloned()
    };
    let crowded = dock.wait_for("a working marble gone round", |s| round(s).is_some());
    let marble = round(&crowded).unwrap();
    let rect = &marble["rect"];
    let (width, height) = (rect[2].as_i64().unwrap() - rect[0].as_i64().unwrap(), rect[3].as_i64().unwrap() - rect[1].as_i64().unwrap());
    assert!(width <= height, "a round marble is no wider than it is tall: {rect}");
    assert_eq!(marble["spinning"], true, "a round working marble spins: {marble}");
}

fn stretch_of(state: &Value, rect: &[i64]) -> Option<Vec<i64>> {
    let bars = state["bars"].as_array().cloned().unwrap_or_default();
    let free = bars.iter().flat_map(|bar| bar["free"].as_array().cloned().unwrap_or_default()).map(|free| numbers(&free));
    free.into_iter().find(|free| rect[0] >= free[0] && rect[2] <= free[2] && rect[1] >= free[1] && rect[3] <= free[3])
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_busy_marble_keeps_its_text_when_its_stretch_overflows() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let state = dock.state();
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let busy = json!({ "kind": "activity", "title": "Render",
        "parts": [["glyph", "spark"], ["title", "Rendering shot twelve"], ["detail", "frame 96 of 240"]] });
    let run = dock.send("island/busy", busy);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the busy marble's text", |s| !painted(s, "island/busy").is_empty());
    let bar = numbers(&state["bars"][0]["rect"]);
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let calm = json!({ "kind": "widget", "title": "Visitors",
        "parts": [["glyph", "chart"], ["title", "Visitors on the shop"], ["detail", "1,284 today"]] });
    for n in 0..16 {
        let id = format!("island/calm-{n}");
        let run = dock.send(&id, calm.clone());
        assert_eq!(run.code, 0, "{}", run.err);
        dock.run(&["pick", &format!("show:{id}")]);
        let state = dock.wait_for("the calm marble", |s| !island(s, &id)["rect"].is_null());
        let busy = rect_of(&state, "island/busy");
        let x = (((busy[0] - bar[0]) as f64) / scale - 8.0).round().to_string();
        let run = dock.run(&["move", &id, &x, "0"]);
        assert_eq!(run.code, 0, "{}", run.err);
        let state = dock.state();
        assert_eq!(island(&state, "island/busy")["round"], false, "the busy marble keeps its text: {state}");
        assert_eq!(painted(&state, "island/busy").len(), texts_of(&state, "island/busy").len(), "both its texts show: {state}");
        let home = stretch_of(&state, &rect_of(&state, "island/busy"));
        let calms: Vec<Value> = (0..=n).map(|m| island(&state, &format!("island/calm-{m}"))).collect();
        if !calms.iter().any(|calm| calm["round"] == true) {
            continue;
        }
        for calm in &calms {
            assert!(calm["visiting"].is_null(), "no marble leaves its taskbar to keep its text: {calm}");
            assert_eq!(stretch_of(&state, &numbers(&calm["rect"])), home, "the calm marbles go round where they were put: {calm}");
        }
        return;
    }
    panic!("sixteen calm marbles never crowded the busy marble's stretch");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_crowded_taskbar_rounds_its_marbles_instead_of_sending_them_to_another() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let state = dock.state();
    let bars = state["bars"].as_array().cloned().unwrap_or_default();
    let flat = bars.iter().filter(|bar| bar["edge"] == "Top" || bar["edge"] == "Bottom").count();
    if bars.len() < 2 || flat < 2 || bars[0]["edge"] == "Left" || bars[0]["edge"] == "Right" {
        return;
    }
    let calm = json!({ "kind": "widget", "title": "Visitors",
        "parts": [["glyph", "chart"], ["title", "Visitors on the shop"], ["detail", "1,284 today"]] });
    let mut state = Value::Null;
    for n in 0..16 {
        let id = format!("island/calm-{n}");
        let run = dock.send(&id, calm.clone());
        assert_eq!(run.code, 0, "{}", run.err);
        dock.run(&["pick", &format!("show:{id}")]);
        dock.wait_for("the calm marble", |s| !island(s, &id)["rect"].is_null());
        let run = dock.run(&["move", &id, "-10", "0"]);
        assert_eq!(run.code, 0, "{}", run.err);
        state = dock.state();
        for m in 0..=n {
            let calm = island(&state, &format!("island/calm-{m}"));
            assert!(calm["visiting"].is_null(), "a marble that fits round stays on its own taskbar: {calm}");
            assert_eq!(calm["bar"], bars[0]["id"], "{calm}");
        }
    }
    let round = (0..16).filter(|m| island(&state, &format!("island/calm-{m}"))["round"] == true).count();
    assert!(round > 0, "sixteen marbles crowded the first taskbar: {state}");
}

fn painted(state: &Value, id: &str) -> Vec<String> {
    let list = island(state, id)["painted"]["texts"].as_array().cloned().unwrap_or_default();
    list.iter().filter_map(Value::as_str).map(str::to_string).collect()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_changed_number_counts_to_its_new_value_and_changed_words_swap_at_once() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let price = |text: &str| json!({ "kind": "activity", "title": "Boi", "parts": [["glyph", "chart"], ["title", text]] });
    let run = dock.send("island/boi", price("R$ 3,10"));
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the price marble", |s| painted(s, "island/boi") == ["R$ 3,10"]);

    let run = dock.send("island/boi", price("R$ 9,90"));
    assert_eq!(run.code, 0, "{}", run.err);
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let shown = painted(&dock.state(), "island/boi");
        if shown == ["R$ 9,90"] {
            break;
        }
        assert!(Instant::now() < deadline, "the count never landed on R$ 9,90: {seen:?}");
        seen.extend(shown);
    }
    let between: Vec<u32> = seen
        .iter()
        .filter(|text| *text != "R$ 3,10")
        .map(|text| text.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap())
        .collect();
    assert!(!between.is_empty(), "the marble showed no value between the two: {seen:?}");
    assert!(between.iter().all(|value| *value > 310 && *value < 990), "every step lies between the two values: {seen:?}");

    let run = dock.send("island/boi", price("Market closed"));
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the new words", |s| texts_of(s, "island/boi") == ["Market closed"]);
    assert_eq!(painted(&state, "island/boi"), ["Market closed"], "words do not count: {state}");
}

fn card_counts(dock: &Dock, key: &str, from: u32, to: &str) -> Vec<String> {
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = dock.state();
        let shown = state["card"]["painted"][key].as_str().unwrap_or_default().to_string();
        if shown == to {
            break;
        }
        assert!(Instant::now() < deadline, "{key} never landed on {to}: {seen:?} {state}");
        seen.push(shown);
    }
    let target: u32 = to.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap();
    let (low, high) = (from.min(target), from.max(target));
    let between: Vec<u32> = seen
        .iter()
        .filter_map(|text| text.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())
        .filter(|value| *value != from)
        .collect();
    assert!(!between.is_empty(), "{key} showed no value between: {seen:?}");
    assert!(between.iter().all(|value| *value > low && *value < high), "{key} stepped outside the two values: {seen:?}");
    seen
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_open_card_s_tile_counts_to_its_new_value() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let visitors = |value: &str| {
        json!({
            "kind": "widget", "title": "Site visitors", "parts": [["glyph", "chart"], ["title", "shop"]],
            "tiles": [{ "key": "shop", "label": "shop.example.com", "value": value, "note": "today" }],
        })
    };
    let run = dock.send("island/visitors", visitors("1,284"));
    assert_eq!(run.code, 0, "{}", run.err);
    dock.run(&["pick", "show:island/visitors"]);
    dock.wait_for("the visitors marble", |s| !island(s, "island/visitors").is_null());
    dock.run(&["card", "open", "island/visitors"]);
    let key = "island/visitors|shop|value";
    dock.wait_for("the shop tile", |s| s["card"]["painted"][key] == "1,284");

    let run = dock.send("island/visitors", visitors("1,902"));
    assert_eq!(run.code, 0, "{}", run.err);
    card_counts(&dock, key, 1284, "1,902");

    let run = dock.send("island/visitors", visitors("Paused"));
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the new words", |s| s["sections"][0]["tiles"][0]["value"] == "Paused");
    assert_eq!(state["card"]["painted"][key], "Paused", "words do not count: {state}");
    dock.run(&["card", "close"]);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_open_card_s_usage_counts_to_its_new_value() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let status = "claude/status?entry=claude-desktop&host=local_test&attended=1&pid=";
    let usage = |used: f64| {
        json!({ "session_id": "e2e",
            "rate_limits": { "five_hour": { "used_percentage": used, "resets_at": 4102444800u64 },
                             "seven_day": { "used_percentage": 30.0, "resets_at": 4102444800u64 } } })
    };
    dock.send(status, usage(12.0));
    dock.wait_for("the usage meters", |s| s["sections"][1]["meters"].is_array());
    dock.run(&["card", "open"]);
    let key = "meter|claude|5-hour|value";
    dock.wait_for("the 5-hour meter", |s| s["card"]["painted"][key] == "12%");

    dock.send(status, usage(62.0));
    card_counts(&dock, key, 12, "62%");
    dock.run(&["card", "close"]);
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_group_keeps_its_order_when_a_marble_s_text_grows() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    for id in ["island/near", "island/far"] {
        let run = dock.send(id, json!({ "kind": "activity", "title": "Short", "parts": [["glyph", "spark"]] }));
        assert_eq!(run.code, 0, "{}", run.err);
    }
    let state =
        dock.wait_for("both marbles", |s| !island(s, "island/near")["rect"].is_null() && !island(s, "island/far")["rect"].is_null());
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let bar = numbers(&state["bars"][0]["rect"]);
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let stretches: Vec<Vec<i64>> = state["bars"][0]["free"].as_array().into_iter().flatten().map(numbers).collect();
    let free = stretches.into_iter().max_by_key(|free| free[2] - free[0]).expect("a free stretch");
    let x = |px: i64| (((px - bar[0]) as f64) / scale).round().to_string();
    let run = dock.run(&["move", "island/near", &x(free[2] - (60.0 * scale) as i64)]);
    assert_eq!(run.code, 0, "{}", run.err);
    let near = rect_of(&serde_json::from_str(&run.out).unwrap(), "island/near");
    let run = dock.run(&["move", "island/far", &x(near[0] - (70.0 * scale) as i64)]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state: Value = serde_json::from_str(&run.out).unwrap();
    let (near, far) = (rect_of(&state, "island/near"), rect_of(&state, "island/far"));
    assert!(far[2] <= near[0], "put beside it, the far marble sits left of the near one: {far:?} {near:?}");

    let long = json!({ "kind": "activity", "title": "Long",
        "parts": [["glyph", "spark"], ["title", "Rendering shot twelve"], ["detail", "frame 96 of 240"]] });
    let run = dock.send("island/near", long);
    assert_eq!(run.code, 0, "{}", run.err);
    let width = near[2] - near[0];
    let state = dock.wait_for("the near marble to grow", |s| {
        let rect = rect_of(s, "island/near");
        rect.len() == 4 && rect[2] - rect[0] > width * 3
    });
    let (near, far) = (rect_of(&state, "island/near"), rect_of(&state, "island/far"));
    assert!(far[2] <= near[0], "a longer text keeps the order: {far:?} {near:?}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_new_marble_with_no_room_by_the_tray_lands_where_there_is_room() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let state = dock.state();
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let stretches: Vec<Vec<i64>> = state["bars"][0]["free"].as_array().into_iter().flatten().map(numbers).collect();
    let Some((tray, before)) = stretches.split_last() else {
        return;
    };
    if !before.iter().any(|free| (free[2] - free[0]) as f64 > 400.0 * scale) {
        return;
    }
    let wide = json!({ "kind": "activity", "title": "Wide",
        "parts": [["glyph", "spark"], ["title", "Rendering shot twelve"], ["detail", "frame 96 of 240"]] });
    for n in 0..12 {
        let id = format!("island/wide-{n}");
        let run = dock.send(&id, wide.clone());
        assert_eq!(run.code, 0, "{}", run.err);
        let state = dock.wait_for("the new marble", |s| !island(s, &id)["rect"].is_null());
        if rect_of(&state, &id)[0] >= tray[0] {
            continue;
        }
        let islands = state["islands"].as_array().cloned().unwrap_or_default();
        let round: Vec<&Value> = islands.iter().filter(|island| island["round"] == true).map(|island| &island["ids"]).collect();
        assert!(round.is_empty(), "with room elsewhere, nobody goes round: {round:?}");
        assert_eq!(island(&state, &id)["placed"], true, "it keeps the spot it landed in");
        return;
    }
    panic!("twelve wide marbles and none left the stretch by the tray");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_package_file_shows_updates_and_leaves_while_the_dock_runs() {
    let folder = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.packages"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("live.json");
    let _ = std::fs::remove_file(&file);
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let visitors = |count: &str| {
        json!({ "title": "Site visitors", "parts": [["glyph", "chart"], ["detail", "shop"], ["title", count]],
                "tiles": [{ "key": "shop", "label": "shop.example.com", "value": "1,284" }] })
    };
    std::fs::write(&file, visitors("37 now").to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while dock.run(&["pick", "show:island/live"]).code != 0 {
        assert!(Instant::now() < deadline, "the package never reached the dock");
        thread::sleep(Duration::from_millis(100));
    }
    let shown = dock.wait_for("the package's marble", |s| texts_of(s, "island/live").contains(&"37 now".to_string()));
    assert_eq!(island(&shown, "island/live")["round"], false, "a marble with room shows its text");
    let mut alert = visitors("40 now");
    alert["tone"] = json!("alert");
    std::fs::write(&file, alert.to_string()).unwrap();
    let check = dock.send("package/live", json!({}));
    assert_eq!(check.code, 1, "a refused package fails the check");
    assert!(check.err.contains("always calm"), "{}", check.err);
    assert!(texts_of(&dock.state(), "island/live").contains(&"37 now".to_string()), "a refused file leaves the marble as it was");
    let swap = folder.join("live.json.tmp");
    std::fs::write(&swap, visitors("52 now").to_string()).unwrap();
    std::fs::rename(&swap, &file).unwrap();
    dock.wait_for("the rewritten package", |s| texts_of(s, "island/live").contains(&"52 now".to_string()));
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, visitors("61 now").to_string()).unwrap();
    dock.wait_for("the package replaced in two steps", |s| texts_of(s, "island/live").contains(&"61 now".to_string()));
    std::fs::remove_file(&file).unwrap();
    dock.wait_for("the package's marble to leave", |s| island(s, "island/live").is_null());
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn package_timers_cover_aging_pinning_visibility_and_restart() {
    let folder = beside("packages");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("signups.json");
    for name in ["signups.json", "aging.json", "visitors.json"] {
        let _ = std::fs::remove_file(folder.join(name));
    }
    let signups = json!({ "kind": "own", "title": "Sign-ups", "show_for": "seen",
                          "parts": [["glyph", "star"], ["title", "New sign-up"]],
                          "items": [{ "key": "ana", "name": "ana@example.com", "activity": "joined 14:02",
                                      "parts": [["glyph", "star"], ["title", "ana@example.com"]] }] });
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    std::fs::write(&file, signups.to_string()).unwrap();
    dock.wait_for("the package's marble", |s| !island(s, "island/signups").is_null());
    thread::sleep(Duration::from_secs(3));
    assert!(!island(&dock.state(), "island/signups").is_null(), "unseen, it stays");

    assert_eq!(dock.run(&["card", "open", "island/signups"]).code, 0);
    thread::sleep(Duration::from_millis(800));
    dock.run(&["card", "close"]);
    let closed = Instant::now();
    thread::sleep(Duration::from_secs(3));
    assert!(!island(&dock.state(), "island/signups").is_null(), "seen, it stays a while in case the user looks again");

    check_show_for_and_pinning(&dock, &folder);
    thread::sleep((LINGER - Duration::from_secs(4)).saturating_sub(closed.elapsed()));
    assert_eq!(dock.run(&["card", "open", "island/signups"]).code, 0);
    thread::sleep((LINGER + Duration::from_secs(1)).saturating_sub(closed.elapsed()));
    assert!(!island(&dock.state(), "island/signups").is_null(), "it never leaves while its card is open");
    dock.run(&["card", "close"]);
    let closed = Instant::now();
    thread::sleep(Duration::from_secs(3));
    assert!(!island(&dock.state(), "island/signups").is_null(), "the last look starts the wait over");
    check_fresh_for_and_rewrite(&dock, &folder);
    dock.within("the marble to rest a while after it was last seen", LINGER + Duration::from_secs(10), |s| {
        island(s, "island/signups").is_null()
    });
    assert!(closed.elapsed() >= LINGER - Duration::from_secs(1), "it rested {:?} after its card closed", closed.elapsed());
    let dock = dock.again();
    dock.wait_for("the dock to start again", |s| !s["islands"].is_null());
    thread::sleep(Duration::from_secs(2));
    assert!(island(&dock.state(), "island/signups").is_null(), "a write already seen stays away after a restart");

    std::fs::write(&file, signups.to_string()).unwrap();
    dock.wait_for("the next write to bring it back", |s| !island(s, "island/signups").is_null());
    std::fs::remove_file(&file).unwrap();
}

fn check_show_for_and_pinning(dock: &Dock, folder: &std::path::Path) {
    let file = folder.join("visitors.json");
    let visitors = json!({ "kind": "own", "title": "Visitors", "show_for": 0.1,
                           "parts": [["glyph", "chart"], ["detail", "shop"], ["title", "37 now"]] });
    std::fs::write(&file, visitors.to_string()).unwrap();
    let shown = dock.wait_for("the package's marble", |s| !island(s, "island/visitors").is_null());
    let written = Instant::now();
    let place = island(&shown, "island/visitors")["rect"].clone();

    dock.within("the marble to rest when its show_for is up", Duration::from_secs(15), |s| island(s, "island/visitors").is_null());
    assert!(written.elapsed() > Duration::from_secs(4), "it stayed its show_for first");
    std::fs::write(&file, visitors.to_string()).unwrap();
    let back = dock.wait_for("the next write to bring it back", |s| !island(s, "island/visitors").is_null());
    assert_eq!(island(&back, "island/visitors")["rect"], place, "it comes back where it was");

    assert_eq!(dock.run(&["pick", "pin:island/visitors"]).code, 0);
    thread::sleep(Duration::from_secs(8));
    assert!(!island(&dock.state(), "island/visitors").is_null(), "\"Keep between updates\" holds it");
    assert_eq!(dock.run(&["pick", "pin:island/visitors"]).code, 0);
    dock.wait_for("unkept, it rests again", |s| island(s, "island/visitors").is_null());
    std::fs::remove_file(&file).unwrap();
}

fn check_fresh_for_and_rewrite(dock: &Dock, folder: &std::path::Path) {
    let file = folder.join("aging.json");
    let uptime = json!({ "title": "Uptime", "fresh_for": 0.1, "parts": [["glyph", "chart"], ["detail", "shop"], ["title", "All 3 up"]],
                         "tiles": [{ "key": "shop", "label": "shop.example.com", "value": "Up", "note": "200 OK" }] });
    std::fs::write(&file, uptime.to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while dock.run(&["pick", "show:island/aging"]).code != 0 {
        assert!(Instant::now() < deadline, "the package never reached the dock");
        thread::sleep(Duration::from_millis(100));
    }
    let fresh = dock.wait_for("the package's marble", |s| texts_of(s, "island/aging").contains(&"All 3 up".to_string()));
    assert_eq!(island(&fresh, "island/aging")["status"]["old"], false, "{fresh}");
    dock.assert_shot();

    let old = dock.within("the marble to go old", Duration::from_secs(15), |s| island(s, "island/aging")["status"]["old"] == true);
    assert_eq!(island(&old, "island/aging")["status"]["tone"], "Calm", "an old widget stays calm");
    assert_eq!(texts_of(&old, "island/aging"), ["shop", "All 3 up"], "an old marble keeps its value");
    thread::sleep(Duration::from_millis(500));
    dock.assert_shot();
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "island/aging"]).out).unwrap();
    let notes: Vec<Value> =
        open["sections"].as_array().into_iter().flatten().filter_map(|s| s["notes"].as_array()).flatten().cloned().collect();
    assert!(notes.iter().any(|note| note["text"].as_str().is_some_and(|text| text.starts_with("Not updated since "))), "{open}");
    thread::sleep(Duration::from_millis(800));
    dock.assert_shot();
    dock.run(&["card", "close"]);

    std::fs::write(&file, uptime.to_string()).unwrap();
    dock.wait_for("the rewrite to bring it back", |s| island(s, "island/aging")["status"]["old"] == false);
    std::fs::remove_file(&file).unwrap();
    dock.wait_for("the package's marble to leave", |s| island(s, "island/aging").is_null());
}

fn menu_after(dock: &Dock, key: &str) -> Value {
    let run = dock.run(&["menu", "key", key]);
    assert_eq!(run.code, 0, "{}", run.err);
    serde_json::from_str::<Value>(&run.out).expect("state is JSON")["menu"].clone()
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_glass_menu_walks_by_keyboard_and_picks() {
    let dock = Dock::legacy();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let run = dock.run(&["menu", "open"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let menu = dock.state()["menu"].clone();
    assert_eq!(menu["open"], true);
    assert_eq!(menu["panels"].as_array().unwrap().len(), 1);
    let menu = menu_after(&dock, "end");
    assert_eq!(menu["panels"][0]["hot"], "Marbles Settings");
    let menu = menu_after(&dock, "up");
    assert_eq!(menu["panels"][0]["hot"], "Pause alerts");
    let menu = menu_after(&dock, "right");
    assert_eq!(menu["panels"].as_array().unwrap().len(), 1, "a row with no submenu opens none");
    dock.assert_shot();
    let menu = menu_after(&dock, "enter");
    assert_eq!(menu["open"], false);
    assert_eq!(dock.state()["paused"], true, "Enter picks the row under the keyboard");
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
fn agent_card_dismisses_one_codex_follow_up_across_restarts_without_affecting_other_work() {
    let dock = Dock::laid_out(json!({"lanes":[["codex"]],"pinned":["codex"]}));
    let id = "01a2371f-79a6-7f50-9a95-525f10d5df6a";
    let key = format!("codex|{id}");
    let start = |session: &str| json!({"event":"task_started","id":session,"desktop":true,"pid":std::process::id()});
    let close = json!({"event":"task_complete","id":id,"desktop":true,"msg":{"last_agent_message":"Release it?"}});
    let has = |state: &Value, key: &str| state["items"].as_array().unwrap().iter().any(|i| i["key"] == key);
    let other = "other & 100%+á";
    let other_key = format!("codex|{other}");
    dock.event("codex/event", start(other));
    dock.event("codex/event", start(id));
    dock.event("codex/event", close.clone());
    let state = dock.wait_for("the follow-up", |s| s["card"]["question"] == key);
    assert_eq!(state["items"][0]["dismissible"], true);
    assert!(state["items"][0]["ask"]["open"].is_string());
    assert!(state["items"][0]["detail"].is_string());
    dock.run(&["card", "close"]);
    dock.run(&["card", "open"]);
    assert!(has(&dock.state(), &key), "a glance keeps the question");
    assert_eq!(dock.run(&["press", &key, "dismiss"]).code, 0);
    let state = dock.wait_for("the next row", |s| !has(s, &key));
    assert!(has(&state, &other_key));
    assert_eq!(state["card"]["open"], true);
    assert!(!state["queue"].as_array().unwrap().contains(&json!(key)));
    dock.event("codex/event", json!({"event":"task_complete","id":other,"desktop":true,"msg":{"last_agent_message":"Ready?"}}));
    dock.wait_for("a follow-up with a special key", |s| s["items"][0]["dismissible"] == true);
    assert_eq!(dock.run(&["press", &other_key, "dismiss"]).code, 0);
    dock.wait_for("no sessions left", |s| !has(s, &other_key) && s["card"]["open"] == false);
    let dock = dock.again();
    assert!(!has(&dock.state(), &key));
    assert!(!has(&dock.state(), &other_key));
    dock.event("codex/event", start(id));
    dock.event("codex/event", close);
    dock.wait_for("the next turn to ask again", |s| s["card"]["question"] == key);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_prioritizes_a_live_request_across_merged_agents_then_returns_to_the_follow_up() {
    let dock = Dock::laid_out(json!({"lanes":[["codex", "claude"]],"pinned":["codex", "claude"]}));
    dock.event("codex/event", json!({"id":"early","event":"task_complete","msg":{"last_agent_message":"Ready to share?"}}));
    dock.wait_for("the early question", |s| s["card"]["question"] == "codex|early");
    let request = hook("PermissionRequest", json!({"tool_name":"Bash","tool_input":{"command":"cargo build"}}));
    let held = thread::spawn(move || dock_send_blocking(request));
    let state = dock.wait_for("the live request ahead of the follow-up", |s| s["card"]["question"] == "claude|e2e");
    assert_eq!(state["items"][0]["key"], "claude|e2e");
    assert_eq!(state["items"][1]["key"], "codex|early");
    assert!(!held.is_finished());
    assert_eq!(dock.run(&["press", "claude|e2e", "1"]).code, 0);
    let reply: Value = serde_json::from_str(&held.join().unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "deny");
    let after = dock.wait_for("the next question", |s| s["card"]["question"] == "codex|early");
    assert_eq!(after["card"]["open"], true);
    assert!(after["card"]["result"].is_null());
    assert_eq!(dock.run(&["press", "codex|early", "dismiss"]).code, 0);
    dock.wait_for("an empty queue", |s| s["queue"] == json!([]));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_pages_reach_every_chat_and_only_clear_results_actually_shown() {
    for (members, limit) in [(json!(["codex"]), 6), (json!(["codex", "claude"]), 3)] {
        let dock = Dock::laid_out(json!({"lanes":[members],"pinned":members}));
        for n in 0..=limit {
            dock.event("codex/event", json!({"id":format!("session{n}"),"event":"task_complete","msg":{"last_agent_message":"All done."}}));
        }
        let count = |s: &Value| s["items"].as_array().unwrap().len();
        let rows = |s: &Value| s["sections"][0]["rows"].as_array().unwrap().clone();
        dock.wait_for("every result", |s| count(s) == limit + 1);
        dock.run(&["card", "open"]);
        let first = dock.state();
        assert_eq!(first["card"]["page"]["forward"], true);
        assert_eq!(rows(&first).len(), limit);
        dock.run(&["card", "close"]);
        let left = dock.wait_for("the unseen result", |s| count(s) == 1);
        assert!(!rows(&first).contains(&left["items"][0]["key"]));
        assert!(left["card"]["page"].is_null());
        for n in 0..limit {
            dock.event("codex/event", json!({"id":format!("active{n}"),"event":"task_started"}));
        }
        dock.run(&["card", "open"]);
        let first = dock.wait_for("a full page", |s| count(s) == limit + 1);
        dock.run(&["card", "next"]);
        let last = dock.wait_for("the last page", |s| s["card"]["page"]["back"] == true);
        assert_eq!(last["card"]["page"]["forward"], false);
        assert_eq!(rows(&last).len(), 1);
        assert!(!rows(&first).contains(&rows(&last)[0]));
        dock.run(&["card", "prev"]);
        assert_eq!(rows(&dock.state()), rows(&first));
        dock.run(&["card", "next"]);
        dock.event("codex/event", json!({"id":"urgent","event":"task_complete","msg":{"last_agent_message":"Send it?"}}));
        dock.wait_for("a new question from the first page", |s| s["card"]["question"] == "codex|urgent");
        dock.run(&["card", "close"]);
        dock.run(&["card", "open"]);
        assert_eq!(rows(&dock.state())[0], "codex|urgent");
    }
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_tracks_codex_through_completion() {
    let dock = Dock::start();
    assert_eq!(dock.run(&["pick", "show:codex"]).code, 0);
    assert_eq!(
        dock.run(&["pick", "pin:codex"]).code,
        0,
        "a finished turn is not live, so only a pin keeps the island while Codex is closed"
    );
    let event = |kind| json!({"id": "codex-e2e", "cwd": "D:/Projects/Example", "desktop": true, "event": kind});
    assert_eq!(dock.send("codex/event", event("task_started")).code, 0);
    assert_eq!(dock.run(&["card", "open", "codex"]).code, 0);
    let state = dock.state();
    assert_eq!(state["source"], "codex");
    assert_eq!(state["items"][0]["name"], "Example");
    assert_eq!(state["items"][0]["status"]["texts"], json!(["Example", "working"]));
    dock.event("codex/event", event("task_complete"));
    assert_eq!(dock.state()["items"][0]["status"]["tone"], "Success");
    dock.run(&["card", "close"]);
    dock.wait_for("the finished turn to leave", |s| s["items"] == json!([]));

    let dir = tempfile::TempDir::new_in(app_data().join("codex/sessions")).unwrap();
    let mut file = File::create(dir.path().join("rollout.jsonl")).unwrap();
    let mut append = |batch: String| {
        writeln!(file, "{batch}").unwrap();
        // Windows can defer size notifications until the writer flushes its cache.
        file.sync_data().unwrap();
    };
    let id = "01a2371f-79a6-7f50-9a95-525f10d5df6a";
    let key = format!("codex|{id}");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let row = |msg: Value| json!({"type":"event_msg","timestamp":"2026-12-21T17:07:18Z","payload":msg});
    let limits = |percent: u32| {
        row(json!({"type":"token_count","rate_limits":{"limit_id":"codex",
        "primary":{"used_percent":percent,"window_minutes":300,"resets_at":now+3600}}}))
    };
    let meta = json!({"type":"session_meta","payload":{"id":id,"originator":"Codex Desktop","cwd":"D:/work/Project"}});
    let old = row(json!({"type":"task_complete","turn_id":"old","completed_at":now-86400,"last_agent_message":"Old question?"}));
    append(format!("{meta}\n{old}\n{}", limits(31)));
    let synced = dock.wait_for("the sync to reach the watcher", |s| s["sections"][1]["meters"][0]["value"] == "31%");
    assert_eq!(synced["items"], json!([]), "the old question stays away");
    let begin = row(json!({"type":"task_started","turn_id":"current","started_at":now}));
    let done = row(json!({"type":"task_complete","turn_id":"current","completed_at":now,"last_agent_message":"New question?"}));
    append(begin.to_string());
    let active = dock.wait_for("a live desktop turn", |s| s["items"][0]["busy"] == true);
    assert_eq!(active["items"][0]["source"], "App");
    append(done.to_string());
    let waiting = dock.wait_for("the current question", |s| s["card"]["question"] == key);
    assert!(waiting["items"][0]["ask"]["open"].is_string());
    assert_eq!(dock.run(&["press", &key, "dismiss"]).code, 0);
    append(format!("{begin}\n{done}\n{}", limits(32)));
    let replay = dock.wait_for("the repeated turn to reach the watcher", |s| s["sections"][1]["meters"][0]["value"] == "32%");
    assert_eq!(replay["items"], json!([]), "a replayed completion cannot undo Dismiss");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_tracks_antigravity_steps_through_completion() {
    let dock = Dock::start();
    assert_eq!(dock.run(&["pick", "show:antigravity"]).code, 0);
    assert_eq!(
        dock.run(&["pick", "pin:antigravity"]).code,
        0,
        "a finished run is not live, so only a pin keeps the island while Antigravity is closed"
    );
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
    dock.event(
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

    dock.event(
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

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn agent_card_tracks_antigravity_subagents_and_closing_questions() {
    let temp = tempfile::TempDir::new().unwrap();
    let parent_transcript = temp.path().join("parent_full.jsonl");
    let sub_transcript = temp.path().join("sub_full.jsonl");
    std::fs::write(&parent_transcript, format!("{}\n", json!({ "type": "USER_INPUT", "content": "Check everything" }))).unwrap();
    std::fs::write(
        &sub_transcript,
        format!(
            "{}\n",
            json!({
                "step_index": 0,
                "source": "SYSTEM",
                "type": "SYSTEM_MESSAGE",
                "status": "DONE",
                "content": "<SYSTEM_MESSAGE>\n[Message] sender=agy-parent-1 content=Read card\n</SYSTEM_MESSAGE>"
            })
        ),
    )
    .unwrap();

    let dock = Dock::start();
    assert_eq!(dock.run(&["pick", "show:antigravity"]).code, 0);
    assert_eq!(dock.run(&["pick", "pin:antigravity"]).code, 0);
    assert_eq!(dock.run(&["card", "open", "antigravity"]).code, 0);

    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-parent-1",
            "title": "Subagent run",
            "workspacePaths": ["d:\\Projects\\Personal\\Smart Dock"],
            "transcriptPath": parent_transcript.to_string_lossy(),
            "hookEventName": "PreInvocation"
        }),
    );
    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-parent-1",
            "hookEventName": "PreToolUse",
            "toolCall": { "name": "invoke_subagent", "args": { "Role": "Card Researcher" } }
        }),
    );
    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-child-1",
            "workspacePaths": ["d:\\Projects\\Personal\\Smart Dock"],
            "transcriptPath": sub_transcript.to_string_lossy(),
            "hookEventName": "PreInvocation"
        }),
    );
    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-child-1",
            "hookEventName": "PreToolUse",
            "toolCall": { "name": "read_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/spike/src/card.rs" } }
        }),
    );

    let state = dock.state();
    assert_eq!(state["items"].as_array().map(Vec::len), Some(1), "subagent folds into parent: {state}");
    assert_eq!(state["items"][0]["name"], "Subagent run");
    assert_eq!(state["items"][0]["activity"], "Card Researcher \u{b7} Reading card.rs");

    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-parent-1",
            "hookEventName": "Stop",
            "terminationReason": "NO_TOOL_CALL",
            "fullyIdle": false
        }),
    );
    assert_eq!(dock.state()["items"][0]["busy"], true, "parent stays busy while background work runs");

    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-child-1",
            "hookEventName": "Stop",
            "terminationReason": "NO_TOOL_CALL"
        }),
    );
    assert_eq!(dock.state()["items"][0]["busy"], true, "child Stop does not finish parent");

    let lines = [
        json!({ "type": "USER_INPUT", "content": "Check everything" }),
        json!({ "type": "PLANNER_RESPONSE", "content": "All set.\n\n**Ship this fix?**" }),
    ];
    std::fs::write(&parent_transcript, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n").unwrap();
    dock.event(
        "antigravity/event",
        json!({
            "conversationId": "agy-parent-1",
            "hookEventName": "Stop",
            "terminationReason": "NO_TOOL_CALL",
            "fullyIdle": true
        }),
    );
    let state = dock.wait_for("closing question to turn amber", |s| s["items"][0]["status"]["tone"] == "Attention");
    assert_eq!(state["items"][0]["status"]["texts"], json!(["Subagent run", "follow-up"]));
    assert_eq!(state["items"][0]["ask"]["text"], "Ship this fix?");
}

const INBOX: &str = "127.0.0.1:47821/claude/";

struct RealRun {
    folder: std::path::PathBuf,
    name: String,
}

impl RealRun {
    fn new(tool: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("marbles-{tool}-check"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("make the run's folder");
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        RealRun { folder, name }
    }

    fn row(&self, state: &Value) -> Value {
        let items = state["items"].as_array().cloned().unwrap_or_default();
        items.into_iter().find(|item| item["name"] == self.name.as_str()).unwrap_or(Value::Null)
    }

    fn watch(&self, dock: &Dock, mut tool: Command) -> (String, Value) {
        let log = self.folder.join("output.txt");
        let out = std::fs::File::create(&log).expect("make the run's log");
        let err = out.try_clone().unwrap();
        let mut child =
            tool.current_dir(&self.folder).stdin(Stdio::null()).stdout(out).stderr(err).spawn().expect("start the tool: is it installed?");
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut working = Value::Null;
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("the run took over 2 minutes: {}", std::fs::read_to_string(&log).unwrap_or_default());
            }
            let row = self.row(&dock.state());
            if row["busy"] == true {
                working = row;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let said = std::fs::read_to_string(&log).unwrap_or_default();
        assert!(child.wait().unwrap().success(), "the run failed: {said}");
        assert!(!working.is_null(), "the row never showed the run working: {said}");
        (said, working)
    }

    fn run(&self, dock: &Dock, tool: Command, finished: &str) -> Value {
        self.watch(dock, tool);
        let done = |s: &Value| self.row(s)["status"]["texts"][1].as_str().is_some_and(|text| text.starts_with(finished));
        let state = dock.within("the row to show the run finished", Duration::from_secs(15), done);
        self.row(&state)
    }
}

impl Drop for RealRun {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn installed_claude_hooks() -> Value {
    let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE is set"));
    let text = std::fs::read_to_string(home.join(".claude").join("settings.json")).expect("read ~/.claude/settings.json");
    let settings: Value = serde_json::from_str(&text).expect("settings.json is JSON");
    let ours = |hook: &&Value| hook["command"].as_str().is_some_and(|command| command.contains(INBOX));
    let moved = |hook: &Value| {
        let mut hook = hook.clone();
        hook["command"] = json!(hook["command"].as_str().unwrap().replace(INBOX, &format!("127.0.0.1:{PORT}/claude/")));
        hook
    };
    let mut hooks = serde_json::Map::new();
    for (event, groups) in settings["hooks"].as_object().into_iter().flatten() {
        let mut kept = Vec::new();
        for group in groups.as_array().into_iter().flatten() {
            let commands: Vec<Value> = group["hooks"].as_array().into_iter().flatten().filter(ours).map(moved).collect();
            if commands.is_empty() {
                continue;
            }
            let mut group = group.clone();
            group["hooks"] = json!(commands);
            kept.push(group);
        }
        if !kept.is_empty() {
            hooks.insert(event.clone(), json!(kept));
        }
    }
    assert!(!hooks.is_empty(), "~/.claude/settings.json has no Smart Dock hooks to test");
    json!(hooks)
}

fn printed(program: &str, args: &[&str]) -> Vec<String> {
    let out = Command::new(program).args(args).output();
    let text = out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

fn on_path(name: &str) -> std::path::PathBuf {
    let runnable = |line: &&String| line.ends_with(".exe") || line.ends_with(".cmd");
    let found = printed("where.exe", &[name]).iter().find(runnable).cloned();
    found.unwrap_or_else(|| name.to_string()).into()
}

fn codex_cli() -> std::path::PathBuf {
    let found = printed("powershell", &["-NoProfile", "-Command", "(Get-AppxPackage OpenAI.Codex).InstallLocation"]);
    let Some(location) = found.first() else {
        return on_path("codex");
    };
    let bundled = std::path::Path::new(location).join("app").join("resources").join("codex.exe");
    if !bundled.is_file() {
        return on_path("codex");
    }
    bundled
}

#[test]
#[ignore = "runs the real Claude Code CLI on this desktop; run with --include-ignored"]
fn a_real_claude_code_run_goes_from_working_to_done() {
    let hooks = installed_claude_hooks();
    let dock = Dock::start();
    let check = RealRun::new("claude");
    std::fs::write(check.folder.join("note.txt"), "marbles").unwrap();
    let settings = check.folder.join("hooks.json");
    std::fs::write(&settings, json!({ "hooks": hooks }).to_string()).unwrap();
    let claude = real_claude("Read note.txt and reply with its contents only.", &settings);
    let row = check.run(&dock, claude, "ran ");
    assert_eq!(row["source"], "Routine", "a headless run is unattended");
}

#[test]
#[ignore = "runs the real Codex CLI on this desktop; run with --include-ignored"]
fn a_real_codex_run_works_then_leaves_when_the_cli_exits() {
    let dock = Dock::launch(Launch { real_codex: true, ..Launch::default() });
    assert_eq!(dock.run(&["pick", "show:codex"]).code, 0);
    assert_eq!(dock.run(&["pick", "pin:codex"]).code, 0);
    assert_eq!(dock.run(&["card", "open", "codex"]).code, 0);
    assert_eq!(dock.run(&["card", "close"]).code, 0);
    let check = RealRun::new("codex");
    let mut codex = Command::new(codex_cli());
    codex.args(["exec", "--skip-git-repo-check", "Reply with the single word ok. Run no commands."]);
    let (_, working) = check.watch(&dock, codex);
    assert_eq!(working["source"], "CLI");
    dock.within("the row to leave once the CLI has exited", Duration::from_secs(15), |state| check.row(state).is_null());
}

const AGY_INBOX: &str = "127.0.0.1:47821/antigravity/";

fn home() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE is set"))
}

fn installed_antigravity_hook() -> Value {
    let text = std::fs::read_to_string(home().join(".gemini").join("config").join("hooks.json")).expect("read ~/.gemini/config/hooks.json");
    let hooks: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("hooks.json is JSON");
    let ours = hooks["marbles"].to_string();
    assert!(ours.contains(AGY_INBOX), "~/.gemini/config/hooks.json has no Marbles hook to test: press Connect Antigravity on its card");
    serde_json::from_str(&ours.replace(AGY_INBOX, &format!("127.0.0.1:{PORT}/antigravity/"))).unwrap()
}

#[test]
#[ignore = "runs the real Antigravity CLI on this desktop; run with --include-ignored"]
fn a_real_antigravity_run_works_then_leaves_when_the_cli_exits() {
    let hook = installed_antigravity_hook();
    let dock = Dock::start();
    assert_eq!(dock.run(&["pick", "show:antigravity"]).code, 0);
    assert_eq!(dock.run(&["pick", "pin:antigravity"]).code, 0);
    assert_eq!(dock.run(&["card", "open", "antigravity"]).code, 0);
    assert_eq!(dock.run(&["card", "close"]).code, 0);
    let check = RealRun::new("antigravity");
    std::fs::write(check.folder.join("note.txt"), "violet harbor 4127").unwrap();
    let workspace = check.folder.join(".agents");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("hooks.json"), json!({ "marbles": hook }).to_string()).unwrap();
    let mut agy = Command::new(home().join(".gemini").join("bin").join("agy.exe"));
    agy.args(["-p", "Use your file viewing tool to read note.txt, then reply with its contents only.", "--print-timeout", "120s"]);
    let (said, working) = check.watch(&dock, agy);
    assert_eq!(working["source"], "CLI");
    assert!(said.contains("violet harbor 4127"), "the hook's PreToolUse answer kept the file from being read: {said}");
    dock.within("the row to leave once the CLI has exited", Duration::from_secs(15), |state| check.row(state).is_null());
}

fn real_claude(prompt: &str, settings: &std::path::Path) -> Command {
    let mut claude = Command::new(on_path("claude"));
    for (key, _) in std::env::vars_os() {
        let key_text = key.to_string_lossy();
        if key_text.starts_with("CLAUDE") || key_text.starts_with("ANTHROPIC") {
            claude.env_remove(key);
        }
    }
    claude.args(["-p", prompt, "--model", "haiku", "--setting-sources", "project", "--settings"]).arg(settings);
    claude
}

fn fresh_claude_hooks(shell: &str) -> Value {
    let home = tempfile::TempDir::new().unwrap();
    let config = home.path().join(".claude");
    std::fs::create_dir_all(&config).unwrap();
    let mut setup = Command::new(env!("CARGO_BIN_EXE_marbles-cli"));
    let ran = setup.arg("setup").env("SMART_DOCK_PORT", PORT.as_str()).env("CLAUDE_CONFIG_DIR", &config).output().unwrap();
    assert!(ran.status.success(), "marbles-cli setup failed: {}", String::from_utf8_lossy(&ran.stdout));
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(config.join("settings.json")).unwrap()).unwrap();
    let mut hooks = settings["hooks"].clone();
    for groups in hooks.as_object_mut().unwrap().values_mut() {
        for group in groups.as_array_mut().unwrap() {
            for hook in group["hooks"].as_array_mut().unwrap() {
                hook["shell"] = json!(shell);
            }
        }
    }
    hooks
}

#[test]
#[ignore = "runs the real Claude Code CLI on this desktop; run with --include-ignored"]
fn a_real_claude_code_run_reaches_the_dock_whether_powershell_or_git_bash_runs_its_hooks() {
    let dock = Dock::start();
    for shell in ["powershell", "bash"] {
        let check = RealRun::new(&format!("claude-{shell}"));
        std::fs::write(check.folder.join("note.txt"), "marbles").unwrap();
        let settings = check.folder.join("hooks.json");
        std::fs::write(&settings, json!({ "hooks": fresh_claude_hooks(shell) }).to_string()).unwrap();
        let claude = real_claude("Read note.txt and reply with its contents only.", &settings);
        let row = check.run(&dock, claude, "ran ");
        assert_eq!(row["source"], "Routine", "{shell}: the hook passed Claude Code's variables, so a headless run reads as unattended");
    }
}

const ROUTE_CLAUDE: &str = "agent/claude-code";

fn route_hooks(folder: &std::path::Path, ask_before: &str) -> std::path::PathBuf {
    let adapter = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("agents").join("claude.ps1");
    let adapter = adapter.to_string_lossy().replace('\\', "/");
    let mut command = format!("powershell -NoProfile -ExecutionPolicy Bypass -File \"{adapter}\" -Port {PORT}");
    if !ask_before.is_empty() {
        command.push_str(&format!(" -AskBefore {ask_before}"));
    }
    let group = json!([{ "hooks": [{ "type": "command", "command": command }] }]);
    let events = ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "StopFailure"];
    let hooks: serde_json::Map<String, Value> = events.iter().map(|event| (event.to_string(), group.clone())).collect();
    let settings = folder.join("hooks.json");
    std::fs::write(&settings, json!({ "hooks": hooks }).to_string()).unwrap();
    settings
}

fn connect_route(dock: &Dock) {
    assert_eq!(dock.send("agent/event", json!({ "tool": "Claude Code", "app": "claude.exe" })).code, 0);
    assert_eq!(dock.run(&["pick", &format!("pin:{ROUTE_CLAUDE}")]).code, 0);
    assert_eq!(dock.run(&["card", "open", ROUTE_CLAUDE]).code, 0);
    assert_eq!(dock.run(&["card", "close"]).code, 0, "a shut card keeps the agent in focus without seeing the finished row away");
}

#[test]
#[ignore = "runs the real Claude Code CLI on this desktop; run with --include-ignored"]
fn a_real_claude_code_run_through_the_agent_route_goes_from_working_to_done() {
    let dock = Dock::start();
    connect_route(&dock);
    let check = RealRun::new("claude-route");
    std::fs::write(check.folder.join("note.txt"), "marbles").unwrap();
    let settings = route_hooks(&check.folder, "");
    let row = check.run(&dock, real_claude("Read note.txt and reply with its contents only.", &settings), "done");
    assert_eq!(row["status"]["tone"], "Success");
}

#[test]
#[ignore = "runs the real Claude Code CLI on this desktop; run with --include-ignored"]
fn a_real_claude_code_tool_call_held_through_the_agent_route_is_allowed_from_the_card() {
    let dock = Dock::start();
    connect_route(&dock);
    let check = RealRun::new("claude-route-ask");
    let settings = route_hooks(&check.folder, "Bash");
    let log = check.folder.join("output.txt");
    let out = std::fs::File::create(&log).unwrap();
    let mut claude = real_claude("Run the shell command `echo violet-harbor-4127` with Bash, then reply with its output only.", &settings);
    let mut child = claude.current_dir(&check.folder).stdin(Stdio::null()).stdout(out.try_clone().unwrap()).stderr(out).spawn().unwrap();
    let asked = |s: &Value| check.row(s)["ask"]["code"].as_str().is_some_and(|code| code.contains("violet-harbor-4127"));
    let state = dock.within("the permission on the card", Duration::from_secs(90), asked);
    let row = check.row(&state);
    assert_eq!(row["status"]["tone"], "Attention");
    assert_eq!(row["ask"]["options"], json!(["Allow", "Deny"]));
    let key = row["key"].as_str().expect("the row has a key").to_string();
    let answered: Value = serde_json::from_str(&dock.run(&["press", &key, "0"]).out).unwrap();
    assert_eq!(answered["card"]["result"], "Allow");
    let deadline = Instant::now() + Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the run took over 2 minutes");
        thread::sleep(Duration::from_millis(100));
    }
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(said.contains("violet-harbor-4127"), "the allowed command ran: {said}");
    dock.within("the row to show the run finished", Duration::from_secs(15), |s| check.row(s)["status"]["tone"] == "Success");
}

fn numbers(value: &Value) -> Vec<i64> {
    value.as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

fn rect_of(state: &Value, id: &str) -> Vec<i64> {
    numbers(&island(state, id)["rect"])
}

fn on_free_space(state: &Value, rect: &[i64]) -> bool {
    let bars = state["bars"].as_array().cloned().unwrap_or_default();
    let free: Vec<Vec<i64>> =
        bars.iter().flat_map(|bar| bar["free"].as_array().cloned().unwrap_or_default()).map(|free| numbers(&free)).collect();
    free.iter().any(|free| free[0] <= rect[0] && free[1] <= rect[1] && rect[2] <= free[2] && rect[3] <= free[3])
}

fn pointer(dock: &Dock, action: &str, at: Option<(i64, i64)>) -> Value {
    let mut words = vec!["pointer".to_string(), action.to_string()];
    if let Some((x, y)) = at {
        words.push(x.to_string());
        words.push(y.to_string());
    }
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    let run = dock.run(&args);
    assert_eq!(run.code, 0, "pointer {action}: {}", run.err);
    serde_json::from_str(&run.out).expect("state is JSON")
}

fn with_calendar(dock: &Dock) -> Value {
    dock.run(&["settings", "calendar", r#"{"links":[]}"#]);
    dock.run(&["pick", "show:calendar"]);
    dock.wait_for("the calendar island", |s| !island(s, "calendar")["rect"].is_null())
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn free_space_moves_once_an_app_button_has_finished_sliding_in_or_out() {
    let dock = Dock::start();
    let before = with_calendar(&dock)["bars"][0]["free"].clone();
    let mut app = App::start("charmap.exe");
    let opened = dock.wait_for("room for Character Map's button", |s| s["bars"][0]["free"] != before)["bars"][0]["free"].clone();
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(dock.state()["bars"][0]["free"], opened, "the first move is the last: nothing read mid-slide seats a marble");
    app.close();
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(dock.state()["bars"][0]["free"], opened, "space a button gives up is taken only once it has stayed free");
    dock.within("the free space from before Character Map", Duration::from_secs(8), |s| s["bars"][0]["free"] == before);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(dock.state()["bars"][0]["free"], before);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_island_goes_where_it_is_put_but_never_onto_the_taskbar_s_buttons() {
    let dock = Dock::start();
    let state = with_calendar(&dock);
    assert_eq!(island(&state, "calendar")["placed"], false, "until it is moved an island sits in the row");
    let bar = numbers(&state["bars"][0]["rect"]);
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let length = (bar[2] - bar[0]).max(bar[3] - bar[1]) as f64 / scale;
    for step in 0..=8 {
        let x = (length * step as f64 / 8.0).round().to_string();
        let run = dock.run(&["move", "calendar", &x]);
        assert_eq!(run.code, 0, "{}", run.err);
        let state: Value = serde_json::from_str(&run.out).unwrap();
        let rect = rect_of(&state, "calendar");
        assert!(on_free_space(&state, &rect), "put at {x}, the island covers a taskbar button: {rect:?} in {}", state["bars"]);
        assert_eq!(island(&state, "calendar")["placed"], true);
    }
    let run = dock.run(&["move", "calendar", "-40"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let put = rect_of(&serde_json::from_str(&run.out).unwrap(), "calendar");
    let dock = dock.again();
    let state = dock.wait_for("the calendar island after a restart", |s| !island(s, "calendar")["rect"].is_null());
    assert_eq!(rect_of(&state, "calendar"), put, "an island stays where it was put");
    let run = dock.run(&["move", "calendar", "auto"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(island(&state, "calendar")["placed"], false);
    let refused = dock.run(&["move", "nothing", "40"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("no island"), "{}", refused.err);
    let refused = dock.run(&["move", "calendar", "40", "9"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("no taskbar"), "{}", refused.err);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_island_dropped_near_others_lines_up_beside_them_one_space_apart() {
    let dock = Dock::start();
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon"]}"#]);
    dock.run(&["pick", "show:clocks"]);
    let state = with_calendar(&dock);
    assert_eq!(dock.run(&["resize", "calendar", "300"]).code, 2, "marbles size themselves: there is no resize");
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let gap = (12.0 * scale).round() as i64;
    let free = numbers(state["bars"][0]["free"].as_array().and_then(|free| free.last()).expect("a free stretch"));
    let centre = |rect: &[i64]| ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    let (x, y) = centre(&rect_of(&state, "calendar"));
    pointer(&dock, "down", Some((x, y)));
    pointer(&dock, "move", Some((x - 40, y)));
    pointer(&dock, "move", Some((free[0] + 20, y)));
    let state = pointer(&dock, "up", None);
    let calendar = rect_of(&state, "calendar");
    assert!((calendar[0] - free[0]).abs() <= 3, "dropped near the start of the stretch, it hugs that end: {calendar:?} in {free:?}");
    assert_eq!(island(&state, "calendar")["placed"], true);

    let (x, y) = centre(&rect_of(&state, "clocks"));
    pointer(&dock, "down", Some((x, y)));
    pointer(&dock, "move", Some((x - 40, y)));
    pointer(&dock, "move", Some((calendar[2] + 3 * gap, y)));
    let state = pointer(&dock, "up", None);
    let clocks = rect_of(&state, "clocks");
    assert_eq!(rect_of(&state, "calendar"), calendar, "the first one stays where it is");
    assert!((clocks[0] - calendar[2] - gap).abs() <= 1, "the second lines up one space after it: {clocks:?} after {calendar:?}");
    assert!(on_free_space(&state, &clocks));
    let dock = dock.again();
    let state = dock.wait_for("both islands after a restart", |s| !island(s, "clocks")["rect"].is_null());
    assert_eq!((rect_of(&state, "calendar"), rect_of(&state, "clocks")), (calendar, clocks), "the group is kept");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_island_dragged_onto_another_merges_and_holding_pulls_one_back_out() {
    let dock = Dock::start();
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon"]}"#]);
    dock.run(&["pick", "show:clocks"]);
    let state = with_calendar(&dock);
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]));
    let centre = |state: &Value, id: &str| {
        let rect = rect_of(state, id);
        ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2)
    };
    let (x, y) = centre(&state, "calendar");
    let state = pointer(&dock, "down", Some((x, y)));
    assert!(state["held"].is_null(), "a press alone picks nothing up");
    let beside = rect_of(&state, "clocks");
    let state = pointer(&dock, "move", Some((x - 40, y)));
    assert_eq!(state["held"], "calendar");
    assert_eq!(state["card"]["open"], false);
    assert_eq!(rect_of(&state, "clocks"), beside, "the others stay put while one is in the air");
    let (over, _) = centre(&state, "clocks");
    pointer(&dock, "move", Some((over, y)));
    let state = pointer(&dock, "up", None);
    assert!(state["held"].is_null());
    assert_eq!(state["lanes"], json!([["claude"], ["clocks", "calendar"]]), "dropped on the clock, the calendar joins it");

    let rect = rect_of(&state, "clocks");
    let grip = rect[2] - (rect[2] - rect[0]) / 6;
    pointer(&dock, "down", Some((grip, y)));
    let state = dock.wait_for("the calendar to come out after a hold", |s| s["held"] == "calendar");
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]));
    let parent = rect_of(&state, "clocks");
    let out = rect_of(&state, "calendar");
    assert!(out[0] >= parent[2] || out[2] <= parent[0], "it comes out beside its island, not on top: {out:?} {parent:?}");
    let away = rect_of(&state, "claude")[0] - (out[2] - out[0]) * 2;
    pointer(&dock, "move", Some((away, y)));
    let state = pointer(&dock, "up", None);
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]));
    assert_eq!(island(&state, "calendar")["placed"], true, "it stays where it was dropped");
    assert!(on_free_space(&state, &rect_of(&state, "calendar")));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_island_moves_to_another_screen_s_taskbar_and_opens_its_card_there() {
    let dock = Dock::start();
    let state = with_calendar(&dock);
    let bars = state["bars"].as_array().cloned().unwrap_or_default();
    if bars.len() < 2 {
        return;
    }
    assert_eq!(bars[1]["shown"], false, "a taskbar with no island on it draws nothing");
    let by_id = dock.run(&["move", "calendar", "60", bars[1]["id"].as_str().unwrap()]);
    assert_eq!(by_id.code, 0, "{}", by_id.err);
    assert_eq!(island(&serde_json::from_str(&by_id.out).unwrap(), "calendar")["bar"], bars[1]["id"]);
    let run = dock.run(&["move", "calendar", "60", "1"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(island(&state, "calendar")["bar"], bars[1]["id"]);
    assert_eq!(state["bars"][1]["shown"], true);
    let rect = rect_of(&state, "calendar");
    assert!(on_free_space(&state, &rect), "{rect:?} in {}", state["bars"]);
    let other = numbers(&bars[1]["rect"]);
    assert!(other[0] <= rect[0] && rect[2] <= other[2] && other[1] <= rect[1] && rect[3] <= other[3], "it sits on the second taskbar");
    assert_eq!(dock.run(&["card", "open", "calendar"]).code, 0);
    let state = dock.wait_for("the card on the second screen", |s| s["card"]["open"] == true);
    let card = numbers(&state["card"]["rect"]);
    let middle = (rect[0] + rect[2]) / 2;
    assert!(card[0] <= middle && middle <= card[2], "the card rises over its island: {card:?} over {rect:?}");
    dock.run(&["card", "close"]);
    let run = dock.run(&["move", "calendar", "auto"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the island back in the row", |s| s["bars"][1]["shown"] == false);
    assert_eq!(island(&state, "calendar")["bar"], bars[0]["id"]);
}

fn calendar_card_width(dock: &Dock) -> f64 {
    assert_eq!(dock.run(&["card", "open", "calendar"]).code, 0);
    let state = dock.wait_for("the calendar card", |s| s["card"]["open"] == true && s["card"]["rect"].is_array());
    let card = numbers(&state["card"]["rect"]);
    dock.run(&["card", "close"]);
    dock.wait_for("the calendar card closed", |s| s["card"]["open"] == false);
    (card[2] - card[0]) as f64
}

fn calendar_height(state: &Value) -> f64 {
    let rect = rect_of(state, "calendar");
    (rect[3] - rect[1]) as f64
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_marble_and_its_card_take_the_scale_of_the_screen_they_are_on() {
    let dock = Dock::start();
    let state = with_calendar(&dock);
    let bars = state["bars"].as_array().cloned().unwrap_or_default();
    if bars.len() < 2 || bars[0]["scale"] == bars[1]["scale"] {
        eprintln!("skipped: needs two taskbars on screens at different scales");
        return;
    }
    let ratio = bars[1]["scale"].as_f64().unwrap() / bars[0]["scale"].as_f64().unwrap();
    let first = (calendar_height(&state), calendar_card_width(&dock));
    let run = dock.run(&["move", "calendar", "60", "1"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the calendar on the second taskbar", |s| island(s, "calendar")["bar"] == bars[1]["id"]);
    let second = (calendar_height(&state), calendar_card_width(&dock));
    assert!((second.0 - first.0 * ratio).abs() <= 1.0, "the marble is {} px tall at {ratio} times {} px", second.0, first.0);
    assert!((second.1 - first.1 * ratio).abs() <= 2.0, "the card is {} px wide at {ratio} times {} px", second.1, first.1);
    let run = dock.run(&["move", "calendar", "auto"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state = dock.wait_for("the calendar back on the first taskbar", |s| island(s, "calendar")["bar"] == bars[0]["id"]);
    assert_eq!((calendar_height(&state), calendar_card_width(&dock)), first, "back home, it is its first size again");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_island_let_go_over_the_taskbar_s_buttons_floats_and_goes_back() {
    let dock = Dock::start();
    let state = with_calendar(&dock);
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let free: Vec<Vec<i64>> = state["bars"][0]["free"].as_array().cloned().unwrap_or_default().iter().map(numbers).collect();
    let Some(buttons) = free.windows(2).find(|pair| pair[1][0] - pair[0][2] > 200).map(|pair| (pair[0][2] + pair[1][0]) / 2) else {
        return;
    };
    let home = rect_of(&state, "calendar");
    let claude = rect_of(&state, "claude");
    let (x, y) = ((home[0] + home[2]) / 2, (home[1] + home[3]) / 2);
    pointer(&dock, "down", Some((x, y)));
    let state = pointer(&dock, "move", Some((x - 40, y)));
    assert_eq!(state["floating"], false, "over free space it stays on the taskbar");
    let state = pointer(&dock, "move", Some((buttons, y)));
    assert_eq!(state["held"], "calendar");
    assert_eq!(state["floating"], true, "over the taskbar's buttons it floats");
    assert_eq!(rect_of(&state, "claude"), claude, "the others keep its place for it");
    let state = pointer(&dock, "up", None);
    assert_eq!(state["floating"], false);
    assert_eq!(rect_of(&state, "calendar"), home, "let go there, it goes back where it was");
    assert_eq!(island(&state, "calendar")["placed"], false, "and nothing was saved");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_marble_pulled_up_off_the_taskbar_and_let_go_leaves_the_dock_but_the_last_one_stays() {
    let dock = Dock::legacy();
    let state = with_calendar(&dock);
    assert_eq!(state["lanes"], json!([["claude"], ["calendar"]]));
    let bar = numbers(&state["bars"][0]["rect"]);
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let edge = state["bars"][0]["edge"].as_str().unwrap_or_default().to_string();
    let off = |rect: &[i64], far: i64| {
        let (x, y) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
        let far = (far as f64 * scale).round() as i64;
        match edge.as_str() {
            "Top" => (x, bar[3] + far),
            "Left" => (bar[2] + far, y),
            "Right" => (bar[0] - far, y),
            _ => (x, bar[1] - far),
        }
    };
    let home = rect_of(&state, "calendar");
    let claude = rect_of(&state, "claude");
    pointer(&dock, "down", Some(((home[0] + home[2]) / 2, (home[1] + home[3]) / 2)));
    let state = pointer(&dock, "move", Some(off(&home, 20)));
    assert_eq!(state["held"], "calendar");
    assert_eq!(state["removing"], false, "just above the taskbar it is still on the dock");
    let state = pointer(&dock, "move", Some(off(&home, 120)));
    assert_eq!(state["removing"], true, "pulled well clear of the taskbar it is about to leave");
    assert_eq!(state["floating"], false);
    assert_ne!(rect_of(&state, "claude"), claude, "the others close up as if it were gone");
    let state = pointer(&dock, "move", Some(off(&home, 20)));
    assert_eq!(state["removing"], false, "brought back, it stays");
    pointer(&dock, "move", Some(off(&home, 120)));
    let state = pointer(&dock, "up", None);
    assert!(state["held"].is_null());
    assert_eq!(state["lanes"], json!([["claude"]]), "let go there, it leaves the dock");
    let run = dock.run(&["pick", "show:calendar"]);
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("the calendar back from its switch in Marbles Settings", |s| shown(s, "calendar"));
    dock.run(&["pick", "show:calendar"]);
    let state = dock.wait_for("the calendar off again", |s| s["lanes"] == json!([["claude"]]) && !island(s, "claude")["rect"].is_null());

    let last = rect_of(&state, "claude");
    pointer(&dock, "down", Some(((last[0] + last[2]) / 2, (last[1] + last[3]) / 2)));
    let state = pointer(&dock, "move", Some(off(&last, 120)));
    assert_eq!(state["removing"], false, "the last marble on the dock can't be pulled off");
    let state = pointer(&dock, "up", None);
    assert_eq!(state["lanes"], json!([["claude"]]));
    let dock = dock.again();
    let state = dock.wait_for("the claude marble after a restart", |s| !island(s, "claude")["rect"].is_null());
    assert_eq!(state["lanes"], json!([["claude"]]), "a marble pulled off stays off after a restart");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_others_make_room_while_an_island_is_dragged_among_them() {
    let dock = Dock::start();
    dock.run(&["settings", "clocks", r#"{"cities":["lisbon"]}"#]);
    dock.run(&["pick", "show:clocks"]);
    let state = with_calendar(&dock);
    if state["bars"][0]["edge"] == "Left" || state["bars"][0]["edge"] == "Right" {
        return;
    }
    let bar = numbers(&state["bars"][0]["rect"]);
    let scale = state["bars"][0]["scale"].as_f64().unwrap();
    let gap = (12.0 * scale).round() as i64;
    let free = numbers(state["bars"][0]["free"].as_array().and_then(|free| free.last()).expect("a free stretch"));
    let first = ((free[0] - bar[0]) as f64 / scale).ceil().to_string();
    let run = dock.run(&["move", "clocks", &first]);
    assert_eq!(run.code, 0, "{}", run.err);
    let state: Value = serde_json::from_str(&run.out).unwrap();
    let clock = rect_of(&state, "clocks");
    assert!(clock[0] - free[0] <= 3, "the clock sits at the start of the free stretch: {clock:?} in {free:?}");

    let calendar = rect_of(&state, "calendar");
    let width = calendar[2] - calendar[0];
    let (x, y) = ((calendar[0] + calendar[2]) / 2, (calendar[1] + calendar[3]) / 2);
    pointer(&dock, "down", Some((x, y)));
    pointer(&dock, "move", Some((x - 40, y)));
    let state = pointer(&dock, "move", Some(((clock[0] + clock[2]) / 2, y)));
    assert_eq!(rect_of(&state, "clocks"), clock, "over its middle the clock waits to be merged with");
    let state = pointer(&dock, "move", Some((free[0] + 2, y)));
    let aside = rect_of(&state, "clocks");
    assert!((aside[0] - (free[0] + width + gap)).abs() <= 2, "the clock steps aside to make room before it: {aside:?} in {free:?}");
    assert_eq!(aside[2] - aside[0], clock[2] - clock[0], "at its own width");

    let state = pointer(&dock, "up", None);
    assert_eq!(state["lanes"], json!([["claude"], ["clocks"], ["calendar"]]), "nothing merged");
    let held = rect_of(&state, "calendar");
    assert!((held[0] - free[0]).abs() <= 3, "it lands in the room made for it: {held:?} in {free:?}");
    assert_eq!(rect_of(&state, "clocks"), aside, "and the clock stays where it stepped to");
    assert_eq!(island(&state, "calendar")["placed"], true);
    assert!(on_free_space(&state, &held) && on_free_space(&state, &aside));
    let dock = dock.again();
    let state = dock.wait_for("both islands after a restart", |s| !island(s, "calendar")["rect"].is_null());
    assert_eq!((rect_of(&state, "calendar"), rect_of(&state, "clocks")), (held, aside), "the new order is kept");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_now_playing_checks_buttons_playback_pause_and_a_call() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let run = dock.run(&["pick", "show:media"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let song = json!({
        "app": "Spotify.exe", "title": "Teardrop", "artist": "Massive Attack", "playing": true,
        "back": true, "forward": false, "toggle": true, "seek": true,
        "position": 30_000, "length": 330_000, "age": 0, "volume": 0.5, "muted": false
    });
    let state = dock.wait_for("the song and three buttons on the marble", |s| {
        dock.event("media/now", song.clone());
        island(s, "media")["buttons"].as_array().is_some_and(|buttons| buttons.len() == 3)
            && texts_of(s, "media") == ["Teardrop", "Massive Attack"]
    });
    check_player_buttons(&dock, &state);
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "media"]).out).unwrap();
    let player = &opened["sections"][0]["player"];
    assert_eq!(player["title"], "Teardrop");
    assert_eq!(player["artist"], "Massive Attack");
    assert_eq!((player["back"].clone(), player["forward"].clone()), (json!(true), json!(false)));
    assert_eq!(player["volume"], 0.5);
    assert!(player["position"].as_u64().unwrap() >= 30_000);
    let mut paused = song.clone();
    paused["playing"] = json!(false);
    dock.wait_for("the paused song", |s| {
        dock.event("media/now", paused.clone());
        texts_of(s, "media") == ["Teardrop", "Paused"]
    });
    let mut old = paused.clone();
    old["title"] = json!("Unfinished Sympathy");
    old["age"] = json!(900_000);
    dock.wait_for("a song paused long ago rests on the note", |s| {
        dock.event("media/now", old.clone());
        texts_of(s, "media").is_empty()
    });
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "media"]).out).unwrap();
    assert_eq!(opened["sections"][0]["player"]["title"], "Unfinished Sympathy");
    let mut calling = old.clone();
    calling["call"] = json!("Zoom.exe");
    dock.wait_for("a call takes the marble", |s| {
        dock.event("media/now", calling.clone());
        texts_of(s, "media") == ["On a call", "Zoom"]
    });
    let opened: Value = serde_json::from_str(&dock.run(&["card", "open", "media"]).out).unwrap();
    let player = &opened["sections"][0]["player"];
    assert_eq!((player["call"].clone(), player["title"].clone()), (json!(true), json!("On a call")));
    assert_eq!(player["toggle"], false, "a call card has no play button");
    let silent = dock.wait_for("no track and only speaker controls", |s| {
        dock.event("media/now", json!({"volume":0.5,"muted":true}));
        let player = &s["sections"][0]["player"];
        player["call"] == false && player["volume"] == 0.5 && player["muted"] == true
    });
    let player = &silent["sections"][0]["player"];
    assert_eq!(player["art"], false);
    assert_eq!(player["toggle"], false);
    assert_eq!(player["back"], false);
    assert_eq!(player["forward"], false);
}

fn check_player_buttons(dock: &Dock, state: &Value) {
    let buttons = island(state, "media")["buttons"].as_array().cloned().unwrap();
    let keys: Vec<&str> = buttons.iter().filter_map(|button| button["key"].as_str()).collect();
    let live: Vec<bool> = buttons.iter().filter_map(|button| button["live"].as_bool()).collect();
    assert_eq!((keys, live), (vec!["back", "toggle", "forward"], vec![true, true, false]));
    let rect = rect_of(state, "media");
    let points: Vec<Vec<i64>> = buttons.iter().map(|button| numbers(&button["at"])).collect();
    for point in &points {
        assert!(
            rect[0] < point[0] && point[0] < rect[2] && rect[1] < point[1] && point[1] < rect[3],
            "{point:?} is on the marble {rect:?}"
        );
    }
    assert!(points[0][0] < points[1][0] && points[1][0] < points[2][0], "back, play, next from left to right: {points:?}");
    pointer(dock, "down", Some((points[2][0], points[2][1])));
    pointer(dock, "up", None);
    let state = dock.state();
    assert_eq!(state["card"]["open"], false, "a click on a button the app does not offer does nothing: {}", state["card"]);
    let title = (points[2][0] + rect[2]) / 2;
    pointer(dock, "down", Some((title, points[2][1])));
    pointer(dock, "up", None);
    dock.wait_for("the card from a click on the song", |s| s["card"]["open"] == true);
}

fn top_window(pid: u32, class: PCWSTR, on: &RECT) -> Option<HWND> {
    let mut after = None;
    loop {
        let hwnd = unsafe { FindWindowExW(None, after, class, PCWSTR::null()) }.ok()?;
        after = Some(hwnd);
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        let mut rect = RECT::default();
        let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
        let meets = rect.left < on.right && on.left < rect.right && rect.top < on.bottom && on.top < rect.bottom;
        if owner == pid && meets && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return Some(hwnd);
        }
    }
}

fn under(window: HWND, bar: HWND) -> bool {
    let mut current = window;
    while let Ok(above) = unsafe { GetWindow(current, GW_HWNDPREV) } {
        if above == bar {
            return true;
        }
        current = above;
    }
    false
}

fn island_windows(dock: &Dock) -> (HWND, HWND, HWND) {
    dock.send(DESKTOP, hook("UserPromptSubmit", json!({})));
    let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.expect("the taskbar");
    let mut on = RECT::default();
    unsafe { GetWindowRect(bar, &mut on) }.unwrap();
    let pid = dock.island.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let stage = loop {
        if let Some(stage) = top_window(pid, w!("IslandSpikeStage"), &on) {
            break stage;
        }
        assert!(Instant::now() < deadline, "the island never showed on the taskbar");
        thread::sleep(Duration::from_millis(50));
    };
    let rail = top_window(pid, w!("IslandSpikeRail"), &on).expect("the window that takes the pointer");
    (bar, stage, rail)
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_island_comes_back_when_another_app_minimizes_its_windows() {
    let dock = Dock::start();
    let (bar, stage, rail) = island_windows(&dock);
    for window in [stage, rail] {
        let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while [stage, rail].iter().any(|window| unsafe { IsIconic(*window) }.as_bool()) {
        assert!(Instant::now() < deadline, "the island's windows stayed minimized");
        thread::sleep(Duration::from_millis(50));
    }
    let (mut taskbar, mut pointer) = (RECT::default(), RECT::default());
    unsafe { GetWindowRect(bar, &mut taskbar) }.unwrap();
    unsafe { GetWindowRect(rail, &mut pointer) }.unwrap();
    assert_eq!(pointer, taskbar, "the window that takes the pointer covers the taskbar again");
    assert!(unsafe { IsWindowVisible(stage) }.as_bool(), "the window that draws the island shows again");
    assert!(!under(stage, bar) && !under(rail, bar), "both back above the taskbar");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_taskbar_cannot_slip_between_the_island_s_windows() {
    let dock = Dock::start();
    let (bar, stage, rail) = island_windows(&dock);
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe { SetWindowPos(stage, Some(rail), 0, 0, 0, 0, flags) }.unwrap();
    unsafe { SetWindowPos(bar, Some(rail), 0, 0, 0, 0, flags) }.unwrap();
    assert!(!under(stage, bar), "the taskbar owns the window that draws the island, so it cannot rise above it");
    assert!(!under(rail, bar), "nor above the window that takes the pointer");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_menu_offers_the_getting_started_page() {
    let dock = Dock::legacy();
    let menu: Value = serde_json::from_str(&dock.run(&["menu", "tray"]).out).unwrap();
    assert_eq!(entry(&menu, "guide").unwrap()["label"], "How Marbles works");
    assert_eq!(entry(&menu, "feedback").unwrap()["label"], "Send feedback", "feedback goes to GitHub, with no account: {menu}");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn custom_hero_and_bars_card_renders_and_updates() {
    let dock = Dock::laid_out(json!({ "lanes": [], "auto_detect": false }));
    let initial = json!({
        "kind": "widget",
        "title": "Website sales",
        "accent": "#30D158",
        "parts": [["glyph", "chart"], ["detail", "Sales"], ["title", "$4,210"]],
        "hero": { "value": "$4,210", "note": "64 orders today", "badge": "+18.4%", "series": [36, 52, 44, 68, 58, 76, 70, 54] },
        "bars": {
            "heading": "Top sellers",
            "rows": [
                { "key": "mat", "label": "Studio Desk Mat", "detail": "24 sold", "value": "$1,440", "fill": 0.72, "open": "https://shop.example.com/mat" },
                { "key": "caps", "label": "Aluminum Keycap Set", "detail": "19 sold", "value": "$1,273", "fill": 0.64 }
            ]
        }
    });
    assert_eq!(dock.run(&["send", "island/sales", &initial.to_string()]).out.trim(), "ok");
    dock.run(&["pick", "show:island/sales"]);
    dock.wait_for("the sales marble on the taskbar", |s| shown(s, "island/sales"));
    dock.run(&["card", "open", "island/sales"]);
    let state = dock.wait_for("the hero and bars sections in the open card", |s| {
        s["card"]["open"] == true && s["sections"].as_array().is_some_and(|a| a.len() >= 2)
    });
    assert_eq!(state["sections"][0]["hero"]["value"], "$4,210", "{state}");
    assert_eq!(state["sections"][1]["bars"]["rows"][0]["value"], "$1,440", "{state}");

    let updated = json!({
        "kind": "widget",
        "title": "Website sales",
        "accent": "#30D158",
        "parts": [["glyph", "chart"], ["detail", "Sales"], ["title", "$4,486"]],
        "hero": { "value": "$4,486", "note": "68 orders today", "badge": "+21.6%", "series": [36, 52, 44, 68, 58, 76, 70, 96] },
        "bars": {
            "heading": "Top sellers",
            "rows": [
                { "key": "mat", "label": "Studio Desk Mat", "detail": "27 sold", "value": "$1,620", "fill": 0.92, "open": "https://shop.example.com/mat" },
                { "key": "caps", "label": "Aluminum Keycap Set", "detail": "20 sold", "value": "$1,340", "fill": 0.76 }
            ]
        }
    });
    assert_eq!(dock.run(&["send", "island/sales", &updated.to_string()]).out.trim(), "ok");
    let state = dock.wait_for("the updated sales figure while open", |s| s["sections"][0]["hero"]["value"] == "$4,486");
    assert_eq!(state["sections"][1]["bars"]["rows"][0]["value"], "$1,620", "{state}");
    dock.run(&["card", "close"]);
    dock.wait_for("the card closed", |s| s["card"]["open"] == false);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_updating_package_marble_spins_while_its_refresh_script_runs() {
    let folder = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.packages"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("spin.json");
    let script = folder.join("spin.cmd");
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_file(&script);
    std::fs::write(&script, "@echo off\r\nping -n 3 127.0.0.1 > nul\r\n").unwrap();
    let manifest = json!({
        "kind": "widget",
        "title": "Spin test",
        "refresh": { "script": "spin.cmd", "every": 5 },
        "parts": [["glyph", "chart"], ["detail", "Refresh"], ["title", "Ready"]]
    });
    std::fs::write(&file, manifest.to_string()).unwrap();

    let dock = Dock::laid_out(json!({ "lanes": [], "auto_detect": false }));
    let deadline = Instant::now() + Duration::from_secs(5);
    while dock.run(&["pick", "show:island/spin"]).code != 0 {
        assert!(Instant::now() < deadline, "the package never reached the dock");
        thread::sleep(Duration::from_millis(100));
    }
    let ready = dock.wait_for("the pill marble on the taskbar", |s| shown(s, "island/spin"));
    assert_eq!(island(&ready, "island/spin")["round"], false, "{ready}");
    assert_eq!(island(&ready, "island/spin")["spinning"], false, "{ready}");

    assert_eq!(dock.run(&["pick", "set:island/spin:~refresh"]).code, 0);
    let spinning =
        dock.within("the updating pill marble to spin", Duration::from_secs(5), |s| island(s, "island/spin")["spinning"] == true);
    assert_eq!(island(&spinning, "island/spin")["round"], false, "a pill marble spins while updating: {spinning}");
    dock.within("the spinning outline to fade out once the script ends", Duration::from_secs(10), |s| {
        island(s, "island/spin")["spinning"] == false
    });
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_file(&script);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_weather_preview_switches_units_and_sets_a_custom_location() {
    let dock = Dock::legacy_laid_out(json!({ "lanes": [], "auto_detect": false }));
    dock.run(&["pick", "show:weather"]);
    dock.wait_for("the weather marble on the taskbar", |s| shown(s, "weather"));

    let preview = json!({ "sky": "partly-cloudy", "temp_c": 23.0, "city": "São Paulo" });
    assert_eq!(dock.send("weather/preview", preview).out.trim(), "ok");
    let state =
        dock.wait_for("the weather preview on the marble", |s| island(s, "weather")["status"]["texts"] == json!(["23°", "Partly cloudy"]));
    assert_eq!(island(&state, "weather")["status"]["tone"], "Calm", "{state}");

    dock.run(&["card", "open", "weather"]);
    let open = dock.wait_for("the expanded weather card", |s| s["card"]["open"] == true && !s["sections"][0]["weather"].is_null());
    let weather = &open["sections"][0]["weather"];
    assert_eq!(weather["temp"], "23°", "{open}");
    assert_eq!(weather["unit"], "C");
    assert_eq!(weather["metrics"], 4, "{open}");
    assert_eq!(weather["hourly"], 6, "{open}");
    assert_eq!(weather["daily"], 5, "{open}");

    let updated = dock.run(&["settings", "weather", r#"{"units":"imperial"}"#]);
    assert_eq!(updated.code, 0, "{}", updated.err);
    let reply: Value = serde_json::from_str(&updated.out).unwrap();
    let keys: Vec<&str> = reply["fields"].as_array().unwrap().iter().filter_map(|f| f["key"].as_str()).collect();
    assert_eq!(keys, ["city", "units"], "Open-Meteo needs no key, and the marble has no display options");
    let imperial =
        dock.wait_for("imperial units on the marble", |s| island(s, "weather")["status"]["texts"] == json!(["73°", "Partly cloudy"]));
    assert_eq!(imperial["sections"][0]["weather"]["temp"], "73°", "{imperial}");
    assert_eq!(imperial["sections"][0]["weather"]["unit"], "F");
    dock.ui(&["settings", "open", "weather"]);
    assert_eq!(dock.ui(&["settings", "key", "down"])["settings"]["focus"], "picker:city");
    let moved = pointer(&dock, "move", Some((0, 0)));
    assert_eq!(moved["settings"]["focus"], "picker:city", "a mouse move cannot redirect Enter");
    assert_eq!(dock.ui(&["settings", "key", "enter"])["settings"]["picker"], "city");
    dock.ui(&["settings", "search", "Goiânia"]);
    assert!(dock.ui(&["settings", "key", "enter"])["settings"]["picker"].is_null());
    assert_eq!(dock.ui(&["settings", "weather"])["values"]["custom_location"], "Goiânia");
    dock.ui(&["settings", "close"]);
    dock.run(&["card", "close"]);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn widget_ui_custom_pages_strip_meters_and_line_hero_render_and_turn() {
    let dock = Dock::laid_out(json!({ "lanes": [], "auto_detect": false }));
    let body = json!({
        "kind": "widget",
        "title": "API usage",
        "accent": "#4F8CFF",
        "parts": [["glyph", "chart"], ["usage", 0.42], ["title", "$42 / $100"]],
        "pages": [
            {
                "title": "Overview",
                "detail": "Today",
                "hero": {
                    "value": "$42.10",
                    "note": "of $100 cap",
                    "badge": "-8%",
                    "style": "line",
                    "series": [28, 32, 35, 34, 39, 42]
                },
                "strip": {
                    "label": "Last 14 days",
                    "value": "99.9%",
                    "start": "14d ago",
                    "end": "today",
                    "cells": [0.2, 0.35, 0.5, 0.4, 0.8, 0.65, 0.45, 0.3, 0.55, 0.7, 0.9, 0.6, 0.4, 0.42]
                },
                "tiles": [
                    { "key": "req", "label": "Requests", "value": "18.4k" },
                    { "key": "err", "label": "Errors", "value": "0.02%" },
                    { "key": "p50", "label": "Median", "value": "112 ms" },
                    { "key": "p99", "label": "Tail", "value": "340 ms" }
                ]
            },
            {
                "title": "Limits",
                "detail": "Monthly",
                "meters": [
                    { "label": "Budget", "used": 0.42, "value": "42%", "note": "$58 left" },
                    { "label": "Tokens", "used": 0.65, "value": "65%" },
                    { "label": "Burst", "used": 0.84, "value": "84%", "note": "resets 10m" }
                ],
                "bars": {
                    "heading": "Top endpoints",
                    "rows": [
                        { "key": "chat", "label": "/v1/messages", "detail": "12.1k", "value": "$29.40", "fill": 0.70 },
                        { "key": "embed", "label": "/v1/embeddings", "detail": "6.3k", "value": "$12.70", "fill": 0.30 }
                    ]
                }
            }
        ]
    });
    assert_eq!(dock.run(&["send", "island/api", &body.to_string()]).out.trim(), "ok");
    dock.run(&["pick", "show:island/api"]);
    dock.wait_for("the API marble on the taskbar", |s| shown(s, "island/api"));
    dock.run(&["card", "open", "island/api"]);

    let page1 = dock.wait_for("page 1 with line hero, strip and 4 tiles", |s| {
        s["card"]["open"] == true && s["card"]["page"]["title"] == "Overview" && s["sections"].as_array().is_some_and(|a| a.len() == 3)
    });
    assert_eq!(page1["sections"][0]["hero"]["style"], "line", "{page1}");
    assert_eq!(page1["sections"][1]["strip"]["cells"], 14, "{page1}");
    assert_eq!(page1["sections"][2]["tiles"].as_array().unwrap().len(), 4, "{page1}");

    assert_eq!(dock.run(&["card", "next"]).code, 0);
    let page2 = dock.wait_for("page 2 with meters and bars", |s| {
        s["card"]["page"]["title"] == "Limits" && s["sections"].as_array().is_some_and(|a| a.len() == 2)
    });
    assert_eq!(page2["sections"][1]["meters"].as_array().unwrap().len(), 3, "{page2}");

    assert_eq!(dock.run(&["card", "today"]).code, 0);
    dock.wait_for("return to page 1", |s| s["card"]["page"]["title"] == "Overview");
    let compact = json!({
        "kind": "widget", "title": "API usage",
        "parts": [["usage", 0.42], ["title", "Budget"], ["divider"], ["title", "2,500"], ["detail", "requests"]]
    });
    assert_eq!(dock.send("island/api", compact).out.trim(), "ok");
    let updated = dock.wait_for("the status alone replaces the pages", |s| s["sections"][0]["notes"][1]["text"].is_string());
    assert!(updated["card"]["page"].is_null());
    assert!(updated["sections"][0]["notes"][0]["text"].as_str().unwrap().contains("42%"));
    assert!(updated["sections"][0]["notes"][1]["text"].as_str().unwrap().contains("2,500"));
    let passive = json!({
        "kind": "widget", "title": "API usage", "show_for": "seen", "parts": [["usage", 0.42], ["title", "Budget"]],
        "notes": [{ "key": "usage", "text": "42% used this month" }]
    });
    assert_eq!(dock.send("island/api", passive).out.trim(), "ok");
    dock.wait_for("an update with no links", |s| s["sections"][0]["notes"][0]["text"] == "42% used this month");
    dock.run(&["card", "close"]);
    dock.wait_for("card closed", |s| s["card"]["open"] == false);
    let saved: Value = serde_json::from_slice(&std::fs::read(state_file()).unwrap()).unwrap();
    assert!(saved["island/api"]["read"].is_u64(), "a note shown without a link also counts as read");
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_card_with_pages_opens_at_its_largest_page_so_the_arrows_never_move() {
    let dock = Dock::laid_out(json!({ "lanes": [], "auto_detect": false }));
    let tile = |key: &str, label: &str, value: &str| json!({ "key": key, "label": label, "value": value });
    let offline = |title: &str| {
        json!({
            "title": title,
            "detail": "Offline",
            "hero": { "value": "Offline" },
            "notes": [{ "key": "off", "text": "Printer offline" }]
        })
    };
    let body = json!({
        "kind": "widget",
        "title": "3D printers",
        "parts": [["glyph", "chart"], ["title", "Printers"]],
        "pages": [
            offline("Creality K1C"),
            {
                "title": "Bambu X2D",
                "detail": "Done",
                "hero": { "value": "100%", "note": "Done" },
                "tiles": [
                    tile("main", "Main nozzle", "21°C"),
                    tile("aux", "Aux nozzle", "21°C"),
                    tile("bed", "Bed", "20°C"),
                    tile("chamber", "Chamber", "20°C"),
                    tile("layer", "Layer", "15/17")
                ],
                "notes": [{ "key": "ptfe", "text": "Auxiliary PTFE Tube Remover" }, { "key": "live", "text": "Live printer status" }]
            },
            offline("Prusa MK4")
        ]
    });
    assert_eq!(dock.run(&["send", "island/printers", &body.to_string()]).out.trim(), "ok");
    dock.run(&["pick", "show:island/printers"]);
    dock.wait_for("the printers marble on the taskbar", |s| shown(s, "island/printers"));
    dock.run(&["card", "open", "island/printers"]);
    let first = dock.wait_for("the short first page", |s| s["card"]["open"] == true && s["card"]["page"]["title"] == "Creality K1C");
    let opened = numbers(&first["card"]["rect"]);
    let rect_on = |step: &str, title: &str| {
        assert_eq!(dock.run(&["card", step]).code, 0);
        dock.wait_for(title, |s| s["card"]["page"]["title"] == title);
        thread::sleep(Duration::from_millis(600));
        numbers(&dock.state()["card"]["rect"])
    };
    assert_eq!(rect_on("next", "Bambu X2D"), opened, "a taller page fits the card it opened with");
    assert_eq!(rect_on("next", "Prusa MK4"), opened, "a shorter page keeps the card where the arrows were");
    assert_eq!(rect_on("prev", "Bambu X2D"), opened);
    dock.run(&["card", "close"]);
    dock.wait_for("the card closed", |s| s["card"]["open"] == false);
    dock.run(&["card", "open", "island/printers"]);
    let again = dock.wait_for("the card again", |s| s["card"]["open"] == true && s["card"]["page"]["title"] == "Creality K1C");
    assert_eq!(numbers(&again["card"]["rect"]), opened);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn a_marble_menu_leaves_moving_to_the_drag_and_the_tray_keeps_the_app() {
    let dock = Dock::laid_out(json!({ "lanes": [["clocks", "markets"]], "auto_detect": false }));
    let weather: Value = serde_json::from_str(&dock.run(&["settings", "weather"]).out).unwrap();
    let weather_keys: Vec<&str> = weather["fields"].as_array().unwrap().iter().filter_map(|f| f["key"].as_str()).collect();
    assert_eq!(weather_keys, ["city", "units"]);

    let menu: Value = serde_json::from_str(&dock.run(&["menu", "clocks"]).out).unwrap();
    assert!(entry(&menu, "gear").is_some());
    assert!(entry(&menu, "split:clocks").is_some(), "a merged marble still splits from its menu: {menu}");
    assert!(entry(&menu, "show:clocks").is_none(), "hiding is dragging off the taskbar: {menu}");
    assert!(entry(&menu, "unplace:clocks").is_none(), "placing is dragging: {menu}");
    let merges = menu.to_string().contains("merge:");
    assert!(!merges, "merging is dropping one marble on another: {menu}");
    assert!(entry(&menu, "quit").is_none());

    let tray: Value = serde_json::from_str(&dock.run(&["menu", "tray"]).out).unwrap();
    assert!(entry(&tray, "app-settings").is_some());
    assert!(entry(&tray, "quit").is_some());
    assert_eq!(entry(&tray, "news").expect("What's new in the tray menu")["label"], "What's new");

    dock.run(&["pick", "news"]);
    dock.wait_for("What's new brought back with its card open", |s| s["source"] == "news" && s["card"]["open"] == true);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn an_app_with_no_shell_makes_and_removes_marbles_through_mcp() {
    let folder = std::path::Path::new(env!("CARGO_BIN_EXE_Marbles")).with_file_name(format!("marbles.{PORT}.packages"));
    let _ = std::fs::remove_file(folder.join("mcp-rate.json"));
    let _ = std::fs::remove_file(folder.join("mcp-rate.ps1"));
    let dock = Dock::start();
    let call = |id: u32, name: &str, arguments: Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }).to_string()
    };
    let mcp = |lines: &[String]| {
        let run = crate::dock(PORT.as_str(), &["mcp"], Some(&(lines.join("\n") + "\n")));
        assert_eq!(run.code, 0, "{}", run.err);
        run.out.lines().map(|line| serde_json::from_str(line).expect("every reply is one JSON line")).collect::<Vec<Value>>()
    };
    let rate = json!({ "title": "Dollar", "refresh": { "script": "mcp-rate.ps1", "every": 60 },
                       "parts": [["glyph", "chart"], ["title", "R$ 5.42"]] });
    let job = json!({ "kind": "activity", "title": "Export", "parts": [["progress", 0.4], ["title", "Shot 12"]] });
    let loud = json!({ "kind": "widget", "title": "Export", "tone": "alert", "parts": [["title", "Shot 12"]] });
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let replies = mcp(&[
        hello.to_string(),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        call(2, "save_package", json!({ "id": "mcp-rate", "package": rate, "script": { "file": "mcp-rate.ps1", "text": "exit 0" } })),
        call(3, "show_island", json!({ "id": "mcp-job", "island": job })),
        call(4, "show_island", json!({ "id": "mcp-job", "island": loud })),
    ]);
    let ids: Vec<Value> = replies.iter().map(|reply| reply["id"].clone()).collect();
    assert_eq!(ids, [1, 2, 3, 4], "every request is answered once and the notification never");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "marbles");
    assert_eq!(replies[1]["result"]["isError"], false, "{}", replies[1]);
    assert_eq!(replies[2]["result"]["isError"], false, "{}", replies[2]);
    assert_eq!(replies[3]["result"]["isError"], true, "the dock's refusal reaches the app: {}", replies[3]);
    assert!(replies[3]["result"]["content"][0]["text"].as_str().unwrap().contains("always calm"), "{}", replies[3]);
    assert!(folder.join("mcp-rate.json").exists());
    dock.wait_for("both marbles on the taskbar", |s| {
        texts_of(s, "island/mcp-rate").contains(&"R$ 5.42".to_string()) && texts_of(s, "island/mcp-job").contains(&"Shot 12".to_string())
    });
    let replies = mcp(&[call(5, "remove_island", json!({ "id": "mcp-rate" })), call(6, "remove_island", json!({ "id": "mcp-job" }))]);
    assert!(replies.iter().all(|reply| reply["result"]["isError"] == false), "{replies:?}");
    assert!(!folder.join("mcp-rate.json").exists());
    dock.wait_for("both marbles gone", |s| island(s, "island/mcp-rate").is_null() && island(s, "island/mcp-job").is_null());
    let _ = std::fs::remove_file(folder.join("mcp-rate.ps1"));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_claude_card_connects_claude_desktop_so_its_chats_can_make_marbles() {
    let desktop = app_data().join("Claude");
    let config = desktop.join("claude_desktop_config.json");
    std::fs::create_dir_all(&desktop).unwrap();
    let theirs = json!({ "mcpServers": { "tavily": { "command": "npx" } }, "preferences": { "sidebarMode": "chat" } });
    std::fs::write(&config, theirs.to_string()).unwrap();
    let backup = desktop.join("claude_desktop_config.json.bak-smartdock1");
    let _ = std::fs::remove_file(&backup);
    let dock = Dock::with_desktop(json!({ "lanes": [["claude"]] }));
    let open: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    assert_eq!(open["sections"][0]["rows"], json!(["claude|connect-chat"]), "{open}");
    let offer = &open["items"][0];
    assert_eq!(offer["ask"]["options"], json!(["Connect Claude Desktop"]), "{open}");
    assert!(offer["ask"]["text"].as_str().unwrap_or_default().contains("backs them up first"), "{open}");
    assert!(texts_of(&open, "claude").is_empty(), "the marble keeps its logo: {open}");
    assert!(!backup.exists(), "nothing changes before the click");
    let pressed: Value = serde_json::from_str(&dock.run(&["press", "claude|connect-chat", "0"]).out).unwrap();
    assert_eq!(pressed["card"]["result"], "Claude Desktop connected", "{pressed}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(saved["mcpServers"]["tavily"], theirs["mcpServers"]["tavily"]);
    assert_eq!(saved["preferences"], theirs["preferences"]);
    let server = &saved["mcpServers"]["marbles"];
    assert_eq!(server["args"], json!(["mcp"]), "{saved}");
    assert_eq!(server["command"].as_str().map(std::path::PathBuf::from), Some(std::path::PathBuf::from(env!("CARGO_BIN_EXE_marbles-cli"))));
    assert_eq!(server["env"]["SMART_DOCK_PORT"], PORT.as_str());
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), theirs.to_string());
    dock.within("the card to close on its own", Duration::from_secs(5), |s| s["card"]["open"] == false);
    let reopened: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    assert_eq!(reopened["sections"][0]["rows"], json!([]), "{reopened}");
    dock.run(&["card", "close"]);
    let picked = dock.run(&["pick", "do:claude:disconnect-chat"]);
    assert_eq!(picked.code, 0, "{}", picked.err);
    let undone: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(undone, theirs, "Claude Desktop's settings are as they were before Marbles connected");
    let offered: Value = serde_json::from_str(&dock.run(&["card", "open", "claude"]).out).unwrap();
    assert_eq!(offered["sections"][0]["rows"], json!(["claude|connect-chat"]), "{offered}");
    drop(dock);
    let _ = std::fs::remove_file(&config);
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::remove_file(desktop.join("claude_desktop_config.json.bak-smartdock2"));
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn custom_phases_checklist_callout_and_pending_meters_render_and_update() {
    let dock = Dock::start();
    dock.send(DESKTOP, hook("SessionEnd", json!({})));
    let make = |current: u8, progress: f64, sources: &str, used: f64, pending: f64| {
        json!({
            "kind": "activity",
            "title": "Deep research",
            "accent": "#30D158",
            "parts": [["glyph", "spark"], ["progress", progress], ["title", "EV batteries"], ["detail", sources]],
            "phases": {
                "label": "Reading 12 pages",
                "detail": sources,
                "eta": "~4m left",
                "steps": 4,
                "current": current,
                "progress": progress,
                "badges": [{ "label": "V", "color": "#30D158" }, { "label": "A", "color": "#FF9F0A" }],
                "action": "Open report",
                "open": "https://research.example.com/ev"
            },
            "checklist": {
                "heading": "Plan",
                "detail": "1/3",
                "items": [
                    { "key": "s1", "label": "Search sources", "state": "done" },
                    { "key": "s2", "label": "Compare yields", "state": "active", "tag": sources }
                ]
            },
            "callout": {
                "eyebrow": "Writing artifact",
                "title": "EV Battery Report",
                "text": "Drafting findings.",
                "state": "working"
            },
            "meters": [
                { "label": "Tokens", "used": used, "pending": pending, "value": "65%", "note": "active" }
            ]
        })
    };
    let run = dock.send("island/research", make(1, 0.4, "16 sources", 0.4, 0.25));
    assert_eq!(run.code, 0, "{}", run.err);
    dock.wait_for("research marble on taskbar", |s| shown(s, "island/research"));
    dock.run(&["card", "open", "island/research"]);

    let open = dock.wait_for("phases, checklist, callout and meters", |s| {
        s["card"]["open"] == true && s["sections"].as_array().is_some_and(|a| a.len() >= 5)
    });
    assert_eq!(open["sections"][1]["phases"]["detail"], "16 sources", "{open}");
    assert_eq!(open["sections"][2]["checklist"]["items"][1]["state"], "active", "{open}");
    assert_eq!(open["sections"][3]["callout"]["state"], "working", "{open}");
    assert_eq!(open["sections"][4]["meters"][0]["pending"], 0.25, "{open}");

    let run = dock.send("island/research", make(2, 0.85, "31 sources", 0.55, 0.15));
    assert_eq!(run.code, 0, "{}", run.err);
    let updated = dock.wait_for("live phases and pending meter update", |s| {
        s["sections"][1]["phases"]["detail"] == "31 sources"
            && s["sections"][4]["meters"][0]["pending"].as_f64().is_some_and(|p| (p - 0.15).abs() < 1e-6)
    });
    assert_eq!(updated["sections"][1]["phases"]["current"], 2, "{updated}");
    dock.run(&["card", "close"]);
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn hardware_marble_shows_metrics_and_card_pages() {
    let dock = Dock::legacy_laid_out(json!({ "lanes": [], "auto_detect": false }));
    dock.run(&["pick", "show:hardware"]);
    dock.wait_for("the hardware marble on the taskbar", |s| shown(s, "hardware"));

    let live = dock.wait_for("live hardware sample on the marble", |s| {
        let texts = &island(s, "hardware")["status"]["texts"];
        texts.as_array().is_some_and(|a| a.iter().any(|t| t == "CPU") && a.iter().any(|t| t == "RAM"))
    });
    assert_eq!(island(&live, "hardware")["status"]["tone"], "Calm", "{live}");

    dock.run(&["card", "open", "hardware"]);
    let overview = dock.wait_for("the expanded hardware overview card", |s| {
        s["card"]["open"] == true && s["card"]["page"]["title"] == "Overview" && !s["sections"][0]["tiles"].is_null()
    });
    assert!(overview["sections"][0]["tiles"].as_array().is_some_and(|t| t.len() >= 2), "{overview}");

    let switch = |s: &Value, key: &str| {
        s["sections"].as_array()?.iter().find_map(|section| section["switches"].as_array()?.iter().find(|w| w["key"] == key).cloned())
    };
    assert_eq!(switch(&overview, "hardware|awake").map(|w| w["on"].clone()), Some(json!(false)), "{overview}");
    dock.run(&["press", "hardware|awake"]);
    dock.wait_for("Keep PC awake on, with the card still open", |s| {
        s["card"]["open"] == true && switch(s, "hardware|awake").is_some_and(|w| w["on"] == true)
    });
    dock.run(&["press", "hardware|awake"]);
    dock.wait_for("Keep PC awake off again", |s| switch(s, "hardware|awake").is_some_and(|w| w["on"] == false));

    dock.run(&["card", "next"]);
    let history = dock.wait_for("the hardware history page", |s| s["card"]["page"]["title"] == "History");
    assert!(!history["sections"][0]["hero"].is_null(), "{history}");

    let bad = dock.run(&["settings", "hardware", r#"{"interval":"99"}"#]);
    assert_ne!(bad.code, 0, "invalid interval must fail");
    let updated = dock.run(&["settings", "hardware", r#"{"metrics":["cpu","memory"],"interval":"5","temp_unit":"f"}"#]);
    assert_eq!(updated.code, 0, "{}", updated.err);
    let trimmed = dock.wait_for("updated hardware marble metrics", |s| {
        island(s, "hardware")["status"]["texts"]
            == json!(["CPU", island(s, "hardware")["status"]["texts"][1], "RAM", island(s, "hardware")["status"]["texts"][3]])
    });
    assert!(!island(&trimmed, "hardware")["status"]["texts"].as_array().unwrap().iter().any(|t| t == "GPU"), "{trimmed}");

    dock.run(&["card", "today"]);
    dock.wait_for("the overview again", |s| s["card"]["open"] == true && switch(s, "hardware|awake").is_some());
    dock.run(&["press", "hardware|awake"]);
    dock.wait_for("Keep PC awake on before the marble leaves", |s| switch(s, "hardware|awake").is_some_and(|w| w["on"] == true));
    dock.run(&["pick", "show:hardware"]);
    dock.wait_for("the hardware marble off the taskbar", |s| !shown(s, "hardware"));
    dock.run(&["pick", "show:hardware"]);
    dock.wait_for("the hardware marble back", |s| shown(s, "hardware"));
    dock.run(&["card", "open", "hardware"]);
    let back =
        dock.wait_for("the overview after the marble came back", |s| s["card"]["open"] == true && switch(s, "hardware|awake").is_some());
    assert_eq!(switch(&back, "hardware|awake").map(|w| w["on"].clone()), Some(json!(false)), "taking it off released the hold: {back}");
    dock.run(&["card", "close"]);
}

fn stand_in_game() -> App {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/bench/fullscreen.ps1");
    let child = Command::new("pwsh")
        .args(["-NoProfile", "-File", script, "-Title", "Marbles e2e fullscreen"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("start the stand-in game: {error}"));
    App(child)
}

#[test]
#[ignore = "starts a dock on this desktop; run with --include-ignored"]
fn the_hardware_marble_keeps_measuring_behind_a_game_only_when_asked() {
    let dock = Dock::legacy_laid_out(json!({ "lanes": [], "auto_detect": false }));
    dock.run(&["pick", "show:hardware"]);
    dock.wait_for("the hardware marble measuring on the taskbar", |s| shown(s, "hardware") && s["hardware"]["measuring"] == true);

    let mut game = stand_in_game();
    let paused = dock.wait_for("the dock resting behind the stand-in game", |s| s["resting"] == "fullscreen");
    assert_eq!(paused["hardware"]["measuring"], false, "by default a game pauses the marble: {paused}");
    assert_eq!(island(&paused, "hardware")["lit"], false, "by default the marble rests with the dock: {paused}");
    game.close();
    dock.wait_for("measuring again after the game", |s| s["resting"].is_null() && s["hardware"]["measuring"] == true);

    let on = dock.run(&["settings", "hardware", r#"{"games":true}"#]);
    assert_eq!(on.code, 0, "{}", on.err);
    let mut game = stand_in_game();
    let playing = dock.wait_for("the dock resting behind the stand-in game again", |s| s["resting"] == "fullscreen");
    assert_eq!(playing["hardware"]["measuring"], true, "{playing}");
    assert_eq!(island(&playing, "hardware")["lit"], true, "the marble stays lit while the rest of the dock dims: {playing}");
    game.close();
    dock.wait_for("awake after the game", |s| s["resting"].is_null() && s["hardware"]["measuring"] == true);
    let awake = dock.state();
    assert_eq!(island(&awake, "hardware")["lit"], false, "{awake}");
}
