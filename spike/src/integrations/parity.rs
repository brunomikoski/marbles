use std::cell::Cell;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use serde_json::{json, Value};

use crate::inbox;
use crate::integrations::agent::{Agents, Tool, BACKGROUND, CONNECT, CONNECT_CHAT, DISCONNECT, DISCONNECT_CHAT, FOLLOW_UP};
use crate::integrations::{antigravity, claude, codex, connected};
use crate::status::{Action, CheckState, Integration, Item, Part, Section, Tone};

const QUESTION: &str = "Ship tonight?";
const PLATFORMS: &str = "Which platforms?";
const TITLE: &str = "Tower balance pass";
const RESETS: u64 = 4102444800;
const PORT: u16 = 47821;

thread_local! {
    static APP: Cell<u32> = const { Cell::new(0) };
}

enum Move {
    Begin,
    Run,
    Plan,
    Ask,
    SubAsk,
    Hold,
    HoldSeveral,
    Permit,
    Finish,
    Rest,
    Settle,
    Close,
    Look,
    Fail,
    Cancel,
    Title,
    Limits(f64, f64),
}

trait Script {
    type T: Tool;
    const KEY: &'static str;
    fn play(step: &Move, dir: &std::path::Path) -> Option<Vec<(String, Value)>>;
}

type Scenario = fn() -> Option<()>;

fn app() -> u32 {
    APP.get()
}

struct Run<S: Script> {
    island: Agents<S::T>,
    held: Option<Receiver<String>>,
    now: Instant,
    temp: tempfile::TempDir,
}

impl<S: Script> Run<S> {
    fn new() -> Self {
        APP.set(std::process::id());
        Run { island: Agents::default(), held: None, now: Instant::now(), temp: tempfile::TempDir::new().unwrap() }
    }

    fn go(&mut self, step: Move) -> Option<()> {
        for (path, body) in S::play(&step, self.temp.path())? {
            let (reply, answer) = inbox::reply_from(app());
            self.island.receive(&path, body.to_string().as_bytes(), reply, self.now);
            self.held = Some(answer);
        }
        Some(())
    }

    fn item(&self) -> Option<Item> {
        self.island.items(self.now).into_iter().find(|item| item.key == S::KEY)
    }

    fn shown(&self) -> Item {
        self.item().unwrap_or_else(|| panic!("{}: the session shows", S::T::TITLE))
    }

    fn offer(&self) -> Option<Item> {
        self.row(CONNECT)
    }

    fn row(&self, key: &str) -> Option<Item> {
        let rows = self.island.sections(self.now).into_iter().find_map(|section| match section {
            Section::Rows(items) => Some(items),
            _ => None,
        });
        rows.into_iter().flatten().find(|item| item.key == key)
    }

    fn restarted(&self) -> Agents<S::T> {
        let mut fresh = Agents::default();
        fresh.restore(&self.island.save(self.now), self.now);
        fresh
    }
}

fn texts(item: &Item) -> Vec<String> {
    let texts = item.status.parts.iter().filter_map(|part| match part {
        Part::Title(text) | Part::Detail(text) => Some(text.clone()),
        _ => None,
    });
    texts.collect()
}

fn works_then_finishes<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    let item = run.shown();
    assert!(item.busy, "{}: a turn works", S::T::TITLE);
    assert!(texts(&item)[1].starts_with("working"), "{}: {:?}", S::T::TITLE, texts(&item));
    run.go(Move::Finish)?;
    let item = run.shown();
    assert_eq!(item.status.tone, Tone::Success, "{}", S::T::TITLE);
    assert!(texts(&item)[1].starts_with("done"), "{}: {:?}", S::T::TITLE, texts(&item));
    Some(())
}

fn shows_the_running_command<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Run)?;
    assert_eq!(run.shown().activity.as_deref(), Some("Running cargo build"), "{}", S::T::TITLE);
    Some(())
}

fn follows_the_plan<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Plan)?;
    assert_eq!(run.shown().activity.as_deref(), Some("2/3 \u{b7} Write the fix"), "{}", S::T::TITLE);
    let sections = run.island.sections(run.now);
    let checklist = sections.iter().find_map(|section| match section {
        Section::Checklist(list) => Some(list),
        _ => None,
    });
    let list = checklist.unwrap_or_else(|| panic!("{}: plan should show a checklist section", S::T::TITLE));
    assert_eq!(list.detail, "1/3", "{}", S::T::TITLE);
    let states: Vec<CheckState> = list.items.iter().map(|item| item.state).collect();
    assert_eq!(states, [CheckState::Done, CheckState::Active, CheckState::Pending], "{}", S::T::TITLE);
    Some(())
}

