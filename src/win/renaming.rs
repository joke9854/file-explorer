//! Typing a new name in the place of the old one, on several lines like the name itself.

use std::path::PathBuf;

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::files::{Item, Task};
use super::pane::Pane;
use super::render::RenameScene;
use super::{App, field_key, held};
use file_explorer::field::{Field, Go};
use file_explorer::guard;
use file_explorer::listing::{Location, last_part, wide};

pub struct Renaming {
    /// The number of its pane.
    pane: u64,
    path: PathBuf,
    folder: bool,
    /// Its place in the list, if it is in there.
    i: Option<usize>,
    pub field: Field,
    pub caret: bool,
    pub selecting: bool,
    problem: Option<String>,
    /// The operation that made it, if this is its first name.
    pub of: Option<u64>,
    /// The task that gives it the name, while that is being done.
    waits: Option<u64>,
}

impl Renaming {
    /// Whether it is being given its new name right now.
    pub fn is_busy(&self) -> bool {
        self.waits.is_some()
    }

    /// What made the thing that gets its first name from this task.
    pub fn first_name(&self, by: u64) -> Option<u64> {
        self.of.filter(|_| self.waits == Some(by))
    }

    /// What to draw, if it is about this pane.
    pub fn scene(&self, pane: &Pane) -> Option<RenameScene<'_>> {
        Some(RenameScene {
            i: self.i.filter(|_| pane.generation == self.pane)?,
            field: &self.field,
            caret: self.caret && self.waits.is_none(),
            problem: self.problem.as_deref(),
        })
    }
}

impl App {
    /// Starts typing a new name for the selected item.
    pub fn rename_selected(&mut self) {
        let pane = self.tabs.now.pane();
        if pane.view.count_selected() > 1 {
            return self.only_one_name();
        }
        let found = pane.view.selected.and_then(|i| Some((i, pane.item(i)?)));
        let Some((i, (kind, path))) = found else {
            return;
        };
        if !self.can_change() {
            return;
        }
        let pane = self.tabs.now.pane();
        let name = pane.view.items.name(i).to_vec();
        let folder = !kind.is_file();
        let end = guard::stem(&name, folder);
        let mut field = Field::new(name);
        field.go(Go::Start, false);
        field.place(end, true);
        self.typing = None;
        self.edit = None;
        self.renaming = Some(Renaming {
            pane: pane.generation,
            path,
            folder,
            i: Some(i),
            field,
            caret: true,
            selecting: false,
            problem: None,
            of: None,
            waits: None,
        });
        let p = self.tabs.now.active;
        self.selection_changed(p, true);
        self.renaming_used();
    }

    /// The caret stays visible while it is being used.
    fn renaming_used(&mut self) {
        if let Some(r) = &mut self.renaming {
            r.caret = true;
            self.blink();
        }
        self.redraw();
    }

    pub fn renaming_typed(&mut self) {
        if let Some(r) = &mut self.renaming {
            r.problem = None;
        }
        self.renaming_used();
    }

    pub fn renaming_char(&mut self, c: u16) {
        // Control characters are dropped by the field itself.
        if let Some(r) = self.renaming.as_mut().filter(|r| r.waits.is_none())
            && c >= 0x20
            && c != 0x7F
        {
            r.field.insert(&[c]);
            self.renaming_typed();
        }
    }

