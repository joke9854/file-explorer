//! Loads icons and thumbnails from Windows in the background.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CopyImage, DestroyIcon, GetIconInfo, HICON, ICONINFO, IMAGE_BITMAP, LR_CREATEDIBSECTION,
};
use windows::core::{HRESULT, Interface, PCWSTR};

use super::first::FIRST;
use super::insides::{self, Inside};
use super::photos;
use super::shell::{self, Com};
use super::system::{attributes, terminated};
use super::thumbs::{self, Effort, Found, Source, Stamp, Thumb};
use super::{News, Post};
use file_explorer::choices::Loading;
use file_explorer::listing;
use file_explorer::sidebar::DriveKind;
use file_explorer::stages::{self, Stage};

/// What an icon belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Folder,
    /// All files with this folded extension.
    Type(Vec<u16>),
    /// One item with an icon of its own, in the folder opened with this number.
    Own(u64, Vec<u16>),
    Place(PathBuf),
    /// A favourite, if it has an icon of its own.
    Pinned(PathBuf),
    Drive(DriveKind),
    Computer,
}

impl What {
    /// Whether many items show it. Windows always has such an icon, without looking at a drive.
    pub fn is_shared(&self) -> bool {
        matches!(
            self,
            What::Folder | What::Type(_) | What::Drive(_) | What::Computer
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    pub what: What,
    /// Its size in real pixels, so that it is never scaled on screen, except for the largest.
    pub pixels: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// With the path to ask, if it is about one item.
    Icon(Icon, Option<PathBuf>),
    TypeName(Option<Vec<u16>>),
    /// Whether files with this folded extension have thumbnails.
    HasThumbs(Vec<u16>),
    Thumb(Thumb, Stamp, PathBuf),
    /// What is in a folder.
    Inside(Inside),
}

/// Colours are blue, green, red, alpha, already multiplied by alpha.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Those that are only near the screen.
pub type Near = Arc<HashSet<Thumb>>;

#[derive(Default)]
struct Queue {
    /// The next one is at the end.
    wants: Vec<Want>,
    busy: Vec<Want>,
    /// Those of them that are still wanted.
    still: Vec<Want>,
    workers: usize,
    /// How many of them make a thumbnail that Windows did not have.
    making: usize,
    /// How many of those are made by Windows, and not by our own process for photos.
    slow: usize,
    /// Whether the page moves. Then fewer of them do, because processors are needed to draw.
    moving: bool,
    /// The thumbnails that Windows does not have yet.
    missing: HashMap<Thumb, Stamp>,
    /// Folders in which some have to be made first.
    unfinished: HashSet<Inside>,
    /// In whose way this is done, and which of them are only near the screen. Only Glint's needs to know them.
    how: Loading,
    ahead: Near,
    /// How many of those are being made.
    making_ahead: usize,
    /// Those that Windows failed to make, and that are tried again after a while.
    later: HashMap<Thumb, Later>,
}

struct Later {
    stamp: Stamp,
    /// Not counting one that Windows refused at once.
    failed: u32,
    after: Instant,
}

/// Who makes a thumbnail that is not there yet.
#[derive(Clone, Copy, PartialEq)]
enum Maker {
    /// Our own process for photos.
    Ours,
    Windows,
}

/// One that is being made.
#[derive(Clone, Copy)]
struct Making {
    by: Maker,
    /// It is only near the screen.
    ahead: bool,
}

/// Where a thumbnail came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Windows had it.
    There,
    Made,
    /// It could not be made, and Windows had a smaller one.
    Smaller,
}

impl Queue {
    fn stage(&self, want: &Want) -> Stage {
        if let Want::Inside(inside) = want {
            // All folders are looked into before anything is made for one of them.
            return match self.unfinished.contains(inside) {
                true => Stage::Make,
                false => Stage::Look,
            };
        }
        let Want::Thumb(thumb, stamp, path) = want else {
            return Stage::Look;
        };
        let later = self.later.get(thumb).filter(|l| l.stamp == *stamp);
        if later.is_some_and(|l| l.after > Instant::now()) {
            return Stage::Wait;
        }
        if self.missing.get(thumb) != Some(stamp) {
            return Stage::Look;
        }
        let most = makers(self.how)[self.moving as usize];
        let room = self.making < most
            && match self.how {
                Loading::Comet => thumbs::is_photo(path) || self.slow < SLOW_MAKERS,
                Loading::Glint => !self.ahead.contains(thumb) || self.making_ahead < most / 2,
            };
        if room { Stage::Make } else { Stage::Wait }
    }

