use std::time::Instant;

use windows::core::Result;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

use crate::spot::{self, Seat, Spot};
use crate::{group, morph, App, OPEN_TIMER, SPLIT_MS, SPLIT_TIMER};

const START: f32 = 4.0;
const THROW: f32 = 56.0;

pub(crate) struct Grab {
    pub key: String,
    pub rail: usize,
    pub home: Option<usize>,
    pub wish: f32,
    pub moved: bool,
    pub aim: Option<f32>,
    pub onto: Option<String>,
    pub slot: Option<(Seat, bool)>,
    pub parent: Option<String>,
    pub scripted: bool,
    pub off: f32,
    pub out: bool,
    from: POINT,
    hook: f32,
}

impl App {
    fn along(&self, rail: usize, point: POINT) -> Result<f32> {
        let bar = &self.rails[rail].bar;
        let rect = bar.rect()?;
        Ok(bar.along(&rect, point.x, point.y) as f32)
    }

    fn off(&self, rail: usize, point: POINT) -> Result<f32> {
        let bar = &self.rails[rail].bar;
        let rect = bar.rect()?;
        Ok((bar.off(&rect, point.x, point.y) as f32 / bar.scale).max(0.0))
    }

    fn held(&self) -> Option<usize> {
        let grab = self.grab.as_ref()?;
        self.lanes.iter().position(|lane| lane.key() == grab.key)
    }

    pub(crate) fn press(&mut self, rail: usize, point: POINT, scripted: bool) -> Result<()> {
        if self.popup.is_open() || self.sheet.is_open() {
            return Ok(());
        }
        let along = self.along(rail, point)?;
        let Some(at) = self.lane_under(rail, along) else {
            return Ok(());
        };
        let Some(seat) = self.lanes[at].seat else {
            return Ok(());
        };
        let key = self.lanes[at].key().to_string();
        let merged = self.lanes[at].ids.len() > 1;
        self.stop(OPEN_TIMER);
        self.point(at);
        if !scripted {
            unsafe {
                SetCapture(self.rails[rail].hwnd);
            }
        }
        if merged {
            unsafe { SetTimer(Some(self.hwnd), SPLIT_TIMER, SPLIT_MS, None) };
        }
        let hook = along - seat.along;
        self.rails[rail].stage.press(Some(&key), merged);
        let (wish, moved, aim, onto, slot, parent) = (seat.along, false, None, None, None, None);
        let (off, out) = (0.0, false);
        self.grab = Some(Grab { key, rail, home: Some(rail), wish, moved, aim, onto, slot, parent, scripted, off, out, from: point, hook });
        Ok(())
    }

    pub(crate) fn drag(&mut self, point: POINT) -> Result<()> {
        let Some(grab) = self.grab.as_mut() else {
            return Ok(());
        };
        if grab.moved {
            return self.pull(point);
        }
        let far = (point.x - grab.from.x).abs().max((point.y - grab.from.y).abs()) as f32;
        if far < START * self.rails[grab.rail].bar.scale {
            return Ok(());
        }
        grab.moved = true;
        let (rail, key) = (grab.rail, grab.key.clone());
        self.stop(SPLIT_TIMER);
        self.close_card()?;
        self.rails[rail].stage.press(None, false);
        self.rails[rail].stage.lift(Some(&key));
        note!("{key} picked up");
        self.pull(point)
    }

    fn pull(&mut self, point: POINT) -> Result<()> {
        let Some(grab) = self.grab.as_ref() else {
            return Ok(());
        };
        let target = self.rail_under(point).unwrap_or(grab.rail);
        if target != grab.rail {
            self.carry(target)?;
        }
        let Some(rail) = self.grab.as_ref().map(|grab| grab.rail) else {
            return Ok(());
        };
        let along = self.along(rail, point)?;
        let off = self.off(rail, point)?;
        let out = off >= THROW && self.lanes.len() > 1;
        let Some(grab) = self.grab.as_mut() else {
            return Ok(());
        };
        grab.wish = along - grab.hook;
        grab.aim = Some(along);
        grab.off = off;
        if out != grab.out {
            note!("{} pulled {} the dock", grab.key, if out { "off" } else { "back onto" });
        }
        grab.out = out;
        self.place(self.statuses())
    }

    fn carry(&mut self, target: usize) -> Result<()> {
        let Some(grab) = self.grab.as_mut() else {
            return Ok(());
        };
        let from = grab.rail;
        let key = grab.key.clone();
        grab.hook *= self.rails[target].bar.scale / self.rails[from].bar.scale;
        grab.rail = target;
        grab.onto = None;
        grab.aim = None;
        grab.slot = None;
        self.rails[from].stage.near(None);
        self.rails[from].stage.press(None, false);
        self.rails[from].stage.lift(None);
        self.look(target);
        self.rehome()?;
        self.rails[target].stage.lift(Some(&key));
        note!("{key} carried to the taskbar on {}", self.rails[target].bar.id);
        Ok(())
    }