fn a_question_needs_you<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Ask)?;
    let item = run.shown();
    assert_eq!(item.status.tone, Tone::Attention, "{}", S::T::TITLE);
    assert_eq!(item.ask.map(|ask| ask.text).as_deref(), Some(QUESTION), "{}", S::T::TITLE);
    Some(())
}

fn a_subagents_question_needs_you<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::SubAsk)?;
    let item = run.shown();
    assert_eq!(item.status.tone, Tone::Attention, "{}", S::T::TITLE);
    assert_eq!(item.ask.map(|ask| ask.text).as_deref(), Some(QUESTION), "{}", S::T::TITLE);
    Some(())
}

fn a_question_is_answered_from_the_island<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Hold)?;
    let ask = run.shown().ask.unwrap_or_else(|| panic!("{}: the question shows", S::T::TITLE));
    assert_eq!(ask.options, ["Ship it", "Wait"], "{}", S::T::TITLE);
    assert!(ask.held, "{}: the tool waits on the dock", S::T::TITLE);
    let (_, outcome) = run.island.answer(S::KEY, 1, run.now);
    assert_eq!(outcome.map(|o| o.title).as_deref(), Some("Wait"), "{}", S::T::TITLE);
    let sent = run.held.take().and_then(|answer| answer.recv().ok()).unwrap_or_default();
    assert!(sent.contains("Wait"), "{}: the pick reaches the tool: {sent}", S::T::TITLE);
    assert_ne!(run.shown().status.tone, Tone::Attention, "{}", S::T::TITLE);
    Some(())
}

fn several_questions_and_a_multi_select_are_answered_from_the_island<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::HoldSeveral)?;
    let ask = run.shown().ask.unwrap_or_else(|| panic!("{}: the first question shows", S::T::TITLE));
    assert_eq!((ask.text.as_str(), ask.step), (QUESTION, Some((1, 2))), "{}", S::T::TITLE);
    assert_eq!(ask.options, ["Ship it", "Wait"], "{}", S::T::TITLE);
    assert_eq!(run.island.answer(S::KEY, 0, run.now), (Action::None, None), "{}: one answer is not all of them", S::T::TITLE);
    let held = run.held.take()?;
    assert!(held.try_recv().is_err(), "{}: the tool waits for every answer", S::T::TITLE);
    let ask = run.shown().ask.unwrap_or_else(|| panic!("{}: the second question shows", S::T::TITLE));
    assert_eq!((ask.text.as_str(), ask.step), (PLATFORMS, Some((2, 2))), "{}", S::T::TITLE);
    assert_eq!(ask.options, ["Windows", "Mac", "Linux"], "{}", S::T::TITLE);
    assert!(ask.confirm.is_some(), "{}: a multi-select confirms its picks", S::T::TITLE);
    for index in [0, 1, 2, 1] {
        assert_eq!(run.island.answer(S::KEY, index, run.now), (Action::None, None), "{}: a toggle sends nothing", S::T::TITLE);
    }
    assert_eq!(run.shown().ask.map(|ask| ask.picked), Some(vec![0, 2]), "{}", S::T::TITLE);
    let (_, outcome) = run.island.answer(S::KEY, 3, run.now);
    assert!(outcome.is_some_and(|o| o.good), "{}", S::T::TITLE);
    let sent = held.recv().unwrap_or_default();
    let answers = sent.rsplit("answers").next().unwrap_or_default();
    for (label, picked) in [("Ship it", true), ("Windows", true), ("Linux", true), ("Mac", false), ("Wait", false)] {
        assert_eq!(answers.contains(label), picked, "{}: {label} in {sent}", S::T::TITLE);
    }
    assert_ne!(run.shown().status.tone, Tone::Attention, "{}", S::T::TITLE);
    Some(())
}

fn a_permission_is_answered_from_the_island<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Permit)?;
    let ask = run.shown().ask.unwrap_or_else(|| panic!("{}: the permission shows", S::T::TITLE));
    assert_eq!(ask.code.as_deref(), Some("cargo build"), "{}", S::T::TITLE);
    assert!(ask.options.len() >= 2, "{}: allow and deny at least: {:?}", S::T::TITLE, ask.options);
    let (_, outcome) = run.island.answer(S::KEY, 0, run.now);
    assert!(outcome.is_some_and(|o| o.good), "{}", S::T::TITLE);
    let sent = run.held.take().and_then(|answer| answer.recv().ok()).unwrap_or_default();
    assert!(!sent.is_empty(), "{}: the decision reaches the tool", S::T::TITLE);
    Some(())
}