    /// The next one, and who makes it if it is a thumbnail that has to be made.
    fn next(&mut self) -> Option<(Want, Option<Making>)> {
        let (i, stage) = match self.how {
            Loading::Comet => stages::next(&self.wants, |w| self.stage(w)),
            Loading::Glint => {
                stages::next_in_turn(&self.wants, |w| self.stage(w), |w| self.is_ahead(w))
            }
        }?;
        let want = self.wants.remove(i);
        let ahead = stage == Stage::Make && self.is_ahead(&want);
        let maker = (stage == Stage::Make).then(|| want.maker());
        self.making += maker.is_some() as usize;
        self.slow += (maker == Some(Maker::Windows)) as usize;
        self.making_ahead += ahead as usize;
        self.busy.push(want.clone());
        self.still.push(want.clone());
        Some((want, maker.map(|by| Making { by, ahead })))
    }

    fn is_ahead(&self, want: &Want) -> bool {
        matches!(want, Want::Thumb(thumb, ..) if self.ahead.contains(thumb))
    }

    /// Takes what is wanted now. In Glint's way whatever waited already keeps its turn.
    fn take(&mut self, wants: Vec<Want>, ahead: Near) {
        let before = std::mem::replace(&mut self.ahead, ahead);
        if self.how == Loading::Comet {
            self.wants = wants;
            return;
        }
        let waited = std::mem::take(&mut self.wants);
        let turns: HashMap<&Thumb, usize> = waited
            .iter()
            .rev()
            .enumerate()
            .filter_map(|(turn, want)| match want {
                Want::Thumb(thumb, ..) => Some((thumb, turn)),
                _ => None,
            })
            .collect();
        self.wants = stages::in_turn(wants, |want| {
            let Want::Thumb(thumb, ..) = want else {
                return (false, None);
            };
            let near = self.ahead.contains(thumb);
            // One that comes on screen is asked for anew.
            let same = near == before.contains(thumb);
            (near, turns.get(thumb).copied().filter(|_| same))
        });
    }

    fn failed_before(&self, thumb: &Thumb, stamp: &Stamp) -> bool {
        self.later.get(thumb).is_some_and(|l| l.stamp == *stamp)
    }

    /// How long until one of them may be tried again.
    fn pause(&self) -> Duration {
        let now = Instant::now();
        let times = self.wants.iter().filter_map(|want| match want {
            Want::Thumb(thumb, ..) => self.later.get(thumb),
            _ => None,
        });
        let next = times.map(|l| l.after).filter(|t| *t > now).min();
        next.map_or(REST, |t| REST.min(t - now + Duration::from_millis(1)))
    }

    /// One less is being made.
    fn made(&mut self, maker: Option<Making>) {
        let Some(maker) = maker else { return };
        self.making -= 1;
        self.slow -= (maker.by == Maker::Windows) as usize;
        self.making_ahead -= maker.ahead as usize;
    }

    /// A worker is done with it. Returns whether it is still wanted.
    fn done(&mut self, want: &Want) -> bool {
        self.busy.retain(|w| w != want);
        let before = self.still.len();
        self.still.retain(|w| w != want);
        self.still.len() < before
    }
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

impl Picture {
    /// How much of the height is empty below what can be seen. A faint shadow does not count.
    pub fn empty_below(&self) -> f32 {
        const FAINT: u8 = 40;
        let row = (self.width as usize * 4).max(4);
        let rows = self.pixels.chunks_exact(row).rev();
        let empty = rows.take_while(|r| r.iter().skip(3).step_by(4).all(|&a| a < FAINT));
        let empty = empty.count() as f32 / self.height.max(1) as f32;
        if empty < 1.0 { empty } else { 0.0 }
    }