    pub(crate) fn release(&mut self, click: bool) -> Result<()> {
        let Some(grab) = self.grab.take() else {
            if click {
                return self.click_island(0);
            }
            return Ok(());
        };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.stop(SPLIT_TIMER);
        self.rails[grab.rail].stage.press(None, false);
        if !grab.moved && click {
            return self.tap(&grab);
        }
        if !grab.moved {
            return Ok(());
        }
        self.rails[grab.rail].stage.lift(None);
        let Some(at) = self.lanes.iter().position(|lane| lane.key() == grab.key) else {
            return self.place(self.statuses());
        };
        if grab.out {
            return self.throw(at);
        }
        if let Some(onto) = grab.onto {
            return self.absorb(at, &onto);
        }
        let Some((slot, end)) = grab.slot else {
            note!("{} let go over the taskbar's buttons: back to its place", grab.key);
            return self.place(self.statuses());
        };
        self.join_group(at, slot.centre(), end)
    }

    fn tap(&mut self, grab: &Grab) -> Result<()> {
        let Some(at) = self.lanes.iter().position(|lane| lane.key() == grab.key) else {
            return self.click_island(0);
        };
        let Some(seat) = self.lanes[at].seat else {
            return self.click_island(0);
        };
        let offset = grab.hook - seat.length / 2.0;
        let Some(button) = self.lanes[at].island.button(offset)? else {
            let side = self.lanes[at].island.owner(offset)?;
            return self.click_island(side);
        };
        self.stop(OPEN_TIMER);
        self.press_marble(at, &button)
    }

    pub(crate) fn hugs_end(&self, key: &str, rail: usize) -> bool {
        let bar = &self.rails[rail].bar.id;
        self.spot(key).filter(|spot| spot.bar == *bar).is_none_or(|spot| spot.from_end)
    }

    pub(crate) fn put(&mut self, at: usize, centre: f32) -> Result<()> {
        let rail = self.lanes[at].rail;
        let spans = self.rails[rail].open_spans();
        if spans.is_empty() {
            return self.place(self.statuses());
        }
        let (start, end) = spans[spot::nearest(&spans, centre)];
        let centre = centre.clamp(start, end);
        let on: Vec<usize> = (0..self.lanes.len()).filter(|&lane| self.lanes[lane].rail == rail).collect();
        let seats: Vec<Option<Seat>> = on.iter().map(|&lane| self.lanes[lane].seat).collect();
        let ends: Vec<bool> = on.iter().map(|&lane| self.hugs_end(self.lanes[lane].key(), rail)).collect();
        let lifted = on.iter().position(|&lane| lane == at).unwrap_or(usize::MAX);
        let size = self.lanes[at].seat.map_or(self.rails[rail].capsule, |seat| seat.length);
        let reach = size / 2.0 + morph::SPACE * self.rails[rail].bar.scale;
        let end = spot::side((start, end), &seats, &ends, lifted, centre, reach);
        self.join_group(at, centre, end)
    }

    fn home_stretch(&self, at: usize, spans: &[(f32, f32)], length: f32) -> Option<usize> {
        let lane = &self.lanes[at];
        if lane.visit.is_some() {
            return None;
        }
        let rail = &self.rails[lane.rail];
        let Some(spot) = self.spot(lane.key()).filter(|spot| spot.bar == rail.bar.id) else {
            return spans.len().checked_sub(1);
        };
        let size = lane.seat.map_or(rail.capsule, |seat| seat.length);
        Some(spot::nearest(spans, spot.place(length, size, rail.bar.scale).along))
    }

    fn join_group(&mut self, at: usize, centre: f32, end: bool) -> Result<()> {
        let rail = self.lanes[at].rail;
        let spans = self.rails[rail].open_spans();
        let bar = &self.rails[rail].bar;
        let (id, scale, length) = (bar.id.clone(), bar.scale, bar.length(&bar.rect()?) as f32);
        let stretch = spot::nearest(&spans, centre);
        let key = self.lanes[at].key().to_string();
        let size = self.lanes[at].seat.map_or(self.rails[rail].capsule, |seat| seat.length);
        let mut spots = vec![(key.clone(), Spot::at(&id, Seat { along: centre - size / 2.0, length: size }, length, scale, end))];
        for (other, lane) in self.lanes.iter().enumerate() {
            if other == at || lane.rail != rail {
                continue;
            }
            let Some(seat) = lane.seat else {
                continue;
            };
            if spot::nearest(&spans, seat.centre()) != stretch {
                continue;
            }
            if self.home_stretch(other, &spans, length) != Some(stretch) {
                continue;
            }
            if self.hugs_end(lane.key(), rail) != end {
                continue;
            }
            spots.push((lane.key().to_string(), Spot::at(&id, seat, length, scale, end)));
        }
        let keys: Vec<String> = spots.iter().map(|(key, _)| key.clone()).collect();
        for (key, spot) in spots {
            self.set_spot(&key, Some(spot));
        }
        self.place(self.statuses())?;
        for key in &keys {
            let Some(seat) = self.lanes.iter().find(|lane| lane.rail == rail && lane.key() == key).and_then(|lane| lane.seat) else {
                continue;
            };
            if spot::nearest(&spans, seat.centre()) != stretch {
                continue;
            }
            self.set_spot(key, Some(Spot::at(&id, seat, length, scale, end)));
        }
        let side = if end { "end" } else { "start" };
        note!("{key} joined the group at the {side} of a free stretch on {id}: {}", keys.join(", "));
        self.keep();
        Ok(())
    }

