//! The size of pictures: the slider at the bottom right, the number beside it, and the menu that says where a size
//! applies. A folder whose size was changed keeps its own, as with its view.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::App;
use super::works::{About, Joins, Kept};
use file_explorer::bar::{Act, Row, SizeFor};
use file_explorer::choices::{self, Inside, Size};
use file_explorer::grid;
use file_explorer::number::Number;
use file_explorer::words::{controls as texts, view as said};

/// The size has not changed for a moment.
pub const TIMER_SIZED: usize = 33;
/// Until then pictures of another size are scaled, and no new ones are asked for.
const RESTS_AFTER: Duration = Duration::from_millis(150);

/// The slider, while it is being pulled.
#[derive(Clone, Copy)]
pub struct Pull {
    /// The file that keeps its place.
    top: usize,
}

impl App {
    /// The size of pictures changes, and may do so again at once.
    pub fn resized(&mut self) {
        self.sized = Some(Instant::now());
        let after = RESTS_AFTER.as_millis() as u32;
        unsafe { SetTimer(Some(self.hwnd), TIMER_SIZED, after, None) };
    }

    pub fn size_rests(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SIZED) };
        self.sized = None;
        self.redraw();
    }

    /// Whether what is on screen will have another size in a moment.
    pub fn resizing(&self) -> bool {
        self.sized.is_some_and(|s| s.elapsed() < RESTS_AFTER)
    }

    /// The folder in this pane has this size from now on. The file `at` keeps its place.
    pub fn size_folder(&mut self, p: usize, size: u32, at: Option<usize>) {
        let pane = &self.tabs.now.panes[p];
        if choices::key(pane.here()).is_none() {
            return;
        }
        let list = pane.view.grid.list;
        let before = self.size_leaves(p, size);
        let pane = &mut self.tabs.now.panes[p];
        if pane.view.set_size(size, at) {
            let size = pane.view.grid.size();
            self.resized();
            self.measure_selection(p);
            let place = self.tabs.now.panes[p].here().clone();
            let joins = Joins::Pulled(About { place, list });
            self.keep_as(p, joins, |own| own.sizes[list as usize] = Size::Is(size));
            self.size_comes(p, before);
        }
    }

    pub fn step_size(&mut self, by: i32) {
        let size = self.tabs.now.pane().view.grid.size();
        self.size_folder(self.tabs.now.active, size.saturating_add_signed(by), None);
    }

    /// The mouse was pressed on the slider.
    pub fn slider_down(&mut self, x: f32) {
        let view = &self.tabs.now.pane().view;
        let visible = view.grid.visible(view.scroll);
        let top = view.selected.filter(|i| visible.contains(i));
        let top = top.unwrap_or(visible.start);
        self.controls.sliding = Some(Pull { top });
        // No step has this number, so that a new one begins.
        self.works.pulled = 0;
        self.slide(x);
    }

    /// Follows the mouse on the slider.
    pub fn slide(&mut self, x: f32) {
        let top = self.controls.sliding.map(|s| s.top);
        if let Some(part) = self.frame().part_at(x) {
            let size = grid::size_at(self.tabs.now.pane().view.grid.list, part);
            self.size_folder(self.tabs.now.active, size, top);
        }
    }

    // The menu ---------------------------------------------------------------

    pub fn open_sizes(&mut self) {
        let frame = self.frame();
        let Some(r) = frame.size_box() else { return };
        let grid = &self.tabs.now.pane().view.grid;
        let (list, size) = (grid.list, grid.size());
        let range = texts::SIZE_RANGE.fill(&[&grid::least(list), &grid::most(list)]);
        let follows = (self.owns).follows_size(self.tabs.now.pane().here(), list);
        let entry = |what, text: &str| Row::new(Act::Size(what), text, "");
        let rows = vec![
            Row::Number(range),
            Row::Line,
            entry(SizeFor::Inside, texts::SIZE_INSIDE.now()),
            entry(SizeFor::All, texts::SIZE_ALL.now()),
            Row::Line,
            entry(SizeFor::Settings, texts::SIZE_SETTINGS.now()).only_if(!follows),
        ];
        self.open_menu_at(r.x, frame.status().y - 2.0, rows, false);
        if let Some(menu) = &mut self.controls.menu {
            menu.number = Some(Number::new(size));
        }
    }

    /// Takes keys for the number in the menu. Returns whether it was one.
    pub fn number_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some(menu) = &mut self.controls.menu else {
            return false;
        };
        let Some(number) = &mut menu.number else {
            return false;
        };
        match key {
            VIRTUAL_KEY(digit @ (0x30..=0x39 | 0x60..=0x69)) => number.digit(digit as u8 & 0x0F),
            VK_BACK | VK_DELETE => number.back(),
            VK_RETURN if menu.chosen.is_none() => {
                let size = number.typed();
                let same = self.menu_is_right();
                self.close_menu();
                match size {
                    Some(size) if same => self.size_folder(self.tabs.now.active, size, None),
                    Some(_) => self.has_changed(),
                    None => {}
                }
                return true;
            }
            _ => return false,
        }
        // The keys are for the number now, and Enter takes it.
        menu.chosen = None;
        self.redraw();
        true
    }

    /// An entry was chosen. What was typed before counts too.
    pub fn use_size(&mut self, what: SizeFor, typed: Option<u32>) {
        let p = self.tabs.now.active;
        if let Some(size) = typed.filter(|_| what != SizeFor::Settings) {
            self.size_folder(p, size, None);
        }
        let pane = self.tabs.now.pane();
        let (list, size) = (pane.view.grid.list, pane.view.grid.size());
        let place = pane.here().clone();
        let before = (self.owns.clone(), self.choices.sizes);
        match what {
            SizeFor::Inside => self.ask_inside(Inside::Size(list, size)),
            SizeFor::All => {
                self.owns.forget_sizes(list);
                self.choices.sizes = before.1.with(list, size);
                self.follow_choices();
                self.settings_changed();
                let text = match list {
                    true => said::SIZE_LIST_EVERYWHERE,
                    false => said::SIZE_GRID_EVERYWHERE,
                };
                let kept = Kept::Owns(self.owns.since(&before.0), Some(before.1));
                let joins = Joins::Folder(About { place, list });
                self.notify_kept(&text.with(size), kept, joins);
            }
            SizeFor::Settings => {
                if self.owns.give_up_size(&place, list) {
                    self.follow_choices();
                    let kept = Kept::Owns(self.owns.since(&before.0), None);
                    self.notify_kept(said::SIZE_FOLLOWS.now(), kept, Joins::Nothing);
                }
            }
        }
    }
}