fn background_work_keeps_it_busy_until_it_ends<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Rest)?;
    let item = run.shown();
    assert!(item.busy, "{}: the marble keeps working", S::T::TITLE);
    assert_eq!(item.status.tone, Tone::Calm, "{}", S::T::TITLE);
    assert!(texts(&item)[1].contains("background"), "{}: {:?}", S::T::TITLE, texts(&item));
    run.go(Move::Settle)?;
    let item = run.shown();
    assert!(!item.busy, "{}", S::T::TITLE);
    assert_eq!(item.status.tone, Tone::Success, "{}", S::T::TITLE);
    assert!(texts(&item)[1].starts_with("done"), "{}: {:?}", S::T::TITLE, texts(&item));
    Some(())
}

fn background_work_never_heard_from_again_lets_it_rest<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Rest)?;
    run.now += BACKGROUND;
    let item = run.item();
    assert!(item.is_none_or(|item| !item.busy), "{}: no marble keeps spinning on work it never hears end", S::T::TITLE);
    Some(())
}

fn a_closing_question_waits_for_you<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Close)?;
    let item = run.shown();
    assert_eq!(item.status.tone, Tone::Attention, "{}", S::T::TITLE);
    assert_eq!(texts(&item)[1], FOLLOW_UP, "{}", S::T::TITLE);
    assert_eq!(item.ask.map(|ask| ask.text).as_deref(), Some("Commit both fixes?"), "{}", S::T::TITLE);
    Some(())
}

fn a_closing_question_seen_in_its_app_stops_waiting<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Close)?;
    run.go(Move::Look)?;
    let item = run.shown();
    assert_ne!(item.status.tone, Tone::Attention, "{}", S::T::TITLE);
    assert!(item.ask.is_none(), "{}", S::T::TITLE);
    Some(())
}

fn a_closing_question_can_be_cleared_without_answering<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Close)?;
    run.island.seen(S::KEY, run.now);
    assert!(run.shown().row.dismissible, "{}: a glance keeps the question", S::T::TITLE);
    assert!(run.island.dismiss(S::KEY, run.now));
    assert!(run.item().is_none());
    assert!(run.restarted().items(run.now).iter().all(|i| i.key != S::KEY));
    run.go(Move::Begin)?;
    assert!(!run.island.dismiss(S::KEY, run.now), "a late click cannot hide live work");
    assert!(run.shown().busy);
    run.go(Move::Close)?;
    assert_eq!(run.shown().status.tone, Tone::Attention);
    assert_ne!(run.island.open(S::KEY, run.now), Action::None);
    assert!(run.item().is_none(), "{}: opening clears the follow-up", S::T::TITLE);
    Some(())
}

fn a_session_leaves_once_its_app_closes<S: Script>() -> Option<()> {
    let mut stand_in =
        Command::new("cmd").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("start a stand-in app");
    let mut run = Run::<S>::new();
    APP.set(stand_in.id());
    let played = run.go(Move::Begin).and_then(|_| run.go(Move::Close));
    let tracked = run.island.sessions.get(S::KEY).is_some_and(|session| session.pid == stand_in.id());
    let waiting = run.item().is_some_and(|item| texts(&item).contains(&FOLLOW_UP.to_string()));
    let _ = stand_in.kill();
    let _ = stand_in.wait();
    played?;
    if !tracked {
        return None;
    }
    assert!(waiting, "{}: the closing question shows while the app runs", S::T::TITLE);
    assert!(run.item().is_none(), "{}: the session leaves once its app closes", S::T::TITLE);
    Some(())
}

fn a_failure_shows_red<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Fail)?;
    let item = run.shown();
    assert_eq!(item.status.tone, Tone::Alert, "{}", S::T::TITLE);
    assert!(!item.busy, "{}", S::T::TITLE);
    Some(())
}

fn a_cancel_clears_quietly<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Cancel)?;
    assert!(run.item().is_none(), "{}: a cancelled turn leaves no row", S::T::TITLE);
    Some(())
}

fn a_title_names_the_session<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Title)?;
    assert_eq!(run.shown().name, TITLE, "{}", S::T::TITLE);
    Some(())
}

fn a_finished_session_survives_a_restart<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Finish)?;
    let back = run.restarted();
    let item = back.items(run.now).into_iter().find(|item| item.key == S::KEY);
    let item = item.unwrap_or_else(|| panic!("{}: the finished session comes back", S::T::TITLE));
    assert!(texts(&item)[1].starts_with("done"), "{}: {:?}", S::T::TITLE, texts(&item));
    Some(())
}

fn a_finished_session_leaves_once_seen<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Finish)?;
    run.island.seen(S::KEY, run.now);
    assert!(run.item().is_none(), "{}", S::T::TITLE);
    Some(())
}

