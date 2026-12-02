use std::time::Instant;

use serde_json::{json, Map, Value};
use windows::core::Result;

use crate::card::Content;
use crate::island::Island;
use crate::settings::{self, DOCK};
use crate::status::Part;
use crate::App;

const ROWS_EACH: usize = 2;
const FIRST: &str = "claude";

pub struct Lane {
    pub ids: Vec<String>,
    pub island: Island,
    pub current: Option<String>,
}

impl Lane {
    pub fn key(&self) -> &str {
        &self.ids[0]
    }
}

pub fn load(saved: &Value) -> Vec<Vec<String>> {
    let lanes = read(&saved[DOCK]["lanes"], 1);
    if !lanes.is_empty() {
        return lanes;
    }
    let mut lanes = vec![vec![FIRST.to_string()]];
    lanes.extend(read(&saved[DOCK]["groups"], 2));
    lanes
}

fn read(value: &Value, least: usize) -> Vec<Vec<String>> {
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_array)
        .map(|lane| lane.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())
        .filter(|lane| lane.len() >= least)
        .collect()
}

pub fn of(lanes: &[Vec<String>], id: &str) -> Option<usize> {
    lanes.iter().position(|lane| lane.iter().any(|member| member == id))
}

fn remove(lanes: &mut Vec<Vec<String>>, id: &str) {
    for lane in lanes.iter_mut() {
        lane.retain(|member| member != id);
    }
    lanes.retain(|lane| !lane.is_empty());
}

pub fn merge(lanes: &mut Vec<Vec<String>>, into: &str, id: &str) {
    if into == id {
        return;
    }
    remove(lanes, id);
    match of(lanes, into) {
        Some(at) => lanes[at].push(id.to_string()),
        None => lanes.push(vec![into.to_string(), id.to_string()]),
    }
}

pub fn split(lanes: &mut Vec<Vec<String>>, id: &str) {
    let Some(at) = of(lanes, id) else {
        return;
    };
    let lane = lanes.remove(at);
    for (offset, member) in lane.into_iter().enumerate() {
        lanes.insert(at + offset, vec![member]);
    }
}

pub fn toggle(lanes: &mut Vec<Vec<String>>, id: &str) {
    if of(lanes, id).is_some() {
        remove(lanes, id);
        return;
    }
    lanes.push(vec![id.to_string()]);
}

impl App {
    pub(crate) fn index(&self, id: &str) -> Option<usize> {
        self.sources.iter().position(|source| source.id() == id)
    }

    pub(crate) fn plan(&self) -> Vec<Vec<String>> {
        self.lanes.iter().map(|lane| lane.ids.clone()).collect()
    }

    pub(crate) fn arrange(&mut self, plan: Vec<Vec<String>>) -> Result<()> {
        let mut plan: Vec<Vec<String>> = plan
            .into_iter()
            .map(|lane| lane.into_iter().filter(|id| self.index(id).is_some()).collect::<Vec<_>>())
            .filter(|lane| !lane.is_empty())
            .collect();
        if plan.is_empty() {
            plan.push(vec![FIRST.to_string()]);
        }
        let mut old: Vec<Option<Lane>> = std::mem::take(&mut self.lanes).into_iter().map(Some).collect();
        let mut lanes = Vec::new();
        for ids in plan {
            let at = old.iter().position(|lane| lane.as_ref().is_some_and(|lane| lane.key() == ids[0]));
            let lane = match at.and_then(|at| old[at].take()) {
                Some(mut lane) => {
                    lane.ids = ids;
                    lane
                }
                None => {
                    let members: Vec<usize> = ids.iter().filter_map(|id| self.index(id)).collect();
                    let status = self.choice(&members, Instant::now()).status;
                    let island = Island::new(&self.comp, self.painter.clone(), self.bar.scale, self.capsule, status)?;
                    Lane { ids, island, current: None }
                }
            };
            lanes.push(lane);
        }
        self.lanes = lanes;
        self.focus = self.focus.min(self.lanes.len() - 1);
        self.arranged = true;
        self.seat()
    }

    pub(crate) fn seat(&mut self) -> Result<()> {
        let islands: Vec<&Island> = self.lanes.iter().map(|lane| &lane.island).collect();
        self.stage.hold(&islands, &self.card)
    }

