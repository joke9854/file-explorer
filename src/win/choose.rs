//! Selecting with the mouse: clicks with Ctrl and Shift, and a frame drawn around items.

use windows::Win32::UI::Input::KeyboardAndMouse::{SetCapture, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::dragging::After;
use super::{App, On, TIMER_FRAME, held};
use file_explorer::grid::Rect;
use file_explorer::marks::Marks;

/// A press becomes a movement when the mouse is this far away. Less is just an unsteady hand.
pub const SLIP: f32 = 5.0;
/// While the mouse is beyond the edge, the page moves this often, in milliseconds.
const MOVES: u32 = 15;

/// A frame being drawn with the mouse.
pub struct Framing {
    pub pane: usize,
    /// Where it began, relative to the top left of all contents of the page.
    x: f32,
    y: f64,
    /// What was selected before and stays so.
    before: Marks,
    /// Whether the mouse has really moved.
    pub started: bool,
    /// How high the items are of the row in which it began, as far as they are highlighted. That row may leave the screen.
    heights: Vec<(usize, f32)>,
}

impl App {
    /// The mouse went down on an item.
    pub fn press_item(&mut self, p: usize, i: usize, x: f32, y: f32) {
        let items = self.area(p).items;
        let view = &self.tabs.now.panes[p].view;
        let tile = view.grid.tile(i, view.scroll);
        let (selected, before) = (view.is_selected(i), view.all_selected());
        // Whatever is highlighted can be dragged. A row that is not, only by its picture and its name: beside them a frame begins,
        // since a full list has no other room for it.
        let drags = !view.grid.list
            || view.grid.cards
            || selected
            || (self.renderer.as_ref())
                .is_none_or(|r| r.on_name(p, i, &view.grid, tile, x - items.x));
        let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
        let mut clicked = false;
        let view = &mut self.tabs.now.panes[p].view;
        let after = if shift {
            view.select_to(i, ctrl);
            After::Nothing
        } else if ctrl && selected && drags {
            // All of them may be dragged from here, so only letting go of the button changes it.
            return self.press_on(p, i, x, y, After::Without);
        } else if ctrl {
            view.toggle(i);
            After::Nothing
        } else if view.count_selected() > 1 && selected && drags {
            return self.press_on(p, i, x, y, After::Only);
        } else {
            view.select(Some(i));
            clicked = true;
            After::Nothing
        };
        self.selection_changed(p, true);
        if clicked {
            self.read_clicked(p, i);
        }
        if drags {
            self.press_on(p, i, x, y, after);
        } else {
            self.start_frame(p, x, y, before);
        }
    }

    /// The mouse went down on the box of an item. Whatever else is selected stays so.
    pub fn press_tick(&mut self, p: usize, i: usize) {
        let view = &mut self.tabs.now.panes[p].view;
        match held(VK_SHIFT) {
            true => view.select_to(i, true),
            false => view.toggle(i),
        }
        self.selection_changed(p, true);
    }

    /// The highlighted part of an item, relative to the top left of the files.
    pub fn marked_at(&self, p: usize, i: usize) -> Rect {
        let view = &self.tabs.now.panes[p].view;
        let tile = view.grid.tile(i, view.scroll);
        let r = self.renderer.as_ref();
        r.map_or(tile, |r| r.marked_part(p, i, &view.grid, tile))
    }

    /// What is below the mouse among the files of a pane, when `on` counts whole tiles.
    pub fn on_marked(&self, p: usize, x: f32, y: f32, on: On) -> On {
        if self.tabs.now.panes[p].loading {
            return on;
        }
        let files = matches!(
            on,
            On::Item(_) | On::Star(_) | On::Tick(_) | On::Empty | On::Heading(_)
        );
        // A long name that is shown whole lies over what is below it.
        let over = self.renderer.as_ref().and_then(|r| r.over_others(p));
        let over = over.filter(|&i| files && self.marked_at(p, i).contains(x, y));
        match (over, on) {
            (Some(i), On::Star(k) | On::Tick(k)) if i == k => on,
            (Some(i), _) => On::Item(i),
            (_, On::Item(i) | On::Star(i) | On::Tick(i))
                if !self.marked_at(p, i).contains(x, y) =>
            {
                On::Empty
            }
            _ => on,
        }
    }

    /// The mouse went down beside the items.
    pub fn press_empty(&mut self, p: usize, x: f32, y: f32) {
        let before = self.tabs.now.panes[p].view.all_selected();
        if !held(VK_CONTROL) && !held(VK_SHIFT) {
            self.tabs.now.panes[p].view.select(None);
            self.selection_changed(p, true);
        }
        self.start_frame(p, x, y, before);
    }

    fn start_frame(&mut self, p: usize, x: f32, y: f32, before: Marks) {
        let items = self.area(p).items;
        let keep = held(VK_CONTROL) || held(VK_SHIFT);
        let view = &self.tabs.now.panes[p].view;
        let near = view.grid.visible(view.scroll);
        let heights = near.map(|i| (i, self.marked_at(p, i))).filter(|(_, r)| {
            let y = y - items.y;
            y >= r.y && y < r.y + view.grid.row_height()
        });
        let heights = heights.map(|(i, r)| (i, r.h)).collect();
        self.framing = Some(Framing {
            pane: p,
            x: x - items.x,
            y: (y - items.y) as f64 + self.tabs.now.panes[p].view.scroll,
            before: if keep { before } else { Marks::default() },
            started: false,
            heights,
        });
        unsafe { SetCapture(self.hwnd) };
    }

    /// The mouse moved while a frame is drawn, or the page did below it.
    pub fn frame_moved(&mut self, x: f32, y: f32) {
        let Some(f) = &mut self.framing else { return };
        let p = f.pane;
        let area = self.area(p).items;
        let Some(f) = &mut self.framing else { return };
        let view = &mut self.tabs.now.panes[p].view;
        let (x, y) = (x - area.x, y - area.y);
        if !f.started {
            let far = (x - f.x)
                .abs()
                .max((y as f64 + view.scroll - f.y).abs() as f32);
            if far < SLIP {
                return;
            }
            f.started = true;
            unsafe { SetTimer(Some(self.hwnd), TIMER_FRAME, MOVES, None) };
        }
        let below = y.clamp(0.0, area.h) as f64 + view.scroll;
        let columns = f.x.min(x)..f.x.max(x);
        let rows = f.y.min(below)..f.y.max(below);
        let mut marks = f.before.clone();
        let height = |i: usize| {
            let known = f.heights.iter().find(|h| h.0 == i).map(|h| h.1);
            let tile = view.grid.tile(i, view.scroll);
            known.unwrap_or_else(|| {
                let r = self.renderer.as_ref();
                r.map_or(tile, |r| r.marked_part(p, i, &view.grid, tile)).h
            })
        };
        view.grid
            .under(columns, rows, height)
            .for_each(|i| marks.set(i, true));
        let near = if below > f.y { usize::MAX } else { 0 };
        view.select_these(marks, near);
        self.redraw();
    }

    /// Moves the page while the mouse is above or below it.
    pub fn frame_timed(&mut self) {
        let started = self.framing.as_ref().filter(|f| f.started);
        let Some(p) = started.map(|f| f.pane) else {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_FRAME) };
            return;
        };
        let (area, (x, y)) = (self.area(p).items, self.mouse);
        let beyond = (y - area.y).min(0.0) + (y - area.y - area.h).max(0.0);
        if beyond != 0.0 {
            let step = (beyond * 0.35).clamp(-60.0, 60.0);
            self.tabs.now.panes[p].view.jump_by(step as f64);
            self.scrolls();
            self.frame_moved(x, y);
        }
    }

    /// The button is up. Returns whether there was a frame, and not just a click.
    pub fn frame_ends(&mut self) -> bool {
        let Some(f) = self.framing.take() else {
            return false;
        };
        if f.started {
            // Room for the full name of the last one, without moving the page.
            self.measure_selection(f.pane);
            self.redraw();
        }
        f.started
    }

    /// Where the frame is in the window.
    pub fn frame_place(&self, p: usize) -> Option<Rect> {
        let f = self.framing.as_ref().filter(|f| f.started && f.pane == p)?;
        let area = self.area(p).items;
        let from = (f.y - self.tabs.now.panes[p].view.scroll) as f32 + area.y;
        let from = from.clamp(area.y - 4.0, area.y + area.h + 4.0);
        let (x, y) = self.mouse;
        let left = area.x + f.x;
        let x = x.clamp(area.x, area.x + area.w);
        let y = y.clamp(area.y, area.y + area.h);
        Some(Rect {
            x: left.min(x),
            y: from.min(y),
            w: (left - x).abs(),
            h: (from - y).abs(),
        })
    }
}
