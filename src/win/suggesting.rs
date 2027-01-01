//! The list below the path while it is typed. Its folders are read beside the window.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};

use super::render::Hit;
use super::{App, News, system};
use file_explorer::listing::wide;
use file_explorer::suggest::{self, List};

/// A folder that is being read. Dropped, it stops at the next name. One that does not answer keeps only its own thread waiting.
pub struct Reading(Arc<AtomicBool>);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

impl App {
    /// Something in the path may have changed. Only while the caret is at its end is there something to suggest.
    /// `asked` is for a list that was closed.
    pub fn suggest(&mut self, asked: bool) {
        let here = self.tabs.now.pane().here().clone();
        let Some(e) = &mut self.edit else { return };
        let text = e.field.text();
        if e.field.caret() != text.len() {
            e.suggested.close();
            return;
        }
        let folder = match asked {
            true => e.suggested.look(text, &here, system::expand),
            false => e.suggested.typed(text, &here, system::expand),
        };
        if let Some(folder) = folder {
            let stop = Arc::new(AtomicBool::new(false));
            e.reading = Some(Reading(stop.clone()));
            let (hidden, post) = (self.show_hidden, self.post.clone());
            std::thread::spawn(move || {
                let names = suggest::read(&folder, hidden, || stop.load(Relaxed));
                if !stop.load(Relaxed) {
                    post.send(News::Folders(folder, names.unwrap_or_default()));
                }
            });
        }
    }

    pub fn suggestions_came(&mut self, folder: &Path, names: Vec<Vec<u16>>) {
        if let Some(e) = &mut self.edit {
            e.suggested.came(folder, names);
            self.rehover();
            self.redraw();
        }
    }

    /// Where the list is, if there is one.
    pub fn suggestions(&self) -> Option<List> {
        let e = self.edit.as_ref()?;
        let shown = !e.suggested.is_empty() && e.problem.is_none();
        let frame = self.frame();
        shown.then(|| {
            e.suggested
                .place(self.path_box, (frame.width, frame.height))
        })
    }

    pub fn close_suggestions(&mut self) -> bool {
        let closed = self.edit.as_mut().is_some_and(|e| e.suggested.close());
        if closed {
            self.rehover();
            self.redraw();
        }
        closed
    }

    pub fn hit_suggested(&self, x: f32, y: f32) -> Option<Hit> {
        let list = self.suggestions().filter(|l| l.all.contains(x, y))?;
        let row = list.rows().find(|r| r.1.contains(x, y));
        Some(Hit::Suggested(row.map(|r| r.0)))
    }

    /// Keys for the list. What it has no use for goes to the text.
    pub fn suggested_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let list = self.suggestions();
        let Some(e) = &mut self.edit else {
            return false;
        };
        let Some(list) = list else {
            if key == VK_DOWN {
                e.problem = None;
                self.suggest(true);
                self.redraw();
            }
            return key == VK_DOWN;
        };
        match key {
            VK_ESCAPE => {
                self.close_suggestions();
            }
            VK_DOWN | VK_UP => {
                e.suggested.step(key == VK_DOWN, list.seen);
                self.redraw();
            }
            VK_TAB if !super::held(VK_SHIFT) => {
                // With what separates it from the next one, so that the folders in it come at once.
                let text = e.suggested.with(e.suggested.chosen().unwrap_or(0));
                self.put_path([text, wide(r"\".as_ref())].concat());
            }
            VK_RETURN if e.suggested.chosen().is_some() => {
                let chosen = e.suggested.chosen().unwrap_or(0);
                self.go_to_suggested(chosen);
            }
            _ => return false,
        }
        true
    }

    /// As if its path had been typed.
    pub fn go_to_suggested(&mut self, i: usize) {
        let Some(e) = &self.edit else { return };
        self.put_path(e.suggested.with(i));
        self.close_suggestions();
        self.edit_key(VK_RETURN, false);
    }

    fn put_path(&mut self, text: Vec<u16>) {
        if let Some(e) = &mut self.edit {
            e.field.select_all();
            e.field.insert(&text);
            e.problem = None;
            e.ticket = 0;
        }
        self.edited();
    }

    pub fn suggested_wheel(&mut self, x: f32, y: f32, distance: f64) -> bool {
        let Some(list) = self.suggestions().filter(|l| l.all.contains(x, y)) else {
            return false;
        };
        if let Some(e) = &mut self.edit {
            let rows = (distance / f64::from(list.all.h / list.seen as f32)).round() as isize;
            e.suggested.scroll(rows, list.seen);
        }
        self.rehover();
        self.redraw();
        true
    }
}
