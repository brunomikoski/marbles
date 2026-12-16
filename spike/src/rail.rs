use std::cmp::Reverse;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::PtInRect;
use windows::Win32::UI::Accessibility::UnhookWinEvent;
use windows::Win32::UI::Shell::{ABM_NEW, ABM_REMOVE, NIM_MODIFY};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetAncestor, GetWindow, IsIconic, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GA_ROOTOWNER, GWLP_HWNDPARENT, GW_HWNDPREV, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};
use windows::UI::Composition::Compositor;

use crate::draw::Painter;
use crate::gap::{self, Gap, Reading, Room, Scanner};
use crate::glass::Shared;
use crate::island::{self, Island};
use crate::rest::Rest;
use crate::spot::{self, Aim, Place, Seat, Spot, Want};
use crate::stage::{Look, Stage};
use crate::status::{Status, Tone, TEXT_LIMIT};
use crate::taskbar::Taskbar;
use crate::{
    morph, tray, App, ROOM_HOLD, ROOM_TIMER, TOP_FALLBACK_MS, TOP_RISE_MS, TOP_SOON_MS, TOP_TIMER, WAKE_TIMER, WATCH_MAX, WATCH_QUIET_MS,
    WATCH_RETRY_MAX_MS, WATCH_SETTLE_MAX, WATCH_SETTLE_MS, WATCH_TIMER,
};

// One taskbar's share of the dock: the invisible window that takes the pointer over that taskbar, the stage
// that draws on it, and the free stretches between its buttons.
pub(crate) struct Rail {
    pub bar: Taskbar,
    pub hwnd: HWND,
    pub stage: Stage,
    pub painter: Rc<Painter>,
    pub capsule: f32,
    pub thickness: i32,
    pub free: Vec<Gap>,
    settled: Vec<Gap>,
    freed: Option<Instant>,
    seen: Vec<Gap>,
    pub read: bool,
    sliding: bool,
    since: Option<Instant>,
    failures: u32,
    confirm: u8,
    pub hit_rects: Vec<RECT>,
    pub shown: bool,
    pub fullscreen: bool,
}

impl Rail {
    // Owned by the taskbar, both windows rise with it when Start lifts it over every topmost window, and die with it.
    pub fn open(comp: &Compositor, shared: &Shared, bar: Taskbar) -> Result<Rail> {
        let hwnd = crate::create_window(w!("IslandSpikeRail"), Some(crate::rail_proc), Some(bar.hwnd), WS_EX_NOACTIVATE)?;
        let style = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let stage_hwnd = crate::create_window(w!("IslandSpikeStage"), Some(crate::stage_proc), Some(bar.hwnd), style)?;
        unsafe { SetLayeredWindowAttributes(stage_hwnd, COLORREF(0), 255, LWA_ALPHA)? };
        let (target, root) = crate::host(comp, stage_hwnd)?;
        let rect = bar.rect()?;
        let capsule = crate::capsule(&bar, &rect);
        let painter = Rc::new(Painter::new(comp, bar.scale)?);
        let look = Look { scale: bar.scale, stem: capsule, theme: bar.theme };
        let stage = Stage::new(comp, shared, stage_hwnd, target, root, look)?;
        crate::appbar(hwnd, ABM_NEW);
        Ok(Rail {
            thickness: bar.thickness(&rect),
            bar,
            hwnd,
            stage,
            painter,
            capsule,
            free: Vec::new(),
            settled: Vec::new(),
            freed: None,
            seen: Vec::new(),
            read: false,
            sliding: false,
            since: None,
            failures: 0,
            confirm: 0,
            hit_rects: Vec::new(),
            shown: false,
            fullscreen: false,
        })
    }

    fn close(self) {
        let (hwnd, stage) = (self.hwnd, self.stage.hwnd());
        crate::appbar(hwnd, ABM_REMOVE);
        drop(self);
        unsafe {
            let _ = DestroyWindow(stage);
            let _ = DestroyWindow(hwnd);
        }
    }

    fn adopt(&mut self, comp: &Compositor, bar: Taskbar) -> Result<bool> {
        let rect = bar.rect()?;
        let capsule = crate::capsule(&bar, &rect);
        let rebuilt = bar.scale != self.bar.scale || bar.theme != self.bar.theme || capsule != self.capsule;
        self.bar = bar;
        self.thickness = self.bar.thickness(&rect);
        if !rebuilt {
            return Ok(false);
        }
        self.capsule = capsule;
        self.painter = Rc::new(Painter::new(comp, self.bar.scale)?);
        self.stage.rebuild(self.bar.scale, capsule, self.bar.theme)?;
        self.reset_scan();
        note!("rebuilt the dock on {}: scale={} theme={:?} capsule={capsule} px", self.bar.id, self.bar.scale, self.bar.theme);
        Ok(true)
    }

    fn reset_scan(&mut self) {
        self.sliding = false;
        self.since = None;
        self.failures = 0;
        self.confirm = 0;
    }