fn usage_shows_as_meters<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Limits(62.0, 84.0))?;
    let sections = run.island.sections(run.now);
    let Some(Section::Meters(meters)) = sections.get(1) else {
        panic!("{}: usage comes second, as meters", S::T::TITLE);
    };
    let shown: Vec<(&str, &str)> = meters.iter().map(|m| (m.label.as_str(), m.value.as_str())).collect();
    assert_eq!(shown, [("5-hour", "62%"), ("Weekly", "84%")], "{}", S::T::TITLE);
    Some(())
}

fn a_full_window_says_the_limit_is_reached<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Limits(100.0, 40.0))?;
    let items = run.island.items(run.now);
    assert!(
        items.iter().any(|item| item.status.tone == Tone::Alert && texts(item).contains(&"Limit reached".to_string())),
        "{}",
        S::T::TITLE
    );
    Some(())
}

fn a_click_opens_the_session<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    assert_ne!(run.island.open(S::KEY, run.now), Action::None, "{}", S::T::TITLE);
    Some(())
}

fn a_resting_click_brings_the_session_forward<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    run.go(Move::Begin)?;
    run.go(Move::Finish)?;
    let pid = run.island.sessions.get(S::KEY).map(|session| session.pid).filter(|pid| *pid != 0)?;
    assert_eq!(run.island.front(), Some(pid), "{}", S::T::TITLE);
    Some(())
}

fn connects_without_powershell<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    let dir = run.temp.path().join("config");
    std::fs::create_dir_all(&dir).ok()?;
    if S::T::hooked(&dir, PORT)? {
        return Some(());
    }
    run.island.reach(dir.clone(), PORT);
    let offer = run.offer().unwrap_or_else(|| panic!("{}: the card offers to connect", S::T::TITLE));
    let ask = offer.ask.unwrap_or_else(|| panic!("{}: the offer has a button", S::T::TITLE));
    assert_eq!(ask.options, [format!("Connect {}", S::T::TITLE)], "{}", S::T::TITLE);
    assert!(ask.text.contains("backs them up first"), "{}: {}", S::T::TITLE, ask.text);
    let (_, outcome) = run.island.answer(CONNECT, 0, run.now);
    assert!(outcome.is_some_and(|outcome| outcome.good), "{}: the card shows it connected", S::T::TITLE);
    assert_eq!(S::T::hooked(&dir, PORT), Some(true), "{}", S::T::TITLE);
    assert!(run.offer().is_none(), "{}: the offer leaves once connected", S::T::TITLE);
    Some(())
}

fn connects_its_chat_app_without_powershell<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    let dir = run.temp.path().join("chat");
    std::fs::create_dir_all(&dir).ok()?;
    if S::T::chat_hooked(&dir, PORT)? {
        return Some(());
    }
    run.island.reach_chat(dir.clone(), PORT);
    let offer = run.row(CONNECT_CHAT).unwrap_or_else(|| panic!("{}: the card offers to connect {}", S::T::TITLE, S::T::CHAT));
    let ask = offer.ask.unwrap_or_else(|| panic!("{}: the chat offer has a button", S::T::TITLE));
    assert_eq!(ask.options, [format!("Connect {}", S::T::CHAT)], "{}", S::T::TITLE);
    let (_, outcome) = run.island.answer(CONNECT_CHAT, 0, run.now);
    assert!(outcome.is_some_and(|outcome| outcome.good), "{}: the card shows the chat app connected", S::T::TITLE);
    assert_eq!(S::T::chat_hooked(&dir, PORT), Some(true), "{}", S::T::TITLE);
    assert!(run.row(CONNECT_CHAT).is_none(), "{}: the chat offer leaves once connected", S::T::TITLE);
    Some(())
}

fn labels<T: Tool>(island: &Agents<T>) -> Vec<String> {
    island.commands().into_iter().map(|command| command.label).collect()
}

fn disconnects_from_the_gear<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    let dir = run.temp.path().join("config");
    std::fs::create_dir_all(&dir).ok()?;
    if S::T::hooked(&dir, PORT)? {
        return Some(());
    }
    run.island.reach(dir.clone(), PORT);
    run.island.answer(CONNECT, 0, run.now);
    assert_eq!(labels(&run.island), [format!("Disconnect {}", S::T::TITLE)], "{}", S::T::TITLE);
    run.island.command(DISCONNECT, run.now);
    assert_eq!(S::T::hooked(&dir, PORT), Some(false), "{}: disconnected", S::T::TITLE);
    assert!(run.offer().is_some(), "{}: the card offers to connect again", S::T::TITLE);
    assert!(labels(&run.island).is_empty(), "{}: nothing left to disconnect", S::T::TITLE);
    Some(())
}

