//! The preview pane as the window sees it: which item it is about, what is known about that, and
//! what still has to be asked for. Nothing here waits: files are opened by workers and the helper.

pub mod bench;
pub mod link;
mod next;

use std::borrow::Cow;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::counts;
use super::icons::{Picture, What};
use super::pane::Message;
use super::render::{self, Hit, InPreview, PreviewScene};
use super::thumbs::{Thumb, Use, shown_as};
use super::weights::Told;
use super::{App, News};
use file_explorer::format;
use file_explorer::frame::Frame;
use file_explorer::grid::{Rect, line_height};
use file_explorer::listing::{self, Facts, Kind, Location};
use file_explorer::messages::{Ask, Codec, Pixels, Tell, Why};
use file_explorer::picture;
use file_explorer::preview::{self, Drawn, Pages, Parts, Scroller, Shape};
use file_explorer::sidebar::DriveKind;
use file_explorer::text::{self, Page};
use file_explorer::view::Total;
use file_explorer::words;
pub use link::Link;
use next::{Next, TIMER_NEXT};

/// Loading starts when nothing else was selected for this long, so that holding an arrow key loads
/// nothing. The first item after a pause is loaded at once.
const AFTER: u32 = 120;
const PAUSE: Duration = Duration::from_millis(250);
/// What takes longer than this shows its icon meanwhile. Sooner, it would only flicker.
const LATE: u32 = 300;
/// A picture is made for another size of the pane when that has stopped changing.
const ROOM_AFTER: u32 = 150;
/// The helper ends after this long without anything to do.
const REST: u32 = 20_000;
/// How often to look whether the helper still does something, and how long it may take to begin
/// with a file and to finish.
const GUARD: u32 = 500;
const BEGINS_WITHIN: Duration = Duration::from_millis(1500);
const ENDS_WITHIN: Duration = Duration::from_secs(20);

pub const TIMER_AFTER: usize = 10;
pub const TIMER_LATE: usize = 11;
pub const TIMER_ROOM: usize = 12;
pub const TIMER_REST: usize = 13;
pub const TIMER_GUARD: usize = 14;

fn explain(why: Why) -> Cow<'static, str> {
    let text = match why {
        Why::Damaged => words::preview::DAMAGED.now(),
        Why::Password => words::preview::PASSWORD.now(),
        Why::Unknown => words::preview::UNKNOWN.now(),
        Why::TooLarge => words::preview::TOO_LARGE.now(),
        Why::Online => words::preview::ONLINE.now(),
        Why::Unreadable => words::preview::UNREADABLE.now(),
        Why::Silent => words::preview::SILENT.now(),
        Why::Lacks(codec) => return words::preview::LACKS.with(codec.name()).into(),
    };
    text.into()
}

/// The item that the pane is about.
pub struct Subject {
    pub path: PathBuf,
    pub title: Vec<u16>,
    pub facts: Facts,
    /// The free space of a drive.
    pub free: String,
    /// How many things are in it.
    pub contains: Option<String>,
    /// How large the folder is.
    pub weight: Option<Told>,
    /// Where it lies, if that is not the folder on screen.
    pub folder: Option<Vec<u16>>,
    /// It is the folder on screen itself, because nothing is selected.
    pub here: bool,
    /// Several items are selected, and the others above are about one of them.
    pub several: Option<Rc<Several>>,
    pub kind: preview::Kind,
    /// Its icon, a better one if it has that, and the folder for icons of single items.
    pub what: What,
    pub own: Option<What>,
    pub place: Location,
    /// How its thumbnail is known among the items.
    pub thumb: Thumb,
}

impl Subject {
    /// Whether it is one folder.
    pub fn is_folder(&self) -> bool {
        let kind = self.facts.kind;
        self.several.is_none() && !kind.is_file() && !matches!(kind, Kind::Drive | Kind::Computer)
    }
}

/// What several selected items have together.
pub struct Several {
    /// Tells whether this is still about the same ones.
    of: (u64, usize, Total, Option<usize>),
    pub bytes: Option<u64>,
    /// The types by the end of the name, with how many there are; `None` for folders.
    pub types: Vec<(Option<Vec<u16>>, usize)>,
    /// The first few.
    pub stack: Vec<(What, Option<What>, Thumb)>,
}

pub enum Contents {
    /// Nothing is known yet.
    Nothing,
    /// Only the icon or thumbnail, and maybe why.
    Plain(Option<Cow<'static, str>>),
    /// The picture itself is with the renderer. This is its real size.
    Picture((u32, u32)),
    Text(Page),
    Document(Document),
    Player(Player),
}

pub struct Document {
    pub pages: Pages,
    drawn: Drawn,
}

/// A video or sound.
#[derive(Clone, Copy, Default)]
pub struct Player {
    pub video: bool,
    /// Whether the helper has it open.
    started: bool,
    pub playing: bool,
    /// Memory for graphics that it takes in the helper, in bytes.
    graphics: u64,
    pub at: f64,
    pub seconds: f64,
    /// Of the picture, if known.
    pub size: (u32, u32),
    /// It plays without its sound, for which Windows has nothing, and what kind that is.
    pub mute: Option<Option<Codec>>,
}

/// What is being dragged in the pane, with the distance from its start to the mouse.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Edge(f32),
    Scrollbar(f32),
    Seek,
    Volume,
    Text,
}

/// An answer of the helper that is still to come.
struct Waiting {
    since: Instant,
    began: bool,
}

pub struct Preview {
    pub open: bool,
    pub width: Option<f32>,
    pub subject: Option<Subject>,
    /// Changes with everything that is asked, so that late answers find nobody.
    ticket: u64,
    tickets: u64,
    /// The picture that probably comes next, and where the person goes.
    next: Option<Next>,
    pub way: next::Way,
    /// Whether loading has begun.
    asked: bool,
    changed: Option<Instant>,
    /// Loading takes so long that the icon is shown.
    pub late: bool,
    pub contents: Contents,
    /// The room that the picture on its way is made for.
    room: (u32, u32),
    pub scroll: Scroller,
    pub parts: Parts,
    /// Its bar for scrolling, and whether everything in the pane moves with it.
    bar: Rect,
    whole: bool,
    /// All of what takes the most space in folders is shown. Stays while the program runs.
    more: bool,
    /// What there was to see last, for as long as nothing is known of the next.
    shape: Shape,
    several: Option<Rc<Several>>,
    drag: Option<Drag>,
    link: Option<Link>,
    links: u64,
    ready: bool,
    waiting: Option<Waiting>,
    pub volume: f32,
    pub muted: bool,
    /// A drive that someone wants to take out.
    held: Option<String>,
    /// While measuring: when the contents were on screen for the first time.
    pub shown_after: Option<Duration>,
    /// What Windows said when the last file could not be shown.
    code: u32,
    /// How many frames of a video came.
    frames: usize,
}

