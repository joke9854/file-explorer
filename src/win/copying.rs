//! Copying, cutting and pasting, one after the other. When another program holds the clipboard, this
//! tries again for about a second without holding up the window, and then says so.

use std::collections::VecDeque;
use std::path::PathBuf;

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::clipboard::{self, Content, Failed, Seen};
use super::files::{Deleted, Task};
use super::{App, TIMER_CLIPBOARD};
use file_explorer::field::Field;
use file_explorer::tries;
use file_explorer::words;

enum What {
    /// With their paths if they were cut.
    Files(Content, Option<Vec<PathBuf>>),
    /// Whether to take the text away afterwards.
    Text(Content, bool),
    PasteFiles(PathBuf),
    PasteText,
}

struct Job {
    what: What,
    /// What was on the clipboard when the key was pressed.
    seen: Seen,
    /// Something else was pressed since, so the text may no longer be what it was about.
    stale: bool,
}

#[derive(Default)]
pub struct Copying {
    jobs: VecDeque<Job>,
    /// How often the first of them has failed.
    failed: usize,
    /// `Works::pressed` when the last one was added.
    pressed: u64,
}

impl App {
    pub fn copy_files(&mut self, paths: Vec<PathBuf>, cut: bool) {
        let content = Content::files(&paths, cut);
        self.when_free(What::Files(content, cut.then_some(paths)));
    }

    /// What was cut in the Recycle Bin can only be pasted here.
    pub fn cut_deleted(&mut self, deleted: Vec<Deleted>) {
        let paths: Vec<PathBuf> = deleted.into_iter().map(|d| d.item.path).collect();
        if !paths.is_empty() {
            self.when_free(What::Files(Content::deleted(&paths), Some(paths)));
        }
    }

    pub fn copy_text(&mut self, text: &[u16]) {
        self.when_free(What::Text(Content::text(text), false));
    }

    pub fn paste_files(&mut self, to: PathBuf) {
        self.when_free(What::PasteFiles(to));
    }