fn disconnects_its_chat_app_from_the_gear<S: Script>() -> Option<()> {
    let mut run = Run::<S>::new();
    let dir = run.temp.path().join("chat");
    std::fs::create_dir_all(&dir).ok()?;
    if S::T::chat_hooked(&dir, PORT)? {
        return Some(());
    }
    run.island.reach_chat(dir.clone(), PORT);
    run.island.answer(CONNECT_CHAT, 0, run.now);
    assert_eq!(labels(&run.island), [format!("Disconnect {}", S::T::CHAT)], "{}", S::T::TITLE);
    run.island.command(DISCONNECT_CHAT, run.now);
    assert_eq!(S::T::chat_hooked(&dir, PORT), Some(false), "{}: the chat app is disconnected", S::T::TITLE);
    assert!(run.row(CONNECT_CHAT).is_some(), "{}: the card offers to connect the chat app again", S::T::TITLE);
    Some(())
}

fn gaps<S: Script>() -> Vec<&'static str> {
    let scenarios: [(&str, Scenario); 27] = [
        ("works then finishes", works_then_finishes::<S>),
        ("background work keeps it busy until it ends", background_work_keeps_it_busy_until_it_ends::<S>),
        ("background work never heard from again lets it rest", background_work_never_heard_from_again_lets_it_rest::<S>),
        ("shows the running command", shows_the_running_command::<S>),
        ("follows the plan", follows_the_plan::<S>),
        ("a question needs you", a_question_needs_you::<S>),
        ("a subagent's question needs you", a_subagents_question_needs_you::<S>),
        ("a question is answered from the island", a_question_is_answered_from_the_island::<S>),
        (
            "several questions and a multi-select are answered from the island",
            several_questions_and_a_multi_select_are_answered_from_the_island::<S>,
        ),
        ("a permission is answered from the island", a_permission_is_answered_from_the_island::<S>),
        ("a closing question waits for you", a_closing_question_waits_for_you::<S>),
        ("a closing question can be cleared without answering", a_closing_question_can_be_cleared_without_answering::<S>),
        ("a closing question seen in its app stops waiting", a_closing_question_seen_in_its_app_stops_waiting::<S>),
        ("a session leaves once its app closes", a_session_leaves_once_its_app_closes::<S>),
        ("a failure shows red", a_failure_shows_red::<S>),
        ("a cancel clears quietly", a_cancel_clears_quietly::<S>),
        ("a title names the session", a_title_names_the_session::<S>),
        ("a finished session survives a restart", a_finished_session_survives_a_restart::<S>),
        ("a finished session leaves once seen", a_finished_session_leaves_once_seen::<S>),
        ("usage shows as meters", usage_shows_as_meters::<S>),
        ("a full window says the limit is reached", a_full_window_says_the_limit_is_reached::<S>),
        ("a click opens the session", a_click_opens_the_session::<S>),
        ("a resting click brings the session forward", a_resting_click_brings_the_session_forward::<S>),
        ("connects without PowerShell", connects_without_powershell::<S>),
        ("connects its chat app without PowerShell", connects_its_chat_app_without_powershell::<S>),
        ("disconnects from the gear", disconnects_from_the_gear::<S>),
        ("disconnects its chat app from the gear", disconnects_its_chat_app_from_the_gear::<S>),
    ];
    scenarios.into_iter().filter(|(_, scenario)| scenario().is_none()).map(|(name, _)| name).collect()
}

fn with(name: &str, extra: Value) -> Value {
    let mut body = extra;
    body["hook_event_name"] = json!(name);
    body
}

struct ClaudeScript;

impl ClaudeScript {
    fn path(route: &str) -> String {
        format!("{route}?entry=claude-desktop&host=local_test&attended=1&pid={}", app())
    }

    fn event(name: &str, extra: Value) -> Vec<(String, Value)> {
        let mut body = with(name, extra);
        body["session_id"] = json!(Self::KEY);
        body["cwd"] = json!("D:/Projects/Personal/match-defense");
        vec![(Self::path("event"), body)]
    }

    fn ask(extra: Value) -> Vec<(String, Value)> {
        let mut body = with("PermissionRequest", extra);
        body["session_id"] = json!(Self::KEY);
        vec![(Self::path("ask"), body)]
    }

    fn question() -> Value {
        json!({ "questions": [{ "question": QUESTION, "multiSelect": false, "options": [{ "label": "Ship it" }, { "label": "Wait" }] }] })
    }

    fn questions() -> Value {
        let platforms = json!({ "question": PLATFORMS, "multiSelect": true, "options": [{ "label": "Windows" }, { "label": "Mac" }, { "label": "Linux" }] });
        let mut asked = Self::question();
        asked["questions"].as_array_mut().into_iter().for_each(|list| list.push(platforms.clone()));
        asked
    }
}

