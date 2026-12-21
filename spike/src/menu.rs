use std::time::Instant;

use serde_json::{json, Value};
use windows::core::Result;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, PostMessageW, WM_CLOSE};

use crate::catalog::{self, CatalogEntry};
use crate::integrations::news::News;
use crate::popup::Key;
use crate::settings::{Choice, Field, Kind};
use crate::sheet::{CatalogView, IslandSheet, SheetAction, SheetData, Tab, View};
use crate::status::{Integration, Part};
use crate::taskbar::Edge;
use crate::{group, perform, refresh, App, CLOSE_MS};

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

pub fn keep(source: &dyn Integration) -> Option<(&'static str, &'static str)> {
    if !source.apps().is_empty() {
        return Some(("Keep when the app closes", "Stays on the taskbar while its app is closed"));
    }
    if source.rests() {
        return Some(("Keep between updates", "Stays on the taskbar all the time, not only after an update"));
    }
    None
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
        Kind::Links { names, .. } => {
            let mut entries = vec![Entry::command(format!("paste:{id}:{}", field.key), "Paste a new link", false)];
            for (at, name) in names.iter().enumerate() {
                entries.push(Entry::command(format!("drop:{id}:{}:{at}", field.key), format!("Remove {name}"), false));
            }
            vec![Entry::Sub(field.label.clone(), entries)]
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
        if let Some((fields, values)) = self.refresh_fields(source.id()) {
            if !entries.is_empty() {
                entries.push(Entry::Separator);
            }
            for field in &fields {
                entries.extend(field_entries(source.id(), field, &values[field.key.as_str()]));
            }
            if values.get(refresh::KEEP).and_then(Value::as_bool) == Some(true) {
                entries.push(Entry::command(format!("do:{}:{}", source.id(), refresh::NOW), "Check now", false));
            }
        }
        let Some((label, _)) = keep(source) else {
            return entries;
        };
        if !entries.is_empty() {
            entries.push(Entry::Separator);
        }
        let pinned = self.pinned.iter().any(|pin| pin == source.id());
        entries.push(Entry::command(format!("pin:{}", source.id()), label, pinned));
        entries
    }

    pub(crate) fn menu(&self, lane: Option<usize>) -> Vec<Entry> {
        let mut entries = Vec::new();
        if self.game_name().is_some() {
            entries.push(Entry::command("catchup".into(), "Refresh now", false));
            entries.push(Entry::Separator);
        }
        let Some(lane) = lane else {
            entries.push(Entry::command("app-settings".into(), "Marbles Settings", false));
            entries.push(Entry::command("pause".into(), "Pause alerts", self.paused));
            entries.push(Entry::Separator);
            entries.push(Entry::command("news".into(), "What's new", false));
            entries.push(Entry::command("feedback".into(), "Send feedback", false));
            entries.push(Entry::command("guide".into(), "How Marbles works", false));
            entries.push(Entry::Separator);
            entries.push(Entry::command("quit".into(), "Quit Marbles", false));
            return entries;
        };
        let members = self.members(lane);
        if let Some(&first) = members.first() {
            let id = self.sources[first].id();
            let title = self.sources[first].title();
            if !self.gear_for(lane).is_empty() {
                let label = if members.len() > 1 { "Settings".to_string() } else { format!("{title} Settings") };
                entries.push(Entry::command("gear".into(), label, false));
            }
            if members.len() > 1 {
                entries.push(Entry::command(format!("split:{id}"), "Split apart", false));
            }
            if !entries.is_empty() {
                entries.push(Entry::Separator);
            }
        }
        entries.push(Entry::command("pause".into(), "Pause alerts", self.paused));
        entries.push(Entry::command("app-settings".into(), "Marbles Settings", false));
        entries
    }

    pub(crate) fn pick(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        let words: Vec<&str> = id.splitn(4, ':').collect();
        let outcome = match words.as_slice() {
            ["set", island, field] => self.change(island, field, None),
            ["set", island, field, value] => self.change(island, field, Some(value)),
            ["paste", island, field] => match clipboard(self.hwnd) {
                Some(text) => self.paste(island, field, text),
                None => Err("Copy the link first, then pick Paste again.".into()),
            },
            ["drop", island, field, at] => self.drop_entry(island, field, at),
            ["clear", island, field] => self.configure(island, field, Value::Null),
            ["do", island, key] => self.run(island, key),
            ["gear"] => {
                self.open_gear()?;
                Ok(())
            }
            ["app-settings"] => {
                self.open_app_settings(Tab::Integrations, self.menu_point())?;
                Ok(())
            }
            ["merge", a, b] => self.join(a, b)?,
            ["split", a] => self.part(a)?,
            ["unplace", a] => self.unplace(a),
            ["show", island] => self.show(island)?,
            ["pin", island] => self.pin(island),
            ["catchup"] => self.catch_up()?,
            ["pause"] => {
                self.paused = !self.paused;
                note!("pause alerts: {}", self.paused);
                Ok(())
            }
            ["log"] => {
                crate::open_log();
                Ok(())
            }
            ["guide"] => {
                perform(self.hwnd, &crate::status::Action::Open(format!("{}/guide", crate::SITE)));
                Ok(())
            }
            ["login"] => {
                let on = !crate::login::on();
                note!("start with Windows: {on}");
                crate::login::set(on)
            }
            ["feedback"] => {
                perform(self.hwnd, &crate::status::Action::Open(format!("{}/issues/new/choose", crate::REPO)));
                Ok(())
            }
            ["news"] => {
                self.whats_new()?;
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
                if query == "tray" {
                    let list: Vec<Value> = self.menu(None).iter().map(Entry::describe).collect();
                    return Ok(Some(Answer::Now(Value::Array(list).to_string())));
                }
                if let Some(id) = query.strip_prefix("island=") {
                    let Some(lane) = self.lane_of(id) else {
                        let reason = format!("\"{id}\" is not on the dock: show it first");
                        return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                    };
                    self.point(lane);
                }
                let list: Vec<Value> = self.menu(Some(self.focus)).iter().map(Entry::describe).collect();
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
                self.open_menu(at, Some(self.focus))?;
                Ok(Some(Answer::State))
            }
            "menu/close" => {
                self.popup.close(true);
                self.sheet.close(true);
                Ok(Some(Answer::State))
            }
            "settings/open" => {
                let target = query.strip_prefix("target=").unwrap_or_default();
                match target {
                    "" | "app" | "integrations" | "browse" => self.open_app_settings(Tab::Integrations, self.menu_point())?,
                    "general" => self.open_app_settings(Tab::General, self.menu_point())?,
                    id => {
                        if self.index(id).is_none() {
                            let reason = format!("there is no island \"{id}\"");
                            return Ok(Some(Answer::Now(json!({ "error": reason }).to_string())));
                        }
                        self.open_island_settings(id)?;
                    }
                }
                Ok(Some(Answer::State))
            }
            "settings/search" => {
                let text = crate::secure::unescape(query.strip_prefix("q=").unwrap_or_default());
                let Some(action) = self.sheet.search(&text) else {
                    return Ok(Some(Answer::Now(json!({ "error": "open the list of marbles or a searchable picker first" }).to_string())));
                };
                self.handle_sheet(action)?;
                Ok(Some(Answer::State))
            }
            "settings/key" => {
                if !self.sheet.is_open() {
                    return Ok(Some(Answer::Now(json!({ "error": "open the settings first" }).to_string())));
                }
                let Some(key) = query.strip_prefix("name=").and_then(Key::named) else {
                    return Ok(Some(Answer::Now(json!({ "error": "use up, down, left, right, enter, esc, home or end" }).to_string())));
                };
                let action = self.sheet.navigate(key)?;
                self.handle_sheet(action)?;
                Ok(Some(Answer::State))
            }
            "settings/close" => {
                self.sheet.close(true);
                Ok(Some(Answer::State))
            }
            "detect" => {
                let (detected, added) = self.detect_and_setup()?;
                Ok(Some(Answer::Now(json!({ "detected": detected, "added": added }).to_string())))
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

    pub(crate) fn open_menu(&mut self, at: POINT, lane: Option<usize>) -> Result<()> {
        let entries = self.menu(lane);
        if entries.is_empty() {
            return Ok(());
        }
        self.sheet.close(false);
        self.close_card()?;
        let region = self.anchor(at)?;
        self.popup.open(entries, at, region)
    }

    pub(crate) fn open_gear(&mut self) -> Result<()> {
        let members: Vec<String> = self
            .members(self.focus)
            .into_iter()
            .filter(|&index| !self.own(index).is_empty())
            .map(|index| self.sources[index].id().to_string())
            .collect();
        if members.is_empty() {
            return self.open_app_settings(Tab::Integrations, self.menu_point());
        }
        self.popup.close(false);
        if !self.card.open {
            self.open_card()?;
        }
        let at = self.gear_anchor().or_else(|| self.island_top()).unwrap_or_else(cursor);
        let region = self.anchor(at)?;
        let active = self
            .card
            .page_owner()
            .and_then(|index| self.sources.get(index))
            .and_then(|source| members.iter().position(|id| id == source.id()))
            .unwrap_or(0);
        let view = View::Island { members, active, from_app: None };
        let data = self.sheet_data(&view);
        note!("settings popup open: island");
        self.sheet.open(view, &data, at, region, None)
    }

    pub(crate) fn open_island_settings(&mut self, id: &str) -> Result<()> {
        self.open_island_settings_at(id, None)
    }

    pub(crate) fn open_island_settings_at(&mut self, id: &str, picker: Option<&str>) -> Result<()> {
        self.popup.close(false);
        if let Some(lane) = self.lane_of(id) {
            self.point(lane);
            if !self.card.open {
                self.open_card()?;
            }
        }
        let at = self.gear_anchor().or_else(|| self.island_top()).unwrap_or_else(cursor);
        let region = self.anchor(at)?;
        let view = View::Island { members: vec![id.to_string()], active: 0, from_app: None };
        let data = self.sheet_data(&view);
        note!("settings popup open: {id}");
        self.sheet.open(view, &data, at, region, picker)
    }

    pub(crate) fn open_app_settings(&mut self, tab: Tab, at: POINT) -> Result<()> {
        self.popup.close(false);
        self.close_card()?;
        let region = self.anchor(at)?;
        let view = View::App { tab };
        let data = self.sheet_data(&view);
        note!("settings popup open: app/{}", tab.name());
        self.sheet.open(view, &data, at, region, None)
    }

    pub(crate) fn sheet_data(&self, view: &View) -> SheetData {
        let now = Instant::now();
        let island = match view {
            View::Island { members, active, .. } => members.get(*active).and_then(|id| self.index(id)).map(|index| {
                let source = &self.sources[index];
                let glyph = source.idle(now).parts.into_iter().find_map(|part| match part {
                    Part::Glyph(g, color) => Some((g, color)),
                    _ => None,
                });
                let member_list: Vec<(String, String)> =
                    members.iter().filter_map(|mid| self.index(mid).map(|i| (mid.clone(), self.sources[i].title().to_string()))).collect();
                let mut commands: Vec<(String, String)> = source.commands().into_iter().map(|c| (c.key, c.label)).collect();
                let mut fields = source.fields();
                let mut values = source.settings();
                if let Some((more, set)) = self.refresh_fields(source.id()) {
                    fields.extend(more);
                    if !values.is_object() {
                        values = Value::Object(Default::default());
                    }
                    let allow_now = set.get(refresh::KEEP).and_then(Value::as_bool) == Some(true);
                    for (key, value) in set {
                        values[key.as_str()] = value;
                    }
                    if allow_now {
                        commands.push((refresh::NOW.to_string(), "Check now".to_string()));
                    }
                }
                IslandSheet {
                    id: source.id().to_string(),
                    title: source.title().to_string(),
                    glyph,
                    members: member_list,
                    active_member: *active,
                    fields,
                    values,
                    commands,
                    keep: keep(source.as_ref()),
                    pinned: self.pinned.iter().any(|p| p == source.id()),
                }
            }),
            View::App { .. } => None,
        };
        let plan = self.plan();
        let catalog: Vec<CatalogView> = self
            .sources
            .iter()
            .enumerate()
            .filter(|(_, source)| catalog::user_facing(catalog::origin_of(source.id(), &self.packages)))
            .map(|(index, source)| {
                let id = source.id();
                let glyph = source.idle(now).parts.into_iter().find_map(|part| match part {
                    Part::Glyph(g, color) => Some((g, color)),
                    _ => None,
                });
                let apps = source.apps();
                let running = !apps.is_empty() && apps.iter().any(|app| self.presence.running(app));
                let entry = CatalogEntry {
                    id: id.to_string(),
                    title: source.title().to_string(),
                    summary: source.summary().to_string(),
                    category: catalog::category_of(id).to_string(),
                    origin: catalog::origin_of(id, &self.packages),
                    detected: self.detected.iter().any(|d| d == id),
                    running,
                    shown: self.lane_of(id).is_some(),
                    enabled: group::of(&plan, id).is_some(),
                    has_settings: !self.own(index).is_empty(),
                };
                CatalogView { entry, glyph }
            })
            .collect();
        SheetData {
            island,
            catalog,
            paused: self.paused,
            login: crate::login::available().then(crate::login::on),
            version: crate::update::VERSION,
        }
    }

    pub(crate) fn sheet_closed(&mut self) {
        self.sheet.close(false);
        self.linger(CLOSE_MS);
    }

    pub(crate) fn sheet_click(&mut self, x: f32, y: f32) -> Result<()> {
        let action = self.sheet.click(x, y);
        self.handle_sheet(action)
    }

    pub(crate) fn sheet_key(&mut self, code: usize, shift: bool) -> Result<()> {
        let action = self.sheet.key_down(code, shift)?;
        self.handle_sheet(action)
    }

    pub(crate) fn sheet_char(&mut self, ch: char) -> Result<()> {
        if ch == '\u{16}' && self.sheet.can_search() {
            if let Some(action) = clipboard(self.hwnd).and_then(|text| self.sheet.search(&text)) {
                return self.handle_sheet(action);
            }
        }
        let action = self.sheet.char_input(ch);
        self.handle_sheet(action)
    }

    fn handle_sheet(&mut self, action: SheetAction) -> Result<()> {
        match action {
            SheetAction::None => Ok(()),
            SheetAction::Close => {
                self.sheet.close(true);
                self.linger(CLOSE_MS);
                Ok(())
            }
            SheetAction::Refresh => self.sync_sheet(None),
            SheetAction::Set(island, key, value) => match self.configure(&island, &key, value) {
                Ok(()) => {
                    self.refresh()?;
                    self.sync_sheet(None)
                }
                Err(reason) => {
                    note!("settings {island}:{key}: {reason}");
                    self.sync_sheet(Some(reason))
                }
            },
            SheetAction::Pick(id) => match self.pick(&id)? {
                Ok(()) => {
                    if id == "quit" || hands_off(&id) {
                        self.sheet.close(false);
                        self.linger(CLOSE_MS);
                        return Ok(());
                    }
                    self.sync_sheet(None)
                }
                Err(reason) => {
                    note!("settings {id}: {reason}");
                    self.sync_sheet(Some(reason))
                }
            },
            SheetAction::DetectApps => {
                let (detected, added) = self.detect_and_setup()?;
                let message = match (added.len(), detected.is_empty()) {
                    (1, _) => "Added 1 marble".to_string(),
                    (0, false) => "Every app found already has its marble".to_string(),
                    (0, true) => "Found no apps Marbles works with".to_string(),
                    (n, _) => format!("Added {n} marbles"),
                };
                self.sync_sheet(Some(message))
            }
            SheetAction::OpenPackagesFolder => {
                if let Some(dir) = catalog::packages_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    perform(self.hwnd, &crate::status::Action::Open(dir.to_string_lossy().to_string()));
                }
                Ok(())
            }
        }
    }

    fn sync_sheet(&mut self, notice: Option<String>) -> Result<()> {
        let Some(view) = self.sheet.view().cloned() else {
            return Ok(());
        };
        let data = self.sheet_data(&view);
        match notice {
            Some(msg) => self.sheet.notify(msg, &data),
            None => self.sheet.sync(&data),
        }
    }

    pub(crate) fn detect_and_setup(&mut self) -> Result<(Vec<String>, Vec<String>)> {
        self.presence.scan();
        let detected = catalog::detect_installed(|exe| self.presence.running(exe));
        self.detected = detected.clone();
        let mut plan = self.plan();
        let added = catalog::auto_setup(&detected, &mut plan);
        if !added.is_empty() {
            note!("auto-setup added: {added:?}");
            self.arrange(plan)?;
            self.keep();
            self.refresh()?;
        }
        Ok((detected, added))
    }

    fn whats_new(&mut self) -> Result<()> {
        self.close_card()?;
        if self.index(News::ID).is_none() {
            let news = crate::news(&self.sources, &self.detected);
            self.sources.push(Box::new(news));
        }
        if self.lane_of(News::ID).is_none() {
            if let Err(reason) = self.show(News::ID)? {
                note!("what's new not shown: {reason}");
                return Ok(());
            }
        }
        self.refresh()?;
        let Some(lane) = self.lane_of(News::ID) else {
            return Ok(());
        };
        self.point(lane);
        self.open_card()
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
        if id == "app-settings" {
            return self.open_app_settings(Tab::Integrations, self.menu_point());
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

    fn anchor(&mut self, at: POINT) -> Result<RECT> {
        let rail = self.rail_under(at).unwrap_or(self.home());
        self.host(rail)?;
        let bar = &self.rails[rail].bar;
        let m = bar.monitor;
        let rect = bar.rect()?;
        let region = match bar.edge {
            Edge::Bottom => RECT { bottom: rect.top, ..m },
            Edge::Top => RECT { top: rect.bottom, ..m },
            Edge::Left => RECT { left: rect.right, ..m },
            Edge::Right => RECT { right: rect.left, ..m },
        };
        Ok(region)
    }

    fn menu_point(&self) -> POINT {
        if self.popup.is_open() {
            return self.popup.at();
        }
        self.island_top().unwrap_or_else(cursor)
    }

    fn island_top(&self) -> Option<POINT> {
        let r = self.seat_rect(self.lanes.get(self.focus)?)?;
        Some(POINT { x: (r.left + r.right) / 2, y: r.top })
    }

    fn change(&mut self, island: &str, key: &str, value: Option<&str>) -> std::result::Result<(), String> {
        if key.starts_with('~') {
            return self.refresh_setting(island, key, value);
        }
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let source = &self.sources[index];
        let fields = source.fields();
        let field = fields.iter().find(|field| field.key == key).ok_or_else(|| format!("{} has no setting \"{key}\"", source.title()))?;
        let current = source.settings()[key].clone();
        let next = field.flip(&current, value).ok_or_else(|| format!("\"{key}\" cannot be changed that way"))?;
        self.configure(island, key, next)
    }

    fn paste(&mut self, island: &str, key: &str, text: String) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let source = &self.sources[index];
        let fields = source.fields();
        let field = fields.iter().find(|field| field.key == key).ok_or_else(|| format!("{} has no setting \"{key}\"", source.title()))?;
        let next = field.pasted(&source.settings()[key], text);
        self.configure(island, key, next)
    }

    fn drop_entry(&mut self, island: &str, key: &str, at: &str) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let source = &self.sources[index];
        let fields = source.fields();
        let field = fields.iter().find(|field| field.key == key).ok_or_else(|| format!("{} has no setting \"{key}\"", source.title()))?;
        let next = at.parse().ok().and_then(|at| field.dropped(&source.settings()[key], at));
        let next = next.ok_or_else(|| format!("{key} has no entry {at}"))?;
        self.configure(island, key, next)
    }

    pub(crate) fn configure(&mut self, island: &str, key: &str, value: Value) -> std::result::Result<(), String> {
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let before = self.sources[index].fetches();
        self.sources[index].set(key, &value)?;
        let after = self.sources[index].fetches();
        self.fetcher.schedule.retry_added(&before, &after, Instant::now());
        note!("{island}: setting {key} changed");
        self.keep();
        Ok(())
    }

    fn run(&mut self, island: &str, key: &str) -> std::result::Result<(), String> {
        if key == refresh::NOW {
            return self.refresh_setting(island, key, None);
        }
        let index = self.index(island).ok_or_else(|| format!("there is no island \"{island}\""))?;
        let action = self.sources[index].command(key, Instant::now());
        if island == "weather" && key == "refresh" {
            let fetches = self.sources[index].fetches();
            self.fetcher.schedule.retry(&fetches, Instant::now());
            return Ok(());
        }
        self.take_action(&action);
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
    id == "log" || id == "guide" || id == "feedback" || id == "news" || (id.starts_with("do:") && id != "do:weather:refresh")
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

pub(crate) fn clipboard(hwnd: HWND) -> Option<String> {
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
    use crate::integrations::calendar::Calendar;
    use crate::integrations::clocks::Clocks;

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
    }

    #[test]
    fn a_link_field_offers_paste_and_the_island_s_own_commands() {
        let mut all = Vec::new();
        ids(&island(&Calendar::new()), &mut all);
        assert_eq!(all, ["set:calendar:lead", "paste:calendar:links", "do:calendar:help"]);
    }

    #[test]
    fn a_marble_that_leaves_by_itself_offers_to_stay_on_the_dock() {
        let pushed = |id: &str, extra: Value| {
            let mut body = json!({ "kind": "own", "title": "Visitors", "parts": [["glyph", "chart"], ["title", "37 now"]] });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let mut sources: Vec<Box<dyn Integration>> = Vec::new();
            let (reply, _) = crate::inbox::reply();
            crate::integrations::custom::deliver(&mut sources, id, body.to_string().as_bytes(), reply, Instant::now());
            keep(sources[0].as_ref()).map(|(label, _)| label)
        };
        assert_eq!(keep(&Clocks::new()), None, "a marble that is always there has nothing to keep");
        assert_eq!(pushed("plain", json!({})), None);
        assert_eq!(pushed("visitors", json!({ "show_for": 10 })), Some("Keep between updates"));
        let row = json!([{ "key": "ana", "name": "ana@example.com", "parts": [["glyph", "star"], ["title", "ana"]] }]);
        assert_eq!(pushed("signups", json!({ "show_for": "seen", "items": row })), Some("Keep between updates"));
        assert_eq!(pushed("render", json!({ "app": "blender.exe" })), Some("Keep when the app closes"));
    }
}