    /// No colour can be stronger than its alpha; some pictures get this wrong and glow.
    pub fn limit_to_alpha(&mut self) {
        for p in self.pixels.as_chunks_mut::<4>().0 {
            let a = p[3];
            p[..3].iter_mut().for_each(|v| *v = (*v).min(a));
        }
    }
}

/// A few threads working through what is wanted.
struct Lane {
    shared: Shared,
    idle: bool,
    /// How many threads it may have.
    most: usize,
}

/// Icons of types only need the registry. Icons of items need their drive, which may be slow
/// or gone, so every drive has a lane of its own, and another one for its thumbnails.
pub struct Loader {
    post: Post,
    lanes: HashMap<Name, Lane>,
    /// Nothing is read from this drive, because someone wants to take it out since then.
    held: Option<(String, Instant)>,
}

/// What a lane is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum About {
    Icons,
    Thumbs,
    Insides,
}

/// The drive, which is empty for types.
type Name = (String, About);

/// How long at most a drive is left alone when it turns out to stay.
const HOLD: Duration = Duration::from_secs(10);
/// Several at a time, so that a huge or damaged picture does not hold up the others, and as many as `photos` can use.
fn thumb_makers() -> [usize; 2] {
    let [still, moving] = photos::threads();
    // None at all is what a test asks for, to see what is there until then.
    [if still == 0 { 0 } else { still.max(2) }, moving]
}
/// How many make them, while the page stands still and while it moves.
pub fn makers(how: Loading) -> [usize; 2] {
    let ours = thumb_makers();
    match how {
        Loading::Glint if ours[0] > 0 => [stages::glints_makers(photos::processors()); 2],
        _ => ours,
    }
}
/// So many more only look up thumbnails that Windows has already, so that those never wait for new ones.
const LOOKERS: usize = 2;
/// Windows makes thumbnails of videos and other files one after the other, and only waits a few seconds for each. More at once
/// would only wait for each other, until the time is up for all of them.
const SLOW_MAKERS: usize = 1;
/// How many thumbnails are remembered as missing. After that they are looked up again.
const MOST_MISSING: usize = 2000;

/// Threads without work end after this long, and what Windows loaded for them goes with them.
const REST: Duration = Duration::from_secs(20);

/// Waits until nothing is read any more. After that time, whatever is read by our own process for photos is cut off.
fn wait_for(shared: &Shared, until: Instant) {
    let still = || !shared.0.lock().unwrap().busy.is_empty();
    while still() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    if still() {
        photos::let_go();
    }
}

impl Loader {
    pub fn new(post: Post) -> Self {
        Loader {
            post,
            lanes: HashMap::new(),
            held: None,
        }
    }

    /// Lets go of a drive that is about to be taken out. Waits for a moment until nothing on it
    /// is being read any more.
    pub fn let_go(&mut self, volume: String) {
        let until = Instant::now() + Duration::from_millis(500);
        for (_, lane) in self.lanes.iter_mut().filter(|(name, _)| name.0 == volume) {
            lane.want(Vec::new(), false, Default::default(), &self.post);
            wait_for(&lane.shared, until);
        }
        self.held = Some((volume, Instant::now()));
    }

    /// Reads nothing more from a drive for a while, since something on it is about to be changed.
    /// Returns what waits until the last of it is done, which a worker has to call.
    pub fn pause(&mut self, volume: String) -> impl FnOnce() + Send + use<> {
        let mut busy = Vec::new();
        for (_, lane) in self.lanes.iter_mut().filter(|(name, _)| name.0 == volume) {
            lane.want(Vec::new(), false, Default::default(), &self.post);
            busy.push(lane.shared.clone());
        }
        self.held = Some((volume, Instant::now()));
        move || {
            let until = Instant::now() + Duration::from_millis(500);
            for shared in busy {
                wait_for(&shared, until);
            }
        }
    }

    /// The drive stays after all, or the person went somewhere else.
    pub fn resume(&mut self) {
        self.held = None;
    }

    /// The page has just stopped: the others need not wait for the next picture of the window.
    pub fn stands_still(&self) {
        for lane in self.lanes.values() {
            let (queue, more) = &*lane.shared;
            queue.lock().unwrap().moving = false;
            more.notify_all();
        }
    }

