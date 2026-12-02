use serde_json::{json, Map, Value};

use crate::settings::DOCK;

const SNAP: f32 = 6.0;
const EDGE: f32 = 8.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    pub bar: String,
    pub from_end: bool,
    pub offset: f32,
    pub width: Option<f32>,
}

impl Spot {
    pub fn wish(&self, bar: f32, length: f32, scale: f32) -> f32 {
        if self.from_end {
            return bar - self.offset * scale - length;
        }
        self.offset * scale
    }

    pub fn at(bar_id: &str, seat: Seat, bar: f32, scale: f32, width: Option<f32>) -> Spot {
        let from_end = seat.along + seat.length / 2.0 > bar / 2.0;
        let mut offset = seat.along / scale;
        if from_end {
            offset = (bar - seat.along - seat.length) / scale;
        }
        Spot { bar: bar_id.to_string(), from_end, offset, width }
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

#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub wish: Option<f32>,
    pub full: f32,
    pub least: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grip {
    Start,
    Body,
    End,
}

#[derive(Clone, Copy)]
struct Open {
    start: f32,
    end: f32,
    last: bool,
}

fn opened(free: &[(f32, f32)]) -> Vec<Open> {
    let count = free.len();
    free.iter().enumerate().map(|(at, &(start, end))| Open { start, end, last: at + 1 == count }).collect()
}

fn take(open: &mut Vec<Open>, wish: f32, length: f32, space: f32, last_only: bool) -> Option<Seat> {
    let mut best: Option<(usize, f32, f32)> = None;
    for (at, slot) in open.iter().enumerate() {
        if last_only && !slot.last {
            continue;
        }
        if slot.end - slot.start < length {
            continue;
        }
        let along = wish.clamp(slot.start, slot.end - length);
        let far = (along - wish).abs();
        if best.is_some_and(|(_, _, nearest)| nearest <= far) {
            continue;
        }
        best = Some((at, along, far));
    }
    let (at, along, _) = best?;
    let slot = open.remove(at);
    let before = Open { end: along - space, ..slot };
    let after = Open { start: along + length + space, ..slot };
    if after.end > after.start {
        open.insert(at, after);
    }
    if before.end > before.start {
        open.insert(at, before);
    }
    Some(Seat { along, length })
}

fn seat(open: &mut Vec<Open>, want: &Want, wish: f32, space: f32) -> Option<Seat> {
    take(open, wish, want.full, space, false).or_else(|| take(open, wish, want.least, space, false))
}

fn far(open: &[Open]) -> f32 {
    open.iter().map(|slot| slot.end).fold(f32::MIN, f32::max)
}

fn flows(open: &[Open], wants: &[&Want], space: f32) -> bool {
    let mut open = open.to_vec();
    wants.iter().rev().all(|want| {
        let end = far(&open);
        take(&mut open, end, want.full, space, true).is_some()
    })
}

fn carve(open: Vec<Open>, low: f32, high: f32) -> Vec<Open> {
    open.into_iter()
        .flat_map(|slot| {
            let before = Open { end: slot.end.min(low), ..slot };
            let after = Open { start: slot.start.max(high), ..slot };
            [before, after]
        })
        .filter(|slot| slot.end > slot.start)
        .collect()
}

// Seats every island in the free stretches of one taskbar. Islands the user placed go nearest their wish, in
// order; the rest line up from the end of the last stretch, as the row always did. The lifted one is being
// dragged: it only avoids the taskbar's own buttons, so it can pass over another island to merge with it.
// The hollow is where the lifted island was picked up: the others keep out of it until the drop.
pub fn settle(
    free: &[(f32, f32)],
    wants: &[Want],
    space: f32,
    lifted: Option<usize>,
    hollow: Option<(f32, f32)>,
) -> Vec<Option<Seat>> {
    let mut seats = vec![None; wants.len()];
    let mut open = opened(free);
    if let Some((low, high)) = hollow {
        open = carve(open, low, high);
    }
    for (at, want) in wants.iter().enumerate() {
        let Some(wish) = want.wish else {
            continue;
        };
        if lifted == Some(at) {
            seats[at] = seat(&mut opened(free), want, wish, space);
            continue;
        }
        seats[at] = seat(&mut open, want, wish, space);
    }
    let loose: Vec<usize> = (0..wants.len()).filter(|&at| wants[at].wish.is_none()).collect();
    let row: Vec<&Want> = loose.iter().map(|&at| &wants[at]).collect();
    let wide = flows(&open, &row, space);
    for &at in loose.iter().rev() {
        let want = &wants[at];
        let mut length = want.least;
        if wide {
            length = want.full;
        }
        let end = far(&open);
        seats[at] = take(&mut open, end, length, space, true)
            .or_else(|| take(&mut open, end, want.least, space, true))
            .or_else(|| seat(&mut open, want, end, space));
    }
    seats
}

pub fn land(free: &[(f32, f32)], others: &[Seat], want: &Want, wish: f32, space: f32) -> Option<Seat> {
    let mut open = opened(free);
    for other in others {
        open = carve(open, other.along - space, other.end() + space);
    }
    seat(&mut open, want, wish, space)
}

pub fn room(free: &[(f32, f32)], others: &[Seat], seat: Seat, space: f32) -> (f32, f32) {
    let within = free.iter().find(|(start, end)| seat.centre() >= *start && seat.centre() <= *end);
    let (mut low, mut high) = within.copied().unwrap_or((seat.along, seat.end()));
    for other in others {
        if other.end() <= seat.along {
            low = low.max(other.end() + space);
        }
        if other.along >= seat.end() {
            high = high.min(other.along - space);
        }
    }
    (low.min(seat.along), high.max(seat.end()))
}

pub fn grip(seat: Seat, along: f32, scale: f32, sizable: bool) -> Grip {
    if !sizable {
        return Grip::Body;
    }
    let edge = (EDGE * scale).min(seat.length / 4.0);
    if along < seat.along + edge {
        return Grip::Start;
    }
    if along >= seat.end() - edge {
        return Grip::End;
    }
    Grip::Body
}

pub fn stretch(seat: Seat, grip: Grip, along: f32, least: f32, room: (f32, f32)) -> Seat {
    match grip {
        Grip::Body => seat,
        Grip::End => {
            let end = along.clamp(seat.along + least, room.1.max(seat.along + least));
            Seat { along: seat.along, length: end - seat.along }
        }
        Grip::Start => {
            let start = along.clamp(room.0.min(seat.end() - least), seat.end() - least);
            Seat { along: start, length: seat.end() - start }
        }
    }
}

pub fn chosen(length: f32, natural: f32, scale: f32) -> Option<f32> {
    if (length - natural).abs() <= SNAP * scale {
        return None;
    }
    Some(length / scale)
}

pub fn joined(widths: [Option<f32>; 2], lengths: [f32; 2]) -> Option<f32> {
    if widths[0].is_none() && widths[1].is_none() {
        return None;
    }
    Some(widths[0].unwrap_or(lengths[0]) + widths[1].unwrap_or(lengths[1]))
}

fn middle(seat: Seat, margin: f32) -> Seat {
    let edge = margin.min(seat.length / 4.0);
    Seat { along: seat.along + edge, length: seat.length - 2.0 * edge }
}

// Fits the dragged island in among the others, which rest where settle left them. Pointing at the middle of
// one picks it to merge with and nothing moves. Anywhere else the dragged island docks beside its neighbours,
// and only when it has no room there do they step aside. The middle is measured where an island rests, not
// where it stepped aside to, so it can still be reached.
pub fn make_way(
    free: &[(f32, f32)],
    seats: &mut [Option<Seat>],
    lifted: usize,
    pointer: f32,
    margin: f32,
    space: f32,
) -> Option<usize> {
    let others = || seats.iter().enumerate().filter(|(at, _)| *at != lifted).filter_map(|(at, seat)| seat.map(|seat| (at, seat)));
    if let Some((at, _)) = others().find(|(_, seat)| middle(*seat, margin).holds(pointer)) {
        return Some(at);
    }
    let held = seats[lifted]?;
    let &(start, end) = free.iter().find(|(start, end)| *start - 0.5 <= held.along && held.end() <= *end + 0.5)?;
    let inside: Vec<(usize, Seat)> = others().filter(|(_, seat)| seat.along >= start && seat.end() <= end).collect();
    let (mut before, mut after): (Vec<_>, Vec<_>) = inside.into_iter().partition(|(_, seat)| seat.centre() <= pointer);
    before.sort_by(|a, b| b.1.along.total_cmp(&a.1.along));
    after.sort_by(|a, b| a.1.along.total_cmp(&b.1.along));
    let mut low = before.first().map_or(start, |(_, seat)| seat.end() + space);
    let mut high = after.first().map_or(end, |(_, seat)| seat.along - space) - held.length;
    if low > high {
        low = start + before.iter().map(|(_, seat)| seat.length + space).sum::<f32>();
        high = end - held.length - after.iter().map(|(_, seat)| seat.length + space).sum::<f32>();
    }
    if low > high {
        return None;
    }
    let along = held.along.clamp(low, high);
    let mut limit = along - space;
    for (at, seat) in before {
        let pushed = seat.along.min(limit - seat.length);
        seats[at] = Some(Seat { along: pushed, ..seat });
        limit = pushed - space;
    }
    let mut limit = along + held.length + space;
    for (at, seat) in after {
        let pushed = seat.along.max(limit);
        seats[at] = Some(Seat { along: pushed, ..seat });
        limit = pushed + seat.length + space;
    }
    seats[lifted] = Some(Seat { along, ..held });
    None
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
            let spot = Spot {
                bar: value["bar"].as_str()?.to_string(),
                from_end: value["end"].as_bool()?,
                offset: value["at"].as_f64()? as f32,
                width: value["width"].as_f64().map(|width| width as f32),
            };
            Some((key.clone(), spot))
        })
        .collect()
}

