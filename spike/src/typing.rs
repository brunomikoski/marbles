use std::time::Instant;

use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::draft::{Edit, Stroke};
use crate::{menu, App, CLOSE_MS, CLOSE_TIMER};

impl App {
    pub(crate) fn focus_field(&mut self, front: bool) -> Result<bool> {
        if !self.card.open {
            return Ok(false);
        }
        if !self.card.type_into(true)? {
            return Ok(false);
        }
        self.stop(CLOSE_TIMER);
        if !front {
            return Ok(true);
        }
        let window = unsafe { GetForegroundWindow() };
        if window != self.card.hwnd() {
            self.before_typing = Some(window);
        }
        let fronted = unsafe { SetForegroundWindow(self.card.hwnd()) }.as_bool();
        note!("card text box focused (in front: {fronted})");
        Ok(true)
    }

    pub(crate) fn card_char(&mut self, ch: char) -> Result<()> {
        if ch.is_control() {
            return Ok(());
        }
        self.stroke(Stroke::Edit(Edit::Type(ch.to_string())))
    }

    pub(crate) fn card_key(&mut self, code: usize) -> Result<()> {
        let Some(stroke) = Stroke::of_key(code, held(VK_CONTROL), held(VK_SHIFT)) else {
            return Ok(());
        };
        self.stroke(stroke)
    }

    pub(crate) fn stroke(&mut self, stroke: Stroke) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        let Some(key) = self.card.field_key().map(str::to_string) else {
            return Ok(());
        };
        let (source, inner) = self.route(&key);
        let now = Instant::now();
        match stroke {
            Stroke::Edit(edit) => self.sources[source].typed(inner, edit, now),
            Stroke::Paste => {
                let Some(text) = menu::clipboard(self.hwnd) else {
                    return Ok(());
                };
                self.sources[source].typed(inner, Edit::Type(text), now);
            }
            Stroke::Send => {
                let setup = self.setup();
                self.sources[source].submit(inner, setup, now);
            }
            Stroke::Close => return self.close_card(),
        }
        self.refresh()
    }

    pub(crate) fn card_blurred(&mut self) -> Result<()> {
        self.before_typing = None;
        if !self.card.type_into(false)? {
            return Ok(());
        }
        if self.keeps_card() {
            return Ok(());
        }
        self.linger(CLOSE_MS);
        Ok(())
    }

    pub(crate) fn stop_typing(&mut self) -> Result<()> {
        self.card.type_into(false)?;
        let Some(window) = self.before_typing.take() else {
            return Ok(());
        };
        if unsafe { GetForegroundWindow() } != self.card.hwnd() {
            return Ok(());
        }
        unsafe {
            let _ = SetForegroundWindow(window);
        }
        Ok(())
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    let state = unsafe { GetKeyState(key.0 as i32) };
    state < 0
}