    /// Replaces everything still waiting, so what has scrolled out of sight is never loaded.
    /// While the page moves, fewer new thumbnails are made at a time.
    /// `ahead` are those that are only near the screen, in Glint's way.
    pub fn want(&mut self, wants: Vec<Want>, moving: bool, (how, ahead): (Loading, Near)) {
        self.held.take_if(|held| held.1.elapsed() > HOLD);
        let mut sorted: HashMap<Name, Vec<Want>> = HashMap::new();
        for want in wants.into_iter().rev() {
            let name = want.lane();
            if self.held.as_ref().is_none_or(|held| held.0 != name.0) {
                sorted.entry(name).or_default().push(want);
            }
        }
        for (name, lane) in &mut self.lanes {
            let wants = sorted.remove(name).unwrap_or_default();
            let thumbs = name.1 == About::Thumbs;
            if thumbs {
                lane.most = makers(how)[0] + LOOKERS;
            }
            let how = if thumbs { how } else { Loading::Comet };
            lane.want(wants, moving, (how, ahead.clone()), &self.post);
        }
        for (name, wants) in sorted {
            let thumbs = name.1 == About::Thumbs;
            // Folders are looked into one at a time.
            let most = if thumbs { makers(how)[0] + LOOKERS } else { 1 };
            let how = if thumbs { how } else { Loading::Comet };
            let new = Lane {
                shared: Default::default(),
                idle: true,
                most,
            };
            self.lanes.entry(name).or_insert(new).want(
                wants,
                moving,
                (how, ahead.clone()),
                &self.post,
            );
        }
    }
}

impl Want {
    /// Whoever would make it.
    fn maker(&self) -> Maker {
        match self {
            Want::Thumb(_, _, path) if thumbs::is_photo(path) => Maker::Ours,
            _ => Maker::Windows,
        }
    }