impl Script for ClaudeScript {
    type T = claude::Hooks;
    const KEY: &'static str = "parity-claude";

    fn play(step: &Move, dir: &std::path::Path) -> Option<Vec<(String, Value)>> {
        let plan = json!([
            { "content": "Read the code", "status": "completed" },
            { "content": "Write the fix", "status": "in_progress" },
            { "content": "Test it", "status": "pending" }
        ]);
        let played = match step {
            Move::Begin => Self::event("UserPromptSubmit", json!({})),
            Move::Run => Self::event("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build" } })),
            Move::Plan => Self::event("PostToolUse", json!({ "tool_name": "mcp__ccd_turn__update_plan", "tool_input": { "items": plan } })),
            Move::Ask => Self::event("PreToolUse", json!({ "tool_name": "AskUserQuestion", "tool_input": Self::question() })),
            Move::SubAsk => {
                Self::event("PreToolUse", json!({ "agent_id": "sub-1", "tool_name": "AskUserQuestion", "tool_input": Self::question() }))
            }
            Move::Hold => Self::ask(json!({ "tool_name": "AskUserQuestion", "tool_input": Self::question() })),
            Move::HoldSeveral => Self::ask(json!({ "tool_name": "AskUserQuestion", "tool_input": Self::questions() })),
            Move::Permit => Self::ask(json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build" } })),
            Move::Finish => Self::event("Stop", json!({ "last_assistant_message": "All done." })),
            Move::Close => Self::event("Stop", json!({ "last_assistant_message": "Both fixes work.\n\n**Commit both fixes?**" })),
            Move::Rest => {
                let path = dir.join("background.jsonl");
                std::fs::write(&path, "").ok()?;
                let transcript = path.to_string_lossy();
                let tests = json!({ "command": "cargo test", "description": "Run the tests", "run_in_background": true });
                let mut played = Self::event(
                    "PostToolUse",
                    json!({ "transcript_path": transcript, "tool_name": "Bash", "tool_input": tests, "tool_response": { "backgroundTaskId": "b1" } }),
                );
                played.extend(Self::event("Stop", json!({ "last_assistant_message": "The tests run in the background." })));
                played
            }
            Move::Settle => {
                let notice = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>";
                let row = json!({ "type": "queue-operation", "operation": "enqueue", "content": notice });
                std::fs::write(dir.join("background.jsonl"), format!("{row}\n")).ok()?;
                Self::event("Stop", json!({ "last_assistant_message": "All tests pass." }))
            }
            Move::Fail => Self::event("StopFailure", json!({ "error": "server_error" })),
            Move::Look => vec![(Self::path("looked"), json!({ "session_id": Self::KEY, "at": 1 }))],
            Move::Cancel => return None,
            Move::Title => {
                let path = dir.join("title.jsonl");
                std::fs::write(&path, format!("{}\n", json!({ "type": "custom-title", "customTitle": TITLE }))).ok()?;
                Self::event("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() }))
            }
            Move::Limits(five, week) => {
                let limits = json!({ "five_hour": { "used_percentage": five, "resets_at": RESETS }, "seven_day": { "used_percentage": week, "resets_at": RESETS } });
                vec![(Self::path("status"), json!({ "session_id": Self::KEY, "rate_limits": limits }))]
            }
        };
        Some(played)
    }
}

struct AntigravityScript;

impl AntigravityScript {
    fn event(name: &str, extra: Value) -> Vec<(String, Value)> {
        let mut body = extra;
        body["hookEventName"] = json!(name);
        body["conversationId"] = json!(Self::KEY);
        body["workspacePaths"] = json!(["D:\\Projects\\Personal\\match-defense"]);
        if body["transcriptPath"].is_null() {
            body["transcriptPath"] = json!(format!("C:/Users/test/.gemini/antigravity/brain/{}/transcript.jsonl", Self::KEY));
        }
        vec![("event".to_string(), body)]
    }

    fn tool(name: &str, args: Value) -> Vec<(String, Value)> {
        Self::event("PreToolUse", json!({ "toolCall": { "name": name, "args": args } }))
    }
}

impl Script for AntigravityScript {
    type T = antigravity::Hooks;
    const KEY: &'static str = "parity-antigravity";

