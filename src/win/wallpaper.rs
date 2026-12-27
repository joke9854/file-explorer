//! The wallpaper of Windows, for the light in the frosted themes. A worker finds out which one it is, and the file is
//! opened only by a helper with few rights, once for each wallpaper. Its colours are kept in the settings file.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Graphics::Gdi::{COLOR_DESKTOP, GetSysColor};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer,
    SystemParametersInfoW,
};

use super::preview::Link;
use super::{App, News};
use file_explorer::light::Wallpaper;
use file_explorer::listing::{self, wide};
use file_explorer::messages::{Ask, Tell};

pub const TIMER_WALLPAPER: usize = 23;
/// Helpers for the preview are counted from 1, so no number is used twice.
const FIRST_LINK: u64 = 1 << 63;
/// The picture is made this small by the helper.
const ROOM: (u32, u32) = (160, 160);
/// A helper that takes longer is ended.
const PATIENCE: Duration = Duration::from_secs(20);
/// Instead of the wallpaper of Windows, for tests.
const CHOICE: &str = "FILE_EXPLORER_TEST_WALLPAPER";

#[derive(Default)]
pub struct Wall {
    /// The last one that is known.
    pub now: Option<Wallpaper>,
    /// The helper that looks at one, its number, and the key of the wallpaper.
    link: Option<(Link, u64)>,
    links: u64,
    /// How many more times to ask, because Windows may still be changing it.
    again: usize,
}

/// Windows tells of a new wallpaper before its file is written. So it is asked again after so many milliseconds.
const AGAIN: [u32; 2] = [1000, 3000];

impl Wall {
    pub fn new(now: Option<Wallpaper>) -> Self {
        Wall {
            now,
            ..Wall::default()
        }
    }
}

/// Which wallpaper there is.
pub enum Which {
    /// Its key, and where it is.
    File(u64, PathBuf),
    Colour(u32),
    /// There is a file, but it cannot be read, with the colour behind it.
    Unreadable(u32),
}

impl App {
    /// Finds out whether there is another wallpaper by now, if the theme needs it.
    pub fn ask_wallpaper(&self) {
        if !self.theme().frosted {
            return;
        }
        let post = self.post.clone();
        std::thread::spawn(move || post.send(News::Wallpaper(which())));
    }

    /// Something about the look of Windows was changed, which may be the wallpaper.
    pub fn wallpaper_changes(&mut self) {
        if self.theme().frosted {
            self.wall.again = AGAIN.len();
            self.ask_wallpaper();
            unsafe { SetTimer(Some(self.hwnd), TIMER_WALLPAPER, AGAIN[0], None) };
        }
    }

    pub fn wallpaper_timer(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_WALLPAPER) };
        self.wall.again = self.wall.again.saturating_sub(1);
        self.ask_wallpaper();
        if self.wall.again > 0 {
            let next = AGAIN[AGAIN.len() - self.wall.again];
            unsafe { SetTimer(Some(self.hwnd), TIMER_WALLPAPER, next, None) };
        }
    }

    pub fn wallpaper_is(&mut self, which: Which) {
        match which {
            // Probably it is being written, and the light would change twice.
            Which::Unreadable(_) if self.wall.again > 0 => {}
            Which::Colour(rgb) | Which::Unreadable(rgb) => {
                self.wall.link = None;
                self.take_wallpaper(Wallpaper::plain(rgb));
            }
            Which::File(key, path) => {
                let known = self.wall.now.as_ref().is_some_and(|w| w.key == key);
                let asked = self.wall.link.as_ref().is_some_and(|l| l.1 == key);
                if known || asked {
                    return;
                }
                self.wall.links += 1;
                let id = FIRST_LINK + self.wall.links;
                let link = Link::new(id, self.post.clone());
                link.ask(Ask::Picture {
                    ticket: 1,
                    path: wide(path.as_os_str()),
                    room: ROOM,
                });
                self.wall.link = Some((link, key));
                let post = self.post.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(PATIENCE);
                    post.send(News::HelperEnded(id));
                });
            }
        }
    }

    /// Whether this came from the helper for the wallpaper, or one before it.
    pub fn wallpaper_told(&mut self, id: u64, tell: &Tell) -> bool {
        if id < FIRST_LINK {
            return false;
        }
        let Some((_, key)) = self.wall.link.as_ref().filter(|l| l.0.id == id) else {
            return true;
        };
        let new = match tell {
            Tell::Picture { pixels, .. } => Wallpaper::new(*key, pixels),
            Tell::Failed { .. } => None,
            _ => return true,
        };
        self.wall.link = None;
        match new {
            Some(new) => self.take_wallpaper(new),
            None => self.no_wallpaper(),
        }
        true
    }

    pub fn wallpaper_ended(&mut self, id: u64) -> bool {
        if self.wall.link.as_ref().is_some_and(|l| l.0.id == id) {
            self.wall.link = None;
            self.no_wallpaper();
        }
        id >= FIRST_LINK
    }

    /// One that cannot be read gives the colour behind it. It is tried again when the program starts.
    fn no_wallpaper(&mut self) {
        if self.wall.again > 0 {
            return;
        }
        self.take_wallpaper(Wallpaper::plain(ground()));
    }

    fn take_wallpaper(&mut self, new: Wallpaper) {
        if self.wall.now.as_ref() != Some(&new) {
            self.wall.now = Some(new);
            self.light_up();
            self.save_soon();
        }
    }

    /// Gives the window its light, or takes it away.
    pub fn light_up(&mut self) {
        let Some(r) = &mut self.renderer else { return };
        let light = r.theme.frosted.then(|| {
            // Until the wallpaper is known, which is once in its life, dark has none and light a pale blue.
            let unknown = Wallpaper::plain(if r.theme.light { 0xD5E6EB } else { 0 });
            let wallpaper = self.wall.now.as_ref().unwrap_or(&unknown);
            match r.theme.light {
                true => wallpaper.bright(),
                false => wallpaper.dark(),
            }
        });
        r.set_light(light.as_ref());
        self.redraw();
    }
}

fn which() -> Which {
    let path = std::env::var_os(CHOICE).map(PathBuf::from).or_else(set);
    match path {
        None => Which::Colour(ground()),
        Some(path) => match key(&path) {
            Some(key) => Which::File(key, path),
            None => Which::Unreadable(ground()),
        },
    }
}

fn set() -> Option<PathBuf> {
    let mut units = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            units.len() as u32,
            Some(units.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let end = units.iter().position(|&u| u == 0)?;
    (end > 0).then(|| PathBuf::from(listing::os_string(&units[..end])))
}

/// Tells one wallpaper from another, also when a new one has the same name. `None` for one that is not there or only
/// online.
fn key(path: &Path) -> Option<u64> {
    let about = std::fs::metadata(path).ok()?;
    if !about.is_file() || listing::only_online(about.file_attributes()) {
        return None;
    }
    let name = wide(path.as_os_str()).into_iter().map(u64::from);
    let more = [about.last_write_time(), about.file_size()];
    Some(name.chain(more).fold(0xcbf2_9ce4_8422_2325, |hash, v| {
        (hash ^ v).wrapping_mul(0x100_0000_01b3)
    }))
}

/// The colour that Windows shows behind the wallpaper, or without one.
fn ground() -> u32 {
    let [_, b, g, r] = unsafe { GetSysColor(COLOR_DESKTOP) }.to_be_bytes();
    u32::from_be_bytes([0, r, g, b])
}