pub fn store(spots: &[(String, Spot)]) -> Value {
    let map: Map<String, Value> = spots
        .iter()
        .map(|(key, spot)| {
            (key.clone(), json!({ "bar": spot.bar, "end": spot.from_end, "at": spot.offset, "width": spot.width }))
        })
        .collect();
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACE: f32 = 12.0;

    fn loose(full: f32) -> Want {
        Want { wish: None, full, least: 40.0 }
    }

    fn placed(wish: f32, full: f32) -> Want {
        Want { wish: Some(wish), full, least: 40.0 }
    }

    fn at(seats: &[Option<Seat>]) -> Vec<(f32, f32)> {
        seats.iter().map(|seat| seat.map_or((-1.0, 0.0), |seat| (seat.along, seat.length))).collect()
    }

    #[test]
    fn islands_nobody_placed_line_up_before_the_tray() {
        let seats = settle(&[(100.0, 400.0), (900.0, 1500.0)], &[loose(120.0), loose(80.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(1288.0, 120.0), (1420.0, 80.0)]);
    }

    #[test]
    fn a_tight_row_goes_round_together_then_spills_into_the_gap_before() {
        let free = [(100.0, 400.0), (900.0, 1040.0)];
        let seats = settle(&free, &[loose(120.0), loose(80.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(948.0, 40.0), (1000.0, 40.0)]);
        let seats = settle(&free, &[loose(120.0), loose(80.0), loose(90.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(280.0, 120.0), (948.0, 40.0), (1000.0, 40.0)]);
    }

    #[test]
    fn a_placed_island_stays_off_the_taskbar_s_own_buttons() {
        let free = [(100.0, 400.0), (900.0, 1500.0)];
        let seats = settle(&free, &[placed(500.0, 120.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(280.0, 120.0)], "the nearest free stretch is the one before the buttons");
        let seats = settle(&free, &[placed(800.0, 120.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(900.0, 120.0)]);
        let seats = settle(&free, &[placed(1000.0, 120.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(1000.0, 120.0)], "free space is taken as asked");
    }

    #[test]
    fn placed_islands_keep_their_distance_and_the_row_flows_around_them() {
        let free = [(900.0, 1500.0)];
        let seats = settle(&free, &[placed(1000.0, 120.0), placed(1050.0, 100.0), loose(80.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(1000.0, 120.0), (1132.0, 100.0), (1420.0, 80.0)]);
        let seats = settle(&free, &[placed(1400.0, 100.0), loose(80.0)], SPACE, None, None);
        assert_eq!(at(&seats), [(1400.0, 100.0), (1308.0, 80.0)]);
    }

    #[test]
    fn a_dragged_island_passes_over_others_but_never_over_buttons() {
        let free = [(100.0, 400.0), (900.0, 1500.0)];
        let wants = [placed(1000.0, 120.0), placed(1040.0, 100.0)];
        let seats = settle(&free, &wants, SPACE, Some(1), None);
        assert_eq!(at(&seats), [(1000.0, 120.0), (1040.0, 100.0)]);
        let seats = settle(&free, &[placed(1000.0, 120.0), placed(700.0, 100.0)], SPACE, Some(1), None);
        assert_eq!(at(&seats)[1], (900.0, 100.0));
    }

    #[test]
    fn the_row_keeps_out_of_the_place_a_lifted_island_left() {
        let free = [(900.0, 1500.0)];
        let wants = [loose(120.0), loose(100.0), placed(1300.0, 200.0)];
        let seats = settle(&free, &wants, SPACE, Some(2), None);
        assert_eq!(at(&seats), [(1268.0, 120.0), (1400.0, 100.0), (1300.0, 200.0)], "left alone the row sits under it");
        let seats = settle(&free, &wants, SPACE, Some(2), Some((1288.0, 1512.0)));
        assert_eq!(at(&seats), [(1056.0, 120.0), (1188.0, 100.0), (1300.0, 200.0)]);
        let pinned = [placed(1400.0, 100.0), placed(1300.0, 200.0)];
        let seats = settle(&free, &pinned, SPACE, Some(1), Some((1288.0, 1512.0)));
        assert_eq!(at(&seats), [(1188.0, 100.0), (1300.0, 200.0)], "an island the user placed steps aside too");
    }

    #[test]
    fn the_rest_of_a_merged_island_stays_on_the_side_away_from_the_pointer() {
        let whole = Seat { along: 200.0, length: 300.0 };
        assert_eq!(kept(whole, 120.0, 450.0), Seat { along: 200.0, length: 120.0 });
        assert_eq!(kept(whole, 120.0, 250.0), Seat { along: 380.0, length: 120.0 });
    }

    fn row(seats: &[(f32, f32)]) -> Vec<Option<Seat>> {
        seats.iter().map(|&(along, length)| Some(Seat { along, length })).collect()
    }

    #[test]
    fn pointing_at_the_middle_of_an_island_merges_and_at_its_ends_docks_beside_it() {
        let free = [(900.0, 1500.0)];
        let mut seats = row(&[(1000.0, 200.0), (1070.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 1, 1100.0, 20.0, SPACE), Some(0));
        assert_eq!(at(&seats), [(1000.0, 200.0), (1070.0, 60.0)], "over the middle nothing moves");
        let mut seats = row(&[(1000.0, 200.0), (1160.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 1, 1190.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(1000.0, 200.0), (1212.0, 60.0)], "at the right end it waits after it");
        let mut seats = row(&[(1000.0, 200.0), (980.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 1, 1010.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(1000.0, 200.0), (928.0, 60.0)], "at the left end it waits before it");
        let mut small = row(&[(1000.0, 40.0), (1000.0, 60.0)]);
        assert_eq!(make_way(&free, &mut small, 1, 1020.0, 20.0, SPACE), Some(0), "a round island keeps a middle to drop on");
    }

    #[test]
    fn an_island_with_no_room_beside_it_makes_its_neighbours_step_aside() {
        let free = [(900.0, 1500.0)];
        let mut seats = row(&[(900.0, 300.0), (900.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 1, 880.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(972.0, 300.0), (900.0, 60.0)], "the first island moves right to let it in before");
        let mut seats = row(&[(900.0, 100.0), (1040.0, 100.0), (1150.0, 100.0), (990.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 3, 1020.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(900.0, 100.0), (1084.0, 100.0), (1196.0, 100.0), (1012.0, 60.0)], "the ones after it shuffle along");
        let mut seats = row(&[(1300.0, 100.0), (1412.0, 88.0), (1380.0, 60.0)]);
        assert_eq!(make_way(&free, &mut seats, 2, 1405.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(1228.0, 100.0), (1412.0, 88.0), (1340.0, 60.0)], "against the tray the ones before it move instead");
        let tight = [(900.0, 1000.0)];
        let mut seats = row(&[(900.0, 100.0), (900.0, 60.0)]);
        assert_eq!(make_way(&tight, &mut seats, 1, 880.0, 20.0, SPACE), None);
        assert_eq!(at(&seats), [(900.0, 100.0), (900.0, 60.0)], "with no room for both nothing moves");
    }

    #[test]
    fn a_dropped_island_gives_way_to_the_ones_already_there() {
        let free = [(900.0, 1500.0)];
        let others = [Seat { along: 1000.0, length: 120.0 }];
        let seat = land(&free, &others, &placed(0.0, 100.0), 1090.0, SPACE).unwrap();
        assert_eq!((seat.along, seat.length), (1132.0, 100.0));
        let seat = land(&free, &others, &placed(0.0, 100.0), 960.0, SPACE).unwrap();
        assert_eq!((seat.along, seat.length), (1132.0, 100.0), "88 px before it are too few: it lands after");
        let seat = land(&[(900.0, 1160.0)], &others, &placed(0.0, 100.0), 960.0, SPACE).unwrap();
        assert_eq!((seat.along, seat.length), (948.0, 40.0), "with no room for its width anywhere, it goes round");
    }

    #[test]
    fn an_island_with_no_room_at_all_is_left_out() {
        let seats = settle(&[(0.0, 30.0)], &[loose(120.0)], SPACE, None, None);
        assert_eq!(seats, [None]);
        assert_eq!(settle(&[], &[placed(10.0, 50.0)], SPACE, None, None), [None]);
    }

    #[test]
    fn a_spot_is_kept_from_the_nearer_end_of_the_taskbar() {
        let seat = Seat { along: 3000.0, length: 200.0 };
        let spot = Spot::at("one", seat, 3840.0, 1.25, None);
        assert!(spot.from_end);
        assert_eq!(spot.offset, 512.0);
        assert_eq!(spot.wish(3840.0, 200.0, 1.25), 3000.0);
        assert_eq!(spot.wish(3840.0, 300.0, 1.25), 2900.0, "a wider island grows away from the tray");
        let spot = Spot::at("one", Seat { along: 250.0, length: 100.0 }, 3840.0, 1.25, Some(80.0));
        assert!(!spot.from_end);
        assert_eq!(spot.wish(1920.0, 100.0, 1.25), 250.0);
    }

    #[test]
    fn the_ends_of_an_island_resize_it_and_the_middle_moves_it() {
        let seat = Seat { along: 100.0, length: 200.0 };
        assert_eq!(grip(seat, 104.0, 1.0, true), Grip::Start);
        assert_eq!(grip(seat, 200.0, 1.0, true), Grip::Body);
        assert_eq!(grip(seat, 296.0, 1.0, true), Grip::End);
        assert_eq!(grip(seat, 104.0, 1.0, false), Grip::Body, "an island on a side taskbar only moves");
        let round = Seat { along: 100.0, length: 40.0 };
        assert_eq!(grip(round, 120.0, 1.25, true), Grip::Body, "a round island keeps a middle to drag");
    }

    #[test]
    fn stretching_stops_at_the_neighbours_and_at_the_round_size() {
        let seat = Seat { along: 100.0, length: 200.0 };
        let room = (40.0, 420.0);
        assert_eq!(stretch(seat, Grip::End, 380.0, 40.0, room), Seat { along: 100.0, length: 280.0 });
        assert_eq!(stretch(seat, Grip::End, 900.0, 40.0, room), Seat { along: 100.0, length: 320.0 });
        assert_eq!(stretch(seat, Grip::End, 0.0, 40.0, room), Seat { along: 100.0, length: 40.0 });
        assert_eq!(stretch(seat, Grip::Start, 60.0, 40.0, room), Seat { along: 60.0, length: 240.0 });
        assert_eq!(stretch(seat, Grip::Start, -50.0, 40.0, room), Seat { along: 40.0, length: 260.0 });
        assert_eq!(stretch(seat, Grip::Start, 900.0, 40.0, room), Seat { along: 260.0, length: 40.0 });
    }

    #[test]
    fn room_to_stretch_ends_at_the_next_island_or_button() {
        let free = [(50.0, 800.0)];
        let others = [Seat { along: 60.0, length: 20.0 }, Seat { along: 500.0, length: 100.0 }];
        let seat = Seat { along: 200.0, length: 100.0 };
        assert_eq!(room(&free, &others, seat, SPACE), (92.0, 488.0));
        assert_eq!(room(&free, &[], seat, SPACE), (50.0, 800.0));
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
    fn merged_islands_add_their_widths_once_one_was_sized_by_hand() {
        assert_eq!(joined([None, None], [150.0, 200.0]), None, "two that fit their text still fit their text");
        assert_eq!(joined([Some(400.0), None], [400.0, 200.0]), Some(600.0));
        assert_eq!(joined([None, Some(90.0)], [150.0, 90.0]), Some(240.0));
        assert_eq!(joined([Some(400.0), Some(90.0)], [380.0, 90.0]), Some(490.0), "a squeezed island still counts as asked");
    }

    #[test]
    fn a_width_near_the_natural_one_goes_back_to_automatic() {
        assert_eq!(chosen(204.0, 200.0, 1.25), None);
        assert_eq!(chosen(250.0, 200.0, 1.25), Some(200.0));
    }

    #[test]
    fn the_pointer_picks_the_island_under_it_and_the_member_inside_it() {
        let free = [(0.0, 400.0)];
        let mut seats = [Some(Seat { along: 100.0, length: 100.0 }), Some(Seat { along: 150.0, length: 80.0 })];
        assert_eq!(make_way(&free, &mut seats, 1, 150.0, 20.0, SPACE), Some(0));
        assert_eq!(make_way(&free, &mut seats, 1, 220.0, 20.0, SPACE), None, "it is not over itself");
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
    fn spots_survive_a_save() {
        let spots = vec![("clocks".to_string(), Spot { bar: "\\\\.\\DISPLAY1".into(), from_end: true, offset: 40.5, width: Some(180.0) })];
        let saved = json!({ "dock": { "spots": store(&spots) } });
        assert_eq!(load(&saved), spots);
        assert!(load(&Value::Null).is_empty());
    }
}
