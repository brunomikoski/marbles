use windows::core::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId,
    UIA_PaneControlTypeId, UIA_TextControlTypeId,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gap {
    pub start: i32,
    pub end: i32,
}

pub struct Scanner {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    any: IUIAutomationCondition,
}

impl Scanner {
    pub fn new() -> Result<Scanner> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let cache = uia.CreateCacheRequest()?;
            cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
            cache.AddProperty(UIA_ControlTypePropertyId)?;
            let any = uia.CreateTrueCondition()?;
            Ok(Scanner { uia, cache, any })
        }
    }

    pub fn last_gap(&self, taskbar: HWND, span: (i32, i32), horizontal: bool, min_len: i32) -> Result<Option<Gap>> {
        let (lo, hi) = span;
        let mut cursor = lo;
        let mut best = None;
        for (start, end) in self.occupied(taskbar, horizontal, hi - lo)? {
            let (start, end) = (start.clamp(lo, hi), end.clamp(lo, hi));
            if start - cursor >= min_len {
                best = Some(Gap { start: cursor, end: start });
            }
            cursor = cursor.max(end);
        }
        if hi - cursor >= min_len {
            best = Some(Gap { start: cursor, end: hi });
        }
        Ok(best)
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