    fn ask(&self, scanner: &Scanner) -> Result<()> {
        scanner.ask(self.bar.ask(self.capsule as i32 + crate::margin(&self.bar) * 2)?);
        Ok(())
    }

    // The stage draws the island and the rail only takes the pointer, so the taskbar can slip between them and
    // hide the island while the rail still sits on top.
    fn dropped(&self) -> bool {
        if !self.shown {
            return false;
        }
        if below(self.stage.hwnd(), self.bar.hwnd) {
            return true;
        }
        below(self.hwnd, self.bar.hwnd)
    }

    fn disowned(&self) -> bool {
        if !self.shown {
            return false;
        }
        if !owned_by(self.stage.hwnd(), self.bar.hwnd) {
            return true;
        }
        !owned_by(self.hwnd, self.bar.hwnd)
    }

    fn own(&self) {
        for window in [self.hwnd, self.stage.hwnd()] {
            unsafe { SetWindowLongPtrW(window, GWLP_HWNDPARENT, self.bar.hwnd.0 as isize) };
        }
    }

    fn reading(&self) -> bool {
        self.sliding || self.since.is_some()
    }

    pub fn open_spans(&self) -> Vec<(f32, f32)> {
        let margin = crate::margin(&self.bar);
        self.free.iter().map(|gap| ((gap.start + margin) as f32, (gap.end - margin) as f32)).filter(|(start, end)| end > start).collect()
    }
}

fn settle_without(spans: &[(f32, f32)], wants: &[Want], space: f32, away: Option<usize>) -> Vec<Option<Seat>> {
    let Some(away) = away else {
        return spot::settle(spans, wants, space);
    };
    let mut rest = wants.to_vec();
    rest.remove(away);
    let mut seats = spot::settle(spans, &rest, space);
    seats.insert(away, None);
    seats
}

pub(crate) fn seat_rects(seats: &[Seat], thickness: i32, horizontal: bool) -> Vec<RECT> {
    seats
        .iter()
        .map(|seat| (seat.along.floor() as i32, seat.end().ceil() as i32))
        .filter(|(start, end)| end > start)
        .map(|(start, end)| {
            if horizontal {
                return RECT { left: start, top: 0, right: end, bottom: thickness };
            }
            RECT { left: 0, top: start, right: thickness, bottom: end }
        })
        .collect()
}

impl App {
    pub(crate) fn home(&self) -> usize {
        self.lanes.get(self.focus).map_or(0, |lane| lane.rail)
    }

    pub(crate) fn shown(&self) -> bool {
        self.rails.iter().any(|rail| rail.shown)
    }

    pub(crate) fn rail_of(&self, hwnd: HWND) -> Option<usize> {
        self.rails.iter().position(|rail| rail.hwnd == hwnd)
    }

    pub(crate) fn rail_under(&self, point: POINT) -> Option<usize> {
        self.rails.iter().position(|rail| unsafe { PtInRect(&rail.bar.monitor, point) }.as_bool())
    }

    pub(crate) fn rail_named(&self, id: &str) -> Option<usize> {
        self.rails.iter().position(|rail| rail.bar.id == id)
    }

    pub(crate) fn spot_key(&self, id: &str) -> String {
        let lane = self.layout.iter().find(|lane| lane.iter().any(|member| member == id));
        lane.and_then(|lane| lane.first()).cloned().unwrap_or_else(|| id.to_string())
    }

    pub(crate) fn spot(&self, id: &str) -> Option<&Spot> {
        let key = self.spot_key(id);
        self.spots.iter().find(|(owner, _)| *owner == key).map(|(_, spot)| spot)
    }

    pub(crate) fn set_spot(&mut self, id: &str, spot: Option<Spot>) {
        let key = self.spot_key(id);
        self.spots.retain(|(owner, _)| *owner != key);
        if let Some(spot) = spot {
            self.spots.push((key.clone(), spot));
        }
        for lane in self.lanes.iter_mut().filter(|lane| lane.key() == key) {
            lane.visit = None;
        }
    }

    fn visit(&self, key: &str) -> Option<&Spot> {
        self.lanes.iter().find(|lane| lane.key() == key).and_then(|lane| lane.visit.as_ref())
    }

    pub(crate) fn rail_for(&self, key: &str) -> usize {
        if let Some(grab) = self.grab.as_ref().filter(|grab| grab.key == key) {
            return grab.rail.min(self.rails.len() - 1);
        }
        if let Some(rail) = self.visit(key).and_then(|spot| self.rail_named(&spot.bar)) {
            return rail;
        }
        self.spot(key).and_then(|spot| self.rail_named(&spot.bar)).unwrap_or(0)
    }

    pub(crate) fn statuses(&self) -> Vec<Status> {
        self.lanes.iter().map(|lane| lane.island.status().clone()).collect()
    }