/// What a worker found out about a file.
pub struct Look {
    size: u64,
    modified: u64,
    folder: bool,
    found: Found,
}

enum Found {
    Text(Page),
    Nothing(Option<&'static str>),
}

impl Several {
    pub fn title(&self) -> String {
        words::common::ITEMS_SELECTED.with(format::grouped(self.of.2.items))
    }
}

/// Of more items than this, the types are not counted.
const MOST_TYPED: usize = 5000;
/// So many of them are told.
const MOST_TYPES: usize = 5;

impl Preview {
    pub fn new(open: bool, width: Option<f32>) -> Self {
        Preview {
            open,
            width,
            subject: None,
            ticket: 0,
            tickets: 0,
            next: None,
            way: next::Way::default(),
            asked: false,
            changed: None,
            late: false,
            contents: Contents::Nothing,
            room: (0, 0),
            scroll: Scroller::default(),
            parts: Parts::default(),
            bar: Rect::default(),
            whole: false,
            more: false,
            shape: Shape::Icon,
            several: None,
            drag: None,
            link: None,
            links: 0,
            ready: false,
            waiting: None,
            volume: 1.0,
            muted: false,
            held: None,
            shown_after: None,
            code: 0,
            frames: 0,
        }
    }

    fn new_ticket(&mut self) {
        self.tickets += 1;
        self.ticket = self.tickets;
    }

    /// The memory of the helper, in bytes.
    pub fn memory(&self) -> usize {
        self.link.as_ref().map_or(0, Link::memory)
    }

    /// The part of it on the graphics card. Only videos use one there.
    pub fn graphics_memory(&self) -> u64 {
        match &self.contents {
            Contents::Player(p) => p.graphics,
            _ => 0,
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn dragging_edge(&self) -> bool {
        matches!(self.drag, Some(Drag::Edge(_)))
    }

    pub fn is_text(&self) -> bool {
        matches!(self.contents, Contents::Text(_))
    }

    /// Whether what was asked for is there, or never will be.
    fn settled(&self) -> bool {
        self.asked && self.waiting.is_none() && !matches!(self.contents, Contents::Nothing)
    }

    /// What the pane shows, for the report of a measurement.
    fn described(&self) -> String {
        match &self.contents {
            Contents::Nothing => "nothing".into(),
            Contents::Plain(None) => "icon".into(),
            Contents::Plain(Some(why)) => format!("icon ({why} {:X})", self.code),
            Contents::Picture((w, h)) => format!("picture of {w} x {h}"),
            Contents::Text(page) => format!("text of {} rows", page.rows()),
            Contents::Document(doc) => format!("document of {} pages", doc.pages.len()),
            Contents::Player(p) => {
                let what = if p.video { "video" } else { "sound" };
                let mute = match p.mute {
                    Some(codec) => {
                        format!(", without its sound ({})", codec.map_or("?", Codec::name))
                    }
                    None => String::new(),
                };
                let (w, h) = p.size;
                format!("{what} of {:.1} s, {w} x {h}{mute}", p.seconds)
            }
        }
    }

    fn player(&mut self) -> Option<&mut Player> {
        match &mut self.contents {
            Contents::Player(p) => Some(p),
            _ => None,
        }
    }

    /// The line in which the handle of the scrollbar moves.
    fn bar(&self) -> Rect {
        self.bar
    }

    /// What to draw in `area`.
    pub fn scene(&self, frame: &Frame, hover: Option<Hit>) -> Option<PreviewScene<'_>> {
        Some(PreviewScene {
            area: frame.preview()?,
            hot_edge: self.dragging_edge() || hover == Some(Hit::PreviewEdge),
            subject: self.subject.as_ref(),
            contents: &self.contents,
            parts: self.parts,
            scroll: self.scroll.at,
            thumb: self.scroll.thumb(self.bar()),
            hover: match hover {
                Some(Hit::Preview(on)) => Some(on),
                _ => None,
            },
            loading: !self.asked || self.waiting.is_some(),
            late: self.late,
            volume: self.loudness(),
        })
    }

    fn loudness(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    fn marked(&self) -> Option<&[u16]> {
        match &self.contents {
            Contents::Text(page) => page.marked_text(),
            _ => None,
        }
    }
}

impl Player {
    fn can_seek(&self) -> bool {
        self.seconds > 0.0
    }
}

/// Reads what the list of the folder does not tell, and the start of a text. Runs on a worker.
fn look(path: PathBuf, read: bool) -> Look {
    use std::io::ErrorKind::NotFound;
    let failed = |gone: bool| Look {
        size: 0,
        modified: 0,
        folder: false,
        found: Found::Nothing((!gone).then_some(words::preview::UNREADABLE.now())),
    };
    let about = match std::fs::metadata(&path) {
        Ok(about) => about,
        Err(e) => return failed(e.kind() == NotFound),
    };
    let mut out = Look {
        size: about.file_size(),
        modified: about.last_write_time(),
        folder: about.is_dir(),
        found: Found::Nothing(None),
    };
    if out.folder || !read {
        return out;
    }
    if listing::only_online(about.file_attributes()) {
        out.found = Found::Nothing(Some(words::preview::ONLINE.now()));
        return out;
    }
    let mut bytes = Vec::new();
    // A program that writes the file meanwhile, or removes it, is not in the way.
    let read = std::fs::File::open(&path)
        .and_then(|f| f.take(text::MOST_BYTES as u64 + 1).read_to_end(&mut bytes));
    if read.is_err() {
        out.found = Found::Nothing(Some(words::preview::UNREADABLE.now()));
        return out;
    }
    let cut = bytes.len() > text::MOST_BYTES;
    bytes.truncate(text::MOST_BYTES);
    if bytes.is_empty() {
        out.found = Found::Nothing(Some(words::preview::EMPTY.now()));
    } else if let Some((encoding, mark)) = text::recognise(&bytes) {
        let units = text::decode(&bytes[mark..], encoding, old_letters);
        out.found = Found::Text(Page::new(units, cut));
    }
    out
}

/// Letters of the encoding that Windows used before Unicode, for the language of this PC.
fn old_letters(bytes: &[u8]) -> Vec<u16> {
    // No such letter becomes more than one unit.
    let mut out = vec![0; bytes.len()];
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let n = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut out)) };
    out.truncate(n.max(0) as usize);
    out
}