    fn lane(&self) -> Name {
        match self {
            Want::Icon(_, Some(path)) => (listing::volume(path), About::Icons),
            Want::Thumb(_, _, path) => (listing::volume(path), About::Thumbs),
            Want::Inside(inside) => {
                let path = PathBuf::from(listing::os_string(&inside.key.path));
                (listing::volume(&path), About::Insides)
            }
            _ => (String::new(), About::Icons),
        }
    }
}

impl Lane {
    fn want(&mut self, wants: Vec<Want>, moving: bool, (how, ahead): (Loading, Near), post: &Post) {
        let idle = wants.is_empty();
        if idle && self.idle {
            return;
        }
        self.idle = idle;
        let (queue, more) = &*self.shared;
        let mut q = queue.lock().unwrap();
        q.how = how;
        q.take(wants, ahead);
        q.moving = moving;
        let Queue {
            wants, busy, still, ..
        } = &mut *q;
        *still = wants.extract_if(.., |w| busy.contains(w)).collect();
        more.notify_all();
        while q.workers < self.most.min(q.wants.len() + q.busy.len()) {
            q.workers += 1;
            let (shared, post) = (self.shared.clone(), post.clone());
            std::thread::spawn(move || work(&shared, &post));
        }
    }
}

fn work((queue, more): &(Mutex<Queue>, Condvar), post: &Post) {
    let _com = Com::start();
    let mut thumbs = Source::default();
    loop {
        let (want, maker) = {
            let mut q = queue.lock().unwrap();
            loop {
                if let Some(next) = q.next() {
                    break next;
                }
                let pause = q.pause();
                let (back, rest) = more.wait_timeout(q, pause).unwrap();
                q = back;
                if rest.timed_out() && q.wants.is_empty() {
                    q.workers -= 1;
                    return;
                }
            }
        };
        match &want {
            Want::Icon(icon, path) => {
                let mut picture = load(icon, path.clone());
                // Now and then Windows fails for no reason, and every folder would look wrong.
                for _ in 0..2 {
                    if picture.is_none() && icon.what.is_shared() {
                        std::thread::sleep(Duration::from_millis(50));
                        picture = load(icon, path.clone());
                    }
                }
                post.send(News::Icon(icon.clone(), picture));
            }
            Want::TypeName(ext) => {
                shell::type_name(ext.as_deref());
                post.send(News::TypeName);
            }
            Want::HasThumbs(ext) => {
                thumbs::find_type(ext);
                post.send(News::TypeName);
            }
            Want::Inside(inside) => {
                let goes_on = || queue.lock().unwrap().still.contains(&want);
                let found = insides::look(inside, &mut thumbs, maker.is_some(), &goes_on);
                let more = found.as_ref().is_some_and(|f| f.more) && maker.is_none();
                if let Some(found) = found {
                    post.send(News::Insides(inside.clone(), found, more));
                }
                let mut q = queue.lock().unwrap();
                if q.unfinished.len() >= MOST_MISSING {
                    q.unfinished.clear();
                }
                if !more {
                    q.unfinished.remove(inside);
                } else if q.still.contains(&want) {
                    q.unfinished.insert(inside.clone());
                    q.wants.insert(0, want.clone());
                }
            }
            Want::Thumb(thumb, stamp, path) => {
                let photo = maker.is_some_and(|m| m.by == Maker::Ours);
                let (failed_before, how) = {
                    let q = queue.lock().unwrap();
                    (q.failed_before(thumb, stamp), q.how)
                };
                let mut origin = maker.map_or(Origin::There, |_| Origin::Made);
                let mut found = Found::Missing;
                let mut took = Duration::ZERO;
                if photo && photos::make(path, thumbs::size_for(stamp.room)) {
                    let asked = Instant::now();
                    found = thumbs.load(path, stamp.room, Effort::Look);
                    photos::read_again(asked.elapsed());
                }
                // Its drive may have to be let go since then, so it must not be read once more.
                if photo && !queue.lock().unwrap().still.contains(&want) {
                    finish(queue, more, &want, maker);
                    continue;
                }
                if matches!(found, Found::Missing) {
                    let effort = match maker {
                        None => Effort::Look,
                        Some(_) if failed_before => Effort::MakeAgain,
                        Some(_) => Effort::Make,
                    };
                    let asked = Instant::now();
                    let mut look = || thumbs.load(path, stamp.room, effort);
                    found = match how {
                        Loading::Glint if effort == Effort::Look => FIRST.alone(look),
                        _ => look(),
                    };
                    took = asked.elapsed();
                }
                let picture = match found {
                    Found::Picture(picture) => {
                        if failed_before {
                            thumbs::came_after_all();
                        }
                        Some(picture)
                    }
                    Found::Never(error) => {
                        if let Some(at_once) = failed(queue, &want, maker, error, took) {
                            // The preview and the pictures in folders have ways of their own.
                            let tile =
                                matches!(thumb.shown_as, thumbs::Use::Tile | thumbs::Use::Card);
                            if tile && !at_once {
                                post.send(News::ThumbLate(thumb.clone(), *stamp));
                            }
                            more.notify_all();
                            continue;
                        }
                        let smaller = || thumbs.load(path, stamp.room, Effort::Smaller);
                        match (how == Loading::Glint).then(smaller) {
                            Some(Found::Picture(picture)) => {
                                origin = Origin::Smaller;
                                Some(picture)
                            }
                            _ => None,
                        }
                    }
                    Found::Missing => {
                        missing(queue, want);
                        more.notify_all();
                        continue;
                    }
                };
                {
                    // The folder may be opened again when it is no longer kept, and then Windows has it.
                    let mut q = queue.lock().unwrap();
                    q.missing.remove(thumb);
                    q.later.remove(thumb);
                }
                post.send(News::Thumb(thumb.clone(), *stamp, picture, origin));
            }
        }
        finish(queue, more, &want, maker);
    }
}

fn finish(queue: &Mutex<Queue>, more: &Condvar, want: &Want, maker: Option<Making>) {
    let mut q = queue.lock().unwrap();
    q.done(want);
    q.made(maker);
    if maker.is_some() {
        more.notify_all();
    }
}

/// Windows could not make a thumbnail. Returns whether that is at once when it is to be tried again. It then waits for that as long as it is wanted,
/// which it is no longer as soon as it cannot be seen.
fn failed(
    queue: &Mutex<Queue>,
    want: &Want,
    maker: Option<Making>,
    error: HRESULT,
    took: Duration,
) -> Option<bool> {
    let Want::Thumb(thumb, stamp, path) = want else {
        return None;
    };
    if thumbs::none_inside(path, error) {
        return None;
    }
    let mut q = queue.lock().unwrap();
    let before = q.later.get(thumb).filter(|l| l.stamp == *stamp);
    let at_once = before.is_none() && took < stages::AT_ONCE && stages::unexplained(error.0 as u32);
    let failed = before.map_or(0, |l| l.failed) + !at_once as u32;
    let pause = match at_once {
        true => Some(Duration::ZERO),
        false => stages::again(error.0 as u32, failed),
    };
    thumbs::failed(path, error, pause.is_some());
    let pause = pause?;
    if q.later.len() >= MOST_MISSING {
        q.later.clear();
    }
    let later = Later {
        stamp: *stamp,
        failed,
        after: Instant::now() + pause,
    };
    q.later.insert(thumb.clone(), later);
    if !at_once {
        // Windows may finish it in the meantime, so it is looked up once more before.
        q.missing.remove(thumb);
    }
    q.made(maker);
    if q.done(want) {
        q.wants.insert(0, want.clone());
    }
    Some(at_once)
}

/// Puts a thumbnail back, to be made as soon as there is a worker for it, unless nobody wants it
/// any more: its drive may be about to be taken out.
fn missing(queue: &Mutex<Queue>, want: Want) {
    let mut q = queue.lock().unwrap();
    let still = q.done(&want);
    if let Want::Thumb(thumb, stamp, _) = &want {
        if q.missing.len() >= MOST_MISSING {
            q.missing.clear();
        }
        q.missing.insert(thumb.clone(), *stamp);
        if still {
            q.wants.insert(0, want);
        }
    }
}

fn load(icon: &Icon, path: Option<PathBuf>) -> Option<Picture> {
    let px = icon.pixels;
    match &icon.what {
        What::Drive(kind) => stock(drive(*kind), px),
        What::Computer => stock(SIID_DESKTOPPC, px),
        What::Type(ext) => {
            let mut name: Vec<u16> = "C:\\x".encode_utf16().collect();
            if !ext.is_empty() {
                name.push(b'.' as u16);
                name.extend_from_slice(ext);
            }
            name.push(0);
            let made_up = unsafe {
                // Describes a file without looking whether it exists.
                let id = SHSimpleIDListFromPath(PCWSTR(name.as_ptr()));
                let item = (!id.is_null()).then(|| SHCreateItemFromIDList::<IShellItem>(id));
                CoTaskMemFree(Some(id as *const c_void));
                item
            };
            made_up
                .and_then(|i| image(&i.ok()?, px))
                .or_else(|| simple(&name, FILE_ATTRIBUTE_NORMAL, true, px))
        }
        // Any folder without settings of its own will do.
        What::Folder => of_path(PathBuf::from(std::env::var_os("SystemRoot")?), px),
        What::Own(..) => {
            let path = path?;
            match attributes(&path).unwrap_or(0) & FILE_ATTRIBUTE_DIRECTORY.0 {
                0 => of_path(path, px),
                _ => of_folder(path, px),
            }
        }
        What::Place(_) => of_path(path?, px),
        What::Pinned(path) => {
            let name = listing::wide(path.as_os_str());
            let own = listing::has_own_icon(attributes(path)?, &name);
            if !own {
                return None;
            }
            match attributes(path)? & FILE_ATTRIBUTE_DIRECTORY.0 {
                0 => of_path(path.clone(), px),
                _ => of_folder(path.clone(), px),
            }
        }
    }
}

/// The icon for a kind of file or for folders, without looking at any of them. Needs `Com`.
pub fn plain(folder: bool, name: &[u16], pixels: u32) -> Option<Picture> {
    let what = if folder {
        What::Folder
    } else {
        What::Type(listing::extension(name).to_vec())
    };
    load(&Icon { what, pixels }, None)
}

/// The icon of a folder that has settings of its own, if it is another one than the usual. Many only have a name in another language, and
/// some name the usual icon as their own.
fn of_folder(path: PathBuf, px: u32) -> Option<Picture> {
    let usual = number(
        &terminated(OsStr::new("folder")),
        FILE_ATTRIBUTE_DIRECTORY,
        true,
    );
    let own = number(&terminated(path.as_os_str()), Default::default(), false);
    if own.is_some() && own == usual {
        return None;
    }
    let picture = of_path(path, px)?;
    let usual = plain(true, &[], px);
    let same = usual.is_some_and(|usual| usual.pixels == picture.pixels);
    (!same).then_some(picture)
}

/// Which icon in the list of the system belongs to a path. For one that is only `made_up`, Windows does not look at the drive.
fn number(path: &[u16], attributes: FILE_FLAGS_AND_ATTRIBUTES, made_up: bool) -> Option<i32> {
    let mut info = SHFILEINFOW::default();
    let mut flags = SHGFI_SYSICONINDEX;
    if made_up {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    let size = size_of::<SHFILEINFOW>() as u32;
    let found = unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            attributes,
            Some(&mut info),
            size,
            flags,
        )
    };
    (found != 0).then_some(info.iIcon)
}