    fn absorb(&mut self, at: usize, onto: &str) -> Result<()> {
        let key = self.lanes[at].key().to_string();
        let rail = self.lanes[at].rail;
        let mut plan = self.plan();
        let ids = group::of(&plan, &key).map(|lane| plan[lane].clone()).unwrap_or_default();
        self.rails[rail].stage.melt(&key, onto);
        for id in &ids {
            group::merge(&mut plan, onto, id);
        }
        note!("{key} dropped on {onto}: merged");
        self.set_spot(&key, None);
        self.arrange(plan)?;
        self.keep();
        self.refresh()
    }

    fn throw(&mut self, at: usize) -> Result<()> {
        let key = self.lanes[at].key().to_string();
        let mut plan = self.plan();
        let Some(lane) = group::of(&plan, &key) else {
            return self.place(self.statuses());
        };
        let gone = plan.remove(lane);
        self.pinned.retain(|pin| !gone.contains(pin));
        self.rails[self.lanes[at].rail].stage.poof(&key);
        note!("{key} thrown off the dock: {}", gone.join(", "));
        self.arrange(plan)?;
        self.keep();
        self.refresh()
    }

    pub(crate) fn hold(&mut self) -> Result<()> {
        self.stop(SPLIT_TIMER);
        let Some(at) = self.held() else {
            return Ok(());
        };
        let Some(grab) = self.grab.as_ref().filter(|grab| !grab.moved) else {
            return Ok(());
        };
        let lane = &self.lanes[at];
        let Some(seat) = lane.seat else {
            return Ok(());
        };
        if lane.ids.len() < 2 {
            return Ok(());
        }
        let rail = grab.rail;
        let pointer = seat.along + grab.hook;
        let now = Instant::now();
        let mut widths = Vec::new();
        for id in &lane.ids {
            let member: Vec<usize> = self.index(id).into_iter().collect();
            widths.push(lane.island.natural(&self.choice(&member, now).status)?);
        }
        let mut member = spot::member(&widths, grab.hook / seat.length);
        if lane.island.cut() {
            member = lane.ids.len() - 1;
        }
        let id = lane.ids[member].clone();
        let old = lane.key().to_string();
        let mut rest = old.clone();
        if member == 0 {
            rest = lane.ids[1].clone();
        }
        let capsule = self.rails[rail].capsule;
        let home = self.spot(&old).cloned();
        self.set_spot(&old, None);
        let mut plan = self.plan();
        group::detach(&mut plan, &id);
        let stage = &mut self.rails[rail].stage;
        stage.press(None, false);
        stage.rekey(&old, &rest);
        stage.bud(&id, &rest, pointer);
        stage.lift(Some(&id));
        if let Some(grab) = self.grab.as_mut() {
            grab.key = id.clone();
            grab.home = None;
            grab.parent = Some(rest.clone());
            grab.moved = true;
            grab.onto = None;
            grab.hook = capsule / 2.0;
            grab.wish = pointer - capsule / 2.0;
        }
        note!("{id} pulled out of {rest}'s island");
        self.close_card()?;
        self.arrange(plan)?;
        self.set_spot(&rest, home);
        self.refresh()?;
        let length = self.held().and_then(|at| self.lanes[at].seat).map_or(capsule, |seat| seat.length);
        let left = self.lanes.iter().find(|lane| lane.rail == rail && lane.key() == rest).and_then(|lane| lane.seat);
        let parent = left.map(|left| spot::kept(seat, left.length, pointer));
        let space = morph::SPACE * self.rails[rail].bar.scale;
        let spans = self.rails[rail].open_spans();
        let (low, high) = spans.get(spot::nearest(&spans, seat.centre())).copied().unwrap_or((seat.along, seat.end()));
        let wish = spot::beside(pointer, length, parent, capsule / 2.0, space).min(high - length).max(low);
        if let Some(grab) = self.grab.as_mut() {
            grab.hook = pointer - wish;
            grab.wish = wish;
            grab.aim = Some(pointer);
        }
        if let Some(at) = self.held() {
            self.point(at);
        }
        self.place(self.statuses())
    }
}
