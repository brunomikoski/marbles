use std::time::Instant;

use serde_json::{json, Value};
use windows::core::Result;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, PostMessageW, WM_CLOSE};

use crate::popup::Key;
use crate::settings::{Choice, Field, Kind};
use crate::status::Integration;
use crate::taskbar::Edge;
use crate::{group, perform, App, CLOSE_MS};

const UNICODE_TEXT: u32 = 13;
const CLIPBOARD_LIMIT: usize = 4096;

pub enum Entry {
    Command { id: String, label: String, checked: bool },
    Sub(String, Vec<Entry>),
    Separator,
}

pub enum Answer {
    Now(String),
    State,
}

impl Entry {
    fn command(id: String, label: impl Into<String>, checked: bool) -> Self {
        Entry::Command { id, label: label.into(), checked }
    }

    pub fn describe(&self) -> Value {
        match self {
            Entry::Command { id, label, checked } => json!({ "id": id, "label": label, "checked": checked }),
            Entry::Sub(label, entries) => json!({ "label": label, "entries": entries.iter().map(Entry::describe).collect::<Vec<_>>() }),
            Entry::Separator => json!("separator"),
        }
    }
}

pub fn island(source: &dyn Integration) -> Vec<Entry> {
    let id = source.id();
    let values = source.settings();
    let mut out = Vec::new();
    for field in source.fields() {
        out.extend(field_entries(id, &field, &values[field.key.as_str()]));
    }
    for command in source.commands() {
        out.push(Entry::command(format!("do:{id}:{}", command.key), command.label, false));
    }
    out
}

fn field_entries(id: &str, field: &Field, value: &Value) -> Vec<Entry> {
    match &field.kind {
        Kind::Toggle => vec![Entry::command(format!("set:{id}:{}", field.key), field.label.as_str(), value.as_bool() == Some(true))],
        Kind::Pick { choices, .. } => {
            let picked = |choice: &Choice| match value {
                Value::Array(list) => list.iter().any(|v| v.as_str() == Some(choice.value.as_str())),
                Value::String(text) => *text == choice.value,
                _ => false,
            };
            let entry =
                |choice: &Choice| Entry::command(format!("set:{id}:{}:{}", field.key, choice.value), choice.label.as_str(), picked(choice));
            let mut groups: Vec<&str> = Vec::new();
            for choice in choices {
                if !groups.contains(&choice.group.as_str()) {
                    groups.push(choice.group.as_str());
                }
            }
            let entries = if groups.len() > 1 {
                groups
                    .iter()
                    .map(|group| Entry::Sub(group.to_string(), choices.iter().filter(|c| c.group == *group).map(entry).collect()))
                    .collect()
            } else {
                choices.iter().map(entry).collect()
            };
            vec![Entry::Sub(field.label.clone(), entries)]
        }
        Kind::Link { .. } => {
            let name = field.label.to_lowercase();
            let mut out = vec![Entry::command(format!("paste:{id}:{}", field.key), format!("Paste {name}"), false)];
            if value.is_string() {
                out.push(Entry::command(format!("clear:{id}:{}", field.key), format!("Remove {name}"), false));
            }
            out
        }
    }
}

impl App {
    pub(crate) fn gear(&self) -> Vec<Entry> {
        self.gear_for(self.focus)
    }

    pub(crate) fn gear_for(&self, lane: usize) -> Vec<Entry> {
        let members = self.members(lane);
        if members.len() == 1 {
            return self.own(members[0]);
        }
        let mut entries = Vec::new();
        for &index in &members {
            let own = self.own(index);
            if !own.is_empty() {
                entries.push(Entry::Sub(self.sources[index].title().into(), own));
            }
        }
        entries
    }

    fn own(&self, index: usize) -> Vec<Entry> {
        let source = self.sources[index].as_ref();
        let mut entries = island(source);
        if source.apps().is_empty() {
            return entries;
        }
        if !entries.is_empty() {
            entries.push(Entry::Separator);
        }
        let pinned = self.pinned.iter().any(|pin| pin == source.id());
        entries.push(Entry::command(format!("pin:{}", source.id()), "Keep on the dock when closed", pinned));
        entries
    }

    pub(crate) fn menu(&self) -> Vec<Entry> {
        let members = self.members(self.focus);
        let mut entries = Vec::new();
        if !self.gear().is_empty() {
            entries.push(Entry::command("gear".into(), "Settings", false));
        }
        if let Some(&first) = members.first() {
            let id = self.sources[first].id();
            let others: Vec<Entry> = self
                .sources
                .iter()
                .enumerate()
                .filter(|(index, _)| !members.contains(index))
                .map(|(_, source)| Entry::command(format!("merge:{id}:{}", source.id()), source.title(), false))
                .collect();
            if !entries.is_empty() {
                entries.push(Entry::Separator);
            }
            if !others.is_empty() {
                entries.push(Entry::Sub("Merge with".into(), others));
            }
            if members.len() > 1 {
                entries.push(Entry::command(format!("split:{id}"), "Split apart", false));
            }
        }
        if !entries.is_empty() {
            entries.push(Entry::Separator);
        }
        let plan = self.plan();
        let show: Vec<Entry> = self
            .sources
            .iter()
            .map(|source| {
                let id = source.id();
                let placed = group::of(&plan, id).is_some();
                let shown = self.lane_of(id).is_some();
                let mut label = source.title().to_string();
                if placed && !shown {
                    label.push_str(" (shows when open)");
                }
                Entry::command(format!("show:{id}"), label, shown)
            })
            .collect();
        entries.push(Entry::Sub("Show".into(), show));
        entries.push(Entry::command("pause".into(), "Pause alerts", self.paused));
        entries.push(Entry::command("refraction".into(), "Glass refraction", self.stage.refracting()));
        entries.push(Entry::command("log".into(), "Open log", false));
        entries.push(Entry::Separator);
        entries.push(Entry::command("quit".into(), "Quit", false));
        entries
    }

