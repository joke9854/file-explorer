//! Scrolling with the middle button. Whatever is pressed while it goes on ends it.

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_MBUTTON, MK_RBUTTON};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::render::{Hit, On};
use super::{App, point};
use file_explorer::autoscroll::{Autoscroll, Let};

impl App {
    /// The middle button went down. It may be for a click, which `middle_up` looks at.
    pub fn middle_down(&mut self, x: f32, y: f32, buttons: WPARAM) {
        let hit = self.hit(x, y);
        self.pressed_middle = hit;
        let others = (MK_LBUTTON.0 | MK_RBUTTON.0) as usize;
        let Some(Hit::Pane(p, on)) = hit else { return };
        let files = on.item().is_some() || matches!(on, On::Empty | On::Heading(_));
        if files
            && buttons.0 & others == 0
            && self.controls.menu.is_none()
            && self.tabs.now.panes[p].view.grid.max_scroll() > 0.0
        {
            self.hide_tip();
            self.autoscroll = Some(Autoscroll::new(p, (x, y)));
            unsafe { SetCapture(self.hwnd) };
        }
    }

    /// What comes while it is on. Returns an answer if nothing else is to have it.
    pub fn autoscroll_input(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let done = Some(LRESULT(0));
        // The second half of a double click that ended it, which would open the file below.
        let was_ended = std::mem::take(&mut self.autoscroll_ended);
        if self.autoscroll.is_none() {
            if was_ended && msg == WM_LBUTTONDBLCLK {
                self.mouse_down(point(lp));
                return done;
            }
            // Until the next press.
            self.autoscroll_ended = was_ended && !matches!(msg, WM_LBUTTONDOWN | WM_KEYDOWN);
            return None;
        }
        match msg {
            WM_MOUSEMOVE => {
                let (x, y) = self.to_view(point(lp));
                let before = self.gliding();
                let held = wp.0 & MK_MBUTTON.0 as usize != 0;
                let scroll = self.autoscroll.as_mut()?;
                scroll.mouse(x, y);
                if scroll.is_held() && !held {
                    // It was let go of where nobody told us.
                    self.end_autoscroll();
                    return None;
                }
                let shows = scroll.shows();
                self.mouse = (x, y);
                if shows && self.hover.is_some() {
                    self.set_hover(None);
                }
                unsafe { SetCursor(LoadCursorW(None, IDC_SIZENS).ok()) };
                self.start_gliding(before);
                self.redraw();
                done
            }
            WM_MBUTTONUP => {
                match self.autoscroll?.let_go() {
                    Let::Nothing => return done,
                    Let::Ended => {
                        self.pressed_middle = None;
                        self.end_autoscroll();
                    }
                    // A folder opens in a tab as always, and anything else scrolls on.
                    Let::Clicked if self.middle_opens() => {
                        self.end_autoscroll();
                        return None;
                    }
                    Let::Clicked => {
                        self.pressed_middle = None;
                        let scroll = self.autoscroll.as_mut()?;
                        scroll.go_on();
                        unsafe {
                            SetCursor(LoadCursorW(None, IDC_SIZENS).ok());
                            // `WM_CAPTURECHANGED` comes while the app is in use, and is not heard.
                            let _ = ReleaseCapture();
                        }
                        self.set_hover(None);
                        self.redraw();
                    }
                }
                done
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK
            | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK => {
                self.end_autoscroll();
                self.autoscroll_ended = true;
                done
            }
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                self.end_autoscroll();
                done
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let holds = [VK_CONTROL, VK_SHIFT, VK_MENU];
                if !holds.iter().any(|k| k.0 as usize == wp.0) {
                    self.end_autoscroll();
                }
                None
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_XBUTTONDOWN | WM_NCLBUTTONDOWN
            | WM_NCRBUTTONDOWN | WM_SIZE | WM_CAPTURECHANGED => {
                self.end_autoscroll();
                None
            }
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => {
                self.end_autoscroll();
                None
            }
            WM_SETCURSOR => {
                unsafe { SetCursor(LoadCursorW(None, IDC_SIZENS).ok()) };
                Some(LRESULT(1))
            }
            _ => None,
        }
    }

    pub fn end_autoscroll(&mut self) {
        if let Some(scroll) = self.autoscroll.take() {
            if scroll.is_held() {
                let _ = unsafe { ReleaseCapture() };
            }
            unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
            if self.scrolling {
                self.scrolls();
            }
            self.redraw();
        }
    }

    /// Whether it moves the files now. At the end of them, and near to where it began, nothing has to be drawn.
    pub fn autoscrolls(&self) -> bool {
        self.autoscroll.is_some_and(|scroll| {
            let view = &self.tabs.now.panes.get(scroll.pane).map(|p| &p.view);
            view.is_some_and(|v| match scroll.speed() {
                0.0 => false,
                down if down > 0.0 => v.scroll < v.grid.max_scroll(),
                _ => v.scroll > 0.0,
            })
        })
    }

    pub fn autoscroll_step(&mut self, seconds: f64) {
        if let Some(scroll) = self.autoscroll
            && let Some(pane) = self.tabs.now.panes.get_mut(scroll.pane)
            && scroll.speed() != 0.0
        {
            pane.view.jump_by(f64::from(scroll.speed()) * seconds);
        }
    }
}
