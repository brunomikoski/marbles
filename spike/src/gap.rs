use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId,
    UIA_TextControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, WM_APP};

pub const SCAN_MSG: u32 = WM_APP + 10;
const TIMEOUT_MS: u32 = 1000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gap {
    pub start: i32,
    pub end: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reading {
    Same,
    Sliding,
    Moved,
    Forced,
}

// The taskbar's buttons slide and spring for up to 700 ms after the event that announces a change, so a reading
// counts only once the next one agrees with it, or once there is no time left to wait.
pub fn settle(free: &mut Vec<Gap>, seen: &mut Vec<Gap>, gaps: Vec<Gap>, last: bool) -> Reading {
    let agreed = gaps == *seen;
    let forced = !agreed && last;
    *seen = gaps;
    if !agreed && !forced {
        return Reading::Sliding;
    }
    if seen == free {
        return Reading::Same;
    }
    free.clone_from(seen);
    if forced {
        return Reading::Forced;
    }
    Reading::Moved
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ask {
    pub taskbar: isize,
    pub span: (i32, i32),
    pub horizontal: bool,
    pub min_len: i32,
}

pub struct Found {
    pub taskbar: isize,
    pub gaps: Result<Vec<Gap>>,
    pub took: Duration,
}

// UI Automation waits on Explorer, so the taskbar is read on a thread of its own and the window only hears the answer.
pub struct Scanner {
    asks: Sender<Ask>,
    found: Receiver<Found>,
}

impl Scanner {
    pub fn start(window: HWND, message: u32) -> Scanner {
        let (asks, waiting) = mpsc::channel();
        let (answer, found) = mpsc::channel();
        let window = window.0 as isize;
        std::thread::spawn(move || serve(&waiting, &answer, window, message));
        Scanner { asks, found }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.asks.send(ask);
    }

    pub fn found(&self) -> Vec<Found> {
        self.found.try_iter().collect()
    }
}

fn serve(waiting: &Receiver<Ask>, answer: &Sender<Found>, window: isize, message: u32) {
    let reader = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().and_then(|()| Reader::new());
    while let Ok(first) = waiting.recv() {
        for ask in latest(std::iter::once(first).chain(waiting.try_iter())) {
            let started = Instant::now();
            let gaps = match &reader {
                Ok(reader) => reader.gaps(ask),
                Err(error) => Err(error.clone()),
            };
            if answer.send(Found { taskbar: ask.taskbar, gaps, took: started.elapsed() }).is_err() {
                return;
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn latest(asks: impl IntoIterator<Item = Ask>) -> Vec<Ask> {
    let mut kept: Vec<Ask> = Vec::new();
    for ask in asks {
        kept.retain(|old| old.taskbar != ask.taskbar);
        kept.push(ask);
    }
    kept
}

struct Reader {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    any: IUIAutomationCondition,
}

impl Reader {
    fn new() -> Result<Reader> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // A busy Explorer otherwise holds a reading for UI Automation's default 20 s, long after the taskbar moved on.
            let timed = uia.cast::<IUIAutomation2>()?;
            timed.SetConnectionTimeout(TIMEOUT_MS)?;
            timed.SetTransactionTimeout(TIMEOUT_MS)?;
            let cache = uia.CreateCacheRequest()?;
            cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
            cache.AddProperty(UIA_ControlTypePropertyId)?;
            let any = uia.CreateTrueCondition()?;
            Ok(Reader { uia, cache, any })
        }
    }

    fn gaps(&self, ask: Ask) -> Result<Vec<Gap>> {
        let (start, end) = ask.span;
        let occupied = self.occupied(HWND(ask.taskbar as _), ask.horizontal, end - start)?;
        let gaps = between(&occupied, ask.span, ask.min_len);
        Ok(gaps.into_iter().map(|gap| Gap { start: gap.start - start, end: gap.end - start }).collect())
    }

    fn occupied(&self, taskbar: HWND, horizontal: bool, length: i32) -> Result<Vec<(i32, i32)>> {
        let kinds = [UIA_ButtonControlTypeId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId, UIA_TextControlTypeId];
        let max_len = length * 2 / 5;
        let mut spans = Vec::new();
        unsafe {
            let root = self.uia.ElementFromHandle(content(taskbar))?;
            let all = root.FindAllBuildCache(TreeScope_Descendants, &self.any, &self.cache)?;
            for i in 0..all.Length()? {
                let Ok(element) = all.GetElement(i) else {
                    continue;
                };
                let Ok(r) = element.CachedBoundingRectangle() else {
                    continue;
                };
                let (start, end) = if horizontal { (r.left, r.right) } else { (r.top, r.bottom) };
                if end - start <= 0 || end - start > max_len {
                    continue;
                }
                let Ok(kind) = element.CachedControlType() else {
                    continue;
                };
                if !kinds.contains(&kind) {
                    continue;
                }
                spans.push((start, end));
            }
        }
        spans.sort();
        Ok(spans)
    }
}

fn between(occupied: &[(i32, i32)], span: (i32, i32), min_len: i32) -> Vec<Gap> {
    let (lo, hi) = span;
    let mut cursor = lo;
    let mut gaps = Vec::new();
    for &(start, end) in occupied {
        let (start, end) = (start.clamp(lo, hi), end.clamp(lo, hi));
        if start - cursor >= min_len {
            gaps.push(Gap { start: cursor, end: start });
        }
        cursor = cursor.max(end);
    }
    if hi - cursor >= min_len {
        gaps.push(Gap { start: cursor, end: hi });
    }
    gaps
}

// The taskbar's UI Automation children include every window it owns, the dock's own among them, and asking about
// those took most of each scan. Every button sits in the XAML content, where there is one.
fn content(taskbar: HWND) -> HWND {
    unsafe { FindWindowExW(Some(taskbar), None, w!("Windows.UI.Composition.DesktopWindowContentBridge"), None) }.unwrap_or(taskbar)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Room {
    Same,
    Shrank,
    Held,
    Grew,
}

// Islands leave space a button takes at once, but take space a button gives up only once it has stayed free for
// `hold`, so a button whose label keeps changing width does not slide the islands beside it back and forth.
pub fn room(room: &mut Vec<Gap>, free: &[Gap], freed: &mut Option<Instant>, now: Instant, hold: Duration) -> Room {
    if room.as_slice() == free {
        *freed = None;
        return Room::Same;
    }
    if !room.iter().all(|kept| free.iter().any(|gap| gap.start <= kept.start && kept.end <= gap.end)) {
        *freed = None;
        free.clone_into(room);
        return Room::Shrank;
    }
    let since = *freed.get_or_insert(now);
    if now.saturating_duration_since(since) < hold {
        return Room::Held;
    }
    *freed = None;
    free.clone_into(room);
    Room::Grew
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stretch_between_the_taskbar_s_buttons_is_free() {
        let buttons = [(0, 60), (60, 120), (900, 1400), (1380, 1500), (3500, 3840)];
        let gaps = between(&buttons, (0, 3840), 64);
        assert_eq!(gaps, [Gap { start: 120, end: 900 }, Gap { start: 1500, end: 3500 }]);
        assert_eq!(between(&[(100, 130)], (0, 200), 64), [Gap { start: 0, end: 100 }, Gap { start: 130, end: 200 }]);
        assert_eq!(between(&[(40, 180)], (0, 200), 64), []);
    }

    #[test]
    fn free_space_moves_only_once_the_sliding_buttons_come_to_rest() {
        let before = vec![Gap { start: 0, end: 1449 }, Gap { start: 2391, end: 3558 }];
        let sliding = vec![Gap { start: 0, end: 1477 }, Gap { start: 2336, end: 3558 }];
        let after = vec![Gap { start: 0, end: 1477 }, Gap { start: 2363, end: 3558 }];
        let (mut free, mut seen) = (before.clone(), before.clone());
        assert_eq!(settle(&mut free, &mut seen, before.clone(), false), Reading::Same);
        assert_eq!(settle(&mut free, &mut seen, sliding.clone(), false), Reading::Sliding);
        assert_eq!(settle(&mut free, &mut seen, after.clone(), false), Reading::Sliding);
        assert_eq!(free, before, "a reading taken mid-slide never seats a marble");
        assert_eq!(settle(&mut free, &mut seen, after.clone(), false), Reading::Moved);
        assert_eq!(free, after);
        assert_eq!(settle(&mut free, &mut seen, after.clone(), false), Reading::Same);
        assert_eq!(settle(&mut free, &mut seen, sliding.clone(), true), Reading::Forced, "out of time, the last reading counts");
        assert_eq!(free, sliding);
        assert_eq!(settle(&mut free, &mut seen, sliding.clone(), true), Reading::Same);
    }

    #[test]
    fn a_taskbar_asked_again_before_its_turn_is_read_once_as_last_asked() {
        let ask = |taskbar, min_len| Ask { taskbar, span: (0, 3840), horizontal: true, min_len };
        assert_eq!(latest([ask(1, 64), ask(2, 64), ask(1, 80), ask(1, 96)]), [ask(2, 64), ask(1, 96)]);
    }

    const HOLD: Duration = Duration::from_secs(4);

    #[test]
    fn islands_take_freed_space_only_once_it_has_stayed_free() {
        let wide = vec![Gap { start: 0, end: 1589 }, Gap { start: 2251, end: 3558 }];
        let narrow = vec![Gap { start: 0, end: 1562 }, Gap { start: 2278, end: 3558 }];
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let (mut used, mut freed) = (narrow.clone(), None);
        assert_eq!(room(&mut used, &wide, &mut freed, at(0), HOLD), Room::Held);
        assert_eq!(room(&mut used, &wide, &mut freed, at(3900), HOLD), Room::Held);
        assert_eq!(used, narrow);
        assert_eq!(room(&mut used, &wide, &mut freed, at(4000), HOLD), Room::Grew);
        assert_eq!(used, wide);
        assert_eq!(freed, None);
        assert_eq!(room(&mut used, &narrow, &mut freed, at(4100), HOLD), Room::Shrank, "space a button takes is left at once");
        assert_eq!(used, narrow);
    }

    #[test]
    fn a_label_that_blinks_faster_than_the_hold_never_moves_the_islands() {
        let wide = vec![Gap { start: 0, end: 1589 }, Gap { start: 2251, end: 3558 }];
        let narrow = vec![Gap { start: 0, end: 1562 }, Gap { start: 2278, end: 3558 }];
        let start = Instant::now();
        let (mut used, mut freed) = (narrow.clone(), None);
        for flip in 0..40u64 {
            let now = start + Duration::from_millis(flip * 3000);
            let free = if flip % 2 == 0 { &wide } else { &narrow };
            let moved = room(&mut used, free, &mut freed, now, HOLD);
            assert!(moved == Room::Held || moved == Room::Same, "flip {flip}: {moved:?}");
            assert_eq!(used, narrow);
        }
    }

    #[test]
    fn space_taken_anywhere_is_left_at_once_even_while_other_space_is_freed() {
        let before = vec![Gap { start: 0, end: 1000 }, Gap { start: 2000, end: 3000 }];
        let after = vec![Gap { start: 0, end: 1100 }, Gap { start: 2100, end: 3000 }];
        let (mut used, mut freed) = (before, Some(Instant::now()));
        assert_eq!(room(&mut used, &after, &mut freed, Instant::now(), HOLD), Room::Shrank);
        assert_eq!(used, after);
        assert_eq!(freed, None);
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn stretches() -> impl Strategy<Value = Vec<Gap>> {
            prop::collection::vec((0i32..=200, 1i32..=600), 0..=3).prop_map(|parts| {
                let mut cursor = 0;
                parts
                    .into_iter()
                    .map(|(gap, len)| {
                        let start = cursor + gap;
                        cursor = start + len;
                        Gap { start, end: cursor }
                    })
                    .collect()
            })
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]

            #[test]
            fn islands_never_use_space_the_taskbar_does_not_have_free(
                readings in prop::collection::vec((stretches(), 0u64..=6000), 1..=12),
            ) {
                let start = Instant::now();
                let (mut used, mut freed) = (Vec::new(), None);
                let mut now = start;
                for (free, step) in readings {
                    now += Duration::from_millis(step);
                    room(&mut used, &free, &mut freed, now, HOLD);
                    for kept in &used {
                        prop_assert!(free.iter().any(|gap| gap.start <= kept.start && kept.end <= gap.end), "{kept:?} outside {free:?}");
                    }
                }
            }
        }
    }
}