fn into_picture(p: Pixels) -> Picture {
    Picture {
        width: p.width,
        height: p.height,
        pixels: p.bytes,
    }
}

impl App {
    fn preview_timer(&self, timer: usize, time: u32) {
        unsafe { SetTimer(Some(self.hwnd), timer, time, None) };
    }

    pub fn toggle_preview(&mut self) {
        self.hide_tip();
        let there = self.frame().preview().is_some();
        if there {
            self.take_picture(super::render::Taken::Preview);
        }
        let places = self.places_of_files();
        self.preview.open = !self.preview.open;
        self.fit();
        // What is selected stays in sight, although there are other columns now.
        let p = self.tabs.now.active;
        self.selection_changed(p, false);
        self.redraw();
        if self.frame().preview().is_some() != there {
            self.preview_moves(!there, places);
        }
    }

    /// Looks whether the pane still shows the right item. Called for every picture of the window,
    /// so that nothing that changes the selection has to think of it.
    pub fn sync_preview(&mut self) {
        let Some(area) = self.frame().preview() else {
            if self.preview.subject.is_some() || self.preview.link.is_some() {
                self.drop_subject();
                self.preview.link = None;
                self.preview.ready = false;
                self.preview_timer(super::TIMER_TIDY, super::TIDY_AFTER);
            }
            return;
        };
        let pane = self.tabs.now.pane();
        // Reading the same folder again is no reason to blink.
        let kept = pane.loading && self.preview.subject.is_some() && {
            let subject = self.preview.subject.as_ref();
            pane.shown.1 == *pane.here() && subject.is_some_and(|s| s.place == pane.shown.1)
        };
        if !kept {
            match self.subject() {
                None if self.preview.subject.is_none() => {}
                None => self.drop_subject(),
                Some(new) => self.take_subject(new),
            }
        }
        self.place_preview(area);
    }

    /// What is selected in the active pane.
    fn subject(&mut self) -> Option<Subject> {
        let pane = self.tabs.now.pane();
        let Some(i) = pane.view.selected else {
            return self.subject_here();
        };
        let (kind, path) = pane.item(i)?;
        let items = &pane.view.items;
        let (what, own) = render::icon_of(&pane.shown, items, &self.sidebar, i);
        let drive = (kind == Kind::Drive).then(|| self.sidebar.drive(items.name(i)));
        let mut out = Subject {
            title: render::title_of(items, &self.sidebar, i).into_owned(),
            facts: items.facts(i),
            free: drive.flatten().map_or(String::new(), |d| d.free_of()),
            contains: None,
            weight: None,
            folder: match items.is_bin() {
                true => Some(items.folder(i).to_vec()).filter(|f| !f.is_empty()),
                false => (pane.shows_results() || kind.pinned())
                    .then(|| listing::folder_of(&listing::wide(path.as_os_str())).to_vec()),
            },
            here: false,
            several: None,
            kind: match kind.is_file() {
                true => preview::kind(listing::last_part(items.name(i))),
                false => preview::Kind::Plain,
            },
            what,
            own,
            place: pane.shown.1.clone(),
            thumb: Thumb::new(&path, shown_as(pane.view.grid.cards)),
            path,
        };
        if pane.view.count_selected() > 1 {
            out.several = self.several();
            out.kind = preview::Kind::Plain;
        } else if kind != Kind::Drive && kind != Kind::Computer && !kind.is_file() {
            out.contains = self.count(&out.path);
            out.weight = self.weight_of(&out.path);
        }
        Some(out)
    }

    /// How many things are in a folder of this PC, as soon as that is known.
    pub fn count(&mut self, path: &Path) -> Option<String> {
        let drive = self.sidebar.drive_of(path)?;
        if !matches!(drive.kind, DriveKind::Fixed | DriveKind::Removable) {
            return None;
        }
        self.counts.of(path, self.show_hidden, &self.post)
    }

    /// The folder on screen, which the pane is about when nothing is selected.
    fn subject_here(&self) -> Option<Subject> {
        let pane = self.tabs.now.pane();
        if pane.loading || pane.message.as_ref().is_some_and(|m| *m != Message::Empty) {
            return None;
        }
        let path = match pane.here() {
            Location::Folder(path) => path.clone(),
            Location::Drives => PathBuf::new(),
            Location::Home | Location::Bin => return None,
        };
        let drive = self.sidebar.drive(&listing::wide(path.as_os_str()));
        let kind = match pane.here() {
            _ if drive.is_some() => Kind::Drive,
            Location::Drives => Kind::Computer,
            _ => Kind::Folder,
        };
        let drives = *pane.here() == Location::Drives;
        let title = match drive {
            Some(d) => d.title(),
            None => pane.label(),
        };
        Some(Subject {
            title: title.encode_utf16().collect(),
            facts: Facts::new(kind),
            free: drive.map_or(String::new(), |d| d.free_of()),
            contains: Some(match pane.view.full().len() {
                // Drives are no folders.
                1 if drives => words::common::ONE_ITEM.now().into(),
                n if drives => words::common::ITEMS.with(format::grouped(n)),
                n => counts::told((pane.view.folders, n - pane.view.folders)),
            }),
            weight: (kind == Kind::Folder)
                .then(|| self.weight_of(&path))
                .flatten(),
            folder: None,
            here: true,
            several: None,
            kind: preview::Kind::Plain,
            what: What::Folder,
            own: None,
            place: pane.shown.1.clone(),
            thumb: Thumb::new(Path::new(""), Use::Tile),
            path,
        })
    }

