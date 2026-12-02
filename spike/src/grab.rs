use std::time::Instant;

use windows::core::Result;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

use crate::spot::{self, Grip, Seat, Spot, Want};
use crate::{group, morph, App, OPEN_TIMER, SPLIT_MS, SPLIT_TIMER};

const START: f32 = 4.0;

pub(crate) struct Grab {
    pub key: String,
    pub rail: usize,
    pub wish: f32,
    pub length: Option<f32>,
    pub moved: bool,
    pub hollow: Option<(f32, f32)>,
    pub aim: Option<f32>,
    pub onto: Option<String>,
    pub pushed: Vec<String>,
    grip: Grip,
    from: POINT,
    hook: f32,
    seat: Seat,
    room: (f32, f32),
}

impl App {
    fn along(&self, rail: usize, point: POINT) -> Result<f32> {
        let bar = &self.rails[rail].bar;
        let rect = bar.rect()?;
        Ok(bar.along(&rect, point.x, point.y) as f32)
    }

    fn held(&self) -> Option<usize> {
        let grab = self.grab.as_ref()?;
        self.lanes.iter().position(|lane| lane.key() == grab.key)
    }

    pub(crate) fn grip_at(&self, rail: usize, point: POINT) -> Option<Grip> {
        let along = self.along(rail, point).ok()?;
        let seat = self.lanes[self.lane_under(rail, along)?].seat?;
        let bar = &self.rails[rail].bar;
        Some(spot::grip(seat, along, bar.scale, bar.horizontal()))
    }

    pub(crate) fn press(&mut self, rail: usize, point: POINT) -> Result<()> {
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
        let bar = &self.rails[rail].bar;
        let grip = spot::grip(seat, along, bar.scale, bar.horizontal());
        let others = self.seats_but(rail, at);
        let room = spot::room(&self.rails[rail].open_spans(), &others, seat, morph::SPACE * bar.scale);
        let mut hook = along - seat.along;
        if grip == Grip::End {
            hook = along - seat.end();
        }
        let key = self.lanes[at].key().to_string();
        let merged = self.lanes[at].ids.len() > 1;
        self.stop(OPEN_TIMER);
        self.point(at);
        unsafe {
            SetCapture(self.rails[rail].hwnd);
        }
        if merged && grip == Grip::Body {
            unsafe { SetTimer(Some(self.hwnd), SPLIT_TIMER, SPLIT_MS, None) };
        }
        let (wish, length, moved, hollow, aim, onto, pushed) = (seat.along, None, false, None, None, None, Vec::new());
        self.grab = Some(Grab { key, rail, wish, length, moved, hollow, aim, onto, pushed, grip, from: point, hook, seat, room });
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
        let space = morph::SPACE * self.rails[grab.rail].bar.scale;
        grab.hollow = Some((grab.seat.along - space, grab.seat.end() + space));
        let (rail, key) = (grab.rail, grab.key.clone());
        self.stop(SPLIT_TIMER);
        self.close_card()?;
        self.rails[rail].stage.lift(Some(&key));
        note!("{key} picked up");
        self.pull(point)
    }

    fn pull(&mut self, point: POINT) -> Result<()> {
        let Some(grab) = self.grab.as_ref() else {
            return Ok(());
        };
        let grip = grab.grip;
        let target = self.rail_under(point).unwrap_or(grab.rail);
        if grip == Grip::Body && target != grab.rail {
            self.carry(target)?;
        }
        let Some(grab) = self.grab.as_ref() else {
            return Ok(());
        };
        let rail = grab.rail;
        let along = self.along(rail, point)?;
        let capsule = self.rails[rail].capsule;
        let Some(grab) = self.grab.as_mut() else {
            return Ok(());
        };
        match grip {
            Grip::Body => {
                grab.wish = along - grab.hook;
                grab.aim = Some(along);
            }
            Grip::Start | Grip::End => {
                let seat = spot::stretch(grab.seat, grip, along - grab.hook, capsule, grab.room);
                grab.wish = seat.along;
                grab.length = Some(seat.length);
            }
        }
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
        grab.hollow = None;
        grab.aim = None;
        grab.pushed.clear();
        self.rails[from].stage.near(None);
        self.rails[from].stage.lift(None);
        self.rails[target].scan(&self.scanner)?;
        self.rehome()?;
        self.rails[target].stage.lift(Some(&key));
        note!("{key} carried to the taskbar on {}", self.rails[target].bar.id);
        Ok(())
    }

    pub(crate) fn release(&mut self, click: bool) -> Result<()> {
        let Some(grab) = self.grab.take() else {
            if click {
                return self.click_island();
            }
            return Ok(());
        };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.stop(SPLIT_TIMER);
        if !grab.moved && click {
            return self.click_island();
        }
        if !grab.moved {
            return Ok(());
        }
        self.rails[grab.rail].stage.lift(None);
        let Some(at) = self.lanes.iter().position(|lane| lane.key() == grab.key) else {
            return self.place(self.statuses());
        };
        match (grab.grip, grab.onto) {
            (Grip::Body, Some(onto)) => self.absorb(at, &onto),
            (Grip::Body, None) => self.settle_down(at, grab.wish, &grab.pushed),
            _ => self.sized(at),
        }
    }

