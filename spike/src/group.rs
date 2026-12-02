use std::time::Instant;

use serde_json::{json, Map, Value};

use crate::card::Content;
use crate::settings::{self, DOCK};
use crate::status::Part;
use crate::App;

const ROWS_EACH: usize = 2;

pub fn load(saved: &Value) -> Vec<Vec<String>> {
    let Some(list) = saved[DOCK]["groups"].as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_array)
        .map(|group| group.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())
        .filter(|group| group.len() > 1)
        .collect()
}

pub fn of<'a>(groups: &'a [Vec<String>], id: &str) -> Option<&'a Vec<String>> {
    groups.iter().find(|group| group.iter().any(|member| member == id))
}

pub fn merge(groups: &mut Vec<Vec<String>>, into: &str, id: &str) {
    if into == id {
        return;
    }
    for group in groups.iter_mut() {
        group.retain(|member| member != id);
    }
    match groups.iter_mut().find(|group| group.iter().any(|member| member == into)) {
        Some(group) => group.push(id.to_string()),
        None => groups.push(vec![into.to_string(), id.to_string()]),
    }
    groups.retain(|group| group.len() > 1);
}

pub fn split(groups: &mut Vec<Vec<String>>, id: &str) {
    groups.retain(|group| !group.iter().any(|member| member == id));
}

impl App {
    pub(crate) fn index(&self, id: &str) -> Option<usize> {
        self.sources.iter().position(|source| source.id() == id)
    }

    pub(crate) fn join(&mut self, into: &str, id: &str) -> Result<(), String> {
        self.mergeable(into)?;
        self.mergeable(id)?;
        merge(&mut self.groups, into, id);
        note!("merged {id} into {into}'s island");
        self.keep();
        Ok(())
    }

    fn mergeable(&self, id: &str) -> Result<(), String> {
        let Some(index) = self.index(id) else {
            return Err(format!("there is no island \"{id}\""));
        };
        if !self.sources[index].widget() {
            return Err(format!("{} cannot be merged, only widgets such as the world clock can", self.sources[index].title()));
        }
        Ok(())
    }

    pub(crate) fn members(&self) -> Vec<usize> {
        let alone = vec![self.showing];
        let Some(group) = of(&self.groups, self.sources[self.showing].id()) else {
            return alone;
        };
        let list: Vec<usize> =
            group.iter().filter_map(|id| self.index(id)).filter(|&index| self.sources[index].widget()).collect();
        if list.len() < 2 {
            return alone;
        }
        list
    }

    pub(crate) fn route<'a>(&self, key: &'a str) -> (usize, &'a str) {
        let Some((id, rest)) = key.split_once('|') else {
            return (self.showing, key);
        };
        match self.index(id) {
            Some(index) => (index, rest),
            None => (self.showing, key),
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
        all.insert(DOCK.to_string(), json!({ "groups": self.groups, "refraction": self.stage.refracting() }));
        settings::store(&all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(groups: &[Vec<String>]) -> Vec<Vec<&str>> {
        groups.iter().map(|group| group.iter().map(String::as_str).collect()).collect()
    }

    #[test]
    fn merging_builds_one_group_in_order() {
        let mut groups = Vec::new();
        merge(&mut groups, "clocks", "calendar");
        merge(&mut groups, "calendar", "markets");
        assert_eq!(ids(&groups), [["clocks", "calendar", "markets"]]);
    }

    #[test]
    fn merging_moves_an_island_out_of_its_old_group() {
        let mut groups = vec![vec!["a".to_string(), "b".to_string()], vec!["c".to_string(), "d".to_string()]];
        merge(&mut groups, "a", "c");
        assert_eq!(ids(&groups), [vec!["a", "b", "c"]]);
    }

    #[test]
    fn splitting_frees_every_member() {
        let mut groups = vec![vec!["a".to_string(), "b".to_string(), "c".to_string()]];
        split(&mut groups, "b");
        assert!(groups.is_empty());
        assert!(of(&groups, "a").is_none());
    }

    #[test]
    fn saved_groups_need_two_members() {
        let saved = json!({ "dock": { "groups": [["clocks", "markets"], ["calendar"]] } });
        assert_eq!(ids(&load(&saved)), [["clocks", "markets"]]);
    }
}