    fn several(&mut self) -> Option<Rc<Several>> {
        let pane = self.tabs.now.pane();
        let view = &pane.view;
        let total = view.total();
        let of = (pane.shown.0, view.items.len(), total, view.selected);
        if let Some(kept) = self.preview.several.as_ref().filter(|s| s.of == of) {
            return Some(kept.clone());
        }
        let marks = view.all_selected();
        let stack = marks.iter().take(3).map(|i| {
            let (what, own) = render::icon_of(&pane.shown, &view.items, &self.sidebar, i);
            let path = render::path_in(&pane.shown.1, &view.items.path(i));
            let thumb = Thumb::new(&path, shown_as(view.grid.cards));
            (what, own, thumb)
        });
        let stack = stack.collect();
        let mut types: Vec<(Option<Vec<u16>>, usize)> = Vec::new();
        if total.items <= MOST_TYPED {
            for i in marks.iter() {
                let file = view.items.kind(i).is_file();
                let ext = file.then(|| render::folded_extension(view.items.name(i)));
                match types.iter_mut().find(|t| t.0 == ext) {
                    Some(t) => t.1 += 1,
                    None => types.push((ext, 1)),
                }
            }
            types.sort_by_key(|t| std::cmp::Reverse(t.1));
            types.truncate(MOST_TYPES);
        }
        let new = Rc::new(Several {
            of,
            bytes: (total.folders < total.items).then_some(total.bytes),
            types,
            stack,
        });
        self.preview.several = Some(new.clone());
        Some(new)
    }

    fn drop_subject(&mut self) {
        self.preview.next = None;
        self.drop_contents(true);
    }

    /// Everything about the present item. What the helper does goes on if it is still wanted.
    fn drop_contents(&mut self, stops: bool) {
        let p = &mut self.preview;
        p.subject = None;
        p.contents = Contents::Nothing;
        p.waiting = None;
        p.changed = None;
        p.new_ticket();
        p.scroll = Scroller::default();
        if p.drag.is_some_and(|d| !matches!(d, Drag::Edge(_))) {
            p.drag = None;
        }
        if let Some(link) = p.link.as_ref().filter(|_| stops) {
            link.ask(Ask::Stop);
        }
        if let Some(r) = &mut self.renderer {
            r.forget_preview();
        }
    }

    fn take_subject(&mut self, mut new: Subject) {
        let p = &mut self.preview;
        if let Some(old) = &mut p.subject
            && old.path == new.path
            && old.here == new.here
            && old.several.is_some() == new.several.is_some()
        {
            let known = new.facts.modified != 0 || new.facts.size != 0;
            let changed = known
                && (old.facts.modified, old.facts.size) != (new.facts.modified, new.facts.size);
            if !known {
                // On the Home page, only a worker has found these out.
                (new.facts.modified, new.facts.size) = (old.facts.modified, old.facts.size);
            }
            let playing = matches!(p.contents, Contents::Player(Player { started: true, .. }));
            let plain = new.kind == preview::Kind::Plain;
            *old = new;
            if changed && !playing && !plain {
                // The old contents stay until the new ones are there.
                p.asked = false;
                self.preview_timer(TIMER_AFTER, AFTER);
            }
            return;
        }
        let quick = p.changed.is_none_or(|t| t.elapsed() > PAUSE);
        let plain = new.kind == preview::Kind::Plain;
        let next = self.preview.next.take().filter(|next| next.is(&new));
        self.drop_contents(next.is_none());
        self.note_way();
        let p = &mut self.preview;
        p.subject = Some(new);
        p.changed = Some(Instant::now());
        p.asked = false;
        p.late = false;
        p.shown_after = None;
        p.code = 0;
        if plain {
            p.contents = Contents::Plain(None);
        }
        if let Some(next) = next {
            self.show_next(next);
        } else if quick {
            self.load_preview();
        } else {
            self.preview_timer(TIMER_AFTER, AFTER);
        }
    }

    /// The new item is the one that was read in advance, or that is being read.
    fn show_next(&mut self, next: Next) {
        let p = &mut self.preview;
        (p.asked, p.ticket, p.room) = (true, next.ticket, next.room);
        p.way.used += 1;
        let Some((full, pixels)) = next.ready else {
            p.waiting = Some(Waiting {
                since: Instant::now(),
                began: next.began,
            });
            self.preview_timer(TIMER_GUARD, GUARD);
            return self.preview_timer(TIMER_LATE, LATE);
        };
        p.contents = Contents::Picture(full);
        self.show_pixels(0, pixels);
        self.preview_timer(TIMER_NEXT, next::AFTER);
    }

    /// Starts reading the item, now that it stays selected.
    pub fn load_preview(&mut self) {
        let room = self.preview_room();
        let p = &mut self.preview;
        let Some(subject) = p.subject.as_ref().filter(|_| !p.asked) else {
            return;
        };
        let volume = listing::volume(&subject.path);
        if p.held.as_ref() == Some(&volume) {
            return;
        }
        p.asked = true;
        // The helper does one thing at a time, and this comes first.
        p.next.take_if(|next| next.ready.is_none());
        p.tickets += 1;
        p.ticket = p.tickets;
        let ticket = p.ticket;
        let path = listing::wide(subject.path.as_os_str());
        let facts = subject.facts;
        // Favourites and folders on the Home page are only known by their path.
        let look_at = facts.modified == 0
            && !matches!(facts.kind, Kind::Drive | Kind::Computer)
            && subject.several.is_none();
        let read = subject.kind == preview::Kind::Unknown;
        if look_at || read {
            let (post, file) = (self.post.clone(), subject.path.clone());
            std::thread::spawn(move || {
                post.send(News::Looked(ticket, look(file, read)));
            });
        }
        let ask = match subject.kind {
            preview::Kind::Picture => Ask::Picture { ticket, path, room },
            preview::Kind::Pdf => Ask::Document { ticket, path },
            preview::Kind::Video | preview::Kind::Sound => Ask::Facts { ticket, path },
            preview::Kind::Unknown | preview::Kind::Plain => {
                if !p.late {
                    self.preview_timer(TIMER_LATE, LATE);
                }
                return;
            }
        };
        if let preview::Kind::Video | preview::Kind::Sound = subject.kind {
            // The thumbnail and the button need not wait for more.
            p.contents = Contents::Player(Player {
                video: subject.kind == preview::Kind::Video,
                ..Player::default()
            });
        }
        p.room = room;
        self.ask_helper(ask);
        self.preview_timer(TIMER_LATE, LATE);
    }