    fn play(step: &Move, dir: &std::path::Path) -> Option<Vec<(String, Value)>> {
        let steps = json!([
            { "title": "Read the code", "status": "done" },
            { "title": "Write the fix", "status": "in_progress" },
            { "title": "Test it", "status": "pending" }
        ]);
        let played = match step {
            Move::Begin => Self::event("PreInvocation", json!({})),
            Move::Run => Self::tool("run_command", json!({ "CommandLine": "cargo build" })),
            Move::Plan => Self::tool("update_steps", json!({ "steps": steps })),
            Move::Ask => Self::tool("default_api:ask_question", json!({ "questions": [{ "question": QUESTION }] })),
            Move::SubAsk => {
                let path = dir.join("antigravity-sub.jsonl");
                let first = json!({
                    "step_index": 0,
                    "source": "SYSTEM",
                    "type": "SYSTEM_MESSAGE",
                    "status": "DONE",
                    "content": format!("<SYSTEM_MESSAGE>\n[Message] sender={} content=Check</SYSTEM_MESSAGE>", Self::KEY),
                });
                std::fs::write(&path, format!("{first}\n")).ok()?;
                vec![(
                    "event".to_string(),
                    json!({
                        "hookEventName": "PreToolUse",
                        "conversationId": "parity-sub-1",
                        "workspacePaths": ["D:\\Projects\\Personal\\match-defense"],
                        "transcriptPath": path.to_string_lossy(),
                        "toolCall": { "name": "default_api:ask_question", "args": { "questions": [{ "question": QUESTION }] } }
                    }),
                )]
            }
            Move::Hold | Move::HoldSeveral | Move::Permit => return None,
            Move::Finish => Self::event("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })),
            Move::Rest => Self::event("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": false })),
            Move::Settle => Self::event("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": true })),
            Move::Close => {
                let path = dir.join("antigravity-close.jsonl");
                let prompt = json!({ "type": "USER_INPUT", "content": "Fix both." });
                let reply = json!({ "type": "PLANNER_RESPONSE", "content": "Both fixes work.\n\n**Commit both fixes?**" });
                std::fs::write(&path, format!("{prompt}\n{reply}\n")).ok()?;
                Self::event("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "transcriptPath": path.to_string_lossy() }))
            }
            Move::Fail => Self::event("Stop", json!({ "terminationReason": "ERROR", "error": "boom" })),
            Move::Look => return None,
            Move::Cancel => Self::event("Stop", json!({ "terminationReason": "USER_CANCELED" })),
            Move::Title => Self::event("PreInvocation", json!({ "title": TITLE })),
            Move::Limits(five, week) => {
                let limits = json!({ "five_hour": { "used_percentage": five, "resets_at": RESETS }, "seven_day": { "used_percentage": week, "resets_at": RESETS } });
                vec![("status".to_string(), json!({ "rate_limits": limits }))]
            }
        };
        Some(played)
    }
}

struct CodexScript;

impl CodexScript {
    fn event(kind: &str, extra: Value) -> Vec<(String, Value)> {
        let mut body = extra;
        body["event"] = json!(kind);
        body["id"] = json!(Self::KEY);
        body["cwd"] = json!("D:\\Projects\\Personal\\match-defense");
        body["desktop"] = json!(true);
        body["pid"] = json!(app());
        vec![("event".to_string(), body)]
    }
}

impl Script for CodexScript {
    type T = codex::Rollouts;
    const KEY: &'static str = "01a2371f-79a6-7f50-9a95-525f10d5df6a";

    fn play(step: &Move, _: &std::path::Path) -> Option<Vec<(String, Value)>> {
        let played = match step {
            Move::Begin => Self::event("task_started", json!({ "msg": { "type": "task_started" } })),
            Move::Run => {
                let item = json!({ "type": "CommandExecution", "parsed_cmd": [{ "type": "unknown", "cmd": "cargo build" }], "status": "completed" });
                Self::event("item", json!({ "msg": item }))
            }
            Move::Plan
            | Move::Ask
            | Move::SubAsk
            | Move::Hold
            | Move::HoldSeveral
            | Move::Permit
            | Move::Fail
            | Move::Rest
            | Move::Settle => return None,
            Move::Finish => Self::event("task_complete", json!({ "msg": { "last_agent_message": "All done." } })),
            Move::Close => {
                Self::event("task_complete", json!({ "msg": { "last_agent_message": "Both fixes work.\n\n**Commit both fixes?**" } }))
            }
            Move::Look => return None,
            Move::Cancel => Self::event("turn_aborted", json!({ "msg": { "reason": "interrupted" } })),
            Move::Title => Self::event("task_started", json!({ "title": TITLE })),
            Move::Limits(five, week) => {
                let window = |used: &f64, minutes: u64| json!({ "used_percent": used, "window_minutes": minutes, "resets_at": RESETS });
                let limits = json!({ "limit_id": "codex", "primary": window(five, 300), "secondary": window(week, 10080) });
                vec![("event".to_string(), json!({ "event": "limits", "timestamp": "2026-12-03T12:00:00Z", "limits": limits }))]
            }
        };
        Some(played)
    }
}