    pub(crate) fn join(&mut self, into: &str, id: &str) -> Result<std::result::Result<(), String>> {
        for name in [into, id] {
            if self.index(name).is_none() {
                return Ok(Err(format!("there is no island \"{name}\"")));
            }
        }
        let mut plan = self.plan();
        merge(&mut plan, into, id);
        note!("merged {id} into {into}'s island");
        self.arrange(plan)?;
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn part(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        let mut plan = self.plan();
        split(&mut plan, id);
        note!("split {id}'s island apart");
        self.arrange(plan)?;
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn show(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        if self.index(id).is_none() {
            return Ok(Err(format!("there is no island \"{id}\"")));
        }
        let mut plan = self.plan();
        toggle(&mut plan, id);
        if plan.is_empty() {
            return Ok(Err("Keep one island on the dock: show another one first.".into()));
        }
        note!("show {id}: {}", of(&plan, id).is_some());
        self.arrange(plan)?;
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn adopt(&mut self, before: &[String]) -> Result<()> {
        let fresh: Vec<String> = self
            .sources
            .iter()
            .filter(|source| !source.widget())
            .map(|source| source.id().to_string())
            .filter(|id| !before.contains(id))
            .collect();
        if fresh.is_empty() {
            return Ok(());
        }
        let mut plan = self.plan();
        for id in fresh {
            plan.push(vec![id]);
        }
        self.arrange(plan)
    }

    pub(crate) fn point(&mut self, lane: usize) {
        let Some(key) = self.lanes.get(lane).map(|lane| lane.key().to_string()) else {
            return;
        };
        self.focus = lane;
        self.stage.focus(&key);
    }

    pub(crate) fn members(&self, lane: usize) -> Vec<usize> {
        let Some(lane) = self.lanes.get(lane) else {
            return Vec::new();
        };
        lane.ids.iter().filter_map(|id| self.index(id)).collect()
    }

    pub(crate) fn route<'a>(&self, key: &'a str) -> (usize, &'a str) {
        let fallback = self.members(self.focus).first().copied().unwrap_or(0);
        let Some((id, rest)) = key.split_once('|') else {
            return (fallback, key);
        };
        match self.index(id) {
            Some(index) => (index, rest),
            None => (fallback, key),
        }
    }

    pub(crate) fn group_content(&self, members: &[usize], now: Instant) -> Content {
        let titles: Vec<&str> = members.iter().map(|&index| self.sources[index].title()).collect();
        let mut items = Vec::new();
        for &index in members {
            let source = &self.sources[index];
            for mut item in source.items(now).into_iter().take(ROWS_EACH) {
                item.key = format!("{}|{}", source.id(), item.key);
                items.push(item);
            }
        }
        Content { head: vec![Part::Title(titles.join(" \u{00b7} "))], tail: Vec::new(), items }
    }

    pub(crate) fn keep(&self) {
        let mut all = Map::new();
        for source in &self.sources {
            let values = source.settings();
            if !values.is_null() {
                all.insert(source.id().to_string(), values);
            }
        }
        all.insert(DOCK.to_string(), json!({ "lanes": self.plan(), "refraction": self.stage.refracting() }));
        settings::store(&all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(lanes: &[Vec<String>]) -> Vec<Vec<&str>> {
        lanes.iter().map(|lane| lane.iter().map(String::as_str).collect()).collect()
    }

    fn lanes(list: &[&[&str]]) -> Vec<Vec<String>> {
        list.iter().map(|lane| lane.iter().map(|id| id.to_string()).collect()).collect()
    }

    #[test]
    fn showing_adds_an_island_at_the_end_and_again_hides_it() {
        let mut row = lanes(&[&["claude"]]);
        toggle(&mut row, "clocks");
        toggle(&mut row, "markets");
        assert_eq!(ids(&row), [vec!["claude"], vec!["clocks"], vec!["markets"]]);
        toggle(&mut row, "clocks");
        assert_eq!(ids(&row), [vec!["claude"], vec!["markets"]]);
    }

    #[test]
    fn merging_pulls_an_island_into_another_one_in_order() {
        let mut row = lanes(&[&["claude"], &["clocks"], &["markets"]]);
        merge(&mut row, "claude", "markets");
        merge(&mut row, "claude", "clocks");
        assert_eq!(ids(&row), [vec!["claude", "markets", "clocks"]]);
    }

    #[test]
    fn merging_a_hidden_island_shows_it_inside_the_other() {
        let mut row = lanes(&[&["claude"]]);
        merge(&mut row, "claude", "calendar");
        assert_eq!(ids(&row), [vec!["claude", "calendar"]]);
    }

    #[test]
    fn splitting_frees_every_member_where_the_island_was() {
        let mut row = lanes(&[&["a", "b", "c"], &["d"]]);
        split(&mut row, "b");
        assert_eq!(ids(&row), [vec!["a"], vec!["b"], vec!["c"], vec!["d"]]);
        assert_eq!(of(&row, "c"), Some(2));
    }

    #[test]
    fn saved_lanes_win_and_old_groups_are_brought_over() {
        let saved = json!({ "dock": { "lanes": [["clocks"], ["claude", "markets"], []] } });
        assert_eq!(ids(&load(&saved)), [vec!["clocks"], vec!["claude", "markets"]]);
        let old = json!({ "dock": { "groups": [["clocks", "markets"], ["calendar"]] } });
        assert_eq!(ids(&load(&old)), [vec!["claude"], vec!["clocks", "markets"]]);
        assert_eq!(ids(&load(&Value::Null)), [vec!["claude"]]);
    }
}