    /// Asks something that has an answer.
    fn ask_helper(&mut self, ask: Ask) {
        self.preview.waiting = Some(Waiting {
            since: Instant::now(),
            began: false,
        });
        self.preview_timer(TIMER_GUARD, GUARD);
        self.tell_helper(ask);
    }

    /// Starts the helper if it is not there.
    fn tell_helper(&mut self, ask: Ask) {
        let p = &mut self.preview;
        if p.link.is_none() {
            p.links += 1;
            p.ready = false;
            p.link = Some(Link::new(p.links, self.post.clone()));
        }
        if let Some(link) = &self.preview.link {
            link.ask(ask);
        }
        self.preview_timer(TIMER_REST, REST);
    }

    /// The room for a picture, in real pixels.
    fn preview_room(&self) -> (u32, u32) {
        let parts = &self.preview.parts;
        let c = match self.preview.contents {
            Contents::Text(_) | Contents::Document(_) => parts.contents,
            _ => parts.most,
        };
        let scale = self.dpi() / 96.0;
        let px = |v: f32| (v * scale).floor().max(1.0) as u32;
        (px(c.w), px(c.h))
    }

    /// Finds out where everything in the pane is.
    fn place_preview(&mut self, area: Rect) {
        let scale = self.dpi() as f64 / 96.0;
        let p = &mut self.preview;
        let Some(subject) = &p.subject else { return };
        let width = area.w - 2.0 * preview::PAD;
        let (mut lines, mut facts) = (1, 0.0);
        if let Some(r) = &mut self.renderer {
            (lines, facts) = r.describe(subject, &p.contents, width);
            let shape = r.preview_shape(subject, &p.contents, p.late);
            p.shape = shape.unwrap_or(match p.shape {
                // These would take away the place of the name for a moment.
                Shape::Text | Shape::Pages | Shape::Nothing | Shape::Stack => Shape::Icon,
                old => old,
            });
        }
        let player = matches!(p.contents, Contents::Player(_));
        p.parts = preview::parts(area, lines, facts, p.shape, player);
        p.whole = subject.is_folder();
        let c = if p.whole { area } else { p.parts.contents };
        p.bar = Rect {
            x: if p.whole {
                area.x + area.w - 10.0
            } else {
                c.x + c.w + 2.0
            },
            w: 8.0,
            ..c
        };
        if p.whole {
            let (told, more) = (subject.weight.as_ref(), p.more);
            let (list, button) = match &mut self.renderer {
                Some(r) => r.list_largest(told, width, more),
                None => Default::default(),
            };
            let high = p.parts.with_list(area, list, button, 0.0);
            p.scroll.set_room(high as f64, area.h as f64);
            let by = (p.scroll.at * scale).round() / scale;
            p.parts.with_list(area, 0.0, (0.0, 0.0), by as f32);
        }
        let whole = p.whole;
        let room = p.parts.contents;
        match &mut p.contents {
            Contents::Text(page) => {
                let cell = self.renderer.as_mut().map_or(7.0, |r| r.code_width());
                // The row at the top stays there when rows get longer or shorter.
                let first = page
                    .row_range((p.scroll.at / line_height() as f64) as usize)
                    .start;
                if page.wrap((room.w / cell) as usize) {
                    if let Some(r) = &mut self.renderer {
                        r.forget_rows();
                    }
                    let height = page.rows() as f64 * line_height() as f64;
                    p.scroll.set_room(height, room.h as f64);
                    if first > 0 {
                        p.scroll
                            .jump(page.row_of(first) as f64 * line_height() as f64);
                    }
                }
                let rows = page.rows() + if page.cut { 2 } else { 0 };
                let height = rows as f64 * line_height() as f64;
                p.scroll.set_room(height, room.h as f64);
            }
            Contents::Document(doc) => {
                let moved = doc.pages.set_width(room.w, p.scroll.at);
                p.scroll.shift(moved);
                p.scroll.set_room(doc.pages.height(), room.h as f64);
            }
            _ if whole => {}
            _ => p.scroll = Scroller::default(),
        }
        self.want_pages();
        let made_for = self.preview.room;
        let room = self.preview_room();
        if made_for == room || !self.preview.asked {
            return;
        }
        match self.preview.contents {
            Contents::Picture(full) => {
                if picture::fit_box(full.0, full.1, room)
                    != picture::fit_box(full.0, full.1, made_for)
                {
                    self.preview_timer(TIMER_ROOM, ROOM_AFTER);
                }
            }
            Contents::Player(Player {
                started: true,
                video: true,
                ..
            }) => {
                self.preview.room = room;
                self.tell_helper(Ask::Room(room.0, room.1));
            }
            _ => {}
        }
    }

    /// Asks for the pages on screen and beside it, and drops all others.
    fn want_pages(&mut self) {
        let scale = self.dpi() / 96.0;
        let p = &mut self.preview;
        let (Contents::Document(doc), Some(r)) = (&mut p.contents, &mut self.renderer) else {
            return;
        };
        let seen = doc.pages.visible(p.scroll.at, p.parts.contents.h);
        let near = doc.pages.near(&seen);
        r.keep_pages(&near);
        let width = (p.parts.contents.w * scale).round() as u32;
        let Some(wanted) = doc.drawn.want(&seen, &near, width) else {
            return;
        };
        let ticket = p.ticket;
        self.tell_helper(Ask::Pages {
            ticket,
            width,
            pages: wanted,
        });
    }

    /// The graphics had to start over, and all pictures are gone.
    pub fn preview_pictures_lost(&mut self) {
        match &mut self.preview.contents {
            Contents::Picture(_) => self.preview.asked = false,
            Contents::Document(doc) => return doc.drawn = Drawn::default(),
            Contents::Player(Player { started: true, .. }) => {
                let (w, h) = self.preview.room;
                return self.tell_helper(Ask::Room(w, h));
            }
            _ => return,
        }
        self.load_preview();
    }