    /// The keys for the clipboard while a text is being typed. Returns whether that is so.
    pub fn text_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some(field) = self.field() else {
            return false;
        };
        let selected = field.selected();
        match key {
            VK_V => self.when_free(What::PasteText),
            _ if selected.is_empty() => {}
            _ => {
                let content = Content::text(selected);
                self.when_free(What::Text(content, key == VK_X));
            }
        }
        true
    }

    /// The text that gets the keys now.
    fn field(&mut self) -> Option<&mut Field> {
        if self.form.is_some() {
            return self.form_field();
        }
        if let Some(r) = &mut self.renaming {
            return Some(&mut r.field);
        }
        if let Some(e) = &mut self.edit {
            return Some(&mut e.field);
        }
        self.typing.as_ref()?;
        let p = self.tabs.now.active;
        let search = self.tabs.now.panes[p].search.as_mut();
        search.map(|s| &mut s.field)
    }

    /// Puts something in the place of what is selected in that text.
    fn put_in_field(&mut self, text: &[u16]) {
        if self.renaming.as_ref().is_some_and(|r| r.is_busy()) {
            return;
        }
        let Some(field) = self.field() else { return };
        let before = field.text().to_vec();
        field.insert(text);
        let other = field.text() != before;
        if self.form.is_some() {
            return self.form_typed();
        }
        if self.renaming.is_some() {
            self.renaming_typed();
        } else if let Some(e) = &mut self.edit {
            if other {
                e.problem = None;
                e.ticket = 0;
            }
            self.edited();
        } else {
            self.type_search();
            if other {
                self.search_typed();
            }
        }
    }

    /// Does it now, or as soon as the clipboard is free and all before it is done.
    fn when_free(&mut self, what: What) {
        let pressed = self.works.pressed;
        let seen = clipboard::seen(self.hwnd);
        let copying = &mut self.copying;
        if pressed > copying.pressed + 1 {
            copying.jobs.iter_mut().for_each(|j| j.stale = true);
        }
        copying.pressed = pressed;
        // Files copied twice in a row: only the last ones count.
        if matches!(what, What::Files(..))
            && let Some(last) = copying.jobs.back()
            && matches!(last.what, What::Files(..))
        {
            copying.jobs.pop_back();
        }
        copying.jobs.push_back(Job {
            what,
            seen,
            stale: false,
        });
        if copying.jobs.len() == 1 {
            copying.failed = 0;
            self.use_clipboard();
        }
    }

    /// Does what waits for the clipboard, as far as that is possible now.
    pub fn use_clipboard(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CLIPBOARD) };
        while let Some(job) = self.copying.jobs.front() {
            let mut text = None;
            let result = match &job.what {
                What::Files(content, _) | What::Text(content, _) => {
                    content.put(self.hwnd, &job.seen).map(Some)
                }
                What::PasteText => clipboard::text(self.hwnd, &job.seen).map(|found| {
                    text = found;
                    None
                }),
                // A worker does that, and waits for the clipboard itself.
                What::PasteFiles(_) => Ok(None),
            };
            let copies = matches!(job.what, What::Files(..) | What::Text(..));
            let why = match result {
                Ok(number) => {
                    self.copying.failed = 0;
                    let job = self.copying.jobs.pop_front().unwrap();
                    self.clipboard_used(job, number, text);
                    continue;
                }
                Err(Failed::Busy) => {
                    self.copying.failed += 1;
                    if let Some(pause) = tries::pause(self.copying.failed) {
                        let pause = pause.as_millis() as u32;
                        unsafe { SetTimer(Some(self.hwnd), TIMER_CLIPBOARD, pause, None) };
                        return;
                    }
                    if copies {
                        words::works::COPY_BUSY.now()
                    } else {
                        words::works::PASTE_BUSY.now()
                    }
                }
                Err(Failed::Newer) if copies => words::works::COPY_NEWER.now(),
                Err(Failed::Newer) => words::works::PASTE_NEWER.now(),
                Err(Failed::Refused) => words::works::REFUSED.now(),
            };
            // What came after it relied on it: pasting now would paste something older.
            self.copying.jobs.clear();
            self.notify(why);
        }
    }

    fn clipboard_used(&mut self, job: Job, number: Option<u32>, text: Option<Vec<u16>>) {
        if let Some(number) = number {
            // For the next ones, what was just put there is what the person expects.
            let now = Seen::own(self.hwnd, number);
            let next = self.copying.jobs.iter_mut();
            next.filter(|j| j.seen.number == job.seen.number)
                .for_each(|j| j.seen = now);
        }
        // Whether the person has pressed nothing else meanwhile.
        let same = !job.stale && self.works.pressed == self.copying.pressed;
        match job.what {
            What::Files(_, cut) => {
                let cut = number.zip(cut);
                self.cut = cut.map(|(number, paths)| clipboard::Cut::new(number, &paths));
                self.items_look_different();
            }
            What::Text(_, cut) => {
                if cut && same {
                    self.put_in_field(&[]);
                }
            }
            What::PasteText => {
                let Some(text) = text else {
                    return;
                };
                if same && self.field().is_some() {
                    self.put_in_field(&text);
                } else {
                    self.notify(words::works::TOO_LATE.now());
                }
            }
            What::PasteFiles(to) => {
                let id = self.start(Task::Paste(to, job.seen));
                if !same {
                    self.works.leave_selection(id);
                }
            }
        }
    }

    pub fn pasting_waits(&self) -> bool {
        let mut jobs = self.copying.jobs.iter();
        jobs.any(|j| matches!(j.what, What::PasteFiles(_)))
    }

    /// Takes back the last pasting of files that still waits. Returns whether there was one.
    pub fn cancel_pasting(&mut self) -> bool {
        let jobs = &mut self.copying.jobs;
        let last = jobs
            .iter()
            .rposition(|j| matches!(j.what, What::PasteFiles(_)));
        last.map(|at| jobs.remove(at)).is_some()
    }
}
