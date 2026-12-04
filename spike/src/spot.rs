use serde_json::{json, Map, Value};

use crate::settings::DOCK;

#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    pub bar: String,
    pub from_end: bool,
    pub offset: f32,
}

impl Spot {
    pub fn wish(&self, bar: f32, length: f32, scale: f32) -> f32 {
        if self.from_end {
            return bar - self.offset * scale - length;
        }
        self.offset * scale
    }

    pub fn place(&self, bar: f32, length: f32, scale: f32) -> Place {
        Place { along: self.wish(bar, length, scale) + length / 2.0, end: self.from_end }
    }

    pub fn at(bar_id: &str, seat: Seat, bar: f32, scale: f32, end: bool) -> Spot {
        let mut offset = seat.along / scale;
        if end {
            offset = (bar - seat.end()) / scale;
        }
        Spot { bar: bar_id.to_string(), from_end: end, offset }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seat {
    pub along: f32,
    pub length: f32,
}

impl Seat {
    pub fn end(&self) -> f32 {
        self.along + self.length
    }

    pub fn centre(&self) -> f32 {
        self.along + self.length / 2.0
    }

    pub fn holds(&self, along: f32) -> bool {
        along >= self.along && along < self.end()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub along: f32,
    pub end: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub place: Option<Place>,
    pub new: bool,
    pub roomy: f32,
    pub full: f32,
    pub least: f32,
}

#[derive(Clone, Copy)]
enum Size {
    Roomy,
    Full,
    Least,
}

impl Want {
    fn length(&self, size: Size) -> f32 {
        match size {
            Size::Roomy => self.roomy,
            Size::Full => self.full,
            Size::Least => self.least,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Aim {
    Onto(usize),
    Slot(Place),
    Float,
}

type Home = Option<(usize, bool)>;

pub fn stretch(free: &[(f32, f32)], along: f32, reach: f32) -> Option<usize> {
    free.iter().position(|(start, end)| along >= start - reach && along <= end + reach)
}

pub fn nearest(free: &[(f32, f32)], along: f32) -> usize {
    let far = |at: &usize| (free[*at].0 - along).max(along - free[*at].1).max(0.0);
    (0..free.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

fn group(homes: &[Home], order: &[f32], k: usize, end: bool) -> Vec<usize> {
    let mut list: Vec<usize> = (0..homes.len()).filter(|&at| homes[at] == Some((k, end))).collect();
    list.sort_by(|a, b| order[*a].total_cmp(&order[*b]));
    list
}

fn extent(wants: &[Want], list: &[usize], size: Size, space: f32) -> f32 {
    if list.is_empty() {
        return 0.0;
    }
    list.iter().map(|&at| wants[at].length(size) + space).sum::<f32>() - space
}

fn fits(span: (f32, f32), wants: &[Want], starts: &[usize], ends: &[usize], size: Size, space: f32) -> bool {
    let mut used = extent(wants, starts, size, space) + extent(wants, ends, size, space);
    if !starts.is_empty() && !ends.is_empty() {
        used += space;
    }
    used <= span.1 - span.0 + 1e-3
}

fn land(free: &[(f32, f32)], wants: &[Want], homes: &mut [Home], order: &mut [f32], at: usize, space: f32) {
    let last = free.len() - 1;
    let usual = order[at];
    for k in std::iter::once(last).chain((0..last).rev()) {
        homes[at] = Some((k, true));
        order[at] = usual;
        if k != last {
            order[at] = f32::MIN;
        }
        if fits(free[k], wants, &group(homes, order, k, false), &group(homes, order, k, true), Size::Full, space) {
            return;
        }
    }
    homes[at] = Some((last, true));
    order[at] = usual;
}

fn refuge(free: &[(f32, f32)], from: usize, tried: &[usize]) -> Home {
    let far = |at: &usize| {
        if *at < from {
            return free[from].0 - free[*at].1;
        }
        free[*at].0 - free[from].1
    };
    let at = (0..free.len()).filter(|at| !tried.contains(at)).min_by(|a, b| far(a).total_cmp(&far(b)))?;
    Some((at, at < from))
}

// Seats every island in the free stretches of one taskbar. Each island belongs to a group that hugs one end of
// a stretch: the stretch around its place, or the nearest one. Groups pack from their end with one space between
// islands, in the order of their places. Islands nobody placed join the group against the tray, nearest the
// tray. One just arriving goes there only while every island in that stretch keeps its usual size; otherwise it
// takes the outer side of the group at the tray end of the nearest stretch where all keep theirs. A stretch shows
// its islands roomy when they all fit, at their usual size when that fits, and round otherwise; when even round
// ones overflow, the innermost moves to the nearest stretch it has not tried.
pub fn settle(free: &[(f32, f32)], wants: &[Want], space: f32) -> Vec<Option<Seat>> {
    let mut seats = vec![None; wants.len()];
    let Some(&(_, tray)) = free.last() else {
        return seats;
    };
    let last = free.len() - 1;
    let mut homes: Vec<Home> = wants
        .iter()
        .map(|want| match (want.place, want.new) {
            (Some(place), _) => Some((nearest(free, place.along), place.end)),
            (None, true) => None,
            (None, false) => Some((last, true)),
        })
        .collect();
    let mut order: Vec<f32> =
        wants.iter().enumerate().map(|(at, want)| want.place.map_or(tray + 1.0 + at as f32, |place| place.along)).collect();
    for at in 0..wants.len() {
        if homes[at].is_none() {
            land(free, wants, &mut homes, &mut order, at, space);
        }
    }
    let mut tried: Vec<Vec<usize>> = vec![Vec::new(); wants.len()];
    loop {
        let crowded = (0..free.len()).find_map(|k| {
            let starts = group(&homes, &order, k, false);
            let ends = group(&homes, &order, k, true);
            if fits(free[k], wants, &starts, &ends, Size::Least, space) {
                return None;
            }
            Some((k, starts, ends))
        });
        let Some((k, starts, ends)) = crowded else {
            break;
        };
        let Some(&victim) = ends.first().or(starts.last()) else {
            break;
        };
        tried[victim].push(k);
        homes[victim] = refuge(free, k, &tried[victim]);
    }
    for (k, &(start, end)) in free.iter().enumerate() {
        let starts = group(&homes, &order, k, false);
        let ends = group(&homes, &order, k, true);
        let sizes = [Size::Roomy, Size::Full, Size::Least];
        let size = sizes.into_iter().find(|size| fits((start, end), wants, &starts, &ends, *size, space)).unwrap_or(Size::Least);
        let mut along = start;
        for &at in &starts {
            let length = wants[at].length(size);
            seats[at] = Some(Seat { along, length });
            along += length + space;
        }
        let mut along = end;
        for &at in ends.iter().rev() {
            let length = wants[at].length(size);
            along -= length;
            seats[at] = Some(Seat { along, length });
            along -= space;
        }
    }
    seats
}

fn middle(seat: Seat, margin: f32) -> Seat {
    let edge = margin.min(seat.length / 4.0);
    Seat { along: seat.along + edge, length: seat.length - 2.0 * edge }
}

fn distance(others: &[(usize, Seat)], ends: &[bool], span: (f32, f32), hug: bool, pointer: f32) -> Option<f32> {
    let members: Vec<Seat> = others
        .iter()
        .filter(|(at, seat)| ends[*at] == hug && seat.centre() >= span.0 && seat.centre() <= span.1)
        .map(|(_, seat)| *seat)
        .collect();
    let low = members.iter().map(|seat| seat.along).reduce(f32::min)?;
    let high = members.iter().map(|seat| seat.end()).reduce(f32::max)?;
    Some((low - pointer).max(pointer - high).max(0.0))
}

// Where a dragged island would go, read from where the others rest. Over the middle of one it merges with it.
// Over the taskbar's own buttons it has nowhere to go and floats. In a free stretch it joins the group within
// reach of the pointer, or else the group at the nearer end of the stretch, in the order the pointer shows.
pub fn aim(free: &[(f32, f32)], seats: &[Option<Seat>], ends: &[bool], lifted: usize, pointer: f32, margin: f32, reach: f32) -> Aim {
    let others: Vec<(usize, Seat)> =
        seats.iter().enumerate().filter(|(at, _)| *at != lifted).filter_map(|(at, seat)| seat.map(|seat| (at, seat))).collect();
    if let Some((at, _)) = others.iter().find(|(_, seat)| middle(*seat, margin).holds(pointer)) {
        return Aim::Onto(*at);
    }
    let Some(k) = stretch(free, pointer, reach) else {
        return Aim::Float;
    };
    Aim::Slot(Place { along: pointer, end: side(free[k], seats, ends, lifted, pointer, reach) })
}

pub fn side(span: (f32, f32), seats: &[Option<Seat>], ends: &[bool], lifted: usize, pointer: f32, reach: f32) -> bool {
    let others: Vec<(usize, Seat)> =
        seats.iter().enumerate().filter(|(at, _)| *at != lifted).filter_map(|(at, seat)| seat.map(|seat| (at, seat))).collect();
    let to_start = distance(&others, ends, span, false, pointer).filter(|far| *far <= reach);
    let to_end = distance(&others, ends, span, true, pointer).filter(|far| *far <= reach);
    match (to_start, to_end) {
        (Some(start), Some(end)) => end < start,
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (None, None) => span.1 - pointer < pointer - span.0,
    }
}

pub fn member(widths: &[f32], fraction: f32) -> usize {
    let total: f32 = widths.iter().sum();
    if widths.is_empty() || total <= 0.0 {
        return 0;
    }
    let mut edge = 0.0;
    for (at, width) in widths.iter().enumerate() {
        edge += width / total;
        if fraction < edge {
            return at;
        }
    }
    widths.len() - 1
}

pub fn kept(whole: Seat, length: f32, pointer: f32) -> Seat {
    if pointer >= whole.centre() {
        return Seat { along: whole.along, length };
    }
    Seat { along: whole.end() - length, length }
}

pub fn beside(pointer: f32, length: f32, parent: Option<Seat>, inset: f32, space: f32) -> f32 {
    let middle = pointer - length / 2.0;
    let Some(parent) = parent else {
        return middle;
    };
    if pointer >= parent.centre() {
        return middle.max((parent.end() + space).min(pointer - inset));
    }
    middle.min((parent.along - space).max(pointer + inset) - length)
}

pub fn fitting(widths: &[f32], room: f32) -> usize {
    widths.iter().rposition(|width| *width <= room).map_or(1, |at| at + 1)
}

pub fn load(saved: &Value) -> Vec<(String, Spot)> {
    let Some(map) = saved[DOCK]["spots"].as_object() else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(key, value)| {
            let spot =
                Spot { bar: value["bar"].as_str()?.to_string(), from_end: value["end"].as_bool()?, offset: value["at"].as_f64()? as f32 };
            Some((key.clone(), spot))
        })
        .collect()
}

pub fn store(spots: &[(String, Spot)]) -> Value {
    let map: Map<String, Value> =
        spots.iter().map(|(key, spot)| (key.clone(), json!({ "bar": spot.bar, "end": spot.from_end, "at": spot.offset }))).collect();
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACE: f32 = 12.0;

    fn loose(full: f32) -> Want {
        Want { place: None, new: false, roomy: full, full, least: 40.0 }
    }

    fn arriving(full: f32) -> Want {
        Want { place: None, new: true, roomy: full, full, least: 40.0 }
    }

    fn placed(along: f32, end: bool, full: f32) -> Want {
        Want { place: Some(Place { along, end }), new: false, roomy: full, full, least: 40.0 }
    }

    fn at(seats: &[Option<Seat>]) -> Vec<(f32, f32)> {
        seats.iter().map(|seat| seat.map_or((-1.0, 0.0), |seat| (seat.along, seat.length))).collect()
    }

    fn row(seats: &[(f32, f32)]) -> Vec<Option<Seat>> {
        seats.iter().map(|&(along, length)| Some(Seat { along, length })).collect()
    }

    #[test]
    fn islands_nobody_placed_line_up_before_the_tray() {
        let seats = settle(&[(100.0, 400.0), (900.0, 1500.0)], &[loose(120.0), loose(80.0)], SPACE);
        assert_eq!(at(&seats), [(1288.0, 120.0), (1420.0, 80.0)]);
    }

    #[test]
    fn a_tight_row_goes_round_together_then_spills_into_the_stretch_before() {
        let free = [(100.0, 400.0), (900.0, 1040.0)];
        let seats = settle(&free, &[loose(120.0), loose(80.0)], SPACE);
        assert_eq!(at(&seats), [(948.0, 40.0), (1000.0, 40.0)]);
        let seats = settle(&free, &[loose(120.0), loose(80.0), loose(90.0)], SPACE);
        assert_eq!(at(&seats), [(280.0, 120.0), (948.0, 40.0), (1000.0, 40.0)], "the innermost moves to the end facing its stretch");
    }

    #[test]
    fn a_new_island_lands_where_every_island_keeps_its_size() {
        let free = [(100.0, 400.0), (900.0, 1040.0)];
        let seats = settle(&free, &[loose(120.0), arriving(80.0)], SPACE);
        assert_eq!(at(&seats), [(920.0, 120.0), (320.0, 80.0)], "no room by the tray, so the stretch before it");
        let seats = settle(&[(100.0, 400.0), (900.0, 1300.0)], &[loose(120.0), arriving(80.0)], SPACE);
        assert_eq!(at(&seats), [(1088.0, 120.0), (1220.0, 80.0)], "with room by the tray it goes there");
    }

    #[test]
    fn a_new_island_takes_the_outer_side_so_the_others_stay_put() {
        let free = [(100.0, 400.0), (900.0, 1040.0)];
        let seats = settle(&free, &[placed(350.0, true, 100.0), loose(120.0), arriving(80.0)], SPACE);
        assert_eq!(at(&seats), [(300.0, 100.0), (920.0, 120.0), (208.0, 80.0)]);
    }

    #[test]
    fn with_no_room_anywhere_a_new_island_joins_the_tray_and_all_go_round() {
        let free = [(100.0, 200.0), (900.0, 1040.0)];
        let seats = settle(&free, &[loose(120.0), arriving(150.0)], SPACE);
        assert_eq!(at(&seats), [(948.0, 40.0), (1000.0, 40.0)]);
    }

    #[test]
    fn a_placed_island_joins_the_end_of_its_stretch_and_never_the_buttons() {
        let free = [(100.0, 400.0), (900.0, 1500.0)];
        let seats = settle(&free, &[placed(500.0, true, 120.0)], SPACE);
        assert_eq!(at(&seats), [(280.0, 120.0)], "over the buttons it goes to the nearest stretch");
        let seats = settle(&free, &[placed(1000.0, false, 120.0)], SPACE);
        assert_eq!(at(&seats), [(900.0, 120.0)], "it hugs the start of the stretch");
        let seats = settle(&free, &[placed(1000.0, true, 120.0)], SPACE);
        assert_eq!(at(&seats), [(1380.0, 120.0)], "or its end");
    }

    #[test]
    fn islands_in_a_group_sit_side_by_side_in_the_order_of_their_places() {
        let free = [(900.0, 1500.0)];
        let wants = [placed(1100.0, false, 100.0), placed(1000.0, false, 120.0), loose(80.0)];
        assert_eq!(at(&settle(&free, &wants, SPACE)), [(1032.0, 100.0), (900.0, 120.0), (1420.0, 80.0)]);
        let wants = [placed(1300.0, true, 100.0), placed(1450.0, true, 80.0), loose(60.0)];
        assert_eq!(at(&settle(&free, &wants, SPACE)), [(1236.0, 100.0), (1348.0, 80.0), (1440.0, 60.0)], "new islands go nearest the tray");
    }

    #[test]
    fn a_busy_island_grows_only_when_its_whole_stretch_has_room() {
        let busy = Want { place: None, new: false, roomy: 150.0, full: 120.0, least: 40.0 };
        let wants = [busy, loose(100.0)];
        assert_eq!(at(&settle(&[(900.0, 1200.0)], &wants, SPACE)), [(938.0, 150.0), (1100.0, 100.0)]);
        assert_eq!(at(&settle(&[(900.0, 1150.0)], &wants, SPACE)), [(918.0, 120.0), (1050.0, 100.0)], "short of room, its usual size");
        assert_eq!(at(&settle(&[(900.0, 1000.0)], &wants, SPACE)), [(908.0, 40.0), (960.0, 40.0)], "shorter still, both go round");
    }

    #[test]
    fn groups_at_both_ends_of_a_stretch_keep_a_space_between_them() {
        let free = [(900.0, 1150.0)];
        let wants = [placed(950.0, false, 120.0), loose(100.0)];
        assert_eq!(at(&settle(&free, &wants, SPACE)), [(900.0, 120.0), (1050.0, 100.0)]);
        let free = [(900.0, 1120.0)];
        assert_eq!(at(&settle(&free, &wants, SPACE)), [(900.0, 40.0), (1080.0, 40.0)]);
    }

    #[test]
    fn an_island_with_no_room_at_all_is_left_out() {
        assert_eq!(settle(&[(0.0, 30.0)], &[loose(120.0)], SPACE), [None]);
        assert_eq!(settle(&[], &[placed(10.0, false, 50.0)], SPACE), [None]);
    }

    #[test]
    fn over_the_middle_of_an_island_the_dragged_one_merges() {
        let free = [(900.0, 1500.0)];
        let seats = row(&[(1000.0, 200.0), (1070.0, 60.0)]);
        assert_eq!(aim(&free, &seats, &[true, true], 1, 1100.0, 20.0, SPACE), Aim::Onto(0));
        let small = row(&[(1000.0, 40.0), (1000.0, 60.0)]);
        assert_eq!(aim(&free, &small, &[true, true], 1, 1020.0, 20.0, SPACE), Aim::Onto(0), "a round island keeps a middle to drop on");
        assert_eq!(
            aim(&free, &seats, &[true, true], 0, 1150.0, 20.0, SPACE),
            Aim::Slot(Place { along: 1150.0, end: false }),
            "not onto itself"
        );
    }

    #[test]
    fn over_the_taskbar_s_buttons_the_dragged_island_floats() {
        let free = [(100.0, 400.0), (900.0, 1500.0)];
        let seats = row(&[(1000.0, 100.0), (300.0, 60.0)]);
        assert_eq!(aim(&free, &seats, &[true, true], 1, 650.0, 20.0, SPACE), Aim::Float);
        assert_eq!(aim(&free, &seats, &[true, true], 1, 408.0, 20.0, SPACE), Aim::Slot(Place { along: 408.0, end: true }));
    }

    #[test]
    fn in_a_free_stretch_the_dragged_island_joins_the_group_near_it_or_the_nearer_end() {
        let free = [(900.0, 1500.0)];
        let seats = row(&[(900.0, 100.0), (1400.0, 100.0), (700.0, 60.0)]);
        let ends = [false, true, false];
        let aim_at = |pointer: f32| aim(&free, &seats, &ends, 2, pointer, 20.0, SPACE);
        assert_eq!(aim_at(1005.0), Aim::Slot(Place { along: 1005.0, end: false }), "beside the group at the start");
        assert_eq!(aim_at(1390.0), Aim::Slot(Place { along: 1390.0, end: true }), "beside the group at the end");
        assert_eq!(aim_at(1150.0), Aim::Slot(Place { along: 1150.0, end: false }), "away from both, the nearer end");
        assert_eq!(aim_at(1250.0), Aim::Slot(Place { along: 1250.0, end: true }));
    }

    #[test]
    fn a_dropped_island_opens_a_slot_where_the_pointer_is() {
        let free = [(900.0, 1500.0)];
        let wants = [placed(1450.0, true, 100.0), placed(1330.0, true, 100.0), placed(1400.0, true, 60.0)];
        assert_eq!(at(&settle(&free, &wants, SPACE)), [(1400.0, 100.0), (1216.0, 100.0), (1328.0, 60.0)]);
    }

    #[test]
    fn the_rest_of_a_merged_island_stays_on_the_side_away_from_the_pointer() {
        let whole = Seat { along: 200.0, length: 300.0 };
        assert_eq!(kept(whole, 120.0, 450.0), Seat { along: 200.0, length: 120.0 });
        assert_eq!(kept(whole, 120.0, 250.0), Seat { along: 380.0, length: 120.0 });
    }

    #[test]
    fn a_spot_keeps_the_end_its_island_hugs() {
        let seat = Seat { along: 3000.0, length: 200.0 };
        let spot = Spot::at("one", seat, 3840.0, 1.25, true);
        assert!(spot.from_end);
        assert_eq!(spot.offset, 512.0);
        assert_eq!(spot.wish(3840.0, 200.0, 1.25), 3000.0);
        assert_eq!(spot.place(3840.0, 200.0, 1.25), Place { along: 3100.0, end: true });
        let spot = Spot::at("one", Seat { along: 250.0, length: 100.0 }, 3840.0, 1.25, false);
        assert!(!spot.from_end);
        assert_eq!(spot.place(1920.0, 100.0, 1.25), Place { along: 300.0, end: false });
    }

    #[test]
    fn an_island_pulled_out_lands_clear_of_its_parent_with_the_pointer_still_on_it() {
        let parent = Some(Seat { along: 200.0, length: 300.0 });
        assert_eq!(beside(560.0, 200.0, parent, 20.0, SPACE), 512.0, "it sits just past its parent");
        assert_eq!(beside(505.0, 200.0, parent, 20.0, SPACE), 485.0, "the pointer keeps hold of it");
        assert_eq!(beside(700.0, 200.0, parent, 20.0, SPACE), 600.0, "far enough away it hangs from its middle");
        assert_eq!(beside(150.0, 200.0, parent, 20.0, SPACE), -12.0, "the same on the other side");
        assert_eq!(beside(560.0, 200.0, None, 20.0, SPACE), 460.0);
    }

    #[test]
    fn the_pointer_picks_the_member_inside_a_merged_island() {
        assert_eq!(member(&[100.0, 50.0, 50.0], 0.2), 0);
        assert_eq!(member(&[100.0, 50.0, 50.0], 0.6), 1);
        assert_eq!(member(&[100.0, 50.0, 50.0], 0.99), 2);
        assert_eq!(member(&[], 0.5), 0);
    }

    #[test]
    fn a_narrow_island_shows_the_parts_that_fit() {
        let widths = [40.0, 90.0, 150.0, 210.0];
        assert_eq!(fitting(&widths, 500.0), 4);
        assert_eq!(fitting(&widths, 160.0), 3);
        assert_eq!(fitting(&widths, 40.0), 1);
        assert_eq!(fitting(&widths, 10.0), 1);
    }

    #[test]
    fn spots_survive_a_save_and_old_widths_are_ignored() {
        let spots = vec![("clocks".to_string(), Spot { bar: "\\\\.\\DISPLAY1".into(), from_end: true, offset: 40.5 })];
        let saved = json!({ "dock": { "spots": store(&spots) } });
        assert_eq!(load(&saved), spots);
        let old = json!({ "dock": { "spots": { "clocks": { "bar": "\\\\.\\DISPLAY1", "end": true, "at": 40.5, "width": 300.0 } } } });
        assert_eq!(load(&old), spots);
        assert!(load(&Value::Null).is_empty());
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn stretches() -> impl Strategy<Value = Vec<(f32, f32)>> {
            prop::collection::vec((20.0f32..=300.0, 40.0f32..=1200.0), 1..=4).prop_map(|parts| {
                let mut out = Vec::with_capacity(parts.len());
                let mut cursor = 0.0f32;
                for (gap, len) in parts {
                    let start = cursor + gap;
                    let end = start + len;
                    out.push((start, end));
                    cursor = end;
                }
                out
            })
        }

        fn want() -> impl Strategy<Value = Want> {
            (proptest::option::of((0.0f32..=2500.0, any::<bool>())), any::<bool>(), 40.0f32..=220.0, 0.0f32..=80.0).prop_map(
                |(place, new, full, extra)| Want {
                    place: place.map(|(along, end)| Place { along, end }),
                    new,
                    roomy: full + extra,
                    full,
                    least: 40.0,
                },
            )
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn settle_never_overlaps_or_leaves_free_stretches(
                free in stretches(),
                wants in prop::collection::vec(want(), 1..=6),
            ) {
                let seats = settle(&free, &wants, SPACE);
                prop_assert_eq!(seats.len(), wants.len());
                let mut placed: Vec<Seat> = Vec::new();
                for (seat, want) in seats.iter().zip(&wants) {
                    if let Some(seat) = *seat {
                        prop_assert!(seat.length >= want.least - 1e-2);
                        prop_assert!(
                            free.iter().any(|&(s, e)| seat.along >= s - 1e-2 && seat.end() <= e + 1e-2),
                            "seat {seat:?} outside free stretches {free:?}"
                        );
                        placed.push(seat);
                    }
                }
                placed.sort_by(|a, b| a.along.total_cmp(&b.along));
                for pair in placed.windows(2) {
                    prop_assert!(pair[0].end() <= pair[1].along + 1e-2, "overlap: {pair:?}");
                }
            }

            #[test]
            fn growing_a_placed_marble_s_text_never_swaps_neighbours(
                end in any::<bool>(),
                offsets in prop::collection::btree_set(100u32..=1800, 2..=4),
                before in prop::collection::vec(40.0f32..=260.0, 4),
                after in prop::collection::vec(40.0f32..=260.0, 4),
            ) {
                let free = [(0.0, 2000.0)];
                let capsule = 40.0;
                let places: Vec<Place> = offsets
                    .into_iter()
                    .map(|off| Spot { bar: "b".into(), from_end: end, offset: off as f32 }.place(2000.0, capsule, 1.0))
                    .collect();
                let make_wants = |widths: &[f32]| -> Vec<Want> {
                    places
                        .iter()
                        .zip(widths)
                        .map(|(&p, &w)| Want { place: Some(p), new: false, roomy: w, full: w, least: capsule })
                        .collect()
                };
                let order = |seats: Vec<Option<Seat>>| -> Vec<usize> {
                    let mut indexed: Vec<(usize, f32)> =
                        seats.into_iter().enumerate().filter_map(|(i, s)| Some((i, s?.along))).collect();
                    indexed.sort_by(|a, b| a.1.total_cmp(&b.1));
                    indexed.into_iter().map(|(i, _)| i).collect()
                };
                let first = order(settle(&free, &make_wants(&before), SPACE));
                let second = order(settle(&free, &make_wants(&after), SPACE));
                prop_assert_eq!(first.len(), places.len());
                prop_assert_eq!(first, second);
            }
        }
    }
}
