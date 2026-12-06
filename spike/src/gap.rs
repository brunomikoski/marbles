use windows::core::{Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId,
    UIA_TextControlTypeId,
};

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
}

// The taskbar's buttons slide and spring for up to 700 ms after the event that announces a change, so a reading
// counts only once the next one agrees with it, or once there is no time left to wait.
pub fn settle(free: &mut Vec<Gap>, seen: &mut Vec<Gap>, gaps: Vec<Gap>, last: bool) -> Reading {
    let agreed = gaps == *seen || last;
    *seen = gaps;
    if !agreed {
        return Reading::Sliding;
    }
    if seen == free {
        return Reading::Same;
    }
    free.clone_from(seen);
    Reading::Moved
}

pub struct Scanner {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    any: IUIAutomationCondition,
}

impl Scanner {
    pub fn new() -> Result<Scanner> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // A busy Explorer otherwise holds the dock's window thread for UI Automation's default 20 s.
            let timed = uia.cast::<IUIAutomation2>()?;
            timed.SetConnectionTimeout(TIMEOUT_MS)?;
            timed.SetTransactionTimeout(TIMEOUT_MS)?;
            let cache = uia.CreateCacheRequest()?;
            cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
            cache.AddProperty(UIA_ControlTypePropertyId)?;
            let any = uia.CreateTrueCondition()?;
            Ok(Scanner { uia, cache, any })
        }
    }

    pub fn gaps(&self, taskbar: HWND, span: (i32, i32), horizontal: bool, min_len: i32) -> Result<Vec<Gap>> {
        Ok(between(&self.occupied(taskbar, horizontal, span.1 - span.0)?, span, min_len))
    }

    fn occupied(&self, taskbar: HWND, horizontal: bool, length: i32) -> Result<Vec<(i32, i32)>> {
        let kinds = [UIA_ButtonControlTypeId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId, UIA_TextControlTypeId];
        let max_len = length * 2 / 5;
        let mut spans = Vec::new();
        unsafe {
            let root = self.uia.ElementFromHandle(taskbar)?;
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
        assert_eq!(settle(&mut free, &mut seen, sliding.clone(), true), Reading::Moved, "out of time, the last reading counts");
        assert_eq!(free, sliding);
    }
}