fn of_path(path: PathBuf, px: u32) -> Option<Picture> {
    let item = shell::item(&path).ok()?;
    image(&item, px).or_else(|| {
        let name = terminated(path.as_os_str());
        simple(&name, Default::default(), false, px)
    })
}

/// The best Windows can do at this exact size.
fn image(item: &IShellItem, px: u32) -> Option<Picture> {
    let size = SIZE {
        cx: px as i32,
        cy: px as i32,
    };
    unsafe {
        let source: IShellItemImageFactory = item.cast().ok()?;
        let bitmap = source.GetImage(size, SIIGBF_ICONONLY).ok()?;
        let picture = pixels(bitmap, MOST_ICON).ok();
        let _ = DeleteObject(bitmap.into());
        let mut picture = picture?;
        if picture.pixels.iter().skip(3).step_by(4).all(|&a| a == 0) {
            return None;
        }
        picture.limit_to_alpha();
        Some(picture)
    }
}

/// The older way, which only knows two sizes.
fn simple(
    name: &[u16],
    attributes: FILE_FLAGS_AND_ATTRIBUTES,
    made_up: bool,
    px: u32,
) -> Option<Picture> {
    let mut info = SHFILEINFOW::default();
    let mut flags = SHGFI_ICON
        | if px <= 16 {
            SHGFI_SMALLICON
        } else {
            SHGFI_LARGEICON
        };
    if made_up {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    unsafe {
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        );
    }
    from_icon(info.hIcon)
}