    pub(crate) fn pick(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        let words: Vec<&str> = id.splitn(4, ':').collect();
        let outcome = match words.as_slice() {
            ["set", island, field] => self.change(island, field, None),
            ["set", island, field, value] => self.change(island, field, Some(value)),
            ["paste", island, field] => match clipboard(self.hwnd) {
                Some(text) => self.configure(island, field, json!(text)),
                None => Err("Copy the link first, then pick Paste again.".into()),
            },
            ["clear", island, field] => self.configure(island, field, Value::Null),
            ["do", island, key] => self.run(island, key),
            ["gear"] => {
                self.open_gear()?;
                Ok(())
            }
            ["merge", a, b] => self.join(a, b)?,
            ["split", a] => self.part(a)?,
            ["show", island] => self.show(island)?,
            ["pin", island] => self.pin(island),
            ["pause"] => {
                self.paused = !self.paused;
                note!("pause alerts: {}", self.paused);
                Ok(())
            }
            ["refraction"] => {
                self.refract(!self.stage.refracting())?;
                Ok(())
            }
            ["log"] => {
                crate::open_log();
                Ok(())
            }
            ["quit"] => {
                unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? };
                Ok(())
            }
            _ => Err(format!("unknown menu entry \"{id}\"")),
        };
        if outcome.is_ok() {
            self.refresh()?;
        }
        Ok(outcome)
    }

    pub(crate) fn menu_route(&mut self, path: &str) -> Result<Option<Answer>> {
        let (command, query) = path.split_once('?').unwrap_or((path, ""));
        match command {
            "menu" => {
                if let Some(id) = query.strip_prefix("island=") {
                    let Some(lane) = self.lane_of(id) else {
                        let reason = format!("\"{id}\" is not on the dock: show it first");
                        return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                    };
                    self.point(lane);
                }
                let list: Vec<Value> = self.menu().iter().map(Entry::describe).collect();
                Ok(Some(Answer::Now(Value::Array(list).to_string())))
            }
            "pick" => {
                let id = query.strip_prefix("id=").unwrap_or_default();
                match self.pick(id)? {
                    Ok(()) => Ok(Some(Answer::State)),
                    Err(reason) => Ok(Some(Answer::Now(json!({ "error": reason }).to_string()))),
                }
            }
            "menu/open" => {
                let at = self.island_top().unwrap_or_else(cursor);
                self.open_menu(at)?;
                Ok(Some(Answer::State))
            }
            "menu/close" => {
                self.popup.close(true);
                Ok(Some(Answer::State))
            }
            "gear" => {
                if let Some(id) = query.strip_prefix("island=") {
                    let Some(lane) = self.lane_of(id) else {
                        let reason = format!("\"{id}\" is not on the dock: show it first");
                        return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                    };
                    self.point(lane);
                }
                let list: Vec<Value> = self.gear().iter().map(Entry::describe).collect();
                Ok(Some(Answer::Now(Value::Array(list).to_string())))
            }
            "gear/open" => {
                if let Some(id) = query.strip_prefix("island=") {
                    let Some(lane) = self.lane_of(id) else {
                        let reason = format!("\"{id}\" is not on the dock: show it first");
                        return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                    };
                    self.point(lane);
                }
                self.open_gear()?;
                Ok(Some(Answer::State))
            }
            "menu/key" => {
                let name = query.strip_prefix("name=").unwrap_or_default();
                let Some(key) = Key::named(name) else {
                    let reason = format!("unknown key \"{name}\": use up, down, left, right, enter, esc, home or end");
                    return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                };
                self.menu_key(key)?;
                Ok(Some(Answer::State))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn open_menu(&mut self, at: POINT) -> Result<()> {
        let entries = self.menu();
        if entries.is_empty() {
            return Ok(());
        }
        self.close_card()?;
        let region = self.region()?;
        self.popup.open(entries, at, region)
    }

    pub(crate) fn open_gear(&mut self) -> Result<()> {
        let entries = self.gear();
        if entries.is_empty() {
            return Ok(());
        }
        if !self.card.open {
            self.open_card()?;
        }
        let at = self.gear_anchor().or_else(|| self.island_top()).unwrap_or_else(cursor);
        let region = self.region()?;
        note!("settings panel open");
        self.popup.open(entries, at, region)
    }

    fn gear_anchor(&self) -> Option<POINT> {
        if !self.card.open {
            return None;
        }
        let point = self.card.gear_point()?;
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.card.hwnd(), &mut r).ok()? };
        Some(POINT { x: r.left + point.X.round() as i32, y: r.top })
    }

    pub(crate) fn menu_closed(&mut self) {
        self.popup.close(false);
        self.linger(CLOSE_MS);
    }

    pub(crate) fn menu_click(&mut self, x: f32, y: f32) -> Result<()> {
        let picked = self.popup.click(x, y)?;
        self.act(picked)
    }

    pub(crate) fn menu_key(&mut self, key: Key) -> Result<()> {
        let picked = self.popup.key(key)?;
        self.act(picked)
    }

    fn act(&mut self, picked: Option<String>) -> Result<()> {
        let Some(id) = picked else {
            return Ok(());
        };
        if id == "gear" {
            return self.open_gear();
        }
        match self.pick(&id)? {
            Ok(()) => {
                self.popup.close(!hands_off(&id));
                self.linger(CLOSE_MS);
                Ok(())
            }
            Err(reason) => {
                note!("menu {id}: {reason}");
                self.popup.refuse(&reason)
            }
        }
    }

    fn region(&self) -> Result<RECT> {
        let m = self.bar.monitor;
        let bar = self.bar.rect()?;
        let region = match self.bar.edge {
            Edge::Bottom => RECT { bottom: bar.top, ..m },
            Edge::Top => RECT { top: bar.bottom, ..m },
            Edge::Left => RECT { left: bar.right, ..m },
            Edge::Right => RECT { right: bar.left, ..m },
        };
        Ok(region)
    }

    fn island_top(&self) -> Option<POINT> {
        let slot = self.slot?;
        if !self.shown {
            return None;
        }
        let bar = self.bar.rect().ok()?;
        let r = self.bar.place(&bar, slot.along, slot.length);
        Some(POINT { x: (r.left + r.right) / 2, y: r.top })
    }

    fn change(&mut self, island: &str, key: &str, value: Option<&str>) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let source = &self.sources[index];
        let fields = source.fields();
        let field = fields.iter().find(|field| field.key == key).ok_or_else(|| format!("{} has no setting \"{key}\"", source.title()))?;
        let current = source.settings()[key].clone();
        let next = field.flip(&current, value).ok_or_else(|| format!("\"{key}\" cannot be changed that way"))?;
        self.configure(island, key, next)
    }

    pub(crate) fn configure(&mut self, island: &str, key: &str, value: Value) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        self.sources[index].set(key, &value)?;
        note!("{island}: setting {key} changed");
        self.keep();
        Ok(())
    }

    fn run(&mut self, island: &str, key: &str) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let action = self.sources[index].command(key, Instant::now());
        perform(self.hwnd, &action);
        Ok(())
    }
}

