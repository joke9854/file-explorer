//! The first thumbnail that is looked up loads what all others need. In the way of Glint it is looked up alone, and a moment after
//! the start already.
//!
//! Adapted from Glint (`glint-core/src/thumbs.rs` and `thumbs/win.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`. The order in which thumbnails are taken there is in `stages.rs`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use super::shell::Com;
use super::thumbs::{Effort, Source};

/// How long the others wait for the first one at the most. It may be about a network that does not answer.
const LONGEST: Duration = Duration::from_millis(250);
/// The first folder should be on screen by then.
const WARMED_AFTER: Duration = Duration::from_secs(1);

pub struct First {
    done: AtomicBool,
    running: Mutex<bool>,
    through: Condvar,
}

/// The first look of this process.
pub static FIRST: First = First::new();

impl First {
    const fn new() -> Self {
        First {
            done: AtomicBool::new(false),
            running: Mutex::new(false),
            through: Condvar::new(),
        }
    }

    /// Runs `look`: the first one alone, the others as soon as that is over or has taken too long.
    pub fn alone<T>(&self, look: impl FnOnce() -> T) -> T {
        if self.done.load(Ordering::Acquire) {
            return look();
        }
        let mut running = self.running.lock().unwrap();
        if *running {
            let waits = |running: &mut bool| *running;
            let (guard, _) = (self.through)
                .wait_timeout_while(running, LONGEST, waits)
                .unwrap();
            drop(guard);
            self.done.store(true, Ordering::Release);
            return look();
        }
        if self.done.load(Ordering::Acquire) {
            drop(running);
            return look();
        }
        *running = true;
        drop(running);
        let found = look();
        self.done.store(true, Ordering::Release);
        *self.running.lock().unwrap() = false;
        self.through.notify_all();
        found
    }
}

/// Looks up a program and a photo that come with Windows, so that the first folder with photos need not wait for what that loads.
/// Nothing is made. Must only be called once.
pub fn warm_up() {
    std::thread::spawn(|| {
        std::thread::sleep(WARMED_AFTER);
        let _com = Com::start();
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        for file in ["explorer.exe", r"Web\Wallpaper\Windows\img0.jpg"] {
            let path = format!(r"{windows}\{file}");
            FIRST.alone(|| Source::default().load(Path::new(&path), (32, 32), Effort::Look));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn the_others_wait_for_the_first() {
        let first = Arc::new(First::new());
        let over = Arc::new(AtomicU32::new(0));
        let (began, begins) = std::sync::mpsc::channel();
        let alone = {
            let (first, over) = (first.clone(), over.clone());
            std::thread::spawn(move || {
                first.alone(|| {
                    began.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(50));
                    over.store(1, Ordering::SeqCst);
                });
            })
        };
        begins.recv().unwrap();
        assert_eq!(first.alone(|| over.load(Ordering::SeqCst)), 1);
        alone.join().unwrap();
        assert_eq!(first.alone(|| 7), 7);
    }
}
