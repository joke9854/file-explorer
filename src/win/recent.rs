//! Recent files for the Home page, if the person wants them there: those of the list that Windows itself keeps. It is
//! only read, and only by a worker.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{FOLDERID_Recent, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

use super::{App, News, shell};
use file_explorer::listing::{Location, wide};

/// How many are shown.
const SHOWN: usize = 8;
/// So many of the last shortcuts are looked at. Some lead to folders, or to what is gone.
const LOOKED_AT: usize = 40;

impl App {
    /// Finds out what was opened lately, while the Home page is on screen.
    pub fn ask_recent(&mut self) {
        if !self.choices.recent {
            if !self.sidebar.recent.is_empty() {
                self.recent_are(Vec::new());
            }
            return;
        }
        let mut panes = self.tabs.now.panes.iter();
        if panes.any(|p| *p.here() == Location::Home) {
            let post = self.post.clone();
            std::thread::spawn(move || post.send(News::Recent(find())));
        }
    }

    pub fn recent_are(&mut self, new: Vec<Vec<u16>>) {
        if self.sidebar.recent != new {
            self.sidebar.recent = new;
            self.sidebar_changed();
        }
    }
}

fn find() -> Vec<Vec<u16>> {
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let found = folder().map(|f| files(&f)).unwrap_or_default();
        if started {
            CoUninitialize();
        }
        found
    }
}

fn folder() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Recent, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

fn files(folder: &Path) -> Vec<Vec<u16>> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    // Windows writes a shortcut again whenever its file is opened, so its time says when that was.
    let mut links: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .map(|e| (e.metadata().and_then(|m| m.modified()), e.path()))
        .filter(|(_, path)| path.extension().is_some_and(|e| e == "lnk"))
        .filter_map(|(time, path)| Some((time.ok()?, path)))
        .collect();
    links.sort_by(|a, b| b.cmp(a));
    let mut out: Vec<Vec<u16>> = Vec::new();
    for (_, link) in links.into_iter().take(LOOKED_AT) {
        let Some(target) = shell::shortcut_target(&link).filter(|t| is_file(t)) else {
            continue;
        };
        let target = wide(target.as_os_str());
        if !out.contains(&target) {
            out.push(target);
        }
        if out.len() == SHOWN {
            break;
        }
    }
    out
}

/// Only what lies on this computer: asking a server that is gone takes very long.
fn is_file(path: &Path) -> bool {
    let letter = Location::Folder(path.into()).drive();
    letter.is_some_and(shell::on_this_pc) && path.is_file()
}