    /// Notes when the contents were first on screen, right after drawing.
    pub fn preview_drawn(&mut self) {
        let p = &mut self.preview;
        if p.shown_after.is_some() || !p.settled() {
            return;
        }
        let there = match &p.contents {
            Contents::Document(_) => self.renderer.as_ref().is_some_and(|r| r.has_pages()),
            _ => true,
        };
        if there {
            p.shown_after = p.changed.map(|t| t.elapsed());
        }
    }

    pub fn preview_timed(&mut self, timer: usize) {
        let _ = unsafe { KillTimer(Some(self.hwnd), timer) };
        match timer {
            TIMER_AFTER => {
                self.load_preview();
                self.redraw();
            }
            TIMER_LATE => {
                self.preview.late = true;
                self.redraw();
            }
            TIMER_ROOM => {
                if matches!(self.preview.contents, Contents::Picture(_))
                    && !self.preview.dragging_edge()
                {
                    self.preview.asked = false;
                    self.load_preview();
                } else if self.preview.dragging_edge() {
                    self.preview_timer(TIMER_ROOM, ROOM_AFTER);
                }
            }
            TIMER_REST => {
                let p = &mut self.preview;
                let used = match &p.contents {
                    Contents::Document(_) => true,
                    Contents::Player(player) => player.started,
                    _ => p.waiting.is_some(),
                };
                if used {
                    self.preview_timer(TIMER_REST, REST);
                } else {
                    p.next.take_if(|next| next.ready.is_none());
                    p.link = None;
                    p.ready = false;
                }
            }
            TIMER_NEXT => self.read_next_picture(),
            _ => self.guard_helper(),
        }
    }

    /// Ends a helper that a file keeps busy forever.
    fn guard_helper(&mut self) {
        let p = &mut self.preview;
        let Some(waiting) = &p.waiting else { return };
        let since = waiting.since.elapsed();
        if since > ENDS_WITHIN {
            p.link = None;
            return self.preview_failed(words::preview::DAMAGED.now());
        }
        if p.ready && !waiting.began && since > BEGINS_WITHIN {
            // Still busy with something older that nobody wants to see any more.
            p.link = None;
            p.waiting = None;
            p.asked = false;
            return self.load_preview();
        }
        self.preview_timer(TIMER_GUARD, GUARD);
    }

    fn preview_failed(&mut self, why: impl Into<Cow<'static, str>>) {
        let p = &mut self.preview;
        p.waiting = None;
        if p.link.is_none() {
            p.ready = false;
        }
        p.contents = Contents::Plain(Some(why.into()));
        if let Some(r) = &mut self.renderer {
            r.forget_preview();
        }
        self.redraw();
    }

    pub fn looked(&mut self, ticket: u64, look: Look) {
        let p = &mut self.preview;
        let Some(subject) = p.subject.as_mut().filter(|_| p.ticket == ticket) else {
            return;
        };
        if subject.facts.modified == 0 && !subject.here || subject.here && look.modified != 0 {
            (subject.facts.modified, subject.facts.size) = (look.modified, look.size);
        }
        if subject.kind == preview::Kind::Unknown {
            match look.found {
                Found::Text(page) => {
                    let again = p.is_text();
                    p.contents = Contents::Text(page);
                    if !again {
                        p.scroll = Scroller::default();
                    }
                    if let Some(r) = &mut self.renderer {
                        r.forget_rows();
                    }
                }
                Found::Nothing(why) => p.contents = Contents::Plain(why.map(Into::into)),
            }
        }
        self.redraw();
    }

    pub fn helper_ended(&mut self, id: u64) {
        let p = &mut self.preview;
        if p.link.as_ref().is_none_or(|l| l.id != id) {
            return;
        }
        p.next = None;
        p.link = None;
        p.ready = false;
        let used = match &p.contents {
            Contents::Document(_) => true,
            Contents::Player(player) => player.started || p.waiting.is_some(),
            _ => p.waiting.is_some(),
        };
        if used {
            self.preview_failed(words::preview::DAMAGED.now());
        }
    }

    pub fn helper_told(&mut self, id: u64, tell: Tell) {
        let p = &mut self.preview;
        if p.link.as_ref().is_none_or(|l| l.id != id) {
            return;
        }
        let now = p.ticket;
        let Some(tell) = self.next_told(tell) else {
            return;
        };
        let p = &mut self.preview;
        match tell {
            Tell::Ready => {
                p.ready = true;
                if let Some(w) = &mut p.waiting {
                    // Windows took its time to start it, which is not the fault of the file.
                    w.since = Instant::now();
                }
            }
            Tell::Began(ticket) => {
                if let Some(w) = p.waiting.as_mut().filter(|_| ticket == now) {
                    w.began = true;
                }
            }
            Tell::Picture {
                ticket,
                full,
                pixels,
            } if ticket == now => {
                p.waiting = None;
                p.contents = Contents::Picture(full);
                self.show_pixels(0, pixels);
                self.preview_timer(TIMER_NEXT, next::AFTER);
            }
            Tell::Facts {
                ticket,
                size,
                seconds,
            } if ticket == now => {
                p.waiting = None;
                if let Some(player) = p.player() {
                    if size.0 > 0 && size.1 > 0 {
                        player.size = size;
                    }
                    if seconds > 0.0 && !player.started {
                        player.seconds = seconds;
                    }
                }
            }
            Tell::Document {
                ticket,
                pages,
                first,
            } if ticket == now => {
                p.waiting = None;
                if pages == 0 {
                    return self.preview_failed(words::preview::EMPTY.now());
                }
                let again = matches!(p.contents, Contents::Document(_));
                p.contents = Contents::Document(Document {
                    pages: Pages::new(pages as usize, first),
                    drawn: Drawn::default(),
                });
                if !again {
                    p.scroll = Scroller::default();
                }
                if let Some(r) = &mut self.renderer {
                    r.forget_preview();
                }
            }
            Tell::Shapes {
                ticket,
                from,
                shapes,
            } if ticket == now => {
                if let Contents::Document(doc) = &mut p.contents {
                    let moved = doc.pages.learn(from as usize, &shapes, p.scroll.at);
                    p.scroll.shift(moved);
                }
            }
            Tell::Page {
                ticket,
                page,
                width,
                pixels,
            } if ticket == now => {
                if let Contents::Document(doc) = &mut p.contents
                    && (page as usize) < doc.pages.len()
                {
                    doc.drawn.arrived(page, width);
                    self.show_pixels(page as usize, pixels);
                }
            }
            Tell::Frame { ticket, pixels } => {
                if ticket == now {
                    p.frames += 1;
                    self.show_pixels(0, pixels);
                }
                self.tell_helper(Ask::Taken);
            }
            Tell::Playing {
                ticket,
                at,
                seconds,
                playing,
                video,
                graphics,
            } if ticket == now => {
                p.waiting = None;
                let seeking = p.drag == Some(Drag::Seek);
                if let Some(player) = p.player() {
                    if !seeking {
                        player.at = at;
                    }
                    if seconds > 0.0 {
                        player.seconds = seconds;
                    }
                    player.playing = playing;
                    player.video |= video;
                    player.graphics = graphics;
                }
            }
            Tell::Mute { ticket, codec } if ticket == now => {
                if let Some(player) = p.player() {
                    player.mute = Some(codec);
                }
            }
            Tell::Failed { ticket, why, code } if ticket == now => {
                p.waiting = None;
                p.code = code;
                let online = why == Why::Online;
                if let Some(player) = p.player().filter(|_| !online) {
                    if player.started {
                        self.preview_failed(explain(why));
                    }
                    // Not even its length is known, but it may play all the same.
                } else {
                    self.preview_failed(explain(why));
                }
            }
            _ => return,
        }
        self.redraw();
    }