struct RouteScript;

impl RouteScript {
    fn event(extra: Value) -> Vec<(String, Value)> {
        let mut body = extra;
        body["tool"] = json!("Claude Code");
        body["session"] = json!(Self::KEY);
        body["cwd"] = json!("D:\\Projects\\Personal\\match-defense");
        body["pid"] = json!(app());
        vec![(connected::EVENT.to_string(), body)]
    }

    fn question() -> Value {
        json!({ "question": QUESTION, "options": ["Ship it", "Wait"] })
    }
}

impl Script for RouteScript {
    type T = connected::Route;
    const KEY: &'static str = "parity-route";

    fn play(step: &Move, _: &std::path::Path) -> Option<Vec<(String, Value)>> {
        let plan = json!([
            { "text": "Read the code", "status": "done" },
            { "text": "Write the fix", "status": "working" },
            { "text": "Test it", "status": "pending" }
        ]);
        let tests = json!([{ "id": "b1", "label": "Run the tests" }]);
        let platforms = json!({ "question": PLATFORMS, "options": ["Windows", "Mac", "Linux"], "multi": true });
        let played = match step {
            Move::Begin => Self::event(json!({ "state": "working" })),
            Move::Run => Self::event(json!({ "state": "working", "step": "Running cargo build" })),
            Move::Plan => Self::event(json!({ "state": "working", "plan": plan })),
            Move::Ask => Self::event(json!({ "state": "waiting", "question": QUESTION })),
            Move::SubAsk => Self::event(json!({ "state": "waiting", "agent": "sub-1", "question": QUESTION })),
            Move::Hold => {
                let mut held = Self::question();
                held["state"] = json!("waiting");
                held["hold"] = json!(true);
                Self::event(held)
            }
            Move::HoldSeveral => Self::event(json!({ "state": "waiting", "questions": [Self::question(), platforms], "hold": true })),
            Move::Permit => Self::event(
                json!({ "state": "waiting", "question": "Run this command?", "code": "cargo build", "options": ["Allow", "Deny"], "hold": true }),
            ),
            Move::Finish => Self::event(json!({ "state": "done", "message": "All done." })),
            Move::Close => Self::event(json!({ "state": "done", "message": "Both fixes work.\n\n**Commit both fixes?**" })),
            Move::Rest => Self::event(json!({ "state": "done", "message": "The tests run in the background.", "background": tests })),
            Move::Settle => Self::event(json!({ "state": "done", "message": "All tests pass.", "background": [] })),
            Move::Fail => Self::event(json!({ "state": "failed", "error": "server error" })),
            Move::Look => return None,
            Move::Cancel => Self::event(json!({ "state": "cancelled" })),
            Move::Title => Self::event(json!({ "state": "working", "title": TITLE })),
            Move::Limits(five, week) => {
                let usage =
                    json!([{ "window": 300, "percent": five, "resets": RESETS }, { "window": 10080, "percent": week, "resets": RESETS }]);
                vec![(connected::EVENT.to_string(), json!({ "tool": "Claude Code", "usage": usage }))]
            }
        };
        Some(played)
    }
}

#[test]
fn claude_code_is_the_reference() {
    assert_eq!(gaps::<ClaudeScript>(), ["a cancel clears quietly"]);
}

#[test]
fn antigravity_matches_claude_code_but_for_its_gaps() {
    assert_eq!(
        gaps::<AntigravityScript>(),
        [
            "a question is answered from the island",
            "several questions and a multi-select are answered from the island",
            "a permission is answered from the island",
            "a closing question seen in its app stops waiting",
            "connects its chat app without PowerShell",
            "disconnects its chat app from the gear"
        ]
    );
}

#[test]
fn codex_matches_claude_code_but_for_its_gaps() {
    assert_eq!(
        gaps::<CodexScript>(),
        [
            "background work keeps it busy until it ends",
            "background work never heard from again lets it rest",
            "follows the plan",
            "a question needs you",
            "a subagent's question needs you",
            "a question is answered from the island",
            "several questions and a multi-select are answered from the island",
            "a permission is answered from the island",
            "a closing question seen in its app stops waiting",
            "a failure shows red",
            "connects its chat app without PowerShell",
            "disconnects its chat app from the gear"
        ]
    );
}

#[test]
fn an_agent_connected_through_the_route_matches_claude_code_but_for_connecting() {
    assert_eq!(
        gaps::<RouteScript>(),
        [
            "a closing question seen in its app stops waiting",
            "connects without PowerShell",
            "connects its chat app without PowerShell",
            "disconnects from the gear",
            "disconnects its chat app from the gear"
        ]
    );
}