    pub(crate) fn full(&self, at: usize) -> Result<f32> {
        let lane = &self.lanes[at];
        let rail = &self.rails[lane.rail];
        if !rail.bar.horizontal() {
            return Ok(rail.capsule);
        }
        if let Some(width) = self.spot(lane.key()).and_then(|spot| spot.width) {
            return Ok((width * rail.bar.scale).max(rail.capsule));
        }
        Ok(lane.island.natural(lane.island.status())?.max(rail.capsule))
    }

    pub(crate) fn land(&mut self, at: usize, wish: f32) -> Result<()> {
        let lane = &self.lanes[at];
        let rail = &self.rails[lane.rail];
        let key = lane.key().to_string();
        let scale = rail.bar.scale;
        let length = rail.bar.length(&rail.bar.rect()?) as f32;
        let width = self.spot(&key).and_then(|spot| spot.width).filter(|_| rail.bar.horizontal());
        let want = Want { wish: Some(wish), full: self.full(at)?, least: rail.capsule };
        let others = self.seats_but(lane.rail, at);
        let Some(seat) = spot::land(&rail.open_spans(), &others, &want, wish, morph::SPACE * scale) else {
            note!("{key} has no free place on {}: it stays where it was", rail.bar.id);
            return self.place(self.statuses());
        };
        let spot = Spot::at(&rail.bar.id, seat, length, scale, width);
        note!("{key} placed on {}: {} px from the {}", spot.bar, spot.offset, if spot.from_end { "end" } else { "start" });
        self.set_spot(&key, Some(spot));
        self.place(self.statuses())?;
        self.keep();
        Ok(())
    }

    fn settle_down(&mut self, at: usize, wish: f32, pushed: &[String]) -> Result<()> {
        let rail = self.lanes[at].rail;
        let others = self.seats_but(rail, at);
        let clear = |seat: &Seat| !others.iter().any(|other| other.along < seat.end() && seat.along < other.end());
        if self.lanes[at].seat.filter(clear).is_none() {
            return self.land(at, wish);
        }
        let mut keys = vec![self.lanes[at].key().to_string()];
        keys.extend(pushed.iter().filter(|key| self.spot(key).is_some()).cloned());
        let bar = &self.rails[rail].bar;
        let length = bar.length(&bar.rect()?) as f32;
        let mut spots = Vec::new();
        for key in keys {
            let Some(seat) = self.lanes.iter().find(|lane| lane.rail == rail && lane.key() == key).and_then(|lane| lane.seat) else {
                continue;
            };
            let width = self.spot(&key).and_then(|spot| spot.width).filter(|_| bar.horizontal());
            spots.push((key, Spot::at(&bar.id, seat, length, bar.scale, width)));
        }
        for (key, spot) in spots {
            note!("{key} placed on {}: {} px from the {}", spot.bar, spot.offset, if spot.from_end { "end" } else { "start" });
            self.set_spot(&key, Some(spot));
        }
        self.place(self.statuses())?;
        self.keep();
        Ok(())
    }

    fn sized(&mut self, at: usize) -> Result<()> {
        let lane = &self.lanes[at];
        let Some(seat) = lane.seat else {
            return self.place(self.statuses());
        };
        let rail = &self.rails[lane.rail];
        let key = lane.key().to_string();
        let scale = rail.bar.scale;
        let length = rail.bar.length(&rail.bar.rect()?) as f32;
        let natural = lane.island.natural(lane.island.status())?.max(rail.capsule);
        let width = spot::chosen(seat.length, natural, scale);
        let spot = Spot::at(&rail.bar.id, seat, length, scale, width);
        note!("{key} resized: width {:?}", spot.width);
        self.set_spot(&key, Some(spot));
        self.place(self.statuses())?;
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
        self.widen(onto, &key)?;
        note!("{key} dropped on {onto}: merged");
        self.set_spot(&key, None);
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
        let width = self.remaining(at, std::slice::from_ref(&id))?;
        let home = self.spot(&old).cloned().map(|home| Spot { width, ..home });
        self.set_spot(&old, None);
        let mut plan = self.plan();
        group::detach(&mut plan, &id);
        let stage = &mut self.rails[rail].stage;
        stage.rekey(&old, &rest);
        stage.bud(&id, &rest, pointer);
        stage.lift(Some(&id));
        if let Some(grab) = self.grab.as_mut() {
            grab.key = id.clone();
            grab.grip = Grip::Body;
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
        let (low, high) = spot::room(&self.rails[rail].open_spans(), &[], seat, space);
        let wish = spot::beside(pointer, length, parent, capsule / 2.0, space).min(high - length).max(low);
        if let Some(grab) = self.grab.as_mut() {
            grab.hook = pointer - wish;
            grab.wish = wish;
            grab.aim = Some(pointer);
            grab.hollow = Some((wish - space, wish + length + space));
        }
        if let Some(at) = self.held() {
            self.point(at);
        }
        self.place(self.statuses())
    }
}