    fn show_pixels(&mut self, n: usize, pixels: Pixels) {
        if let Some(r) = &mut self.renderer {
            let _ = r.add_preview(n, &into_picture(pixels));
        }
    }

    /// Someone wants to take out this drive.
    pub fn preview_let_go(&mut self, volume: String) {
        self.gather_let_go();
        self.measure_let_go();
        self.next_let_go();
        let subject = self.preview.subject.as_ref();
        if subject.is_some_and(|s| listing::volume(&s.path) == volume) {
            // Ending the helper closes its files at once.
            self.preview.link = None;
            self.preview.ready = false;
            self.preview.waiting = None;
            if matches!(
                self.preview.contents,
                Contents::Player(_) | Contents::Document(_)
            ) {
                self.preview.contents = Contents::Plain(None);
            }
            self.preview.held = Some(volume);
            self.redraw();
        }
    }

    pub fn preview_resume(&mut self) {
        self.gather_resume();
        self.preview.held = None;
    }

    // Playing ---------------------------------------------------------------

    /// Plays or pauses. Returns false if there is nothing to play.
    pub fn play_or_pause(&mut self) -> bool {
        let (room, volume) = (self.preview_room(), self.preview.loudness());
        let p = &mut self.preview;
        let ticket = p.ticket;
        let path = p
            .subject
            .as_ref()
            .map(|s| listing::wide(s.path.as_os_str()));
        let (Some(player), Some(path)) = (p.player(), path) else {
            return false;
        };
        player.playing = !player.playing;
        if player.started {
            let pause = !player.playing;
            self.tell_helper(Ask::Pause(pause));
        } else {
            player.started = true;
            let video = player.video;
            p.room = room;
            self.ask_helper(Ask::Play {
                ticket,
                path,
                room,
                volume,
                video,
            });
        }
        self.redraw();
        true
    }

    fn seek_preview(&mut self, x: f32) {
        let part = preview::part_at(self.preview.parts.seek, x);
        let Some(player) = self.preview.player() else {
            return;
        };
        if !player.can_seek() {
            return;
        }
        let at = part * player.seconds;
        self.preview_seek_to(at);
    }

    fn preview_seek_to(&mut self, at: f64) {
        let Some(player) = self.preview.player() else {
            return;
        };
        player.at = at;
        let started = player.started;
        if !started {
            self.play_or_pause();
        }
        self.tell_helper(Ask::Seek(at));
        self.redraw();
    }

    fn set_preview_volume(&mut self, volume: f32, muted: bool) {
        (self.preview.volume, self.preview.muted) = (volume, muted);
        let loudness = self.preview.loudness();
        if self.preview.player().is_some_and(|p| p.started) {
            self.tell_helper(Ask::Volume(loudness));
        }
        self.redraw();
    }

    // Input -----------------------------------------------------------------

    pub fn hit_preview(&self, x: f32, y: f32) -> Option<Hit> {
        let frame = self.frame();
        if frame.preview_edge().is_some_and(|r| r.contains(x, y)) {
            return Some(Hit::PreviewEdge);
        }
        if !frame.preview()?.contains(x, y) {
            return None;
        }
        let p = &self.preview;
        let parts = &p.parts;
        let on = match () {
            _ if p.subject.is_none() => InPreview::Nothing,
            _ if p.scroll.thumb(p.bar()).is_some() && p.bar().contains(x, y) => {
                InPreview::Scrollbar
            }
            _ if parts.more.contains(x, y) => InPreview::More,
            _ if parts.button.contains(x, y) => InPreview::Play,
            _ if parts.sound.contains(x, y) => InPreview::Sound,
            _ if parts.volume.contains(x, y) => InPreview::Volume,
            _ if parts.seek.contains(x, y) => InPreview::Seek,
            _ if parts.contents.contains(x, y) => InPreview::Contents,
            _ => InPreview::Nothing,
        };
        Some(Hit::Preview(on))
    }

    /// The place in the text at the mouse.
    fn preview_text_at(&self, x: f32, y: f32) -> Option<usize> {
        let Contents::Text(page) = &self.preview.contents else {
            return None;
        };
        let c = self.preview.parts.contents;
        let row = ((y - c.y) as f64 + self.preview.scroll.at) / line_height() as f64;
        let row = (row.max(0.0) as usize).min(page.rows().saturating_sub(1));
        let r = self.renderer.as_ref()?;
        Some(page.row_range(row).start + r.code_hit(page.row(row), x - c.x))
    }