    pub fn renaming_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        let Some(r) = self.renaming.as_mut().filter(|r| r.waits.is_none()) else {
            return;
        };
        let before = r.field.text().to_vec();
        match key {
            VK_ESCAPE => {
                self.renaming = None;
                return self.redraw();
            }
            VK_RETURN => return self.rename_now(),
            // To where the caret would be in the line above or below.
            VK_UP | VK_DOWN => {
                let shift = held(VK_SHIFT);
                let up = key == VK_UP;
                if let Some(draw) = &self.renderer {
                    let at = draw.rename_line(r.field.caret(), up);
                    r.field.place(at, shift);
                }
            }
            VK_F2 => {
                // Again: all of the name, or only what is before the extension.
                let (stem, all) = (guard::stem(&before, r.folder), before.len());
                let end = if r.field.selection() == (0..stem) {
                    all
                } else {
                    stem
                };
                r.field.place(0, false);
                r.field.place(end, true);
            }
            _ if field_key(&mut r.field, key, ctrl) => {}
            _ => return,
        }
        let r = self.renaming.as_ref();
        if r.is_some_and(|r| r.field.text() != before) {
            self.renaming_typed();
        } else {
            self.renaming_used();
        }
    }

    /// The mouse went down. Returns whether that was in the field; elsewhere it ends the typing.
    pub fn renaming_down(&mut self, x: f32, y: f32) -> bool {
        if self.renaming.is_none() {
            return false;
        }
        let at = self
            .renderer
            .as_ref()
            .and_then(|r| r.rename_hit(x, y, false));
        let Some(at) = at else {
            self.rename_now();
            if let Some(id) = self.renaming.as_ref().and_then(|r| r.waits) {
                // What was clicked shall be selected, and not this.
                self.works.leave_selection(id);
            }
            // With a name that is not possible, it stays open and this only was a click.
            return self.renaming.as_ref().is_some_and(|r| r.problem.is_some());
        };
        if let Some(r) = self.renaming.as_mut().filter(|r| r.waits.is_none()) {
            r.field.place(at, held(VK_SHIFT));
            r.selecting = true;
            self.renaming_used();
        }
        true
    }

    pub fn renaming_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(r) = self.renaming.as_mut().filter(|r| r.selecting) else {
            return false;
        };
        let at = self
            .renderer
            .as_ref()
            .and_then(|d| d.rename_hit(x, y, true));
        if let Some(at) = at {
            r.field.place(at, true);
            self.renaming_used();
        }
        true
    }

    /// Gives the item the typed name, or says why that is not possible.
    fn rename_now(&mut self) {
        let Some(r) = self.renaming.as_mut().filter(|r| r.waits.is_none()) else {
            return;
        };
        let name = r.field.text().to_vec();
        if name == last_part(&wide(r.path.as_os_str())) {
            self.renaming = None;
            return self.redraw();
        }
        if let Some(problem) = guard::problem(&name) {
            r.problem = Some(problem.into());
            return self.renaming_used();
        }
        let item = Item {
            path: r.path.clone(),
            folder: r.folder,
        };
        let id = self.start(Task::Rename(item, name));
        if let Some(r) = &mut self.renaming {
            r.waits = Some(id);
        }
    }

    /// A task is done. If it was to give this name, either that worked, or what was typed stays
    /// there with the reason. Returns whether the message has been shown with it.
    pub fn renaming_ends(&mut self, id: u64, message: Option<&str>, worked: bool) -> bool {
        let Some(r) = self.renaming.as_mut().filter(|r| r.waits == Some(id)) else {
            return false;
        };
        if worked || message.is_none() {
            self.renaming = None;
            return false;
        }
        r.waits = None;
        r.problem = message.map(str::to_owned);
        self.renaming_used();
        true
    }

    /// The items of a pane have changed, so its place may be another one. If it is gone or this is
    /// another folder, there is nothing to name any more.
    pub fn renaming_follows(&mut self) {
        let Some(r) = &mut self.renaming else { return };
        let mut panes = self.tabs.now.panes.iter();
        let pane = panes.find(|p| p.generation == r.pane);
        let place = pane.and_then(|pane| {
            let Location::Folder(here) = pane.here() else {
                return None;
            };
            let below = wide(r.path.strip_prefix(here).ok()?.as_os_str());
            pane.view.items.find(&below)
        });
        r.i = place;
        if place.is_none() && r.waits.is_none() {
            self.renaming = None;
        }
    }

    /// Whether the mouse is over the field.
    pub fn over_renaming(&self, x: f32, y: f32) -> bool {
        let hit = |r: &super::Renderer| r.rename_hit(x, y, false).is_some();
        self.renaming.is_some() && self.renderer.as_ref().is_some_and(hit)
    }
}