pub fn cursor() -> POINT {
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

fn hands_off(id: &str) -> bool {
    id == "log" || id.starts_with("do:")
}

pub fn copy(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else {
            return false;
        };
        let pointer = GlobalLock(memory) as *mut u16;
        if pointer.is_null() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
        let _ = GlobalUnlock(memory);
        if OpenClipboard(Some(hwnd)).is_err() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        let _ = EmptyClipboard();
        let placed = SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).is_ok();
        let _ = CloseClipboard();
        if !placed {
            let _ = GlobalFree(Some(memory));
        }
        placed
    }
}

fn clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = read_clipboard();
        let _ = CloseClipboard();
        text
    }
}

unsafe fn read_clipboard() -> Option<String> {
    let handle = GetClipboardData(UNICODE_TEXT).ok()?;
    let memory = HGLOBAL(handle.0);
    let pointer = GlobalLock(memory) as *const u16;
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    while length < CLIPBOARD_LIMIT && *pointer.add(length) != 0 {
        length += 1;
    }
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
    let _ = GlobalUnlock(memory);
    Some(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::clocks::Clocks;
    use crate::integrations::calendar::Calendar;

    fn ids(entries: &[Entry], out: &mut Vec<String>) {
        for entry in entries {
            match entry {
                Entry::Command { id, .. } => out.push(id.clone()),
                Entry::Sub(_, children) => ids(children, out),
                _ => {}
            }
        }
    }

    #[test]
    fn a_pick_field_becomes_grouped_submenus_with_checks() {
        let entries = island(&Clocks::new());
        let Entry::Sub(label, regions) = &entries[0] else {
            panic!("cities should be a submenu");
        };
        assert_eq!(label, "Cities");
        assert_eq!(regions.len(), 3);
        let mut all = Vec::new();
        ids(&entries, &mut all);
        assert!(all.contains(&"set:clocks:cities:lisbon".to_string()));
        assert!(all.contains(&"set:clocks:hour24".to_string()));
    }

    #[test]
    fn a_link_field_offers_paste_and_the_island_s_own_commands() {
        let mut all = Vec::new();
        ids(&island(&Calendar::new()), &mut all);
        assert_eq!(all, ["paste:calendar:link", "do:calendar:help"]);
    }
}