    pub(crate) fn lane_under(&self, rail: usize, along: f32) -> Option<usize> {
        self.lanes.iter().position(|lane| lane.rail == rail && lane.seat.is_some_and(|seat| seat.holds(along)))
    }

    pub(crate) fn lane_at(&self, rail: usize, along: f32) -> Option<usize> {
        if let Some(lane) = self.lane_under(rail, along) {
            return Some(lane);
        }
        let far = |seat: Seat| (seat.centre() - along).abs();
        let on = self.lanes.iter().enumerate().filter(|(_, lane)| lane.rail == rail);
        let seated = on.filter_map(|(at, lane)| lane.seat.map(|seat| (at, far(seat))));
        seated.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(at, _)| at)
    }

    pub(crate) fn on_island(&self, cursor: POINT) -> bool {
        for rail in &self.rails {
            if !rail.shown {
                continue;
            }
            let Ok(bar) = rail.bar.rect() else {
                continue;
            };
            let local = POINT { x: cursor.x - bar.left, y: cursor.y - bar.top };
            if rail.hit_rects.iter().any(|rect| unsafe { PtInRect(rect, local) }.as_bool()) {
                return true;
            }
        }
        false
    }

    fn dress(&mut self, at: usize) -> Result<()> {
        let lane = &self.lanes[at];
        let rail = &self.rails[lane.rail];
        let status = lane.island.status().clone();
        let quiet = lane.island.quiet;
        let updating = lane.island.updating();
        let asleep = lane.island.asleep();
        let mut island =
            Island::new(&self.comp, &self.shared, rail.painter.clone(), rail.bar.scale, rail.capsule, status, rail.bar.theme.light)?;
        island.quiet = quiet;
        island.set_updating(updating, asleep)?;
        self.lanes[at].island = island;
        Ok(())
    }

    pub(crate) fn rehome(&mut self) -> Result<bool> {
        let mut moved = false;
        for at in 0..self.lanes.len() {
            let rail = self.rail_for(self.lanes[at].key());
            let old = self.lanes[at].rail;
            if rail == old {
                continue;
            }
            let was = self.rails.get(old).map_or(self.rails[rail].bar.scale, |old| old.bar.scale);
            self.lanes[at].widest *= self.rails[rail].bar.scale / was;
            self.lanes[at].rail = rail;
            self.dress(at)?;
            moved = true;
        }
        if moved {
            self.seat()?;
        }
        Ok(moved)
    }

    pub(crate) fn host(&mut self, rail: usize) -> Result<()> {
        let bar = &self.rails[rail].bar;
        let look = (bar.scale, bar.theme);
        let mut changed = rail != self.card_rail;
        if changed && self.card.open {
            self.rails[self.card_rail].stage.close();
        }
        if self.dressed != Some(look) {
            let painter = self.rails[rail].painter.clone();
            self.card.rescale(painter.clone(), look.0, look.1.light)?;
            self.popup.rescale(painter.clone(), look.0, look.1)?;
            self.sheet.rescale(painter, look.0, look.1)?;
            self.dressed = Some(look);
            changed = true;
        }
        if !changed {
            return Ok(());
        }
        self.card_rail = rail;
        self.seat()
    }

    pub(crate) fn relayout(&mut self) -> Result<()> {
        let mut bars = Taskbar::all()?;
        let first = bars.remove(0);
        let homes: Vec<String> = self.lanes.iter().map(|lane| self.rails[lane.rail].bar.id.clone()).collect();
        let mut rebuilt = Vec::new();
        if first.hwnd == self.rails[0].bar.hwnd {
            rebuilt.push(self.rails[0].adopt(&self.comp, first)?);
        } else {
            for hook in self.hooks {
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
            }
            self.hooks = crate::hook_bar(&first);
            let id = first.id.clone();
            let gone = std::mem::replace(&mut self.rails[0], Rail::open(&self.comp, &self.shared, first)?);
            note!("the taskbar on {} has a new window: the dock opens new windows on {id}", gone.bar.id);
            gone.close();
            rebuilt.push(true);
        }
        let mut old: Vec<Option<Rail>> = self.rails.drain(1..).map(Some).collect();
        for bar in bars {
            let found = old.iter_mut().find(|slot| slot.as_ref().is_some_and(|rail| rail.bar.hwnd == bar.hwnd));
            if let Some(mut rail) = found.and_then(Option::take) {
                rebuilt.push(rail.adopt(&self.comp, bar)?);
                self.rails.push(rail);
                continue;
            }
            let id = bar.id.clone();
            match Rail::open(&self.comp, &self.shared, bar) {
                Ok(rail) => {
                    note!("a taskbar on {id} joined");
                    rebuilt.push(true);
                    self.rails.push(rail);
                }
                Err(e) => note!("the taskbar on {id} gets no dock: {e:?}"),
            }
        }
        for rail in old.into_iter().flatten() {
            note!("the taskbar on {} left", rail.bar.id);
            rail.close();
        }
        self.card_rail = self.card_rail.min(self.rails.len() - 1);
        for at in 0..self.lanes.len() {
            let rail = self.rail_for(self.lanes[at].key());
            let same = self.rails[rail].bar.id == homes[at];
            self.lanes[at].rail = rail;
            if same && !rebuilt[rail] {
                continue;
            }
            self.dress(at)?;
        }
        self.dressed = None;
        self.host(self.home())?;
        self.seat()?;
        tray::show(self.hwnd, NIM_MODIFY, &self.rails[0].bar);
        for r in 0..self.rails.len() {
            let bar = &self.rails[r].bar;
            note!("layout {} ({}) edge={:?} autohide={}", bar.screen, bar.id, bar.edge, bar.autohide);
            self.rails[r].reset_scan();
            self.look(r);
        }
        self.place(self.statuses())
    }

    pub(crate) fn widths(&self, at: usize, status: &Status) -> Result<(f32, f32)> {
        let lane = &self.lanes[at];
        let rail = &self.rails[lane.rail];
        if !rail.bar.horizontal() {
            return Ok((rail.capsule, rail.capsule));
        }
        let roomy = lane.island.natural(status)?.max(rail.capsule);
        let full = lane.island.natural(&status.clipped(TEXT_LIMIT))?.max(rail.capsule);
        Ok((roomy, full))
    }

    fn widths_on(&self, status: &Status, r: usize) -> Result<(f32, f32)> {
        let rail = &self.rails[r];
        if !rail.bar.horizontal() {
            return Ok((rail.capsule, rail.capsule));
        }
        let roomy = island::width(&rail.painter, rail.capsule, status)?.max(rail.capsule);
        let full = island::width(&rail.painter, rail.capsule, &status.clipped(TEXT_LIMIT))?.max(rail.capsule);
        Ok((roomy, full))
    }

    fn want(&self, at: usize, r: usize, status: &Status, length: f32) -> Result<Want> {
        let lane = &self.lanes[at];
        let rail = &self.rails[r];
        let (roomy, full, need) = match r == lane.rail {
            true => {
                let (roomy, full) = self.widths(at, status)?;
                (roomy, full, lane.widest)
            }
            false => {
                let (roomy, full) = self.widths_on(status, r)?;
                (roomy, full, full.max(lane.widest * rail.bar.scale / self.rails[lane.rail].bar.scale))
            }
        };
        let key = lane.key();
        // At one width for all, a group keeps the order of its saved spots however long each text grows.
        let saved = [self.visit(key), self.spot(key)].into_iter().flatten().find(|spot| spot.bar == rail.bar.id);
        let place = saved.map(|spot| spot.place(length, rail.capsule, rail.bar.scale));
        let new = self.spot(key).is_none() && lane.seat.is_none();
        Ok(Want { place, new, roomy, full, need, least: rail.capsule, rank: status.rank() })
    }

    fn homeless(&self, at: usize) -> bool {
        let lane = &self.lanes[at];
        if self.rails[lane.rail].fullscreen {
            return false;
        }
        if !self.rails[lane.rail].read {
            return false;
        }
        lane.seat.is_none()
    }

    fn fits_home(&self, at: usize, statuses: &[Status]) -> Result<bool> {
        let key = self.lanes[at].key();
        let home = self.spot(key).and_then(|spot| self.rail_named(&spot.bar)).unwrap_or(0);
        let rail = &self.rails[home];
        if rail.fullscreen {
            return Ok(false);
        }
        let length = rail.bar.length(&rail.bar.rect()?) as f32;
        let mut wants = Vec::new();
        for other in 0..self.lanes.len() {
            if other != at && self.lanes[other].rail != home {
                continue;
            }
            wants.push(self.want(other, home, &statuses[other], length)?);
        }
        let seats = spot::settle(&rail.open_spans(), &wants, morph::SPACE * rail.bar.scale);
        Ok(seats.iter().all(Option::is_some))
    }

    fn haven(&self, at: usize, statuses: &[Status]) -> Result<Option<Spot>> {
        let home = self.lanes[at].rail;
        for (r, rail) in self.rails.iter().enumerate() {
            if r == home || rail.fullscreen || !rail.bar.horizontal() {
                continue;
            }
            let length = rail.bar.length(&rail.bar.rect()?) as f32;
            let need = self.want(at, r, &statuses[at], length)?.need;
            let space = morph::SPACE * rail.bar.scale;
            for &(start, end) in rail.open_spans().iter().rev() {
                let mut used = need;
                for other in (0..self.lanes.len()).filter(|&other| self.lanes[other].rail == r) {
                    let Some(seat) = self.lanes[other].seat.filter(|seat| seat.centre() >= start && seat.centre() <= end) else {
                        continue;
                    };
                    if seat.length + 0.5 < self.widths(other, &statuses[other])?.1 {
                        used = f32::INFINITY;
                    }
                    used += self.lanes[other].widest + space;
                }
                if used > end - start + 1e-3 {
                    continue;
                }
                return Ok(Some(Spot::at(&rail.bar.id, Seat { along: end - need, length: need }, length, rail.bar.scale, true)));
            }
        }
        Ok(None)
    }

    fn travel(&mut self, statuses: &[Status]) -> Result<bool> {
        if self.grab.is_some() || self.card.open {
            return Ok(false);
        }
        for at in 0..self.lanes.len() {
            let Some(visit) = self.lanes[at].visit.as_ref() else {
                continue;
            };
            if self.rail_named(&visit.bar).is_some() && !self.fits_home(at, statuses)? {
                continue;
            }
            note!("{} has room again on its own taskbar", self.lanes[at].key());
            self.lanes[at].visit = None;
            return Ok(true);
        }
        let mut homeless: Vec<usize> = (0..statuses.len()).filter(|&at| self.homeless(at)).collect();
        homeless.sort_by_key(|&at| Reverse(statuses[at].rank()));
        for at in homeless {
            let Some(spot) = self.haven(at, statuses)? else {
                continue;
            };
            note!("{} has no room on its taskbar, even round, so it visits {}", self.lanes[at].key(), spot.bar);
            self.lanes[at].visit = Some(spot);
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn place(&mut self, statuses: Vec<Status>) -> Result<()> {
        self.lay(&statuses)?;
        for _ in 0..self.lanes.len() {
            // Laying out can hide a taskbar's dock, which closes the card and may rebuild the lanes.
            let statuses = self.statuses();
            if !self.travel(&statuses)? {
                return Ok(());
            }
            self.lay(&statuses)?;
        }
        Ok(())
    }

    fn lay(&mut self, statuses: &[Status]) -> Result<()> {
        self.rehome()?;
        for r in 0..self.rails.len() {
            let on: Vec<usize> = (0..self.lanes.len()).filter(|&at| self.lanes[at].rail == r).collect();
            // A stage's first fit decides whether its marbles appear at once or spring in, so it waits for the first reading.
            if !self.rails[r].read {
                for &at in &on {
                    self.lanes[at].seat = None;
                }
                continue;
            }
            let rail = &self.rails[r];
            let scale = rail.bar.scale;
            let capsule = rail.capsule;
            let length = rail.bar.length(&rail.bar.rect()?) as f32;
            let held = self.grab.as_ref().filter(|grab| grab.moved && grab.rail == r);
            let mut wants = Vec::new();
            let mut ends = Vec::new();
            let mut lifted = None;
            for (slot, &at) in on.iter().enumerate() {
                let (_, full) = self.widths(at, &statuses[at])?;
                let lane = &mut self.lanes[at];
                lane.widest = lane.widest.max(full);
                if statuses[at].rank() == Tone::Calm.rank(false) {
                    lane.widest = full;
                }
                wants.push(self.want(at, r, &statuses[at], length)?);
                let key = self.lanes[at].key();
                ends.push(self.hugs_end(key, r));
                if held.is_some_and(|grab| grab.key == key) {
                    lifted = Some(slot);
                }
            }
            let spans = rail.open_spans();
            let space = morph::SPACE * scale;
            let away = lifted.filter(|_| held.is_some_and(|grab| grab.out || grab.home != Some(r)));
            let rest = settle_without(&spans, &wants, space, away);
            let mut seats = rest.clone();
            let mut target = None;
            let mut landing = None;
            let mut floating = false;
            let mut left_parent = false;
            if let (Some(slot), Some(grab)) = (lifted, held.filter(|grab| grab.out)) {
                seats[slot] = Some(Seat { along: grab.wish, length: wants[slot].full });
            }
            if let (Some(slot), Some(grab)) = (lifted, held.filter(|grab| !grab.out)) {
                let pointer = grab.aim.unwrap_or(grab.wish);
                let reach = wants[slot].full / 2.0 + space;
                let parent = grab.parent.as_deref().and_then(|key| on.iter().position(|&at| self.lanes[at].key() == key));
                left_parent = parent.and_then(|at| rest[at]).is_some_and(|seat| !seat.holds(pointer));
                let mut aimed = spot::aim(&spans, &rest, &ends, slot, pointer, capsule / 2.0, reach);
                if let (Aim::Onto(other), Some(span)) = (aimed, spans.get(spot::nearest(&spans, pointer))) {
                    if Some(other) == parent {
                        aimed = Aim::Slot(Place { along: pointer, end: spot::side(*span, &rest, &ends, slot, pointer, reach) });
                    }
                }
                match aimed {
                    Aim::Onto(other) => target = Some(self.lanes[on[other]].key().to_string()),
                    Aim::Float => floating = true,
                    Aim::Slot(place) => {
                        let mut moved = wants.clone();
                        for (other, seat) in rest.iter().enumerate() {
                            let Some(seat) = seat else {
                                continue;
                            };
                            moved[other].place = Some(Place { along: seat.centre(), end: ends[other] });
                        }
                        moved[slot].place = Some(place);
                        seats = spot::settle(&spans, &moved, space);
                        landing = seats[slot].map(|seat| (seat, place.end));
                    }
                }
                let size = seats[slot].map_or(wants[slot].full, |seat| seat.length);
                seats[slot] = Some(Seat { along: grab.wish, length: size });
            }
            let tray = spans.last().map_or(f32::MIN, |span| span.0);
            let mut fit = Vec::new();
            let mut tints = Vec::new();
            let mut landed = Vec::new();
            for (slot, (&at, seat)) in on.iter().zip(seats).enumerate() {
                let lane = &mut self.lanes[at];
                let status = statuses[at].clone();
                let key = lane.key().to_string();
                tints.push((key.clone(), island::tint(status.tone)));
                lane.seat = seat;
                lane.island.show(status, seat.map_or(capsule, |seat| seat.length))?;
                let Some(seat) = seat else {
                    continue;
                };
                if wants[slot].new && seat.along < tray {
                    landed.push((key.clone(), seat));
                }
                fit.push((key, seat.along, seat.length));
            }
            let id = self.rails[r].bar.id.clone();
            for (key, seat) in &landed {
                self.set_spot(key, Some(Spot::at(&id, *seat, length, scale, true)));
                note!("{key} had no room by the tray on {id}, so it landed in the stretch before");
            }
            if !landed.is_empty() {
                self.keep();
            }
            let stage = &mut self.rails[r].stage;
            stage.fit(&fit);
            for (key, tint) in tints {
                stage.tint(&key, tint);
            }
            let Some(grab) = self.grab.as_mut().filter(|grab| grab.moved && grab.rail == r) else {
                continue;
            };
            grab.slot = landing;
            if left_parent {
                grab.parent = None;
            }
            let mut float = None;
            if floating {
                float = Some(grab.key.as_str());
            }
            stage.float(float);
            stage.hang(grab.off, grab.out);
            if grab.onto == target {
                continue;
            }
            grab.onto = target;
            stage.near(grab.onto.as_deref());
        }
        for r in 0..self.rails.len() {
            self.follow(r)?;
        }
        Ok(())
    }

    pub(crate) fn follow(&mut self, r: usize) -> Result<()> {
        let rail = &self.rails[r];
        let rect = rail.bar.rect()?;
        if rail.bar.thickness(&rect) != rail.thickness {
            crate::schedule_layout(self.hwnd);
        }
        let seats: Vec<Seat> = self.lanes.iter().filter(|lane| lane.rail == r).filter_map(|lane| lane.seat).collect();
        let away = rail.fullscreen || self.covered(r) || !rail.bar.visible(&rect);
        if away {
            self.hide(r, &rect)?;
            return self.rails[r].stage.hide();
        }
        if seats.is_empty() {
            self.hide(r, &rect)?;
            return self.rails[r].stage.retire();
        }
        let rail = &mut self.rails[r];
        rail.stage.place(&rail.bar, &rect)?;
        let rail = &self.rails[r];
        unsafe {
            SetWindowPos(
                rail.hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        let rects = seat_rects(&seats, rail.bar.thickness(&rect), rail.bar.horizontal());
        let rail = &mut self.rails[r];
        if rects != rail.hit_rects {
            crate::apply_hit_region(rail.hwnd, &rects);
            rail.hit_rects = rects;
        }
        if self.card.open && self.card_rail == r {
            let landing = rail.stage.landing(self.card.size());
            self.card.open_at(landing)?;
        }
        if rail.shown {
            return Ok(());
        }
        rail.shown = true;
        note!("shown on {} at {rect:?}", rail.bar.id);
        self.check_top(TOP_FALLBACK_MS);
        self.refresh()
    }

    fn hide(&mut self, r: usize, rect: &RECT) -> Result<()> {
        if !self.rails[r].shown {
            return Ok(());
        }
        let rail = &mut self.rails[r];
        unsafe {
            let _ = ShowWindow(rail.hwnd, SW_HIDE);
        }
        rail.shown = false;
        rail.hit_rects.clear();
        let _ = rail.stage.hover(None);
        note!("hidden on {}: fullscreen={} bar={rect:?}", rail.bar.id, rail.fullscreen);
        if self.card_rail == r {
            self.close_card()?;
            if !self.card.open {
                self.card.clear()?;
            }
        }
        if self.shown() {
            return Ok(());
        }
        self.over_island = false;
        self.stop(WAKE_TIMER);
        self.stop(TOP_TIMER);
        Ok(())
    }

    pub(crate) fn bar_closed(&mut self, hwnd: HWND) -> Result<()> {
        let Some(r) = self.rails.iter().position(|rail| rail.bar.hwnd == hwnd) else {
            return Ok(());
        };
        note!("the taskbar on {} closed", self.rails[r].bar.id);
        let monitor = self.rails[r].bar.monitor;
        self.hide(r, &monitor)?;
        self.rails[r].stage.hide()
    }

    pub(crate) fn nudge(&mut self) -> Result<()> {
        self.check_top(TOP_SOON_MS);
        let now = Instant::now();
        let first = *self.nudged.get_or_insert(now);
        if now - first >= WATCH_MAX {
            return Ok(());
        }
        unsafe { SetTimer(Some(self.hwnd), WATCH_TIMER, WATCH_QUIET_MS, None) };
        Ok(())
    }

    pub(crate) fn watch(&mut self) {
        self.nudged = None;
        for r in 0..self.rails.len() {
            let rail = &self.rails[r];
            if rail.fullscreen {
                continue;
            }
            let used = rail.sliding || rail.confirm > 0 || self.grab.is_some() || self.lanes.iter().any(|lane| lane.rail == r);
            if !used {
                continue;
            }
            self.look(r);
        }
    }

    pub(crate) fn look(&mut self, r: usize) {
        let rail = &mut self.rails[r];
        rail.since.get_or_insert_with(Instant::now);
        if let Err(error) = rail.ask(&self.scanner) {
            note!("taskbar scan on {} not asked: {error}", rail.bar.id);
            rail.sliding = false;
            rail.since = None;
        }
    }

    pub(crate) fn scanned(&mut self) -> Result<()> {
        let found = self.scanner.found();
        if found.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        let mut changed = false;
        let mut waits = Vec::new();
        for found in found {
            let Some(rail) = self.rails.iter_mut().find(|rail| rail.bar.hwnd.0 as isize == found.taskbar) else {
                continue;
            };
            let gaps = match found.gaps {
                Ok(gaps) => gaps,
                Err(error) => {
                    // Explorer stops answering for seconds while a console window opens, so a failed read is asked again,
                    // more slowly each time, and the wait for two readings that agree starts over once Explorer answers.
                    rail.failures += 1;
                    rail.since = None;
                    rail.sliding = true;
                    let wait = retry_ms(rail.failures);
                    note!("taskbar scan on {} failed {} times, trying again in {wait} ms: {error}", rail.bar.id, rail.failures);
                    waits.push(wait);
                    continue;
                }
            };
            rail.failures = 0;
            let waited = rail.since.map_or(Duration::ZERO, |at| now - at);
            let reading = gap::settle(&mut rail.settled, &mut rail.seen, gaps, waited >= WATCH_SETTLE_MAX);
            rail.sliding = reading == Reading::Sliding;
            if rail.sliding {
                rail.confirm = 0;
                waits.push(WATCH_SETTLE_MS);
                continue;
            }
            rail.since = None;
            if reading == Reading::Forced {
                rail.confirm = 2;
                waits.push(WATCH_SETTLE_MS * 3);
            } else if rail.confirm > 0 {
                rail.confirm -= 1;
                if rail.confirm > 0 {
                    waits.push(WATCH_SETTLE_MS * 3);
                }
            }
            if !rail.read {
                rail.read = true;
                rail.free.clone_from(&rail.settled);
                changed = true;
            }
            if reading == Reading::Same {
                continue;
            }
            let room = gap::room(&mut rail.free, &rail.settled, &mut rail.freed, now, ROOM_HOLD);
            let took = found.took.as_millis();
            let how = if reading == Reading::Forced { "forced" } else { "settled" };
            let held = if room == Room::Held { ", islands wait for it to stay free" } else { "" };
            note!(
                "free space on {} changed: {:?} (scan {took} ms, {how} after {} ms){held}",
                rail.bar.id,
                rail.settled,
                waited.as_millis()
            );
            changed |= room == Room::Shrank || room == Room::Grew;
        }
        if let Some(wait) = waits.into_iter().min() {
            unsafe { SetTimer(Some(self.hwnd), WATCH_TIMER, wait, None) };
        }
        self.arm_room(now);
        if !changed {
            return Ok(());
        }
        self.place(self.statuses())
    }

    pub(crate) fn grow_back(&mut self) -> Result<()> {
        self.stop(ROOM_TIMER);
        if self.nudged.is_some() {
            return Ok(());
        }
        let now = Instant::now();
        let mut grew = false;
        for rail in self.rails.iter_mut().filter(|rail| !rail.reading()) {
            let Some(since) = rail.freed else {
                continue;
            };
            if gap::room(&mut rail.free, &rail.settled, &mut rail.freed, now, ROOM_HOLD) != Room::Grew {
                continue;
            }
            note!("islands on {} take the space freed {} ms ago: {:?}", rail.bar.id, (now - since).as_millis(), rail.free);
            grew = true;
        }
        self.arm_room(now);
        if !grew {
            return Ok(());
        }
        self.place(self.statuses())
    }

    fn arm_room(&self, now: Instant) {
        if self.nudged.is_some() {
            return;
        }
        let Some(since) = self.rails.iter().filter(|rail| !rail.reading()).filter_map(|rail| rail.freed).min() else {
            return;
        };
        let due = ROOM_HOLD.saturating_sub(now.saturating_duration_since(since));
        let wait = u32::try_from(due.as_millis()).unwrap_or(u32::MAX).max(WATCH_SETTLE_MS);
        unsafe { SetTimer(Some(self.hwnd), ROOM_TIMER, wait, None) };
    }

    pub(crate) fn check_top(&mut self, after: u32) {
        if !self.shown() {
            return;
        }
        if self.rest.is_some_and(|rest| rest != Rest::Economy) {
            return;
        }
        self.top_after = after;
        unsafe { SetTimer(Some(self.hwnd), TOP_TIMER, after, None) };
    }

    pub(crate) fn keep_on_top(&mut self) -> Result<()> {
        let after = self.top_after;
        self.stop(TOP_TIMER);
        self.check_top(next_check(after));
        self.lift(&format!("{after} ms check"))
    }

    pub(crate) fn lift(&mut self, check: &str) -> Result<()> {
        // A running dock has been seen with its windows no longer owned by the taskbar, and Start then covers them.
        for rail in self.rails.iter().filter(|rail| rail.disowned()) {
            note!("{} lost its taskbar as owner: owned again ({check})", rail.bar.id);
            rail.own();
        }
        if !self.rails.iter().any(Rail::dropped) {
            return Ok(());
        }
        self.drops += 1;
        note!("island was below the taskbar: re-raised (drop {}, {check})", self.drops);
        self.raise()
    }

    pub(crate) fn restore(&mut self, window: HWND) -> Result<()> {
        let Some(rail) = self.rails.iter().find(|rail| rail.hwnd == window || rail.stage.hwnd() == window) else {
            return Ok(());
        };
        if !unsafe { IsIconic(window) }.as_bool() {
            return Ok(());
        }
        let shown = if window == rail.hwnd { rail.shown } else { rail.stage.shown() };
        note!("another app minimized the dock on {}: restored", rail.bar.id);
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            if !shown {
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
        self.raise()
    }

    pub(crate) fn raise(&self) -> Result<()> {
        for rail in self.rails.iter().filter(|rail| rail.shown) {
            rail.stage.raise()?;
            unsafe {
                SetWindowPos(rail.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER)?;
            }
        }
        Ok(())
    }
}

fn retry_ms(failures: u32) -> u32 {
    WATCH_SETTLE_MS.saturating_mul(1 << failures.saturating_sub(1).min(8)).min(WATCH_RETRY_MAX_MS)
}

fn next_check(after: u32) -> u32 {
    if after == TOP_RISE_MS {
        return TOP_SOON_MS;
    }
    TOP_FALLBACK_MS
}

// While Start is open GW_OWNER reads empty even on a window the taskbar owns, and owning it again then loses it; the
// root owner stays the taskbar.
fn owned_by(window: HWND, bar: HWND) -> bool {
    let root = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    root == bar
}

fn below(window: HWND, bar: HWND) -> bool {
    let mut current = window;
    for _ in 0..1024 {
        let Ok(above) = (unsafe { GetWindow(current, GW_HWNDPREV) }) else {
            return false;
        };
        if above == bar {
            return true;
        }
        current = above;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quick_check_after_a_foreground_change_keeps_the_later_ones() {
        assert_eq!(next_check(TOP_RISE_MS), TOP_SOON_MS);
        assert_eq!(next_check(TOP_SOON_MS), TOP_FALLBACK_MS);
        assert_eq!(next_check(TOP_FALLBACK_MS), TOP_FALLBACK_MS);
    }

    #[test]
    fn a_taskbar_explorer_cannot_read_is_asked_again_ever_more_slowly_and_never_given_up() {
        assert_eq!(retry_ms(1), WATCH_SETTLE_MS);
        assert_eq!(retry_ms(2), WATCH_SETTLE_MS * 2);
        assert_eq!(retry_ms(3), WATCH_SETTLE_MS * 4);
        assert_eq!(retry_ms(40), WATCH_RETRY_MAX_MS);
    }

    #[test]
    fn only_the_islands_take_the_pointer_and_the_taskbar_between_them_stays_clickable() {
        let seats = [Seat { along: 108.2, length: 99.6 }, Seat { along: 220.0, length: 80.0 }];
        assert_eq!(
            seat_rects(&seats, 48, true),
            [RECT { left: 108, top: 0, right: 208, bottom: 48 }, RECT { left: 220, top: 0, right: 300, bottom: 48 }]
        );
        let side = [Seat { along: 22.0, length: 32.0 }];
        assert_eq!(seat_rects(&side, 48, false), [RECT { left: 0, top: 22, right: 48, bottom: 54 }]);
        assert!(seat_rects(&[], 48, true).is_empty());
    }
}