    pub fn preview_down(&mut self, hit: Hit, x: f32, y: f32) {
        let bar = self.preview.bar();
        let drag = match hit {
            Hit::PreviewEdge => {
                let edge = self.frame().preview_edge();
                edge.map(|r| Drag::Edge(x - r.x))
            }
            Hit::Preview(InPreview::Scrollbar) => {
                let Some(thumb) = self.preview.scroll.thumb(bar) else {
                    return;
                };
                if y < thumb.y || y >= thumb.y + thumb.h {
                    let page = bar.h as f64 * 0.9;
                    return self.glide_preview(if y < thumb.y { -page } else { page });
                }
                Some(Drag::Scrollbar(y - thumb.y))
            }
            Hit::Preview(InPreview::Seek) => Some(Drag::Seek),
            Hit::Preview(InPreview::Volume) => Some(Drag::Volume),
            Hit::Preview(InPreview::Contents) => {
                let at = self.preview_text_at(x, y);
                if let (Contents::Text(page), Some(at)) = (&mut self.preview.contents, at) {
                    let shift = super::held(super::VK_SHIFT);
                    let from = page.marked.filter(|_| shift).map_or(at, |m| m.0);
                    page.marked = Some((from, at));
                    Some(Drag::Text)
                } else {
                    None
                }
            }
            _ => None,
        };
        if drag.is_some() {
            self.preview.drag = drag;
            unsafe { SetCapture(self.hwnd) };
            if matches!(drag, Some(Drag::Seek | Drag::Volume | Drag::Text)) {
                self.preview_moved(x, y);
            }
        }
        self.redraw();
    }

    /// The mouse moved. Returns whether it drags something in the pane.
    pub fn preview_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.preview.drag else {
            return false;
        };
        let parts = self.preview.parts;
        match drag {
            Drag::Edge(offset) => {
                self.preview.width = Some(self.frame().preview_at(x - offset));
            }
            Drag::Scrollbar(offset) => {
                let bar = self.preview.bar();
                self.preview.scroll.drag(bar, y - bar.y - offset);
            }
            Drag::Seek => self.seek_preview(x),
            Drag::Volume => {
                let volume = preview::part_at(parts.volume, x) as f32;
                self.set_preview_volume(volume, volume == 0.0);
            }
            Drag::Text => {
                let c = parts.contents;
                // Going on beyond the edge.
                let beyond = (y - c.y).min(0.0) + (y - c.y - c.h).max(0.0);
                self.preview.scroll.jump_by(beyond as f64);
                let at = self.preview_text_at(x, y.clamp(c.y, c.y + c.h - 1.0));
                if let (Contents::Text(page), Some(at)) = (&mut self.preview.contents, at)
                    && let Some(marked) = &mut page.marked
                {
                    marked.1 = at;
                }
            }
        }
        self.redraw();
        true
    }

    /// The mouse button is up. Returns whether something was being dragged.
    pub fn preview_up(&mut self) -> bool {
        if self.preview.drag.take().is_none() {
            return false;
        }
        let _ = unsafe { ReleaseCapture() };
        self.redraw();
        true
    }

    pub fn preview_drag_ends(&mut self) {
        self.preview.drag = None;
    }

    pub fn preview_click(&mut self, on: InPreview) {
        match on {
            InPreview::Play | InPreview::Contents => {
                self.play_or_pause();
            }
            InPreview::More if self.more_button().is_none() => {}
            InPreview::More => {
                self.preview.more = !self.preview.more;
                self.redraw();
            }
            InPreview::Sound => {
                // Turned off with the bar, it comes back as loud as it can be.
                let volume = match self.preview.volume {
                    v if v > 0.0 => v,
                    _ => 1.0,
                };
                self.set_preview_volume(volume, !self.preview.muted);
            }
            _ => {}
        }
    }

    /// Nothing in the text stays marked after a click elsewhere.
    pub fn unmark_preview(&mut self) {
        if let Contents::Text(page) = &mut self.preview.contents
            && page.marked.take().is_some()
        {
            self.redraw();
        }
    }

    /// Copies what is marked. Returns false if nothing is.
    pub fn copy_preview(&mut self) -> bool {
        let marked = self.preview.marked();
        let text = marked.map(|text| {
            // As other programs expect the end of a line.
            let mut out = Vec::with_capacity(text.len());
            for (i, &c) in text.iter().enumerate() {
                let after = i.checked_sub(1).map(|i| text[i]);
                if c == 10 && after != Some(13) {
                    out.push(13);
                }
                out.push(c);
            }
            out
        });
        if let Some(text) = &text {
            self.copy_text(text);
        }
        text.is_some()
    }

    pub fn glide_preview(&mut self, distance: f64) {
        let before = self.gliding();
        self.preview.scroll.glide_by(distance);
        self.start_gliding(before);
        self.redraw();
    }

    /// A page up or down by the keyboard. Returns false if there is no pane.
    pub fn page_preview(&mut self, down: bool) -> bool {
        if self.frame().preview().is_none() {
            return false;
        }
        let page = self.preview.bar().h as f64 * 0.9;
        self.glide_preview(if down { page } else { -page });
        true
    }

    /// The button for more or less of what takes the most space, if it is there.
    pub fn more_button(&self) -> Option<Rect> {
        self.frame().preview()?;
        Some(self.preview.parts.more).filter(|r| r.h > 0.0 && self.preview.whole)
    }

    /// Scrolls until that button can be seen.
    pub fn reveal_more(&mut self) {
        let (Some(r), Some(area)) = (self.more_button(), self.frame().preview()) else {
            return;
        };
        let below = r.y + r.h + 8.0 - area.y - area.h;
        let above = r.y - 8.0 - area.y;
        if below > 0.0 || above < 0.0 {
            let by = if below > 0.0 { below } else { above };
            self.preview.scroll.jump_by(by as f64);
        }
    }

    pub fn over_preview(&self, x: f32, y: f32) -> bool {
        self.frame().preview().is_some_and(|r| r.contains(x, y))
    }
}

pub fn is_timer(timer: usize) -> bool {
    (TIMER_AFTER..=TIMER_GUARD).contains(&timer) || timer == TIMER_NEXT
}