fn drive(kind: DriveKind) -> SHSTOCKICONID {
    match kind {
        DriveKind::Fixed => SIID_DRIVEFIXED,
        DriveKind::Removable => SIID_DRIVEREMOVE,
        DriveKind::Network => SIID_DRIVENET,
        DriveKind::Disc => SIID_DRIVECD,
    }
}

/// Icons that are part of Windows. Those for drives do not need the drive to answer.
fn stock(id: SHSTOCKICONID, px: u32) -> Option<Picture> {
    // Sizes these icons come in; anything between is scaled down when drawn.
    let source = [16, 20, 24, 32, 48]
        .into_iter()
        .find(|&s| s >= px)
        .unwrap_or(256);
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    let mut icon = HICON::default();
    unsafe {
        SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info).ok()?;
        let _ = SHDefExtractIconW(
            PCWSTR(info.szPath.as_ptr()),
            info.iIcon,
            0,
            Some(&mut icon),
            None,
            source,
        );
    }
    from_icon(icon)
}

/// Takes over the icon.
pub fn from_icon(icon: HICON) -> Option<Picture> {
    if icon.is_invalid() {
        return None;
    }
    unsafe {
        let mut info = ICONINFO::default();
        let found = GetIconInfo(icon, &mut info);
        let _ = DestroyIcon(icon);
        found.ok()?;
        let colour = pixels(info.hbmColor, MOST_ICON).ok();
        let mask = pixels(info.hbmMask, MOST_ICON).ok();
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let (mut colour, mask) = (colour?, mask?);
        let no_alpha = colour.pixels.iter().skip(3).step_by(4).all(|&a| a == 0);
        for (c, m) in colour
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.pixels.as_chunks::<4>().0)
        {
            if no_alpha {
                // Old icons say what is see-through in a separate black and white picture.
                c[3] = 255 - m[0];
            }
            let a = c[3] as u32;
            c[..3]
                .iter_mut()
                .for_each(|v| *v = (*v as u32 * a / 255) as u8);
        }
        Some(colour)
    }
}

/// No icon is larger.
const MOST_ICON: i32 = 1024;

/// Why a bitmap of Windows could not be read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// Windows does not know it.
    Unknown,
    /// Larger than allowed.
    Size,
    /// It has no points at all.
    Empty,
    /// There is no memory for it.
    Memory,
    /// Windows did not give all rows.
    Rows,
}

/// Width, height and bits for each point, as far as they are known.
pub type Shape = (i32, i32, u16);

/// The points of a bitmap with at most so many on each side, whatever way they are kept in it.
pub fn pixels(bitmap: HBITMAP, most: i32) -> Result<Picture, (Refused, Shape)> {
    unsafe {
        let mut shape = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        if GetObjectW(bitmap.into(), size, Some((&raw mut shape).cast())) == 0 {
            return Err((Refused::Unknown, (0, 0, 0)));
        }
        let (w, h) = (shape.bmWidth, shape.bmHeight.saturating_abs());
        let refused = |why| Err((why, (w, h, shape.bmBitsPixel)));
        if w < 1 || h < 1 {
            return refused(Refused::Empty);
        }
        if w.max(h) > most {
            return refused(Refused::Size);
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative means from top to bottom.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bytes = w as usize * h as usize * 4;
        let mut pixels = Vec::new();
        if pixels.try_reserve_exact(bytes).is_err() {
            return refused(Refused::Memory);
        }
        pixels.resize(bytes, 0u8);
        let mut read = |bitmap| {
            let screen = GetDC(None);
            let points = Some(pixels.as_mut_ptr().cast());
            let rows = GetDIBits(
                screen,
                bitmap,
                0,
                h as u32,
                points,
                &mut info,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, screen);
            rows
        };
        let mut rows = read(bitmap);
        if rows != h {
            // Someone else may be using it at this moment, which does not keep it from being copied.
            if let Ok(copy) = CopyImage(HANDLE(bitmap.0), IMAGE_BITMAP, 0, 0, LR_CREATEDIBSECTION) {
                rows = read(HBITMAP(copy.0));
                let _ = DeleteObject(HGDIOBJ(copy.0));
            }
        }
        if rows != h {
            return refused(Refused::Rows);
        }
        Ok(Picture {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red in the first row from above, blue in all others.
    fn bitmap(w: i32, h: i32, bits: u16) -> HBITMAP {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: h,
                biPlanes: 1,
                biBitCount: bits,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let (rows, each) = (h.unsigned_abs() as usize, bits as usize / 8);
        let row = (w as usize * each).next_multiple_of(4);
        let mut points = std::ptr::null_mut();
        unsafe {
            let made = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut points, None, 0).unwrap();
            let all = std::slice::from_raw_parts_mut(points as *mut u8, row * rows);
            for (y, line) in all.chunks_exact_mut(row).enumerate() {
                let first = y == if h < 0 { 0 } else { rows - 1 };
                line.chunks_exact_mut(each)
                    .for_each(|p| p[if first { 2 } else { 0 }] = 255);
            }
            made
        }
    }

    fn is_right(picture: &Picture, w: u32, h: u32) {
        assert_eq!((picture.width, picture.height), (w, h));
        let at = |i: usize| &picture.pixels[i * 4..i * 4 + 3];
        assert_eq!(at(0), [0, 0, 255]);
        assert_eq!(at(w as usize), [255, 0, 0]);
        assert_eq!(at((w * h) as usize - 1), [255, 0, 0]);
    }

    #[test]
    fn bitmaps_of_all_kinds_are_read() {
        for (w, h, bits) in [(7, 5, 32), (7, -5, 32), (2001, 1080, 24), (4096, -9, 24)] {
            let made = bitmap(w, h, bits);
            is_right(
                &pixels(made, 4096).ok().unwrap(),
                w as u32,
                h.unsigned_abs(),
            );
            unsafe {
                // While someone else is drawing on it.
                let other = CreateCompatibleDC(None);
                let before = SelectObject(other, made.into());
                is_right(
                    &pixels(made, 4096).ok().unwrap(),
                    w as u32,
                    h.unsigned_abs(),
                );
                SelectObject(other, before);
                let _ = DeleteDC(other);
                let _ = DeleteObject(made.into());
            }
        }
    }

    #[test]
    fn icons_stand_on_what_can_be_seen() {
        let with = |rows: &[u8]| Picture {
            width: 2,
            height: rows.len() as u32,
            pixels: rows
                .iter()
                .flat_map(|&a| [0, 0, 0, 0, 9, 9, 9, a])
                .collect(),
        };
        assert_eq!(with(&[255, 255, 255, 255]).empty_below(), 0.0);
        // A faint shadow below it.
        assert_eq!(with(&[0, 255, 20, 0]).empty_below(), 0.5);
        assert_eq!(with(&[0, 0, 0, 0]).empty_below(), 0.0);
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        let made = bitmap(1025, 3, 24);
        assert_eq!(
            pixels(made, 1024).err(),
            Some((Refused::Size, (1025, 3, 24)))
        );
        let _ = unsafe { DeleteObject(made.into()) };
        let none = pixels(HBITMAP::default(), 1024);
        assert_eq!(none.err(), Some((Refused::Unknown, (0, 0, 0))));
    }
}
