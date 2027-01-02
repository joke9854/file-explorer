//! Drawing, straight to the graphics card with Direct2D.

mod art;
mod busy;
mod chrome;
mod forms;
mod preview;
mod question;
mod settings;
mod works;

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{BOOL, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::clipboard::Cut;
use super::controls::Fresh;
use super::dragging::HeldScene;
use super::icons::{Icon, Near, Picture, Want, What};
use super::measures::{Cover, Measures, Which};
use super::moving::slowly;
use super::thumbs::{self, Stamp, Thumb};
use super::{shell, system};
use file_explorer::art::Place;
use file_explorer::bar::{self, Tool};
use file_explorer::cache::Cache;
use file_explorer::choices::Tempo;
use file_explorer::details::Details;
use file_explorer::field::Field;
use file_explorer::format;
use file_explorer::frame::{self, Area, CELL_BESIDES, Columns, Frame, Shown};
use file_explorer::glints::{self, Moved, Settle, Way};
use file_explorer::glow::Glow;
use file_explorer::grid::SMALL_ICON;
use file_explorer::grid::{self, Grid, Rect, line_height, list_row};
use file_explorer::light::{self, Light};
use file_explorer::listing::{self, Column, Kind, Listing, Location, Order};
use file_explorer::motion;
use file_explorer::names::{self, Cluster};
use file_explorer::preview as previews;
use file_explorer::programs::Offer;
use file_explorer::query::Query;
use file_explorer::sidebar::{Drive, Mark, Section, Sidebar, Spot};
use file_explorer::sort;
use file_explorer::suggest::{List, Suggestions};
use file_explorer::tabs::{Part, Strip, TAB, TITLE};
use file_explorer::theme::{self, Theme};
use file_explorer::view::View;

pub use busy::BusyScene;
pub use chrome::{
    CardScene, EDIT_PAD, PART_GAP, PART_LEFT, PART_PAD, StatusScene, TabIcon, TipScene, glyph,
};
use chrome::{Size, middle};
use file_explorer::moves::{Files, LIFTS, Moves, Pose};
use file_explorer::words::{self, Text};
pub use forms::FormScene;
pub use preview::{InPreview, PreviewScene};
pub use question::AskScene;
pub use settings::SettingsScene;
pub use works::{QuestionScene, RenameScene};

/// Icons that are drawn here when Windows has none to give.
const PAPER: u32 = 0xD8DBE2;
const DRIVE: u32 = 0x8A94A6;

/// Pictures of icons kept ready, in bytes. More than one screen of them at any scaling.
const ICON_LIMIT: usize = 6 << 20;
/// The same for thumbnails, whatever the folder and the size of the pictures.
const THUMB_LIMIT: usize = 24 << 20;
/// One screen of thumbnails is asked for in advance, as long as everything together takes no more than this.
const AHEAD_LIMIT: usize = 18 << 20;
/// How long a thumbnail takes to appear over its icon.
const FADE: Duration = Duration::from_millis(150);
/// Thumbnails of a folder that was left stay for so long.
const KEPT_FOR: Duration = Duration::from_secs(120);
/// Graphics drivers round up, so small pictures take more room than they need.
const LEAST_THUMB: usize = 16 << 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Title(Part),
    Back,
    Forward,
    Up,
    Refresh,
    /// A button of the question on screen, and everything around these.
    Answer(bool),
    /// The same for the options for compressing and extracting.
    Form(file_explorer::form::Part),
    /// The same for the list of programs that have something in use.
    Busy(file_explorer::holders::Part),
    Question,
    /// A part of the path.
    Part(usize),
    /// The rest of the path bar.
    Path,
    /// A folder that is suggested for the path, or the edge of their list.
    Suggested(Option<usize>),
    Search,
    /// Ends the search.
    SearchCross,
    /// A button for files.
    Tool(Tool),
    /// An entry of the menu that is open, or something else in it.
    /// An entry of a menu: how many menus it is away from the first one, and which one it is.
    Entry(usize, usize),
    Menu,
    Side(Spot),
    /// The title of a part of the sidebar, unless it is one of its places.
    SideTitle(Section),
    /// Where the sidebar can be made wider.
    SideEdge,
    /// Something in the pane with this number.
    Pane(usize, On),
    /// The line between two panes.
    Divider,
    /// The line at the left of the preview pane.
    PreviewEdge,
    Preview(InPreview),
    /// Shows a list, or a grid.
    View(bool),
    /// Changes the size of the pictures.
    Slider,
    /// The size as a number, which opens a menu.
    Size,
    /// The numbers of folders and files at the bottom.
    Counts,
    /// The message in the corner, and the button in it.
    Notice,
    /// With the number of the operation that it undoes.
    NoticeButton(u64),
}

/// The parts of a pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    /// The name of the folder, when there are two panes, and the cross that closes this one.
    Title,
    Close,
    Column(Column),
    /// The line at the right of a column's title.
    Line(Column),
    Item(usize),
    /// The star of an item, which makes it a favourite.
    Star(usize),
    /// The box that selects an item, or takes it out of what is selected.
    Tick(usize),
    /// The name of the folder that a result is in.
    Folder(usize),
    /// The heading of a group.
    Heading(usize),
    /// Beside the items.
    Empty,
    Scrollbar,
    /// What is said about a search, and the button there.
    Note,
    NoteButton,
    /// The button of what is said in place of files.
    StateButton,
}

/// The buttons in something that has a ground of its own below the mouse.
fn inner(hit: Hit) -> Option<Hit> {
    let is = matches!(hit, Hit::Title(Part::Cross(_)) | Hit::SearchCross);
    is.then_some(hit)
}

/// What has its ground because the mouse is there.
fn outer(hit: Hit) -> Hit {
    match hit {
        Hit::Title(Part::Cross(i)) => Hit::Title(Part::Tab(i)),
        Hit::SearchCross => Hit::Search,
        Hit::Pane(p, on) => Hit::Pane(p, on.item().map_or(on, On::Item)),
        _ => hit,
    }
}

impl On {
    /// The item that something belongs to.
    pub fn item(self) -> Option<usize> {
        match self {
            On::Item(i) | On::Star(i) | On::Tick(i) | On::Folder(i) => Some(i),
            _ => None,
        }
    }
}

pub enum PathBar<'a> {
    Parts {
        parts: &'a [(String, Location)],
        places: &'a [(usize, Rect)],
    },
    Edit {
        field: &'a Field,
        caret: bool,
        problem: Option<&'a str>,
        /// Nothing while there is nothing to suggest.
        suggested: Option<(&'a Suggestions, List)>,
    },
}

/// What moves in the sidebar.
#[derive(Default)]
pub struct SideMoves {
    /// Where everything was, and how much of the way from there is left.
    pub slides: Option<(Vec<(Mark, f32)>, f32)>,
    /// Where something that is being dragged would go, from the top of the sidebar.
    pub line: Option<f32>,
    /// Its edge is being dragged.
    pub edge: bool,
}

pub struct Scene<'a> {
    pub frame: Frame,
    pub strip: Strip,
    pub tabs: Vec<(String, TabIcon)>,
    /// The tab that is shown, and where its left edge is while it is being dragged.
    pub tab: usize,
    pub tab_left: Option<f32>,
    pub maximized: bool,
    /// Whether the window is the one being used.
    pub focused: bool,
    pub panes: Vec<PaneScene<'a>>,
    pub preview: Option<PreviewScene<'a>>,
    /// Whether the preview pane is open, even if there is no room for it.
    pub preview_open: bool,
    /// The folder that the bars are about.
    pub here: &'a Location,
    pub sidebar: &'a Sidebar,
    pub side: SideMoves,
    pub hover: Option<Hit>,
    /// Whether what the mouse is on may get its light little by little.
    pub glows: bool,
    /// Whether the mouse button is down there.
    pub pressed: bool,
    /// Where the keys are, when they are not in the files.
    pub ring: Option<Rect>,
    pub path: Rect,
    pub bar: PathBar<'a>,
    pub search: SearchScene<'a>,
    pub tools: &'a bar::Bar,
    /// The buttons that can be used now.
    pub usable: Vec<Tool>,
    pub sort_word: &'a str,
    pub group_word: &'a str,
    pub menu: Option<&'a bar::Menu>,
    pub status: StatusScene,
    pub stats: Option<&'a str>,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_up: bool,
    pub tip: Option<TipScene<'a>>,
    pub card: Option<CardScene<'a>>,
    /// A message to the person, with a button.
    pub notice: Option<(&'a str, Option<(&'static str, u64)>)>,
    /// How far the menu and the message have appeared, from 0 to 1.
    pub moves: &'a Moves,
    /// The tab that was just closed, with its left edge and its width.
    pub closed: Option<&'a (String, TabIcon, f32, f32)>,
    pub appeared: [Seen; 4],
    pub question: Option<QuestionScene<'a>>,
    pub form: Option<FormScene<'a>>,
    pub busy: Option<BusyScene<'a>>,
    /// While files are held over the window.
    pub held: Option<HeldScene<'a>>,
    /// Where scrolling with the middle button began.
    pub began: Option<(f32, f32)>,
    pub measures: &'a Measures,
}

pub struct PaneScene<'a> {
    /// Which one it is.
    pub n: usize,
    /// Where its files come from, while they go to new places.
    pub was: Option<&'a (Grid, f64, Rect)>,
    /// The name of its folder.
    pub title: String,
    pub icon: TabIcon,
    /// Whether this is the pane that keys and path bar are about.
    pub active: bool,
    pub area: Area,
    pub view: &'a View,
    /// The folder the items came from and its number, which changes with every folder opened.
    pub shown: &'a (u64, Location),
    /// `None` while the items are in no order.
    pub order: Option<Order>,
    pub hover: Option<On>,
    /// What is said in place of files.
    pub state: Option<State>,
    pub thumb: Option<Rect>,
    /// A frame being drawn around items.
    pub frame: Option<Rect>,
    pub rename: Option<RenameScene<'a>>,
    /// What was cut and waits to be put somewhere.
    pub cut: Option<&'a Cut>,
    /// Whether the item below the mouse is a favourite; none if it cannot be one.
    pub star: Option<bool>,
    /// How many things are in the places on Home.
    pub counts: Vec<String>,
    pub chosen: &'a Columns,
    /// What is known about its files.
    pub details: Arc<Details>,
    /// The line being dragged.
    pub dragged: Option<Column>,
    /// Whether the keys were used last, so that the item they are at gets a line around it.
    pub keys: bool,
    /// What is said about a search, and what its button does.
    pub note: Option<(String, Option<Text>)>,
}

/// What is said in place of files.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The folder is still being read. Grey tiles stand where the files will be.
    Loading,
    Says {
        icon: u16,
        title: String,
        text: String,
        button: Option<Text>,
    },
}

/// The search, which is about the active pane.
pub struct SearchScene<'a> {
    pub field: Option<&'a Field>,
    /// Whether keys go there.
    pub typing: bool,
    pub caret: bool,
    pub hint: String,
}

/// The texts of a pane, prepared for the items near the screen only.
#[derive(Default)]
struct Texts {
    /// For which columns names were prepared if it was for the list, and for which width and lines otherwise.
    shape: (bool, Vec<Shown>, u32, bool),
    items: HashMap<usize, Prepared>,
    /// The selected name in full, if it does not fit in its place.
    full: Option<(usize, Name)>,
    /// What was looked for, which is marked in the names.
    query: Option<Query>,
}

impl Texts {
    fn forget(&mut self) {
        self.items.clear();
        self.full = None;
    }

    /// How many lines the whole name of an item has, if it is shown over what is below it.
    fn reaches_below(&self, i: usize) -> Option<usize> {
        let full = self.full.as_ref().filter(|f| f.0 == i)?;
        let shortened = self.items.get(&i)?.name.shortened;
        shortened.then_some(full.1.lines)
    }
}

struct Name {
    layout: IDWriteTextLayout,
    lines: usize,
    shortened: bool,
    /// Lines below the letters that were looked for, from the corner of the layout.
    marks: Vec<Rect>,
}

/// What an item near the screen needs to be drawn.
/// An icon as Windows made it.
#[derive(Clone)]
struct IconPicture {
    bitmap: ID2D1Bitmap1,
    /// How much of its height is empty below what can be seen.
    below: f32,
}

struct Prepared {
    name: Name,
    icon: What,
    /// A better icon to show as soon as it is there.
    own_icon: Option<What>,
    /// It was drawn as an icon, which is smaller than a thumbnail in the grid.
    /// It was cut, so it looks as if it was half gone.
    cut: bool,
    hidden: bool,
    /// The other columns, in the list only. The type may still be missing.
    date: Option<IDWriteTextLayout>,
    kind: Option<IDWriteTextLayout>,
    size: Option<IDWriteTextLayout>,
    /// Those that only some folders show, once it is known what is in them.
    more: Vec<(Column, Option<IDWriteTextLayout>)>,
    /// Some of them are about the file as it was, and are looked up again.
    passing: bool,
    /// The name of the folder it is in and how wide that is, for results only.
    folder: Option<(IDWriteTextLayout, f32)>,
}

/// Where an item is that is shown in this place.
/// How round the corners of pictures are.
fn corners(grid: &Grid) -> f32 {
    match (grid.cards, grid.list) {
        (true, _) => 4.0,
        (_, true) => 3.0,
        _ => 6.0,
    }
}

pub fn path_in(place: &Location, path: &[u16]) -> PathBuf {
    let path = PathBuf::from(listing::os_string(path));
    match place {
        Location::Folder(folder) => folder.join(path),
        _ => path,
    }
}

/// Which way a page goes: in which folder, how many files, columns and pixels, and whether down.
#[derive(Default)]
struct Head {
    context: (u64, usize, usize, (u32, u32)),
    scroll: f64,
    down: Option<bool>,
}

/// A thumbnail that is ready.
struct Ready {
    stamp: Stamp,
    /// The number of the folder it was in when it was on screen last.
    shown: u64,
    /// When that folder was left. Then it stays for a while, in case one comes back.
    left: Option<Instant>,
    /// It came while its icon or its tile was on screen, over which it fades in.
    came: Option<Instant>,
    /// Windows could not make it, and whether that was so before this one too. Then its icon was on screen.
    failed: bool,
    failed_before: bool,
    /// It is tried again after a while, and its icon is there until then.
    trying: bool,
    /// With its size in real pixels, or `None` when Windows could not make it.
    picture: Option<(ID2D1Bitmap1, u32, u32)>,
}

/// The kinds of text, in the size that was chosen.
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

/// A part of the window that a picture is taken of before it changes.
#[derive(Clone, Copy, Debug)]
pub enum Taken {
    Files(usize),
    /// Those of all panes.
    Tab,
    /// The same as of one pane, with the ground below them, so that they can lie over each other.
    Rows(usize),
    Preview,
    /// A menu, a message, a question or the card, on its way out.
    Sheet(Fresh),
}

/// How something is drawn that appears: how large, how solid, and how far below its place.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub scale: f32,
    pub solid: f32,
    pub beside: f32,
}

impl Seen {
    pub const ALL: Seen = Seen {
        scale: 1.0,
        solid: 1.0,
        beside: 0.0,
    };
}

/// The picture of something that went, and since when. A question had darkened the window.
struct Gone {
    what: Fresh,
    picture: Cutout,
    since: Instant,
    veil: bool,
}

/// Which files were selected in the last picture of a pane, and which of them only since a moment ago.
#[derive(Default)]
struct Chosen {
    of: Option<(u64, usize, Option<Order>)>,
    before: Vec<(usize, bool)>,
    fresh: Vec<(usize, Instant)>,
}

/// A picture of a part of the window, and which part.
type Cutout = (ID2D1Bitmap1, Rect);

struct Fonts {
    names: IDWriteTextFormat,
    bar: IDWriteTextFormat,
    /// For the box with figures, with as many lines as it takes.
    figures: IDWriteTextFormat,
    cells: IDWriteTextFormat,
    hint: IDWriteTextFormat,
    notice: IDWriteTextFormat,
    card: IDWriteTextFormat,
    /// Heavier letters: of 12, 13, 14 and 16.
    strong: [IDWriteTextFormat; 4],
    /// Lines in the middle of their room.
    centred: IDWriteTextFormat,
    /// One line in the middle of a button.
    button: IDWriteTextFormat,
    /// The title of a page in the settings.
    heading: IDWriteTextFormat,
    glyphs: [IDWriteTextFormat; 5],
    ellipsis: f32,
}

impl Fonts {
    fn new(write: &IDWriteFactory) -> Result<Fonts> {
        let grown = grid::grown();
        let (letters, pictures) = fonts(write);
        unsafe {
            let format = |size, weight| {
                write.CreateTextFormat(
                    letters,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )
            };
            let names = format(grid::text_size(), DWRITE_FONT_WEIGHT_NORMAL)?;
            names.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            names.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            // Fixed lines, so a name in another script cannot push the others around.
            names.SetLineSpacing(
                DWRITE_LINE_SPACING_METHOD_UNIFORM,
                line_height(),
                12.5 + grown,
            )?;
            let notice = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            let uniform = DWRITE_LINE_SPACING_METHOD_UNIFORM;
            notice.SetLineSpacing(uniform, frame::notice_line(), 14.0 + grown)?;
            let bar = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            bar.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            bar.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let figures = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            let bold = |size| -> Result<IDWriteTextFormat> {
                let f = format(size + grown, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            let strong = [bold(12.0)?, bold(13.0)?, bold(14.0)?, bold(16.0)?];
            let heading = bold(18.0)?;
            let button = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            button.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            button.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            button.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let centred = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            centred.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            centred.SetLineSpacing(uniform, 19.0 + 1.5 * grown, 14.5 + grown)?;
            // The names on Home, over up to two lines.
            let card = format(grid::bar_text(), DWRITE_FONT_WEIGHT_NORMAL)?;
            card.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            card.SetLineSpacing(uniform, card_line(), 13.0 + grown)?;
            let picture = |size: f32| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    pictures,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            let [a, b, c, d, e] = chrome::GLYPH_SIZES;
            let glyphs = [
                picture(a)?,
                picture(b)?,
                picture(c)?,
                picture(d)?,
                picture(e)?,
            ];
            // Text that is too long for its column ends in an ellipsis.
            let hint = format(grid::text_size(), DWRITE_FONT_WEIGHT_NORMAL)?;
            let cells = format(grid::text_size(), DWRITE_FONT_WEIGHT_NORMAL)?;
            cells.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            cells.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let sign = write.CreateEllipsisTrimmingSign(&cells)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            cells.SetTrimming(&trimming, &sign)?;
            bar.SetTrimming(&trimming, &sign)?;
            for f in &strong {
                f.SetTrimming(&trimming, &sign)?;
            }

            let mut metrics = DWRITE_TEXT_METRICS::default();
            write
                .CreateTextLayout(&[0x2026], &names, 1000.0, 100.0)?
                .GetMetrics(&mut metrics)?;

            Ok(Fonts {
                names,
                bar,
                figures,
                cells,
                hint,
                notice,
                card,
                strong,
                centred,
                button,
                heading,
                glyphs,
                ellipsis: metrics.width,
            })
        }
    }
}

pub struct Renderer {
    /// Those of the entries of other programs in an open menu.
    pub menu_pictures: HashMap<u32, ID2D1Bitmap1>,
    context: ID2D1DeviceContext,
    device: ID2D1Device,
    dxgi: IDXGIDevice1,
    adapter: Option<IDXGIAdapter3>,
    swap: IDXGISwapChain1,
    brush: ID2D1SolidColorBrush,
    /// Paints with a picture, for those with round corners.
    paint: ID2D1BitmapBrush1,
    /// What lies below a frosted window, and how much of it is seen.
    light: Option<(ID2D1Bitmap1, f32)>,
    /// The shadow and the light edge of the active tab, for which scaling and theme, and how long its ends are.
    lift: Option<((f32, bool), ID2D1Bitmap1, f32)>,
    /// While something moves: the files and the preview as they are now, and what goes away.
    files_now: Option<Cutout>,
    preview_now: Option<Cutout>,
    leaves: Option<Cutout>,
    pub art: art::Art,
    pub theme: Theme,
    /// Things turn slowly, for people who want no movement.
    pub calm: bool,
    write: IDWriteFactory,
    fonts: Fonts,
    size: (u32, u32),
    dpi: f32,
    /// One for each pane on screen.
    texts: [Texts; 2],
    clusters: Vec<DWRITE_CLUSTER_METRICS>,
    /// `None` for icons that Windows could not give.
    /// How wide letters are in names: the usual ones, and others.
    letters: ([Option<f32>; 128], HashMap<char, f32>),
    icons: Cache<Icon, Option<IconPicture>>,
    /// The size of pictures is changing, so those of another size are scaled and none are asked for.
    pub resizing: bool,
    thumbs: Cache<Thumb, Ready>,
    /// How many thumbnails were missing on screen in the last frame, and near it as well.
    pub missing: (usize, usize),
    /// It is not known yet whether some of the files have any.
    pub unsure: bool,
    /// In whose way they are loaded.
    /// What the last frame would have liked to show but did not have.
    pub wants: Vec<Want>,
    /// The videos whose length it did not know.
    pub unmeasured: Vec<Which>,
    /// The documents whose first page is wanted as a thumbnail, because no program makes one.
    pub covers: Vec<Cover>,
    /// Thumbnails that were asked for and are not on screen, with the number of their folder.
    ahead: HashMap<Thumb, u64>,
    /// Where each pane was scrolled to and which way it moved last, in which folder that was, with how many files and how many beside each other, and nowhere before
    /// something moved there.
    heads: [Head; 2],
    fading: bool,
    /// The light of what the mouse is on, of buttons inside of it, and what the numbers of files were about then.
    glow: Glow<Hit>,
    glow_inside: Glow<Hit>,
    glow_in: [Option<(u64, usize, Option<Order>)>; 2],
    /// What went away a moment ago, in Glint's way.
    gone: Vec<Gone>,
    /// Where the menu, the message, the question and the card were drawn last, and what was drawn just now.
    sheets: [Option<Rect>; 4],
    sheet_at: Cell<Option<Rect>>,
    /// The window is darkened on its own at the moment.
    unveiled: bool,
    chosen: [Chosen; 2],
    /// How long the parts of the last frame took, in milliseconds: the files, the bars, and sending it all to the graphics card.
    pub took: [f64; 3],
    /// The pictures of buttons and places, laid out once: a few dozen, in the sizes there are.
    laid_out: RefCell<HashMap<(u16, Size), Option<IDWriteTextLayout>>>,
    /// How far the text in the path bar, in the search and in a form is scrolled.
    edit_scroll: [f32; 3],
    /// Where the button of a pane without files was drawn.
    pub state_buttons: [Option<Rect>; 2],
    /// Where the message in the corner was drawn, and its button.
    /// The buttons of the question.
    pub answers: Option<[Rect; 2]>,
    pub notice_places: Option<(Rect, Option<(Rect, u64)>)>,
    preview: preview::Kept,
    /// The field for a new name, if there is one.
    named: Option<works::NameField>,
}

/// The corner of the sheet with the files in the frosted dark theme.
const SHEET_CORNER: f32 = 10.0;

/// The path bar for `edit_hit`, and the search.
pub const PATH_BAR: usize = 0;
pub const SEARCH: usize = 1;

fn color(rgb: u32) -> D2D1_COLOR_F {
    let c = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: c(16),
        g: c(8),
        b: c(0),
        a: theme::solidity(rgb),
    }
}

fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn device() -> Result<ID3D11Device> {
    let create = |kind| {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                Default::default(),
                // One thread draws, so the driver need not start helpers of its own.
                D3D11_CREATE_DEVICE_BGRA_SUPPORT
                    | D3D11_CREATE_DEVICE_SINGLETHREADED
                    | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        Ok(device.unwrap())
    };
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_: windows::core::Error| create(D3D_DRIVER_TYPE_WARP))
}

/// The corners of what is highlighted in the list.
const ROW_ROUND: f32 = 4.0;

/// Where the picture of a file is in its tile or row.
fn picture_in(grid: &Grid, r: Rect) -> Rect {
    if grid.list {
        let size = grid.list_icon();
        let x = r.x + frame::picture_left() + (grid.list_box() - size) / 2.0;
        return rect(x, r.y + (r.h - size) / 2.0, size, size);
    }
    let size = grid.icon();
    rect(r.x + (r.w - size) / 2.0, r.y + grid::icon_top(), size, size)
}

impl Scene<'_> {
    /// Whether something lies over the whole window, so that keys and clicks are only for it.
    fn asks(&self) -> bool {
        self.question.is_some() || self.form.is_some() || self.busy.is_some()
    }
}

impl Renderer {
    /// Whatever lies over the whole window.
    fn over(&mut self, scene: &Scene) -> Result<()> {
        self.busy(scene);
        self.question(scene).and(self.form(scene))
    }

    pub fn new(hwnd: HWND, size: (u32, u32), dpi: f32, theme: Theme) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice1 = device()?.cast()?;
            let _ = dxgi.SetMaximumFrameLatency(1);
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device: ID2D1Device = factory.CreateDevice(&dxgi)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Self::on(&dxgi, device, write, hwnd, size, dpi, theme)
        }
    }

    /// For another window, with the same connection to the graphics card, so that it costs little.
    pub fn beside(&self, hwnd: HWND, size: (u32, u32), dpi: f32, theme: Theme) -> Result<Self> {
        let (device, write) = (self.device.clone(), self.write.clone());
        Self::on(&self.dxgi, device, write, hwnd, size, dpi, theme)
    }

    fn on(
        dxgi: &IDXGIDevice1,
        device: ID2D1Device,
        write: IDWriteFactory,
        hwnd: HWND,
        size: (u32, u32),
        dpi: f32,
        theme: Theme,
    ) -> Result<Self> {
        unsafe {
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let adapter = dxgi.GetAdapter()?;
            let output: IDXGIFactory2 = adapter.GetParent()?;
            let size = (size.0.max(1), size.1.max(1));
            let swap = output.CreateSwapChainForHwnd(
                dxgi,
                hwnd,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_NONE,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                },
                None,
                None,
            )?;
            let _ = output.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            let brush = context.CreateSolidColorBrush(&color(theme.text), None)?;
            let paint = context.CreateBitmapBrush(None, None, None)?;

            let fonts = Fonts::new(&write)?;

            let renderer = Renderer {
                menu_pictures: HashMap::new(),
                context,
                device,
                adapter: adapter.cast().ok(),
                dxgi: dxgi.clone(),
                swap,
                brush,
                paint,
                light: None,
                lift: None,
                files_now: None,
                preview_now: None,
                leaves: None,
                art: Default::default(),
                calm: false,
                theme,
                write,
                fonts,
                size,
                dpi,
                texts: Default::default(),
                clusters: Vec::new(),
                letters: ([None; 128], HashMap::new()),
                icons: Cache::new(ICON_LIMIT),
                resizing: false,
                thumbs: Cache::new(THUMB_LIMIT),
                missing: (0, 0),
                unsure: false,
                wants: Vec::new(),
                unmeasured: Vec::new(),
                covers: Vec::new(),
                ahead: HashMap::new(),
                heads: Default::default(),
                fading: false,
                glow: Glow::default(),
                glow_inside: Glow::default(),
                glow_in: Default::default(),
                gone: Vec::new(),
                sheets: Default::default(),
                sheet_at: Cell::new(None),
                unveiled: false,
                chosen: Default::default(),
                took: [0.0; 3],
                laid_out: Default::default(),
                edit_scroll: [0.0; 3],
                state_buttons: [None; 2],
                answers: None,
                notice_places: None,
                preview: Default::default(),
                named: None,
            };
            renderer.attach()?;
            Ok(renderer)
        }
    }

    fn attach(&self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            let target = self.context.CreateBitmapFromDxgiSurface(
                &surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: self.dpi,
                    dpiY: self.dpi,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    colorContext: ManuallyDrop::new(None),
                }),
            )?;
            self.context.SetTarget(&target);
            self.context.SetDpi(self.dpi, self.dpi);
        }
        Ok(())
    }

    pub fn resize(&mut self, size: (u32, u32), dpi: f32) -> Result<()> {
        let size = (size.0.max(1), size.1.max(1));
        if size == self.size && dpi == self.dpi {
            return Ok(());
        }
        (self.size, self.dpi) = (size, dpi);
        unsafe {
            self.context.SetTarget(None);
            self.swap
                .ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, Default::default())?;
        }
        self.attach()
    }

    /// Call when another size of text was chosen.
    pub fn new_text_size(&mut self) {
        if let Ok(fonts) = Fonts::new(&self.write) {
            self.fonts = fonts;
        }
        self.letters = ([None; 128], HashMap::new());
        self.preview.forget_text();
        for p in 0..self.texts.len() {
            self.forget_names(p);
        }
    }

    /// Call when the items of a pane change.
    pub fn forget_names(&mut self, p: usize) {
        self.texts[p].forget();
    }

    /// Which letters are marked in the names of a pane.
    pub fn set_query(&mut self, p: usize, query: Option<Query>) {
        if self.texts[p].query != query {
            self.texts[p].query = query;
            self.texts[p].forget();
        }
    }

    /// Marks what was looked for in a name. Of the `text` that is shown, so much is the name itself.
    fn mark_words(&self, p: usize, name: &mut Name, text: &[u16], own: usize) -> Result<()> {
        let Some(query) = &self.texts[p].query else {
            return Ok(());
        };
        let places = query.places(&text[..own]);
        if places.is_empty() {
            return Ok(());
        }
        let layout = &name.layout;
        let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); text.len()];
        let mut lines = vec![DWRITE_LINE_METRICS::default(); name.lines + 1];
        let (mut count, mut rows) = (0, 0);
        let mut all = DWRITE_TEXT_METRICS::default();
        let centred = unsafe {
            for r in &places {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: r.start as u32,
                    length: r.len() as u32,
                };
                layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, range)?;
            }
            layout.GetClusterMetrics(Some(&mut clusters), &mut count)?;
            layout.GetLineMetrics(Some(&mut lines), &mut rows)?;
            layout.GetMetrics(&mut all)?;
            layout.GetTextAlignment() == DWRITE_TEXT_ALIGNMENT_CENTER
        };
        let mut next = clusters[..count as usize].iter();
        let (mut at, mut y) = (0, all.top);
        for line in &lines[..rows as usize] {
            let end = at + line.length as usize;
            let mut marked: Vec<(f32, f32)> = Vec::new();
            let mut x = 0.0;
            let mut full = 0.0;
            while at < end {
                let Some(c) = next.next() else { break };
                if places.iter().any(|r| r.contains(&at)) {
                    match marked.last_mut().filter(|m| m.1 == x) {
                        Some(m) => m.1 = x + c.width,
                        None => marked.push((x, x + c.width)),
                    }
                }
                x += c.width;
                at += c.length.max(1) as usize;
                // Spaces at the end do not count for the middle of the line.
                if at <= end - line.trailingWhitespaceLength as usize {
                    full = x;
                }
            }
            let left = if centred {
                (all.layoutWidth - full) / 2.0
            } else {
                0.0
            };
            for (from, to) in marked {
                name.marks.push(Rect {
                    x: left + from,
                    y: y + line.baseline + 2.0,
                    w: to - from,
                    h: 2.0,
                });
            }
            y += line.height;
        }
        Ok(())
    }

    /// The lines below the marked letters of a name drawn at this place.
    fn draw_marks(&self, name: &Name, x: f32, y: f32, selected: bool) {
        let t = &self.theme;
        let rgb = if t.contrast && selected {
            t.on_selected
        } else {
            t.accent
        };
        for m in &name.marks {
            let r = Rect {
                x: x + m.x,
                y: self.snap(y + m.y),
                ..*m
            };
            self.fill(r, rgb);
        }
    }

    /// Adapts to grid or list and its columns. Returns whether names have to be measured again.
    pub fn set_shape(&mut self, p: usize, grid: &Grid, chosen: &Columns) -> bool {
        let (columns, width) = if grid.rows_only() {
            (frame::columns(grid.width, chosen), grid.list_box() as u32)
        } else {
            (Vec::new(), grid.text_width() as u32 + grid.cards as u32)
        };
        let texts = &mut self.texts[p];
        let shape = (grid.rows_only(), columns, width, grid.below);
        let changed = texts.shape != shape;
        if changed {
            texts.shape = shape;
            texts.forget();
        }
        changed
    }

    /// Icons of items in folders left behind are of no more use. Thumbnails stay for a while, but not those that Windows could
    /// not make, so that they are asked for again, and not the large ones of the preview. Returns whether anything was dropped, so
    /// that `give_back` is worth calling, and whether anything waits for `forget_old`.
    pub fn forget_icons(&mut self, shown: &[u64]) -> (bool, bool) {
        let folders = self.art.left(shown);
        self.icons.retain(|icon, picture| match &icon.what {
            What::Own(folder, _) => shown.contains(folder),
            // Windows had none, which can be a passing problem, so it is asked again.
            what => picture.is_some() || !what.is_shared(),
        });
        let before = self.thumbs.len();
        let mut waits = folders.1;
        self.thumbs.retain(|thumb, ready| {
            let still = thumb.shown_as == thumbs::Use::Still;
            if shown.contains(&ready.shown) && !still {
                return true;
            }
            let left = ready.left.get_or_insert_with(Instant::now).elapsed();
            let keep = ready.picture.is_some() && !still && left < KEPT_FOR;
            waits |= keep;
            keep
        });
        (self.thumbs.len() < before || folders.0, waits)
    }

    /// Drops the thumbnails of folders that were left long ago, or of all that were left. Returns the same as `forget_icons`.
    pub fn forget_old(&mut self, all: bool) -> (bool, bool) {
        let folders = self.art.forget_old(all);
        let before = self.thumbs.len();
        let mut waits = folders.1;
        self.thumbs.retain(|_, ready| {
            let keep = ready
                .left
                .is_none_or(|left| !all && left.elapsed() < KEPT_FOR);
            waits |= keep && ready.left.is_some();
            keep
        });
        (self.thumbs.len() < before || folders.0, waits)
    }

    /// Direct2D and the graphics driver keep some memory of dropped pictures for later. This asks
    /// for it back; Windows takes a few seconds to do so.
    pub fn give_back(&self) {
        unsafe {
            self.device.ClearResources(0);
            if let Ok(device) = self.dxgi.cast::<ID3D11Device>()
                && let Ok(context) = device.GetImmediateContext()
            {
                context.ClearState();
                context.Flush();
            }
            if let Ok(dxgi) = self.dxgi.cast::<IDXGIDevice3>() {
                dxgi.Trim();
            }
        }
    }

    /// Memory of the graphics card, or the part of ordinary memory it uses, in bytes.
    pub fn graphics_memory(&self) -> u64 {
        self.adapter.as_ref().map_or(0, system::graphics_memory)
    }

    /// How many thumbnails are kept, those in folders included, and how many bytes they count for.
    pub fn thumbs_kept(&self) -> (usize, usize) {
        let (folders, bytes) = self.art.kept();
        (self.thumbs.len() + folders, self.thumbs.bytes() + bytes)
    }

    /// Returns whether it is on screen.
    pub fn add_thumb(
        &mut self,
        thumb: Thumb,
        stamp: Stamp,
        new: Option<&Picture>,
        fades: bool,
    ) -> Result<bool> {
        let bitmap = self.bitmap(new)?;
        let bytes = new.map_or(0, |p| p.pixels.len().max(LEAST_THUMB));
        let picture = bitmap.zip(new).map(|(b, p)| (b, p.width, p.height));
        let ahead = self.ahead.remove(&thumb);
        // One of another size is only replaced.
        let before = self.thumbs.peek(&thumb);
        let failed_before = before.is_some_and(|t| t.failed);
        let first = before.is_none_or(|t| t.picture.is_none());
        // An icon that is there stays.
        let first = first && !(failed_before && new.is_none());
        let now = Instant::now();
        let ready = Ready {
            stamp,
            shown: ahead.unwrap_or(0),
            // The next frame says that it is still wanted.
            left: ahead.is_none().then_some(now),
            came: (fades && first && ahead.is_none()).then_some(now),
            failed: new.is_none(),
            failed_before,
            trying: false,
            picture,
        };
        self.thumbs.insert(thumb, ready, bytes);
        Ok(ahead.is_none())
    }

    /// Windows failed to make it and is asked again in some seconds. So long nobody should look at a grey tile, so its icon comes.
    /// Returns whether it is on screen.
    pub fn thumb_is_late(&mut self, thumb: Thumb, stamp: Stamp, fades: bool) -> bool {
        let before = self.thumbs.peek(&thumb);
        if before.is_some_and(|t| t.stamp == stamp || t.picture.is_some()) {
            return false;
        }
        let failed_before = before.is_some_and(|t| t.failed);
        // It stays noted there, because the picture may still come before it is on screen.
        let ahead = self.ahead.get(&thumb).copied();
        let now = Instant::now();
        let ready = Ready {
            stamp,
            shown: ahead.unwrap_or(0),
            left: ahead.is_none().then_some(now),
            came: (fades && !failed_before && ahead.is_none()).then_some(now),
            failed: true,
            failed_before,
            trying: true,
            picture: None,
        };
        self.thumbs.insert(thumb, ready, 0);
        ahead.is_none()
    }

    /// Nobody can see it.
    pub fn fades_end(&mut self) {
        self.fading = false;
    }

    /// Whether a thumbnail was still appearing in the last frame.
    pub fn fading(&self) -> bool {
        self.fading
    }

    pub fn add_icon(&mut self, icon: Icon, picture: Option<&Picture>) -> Result<()> {
        let bitmap = self.bitmap(picture)?;
        let bytes = picture.map_or(0, |p| p.pixels.len());
        let ready = bitmap.zip(picture).map(|(bitmap, picture)| IconPicture {
            bitmap,
            below: picture.empty_below(),
        });
        self.icons.insert(icon, ready, bytes);
        Ok(())
    }

    fn bitmap(&self, picture: Option<&Picture>) -> Result<Option<ID2D1Bitmap1>> {
        let bitmap = picture.map(|p| unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U {
                    width: p.width,
                    height: p.height,
                },
                Some(p.pixels.as_ptr().cast()),
                p.width * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        });
        bitmap.transpose()
    }

    /// Gets the pictures of entries ready, for as long as the menu is open.
    pub fn keep_menu_pictures(&mut self, offers: &[Offer]) {
        for offer in offers {
            let picture = offer.picture.as_ref().map(|p| Picture {
                width: p.width,
                height: p.height,
                pixels: p.bytes.clone(),
            });
            if let Ok(Some(bitmap)) = self.bitmap(picture.as_ref()) {
                self.menu_pictures.insert(offer.number, bitmap);
            }
        }
    }

    /// The characters of a text and how wide they are.
    fn measure(&mut self, text: &[u16]) -> Result<Vec<Cluster>> {
        self.measure_in(text, &self.fonts.names.clone())
    }

    fn measure_in(&mut self, text: &[u16], format: &IDWriteTextFormat) -> Result<Vec<Cluster>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        self.clusters.resize(text.len(), Default::default());
        let mut count = 0;
        unsafe {
            self.write
                .CreateTextLayout(text, format, 1e6, 100.0)?
                .GetClusterMetrics(Some(&mut self.clusters), &mut count)?;
        }
        let measured = self.clusters[..count as usize].iter();
        Ok(measured
            .map(|c| Cluster {
                units: c.length,
                width: c.width,
            })
            .collect())
    }

    /// How many lines the longest name in a folder needs. The letters are measured one by one and only once each, so that
    /// this takes no time in a large folder.
    pub fn lines_needed(&mut self, view: &View, sidebar: &Sidebar) -> usize {
        let mut needs = names::Needs::new(view.grid.text_width(), grid::max_lines());
        let mut clusters = Vec::new();
        for i in 0..view.items.len() {
            if needs.is_full() {
                break;
            }
            let (name, below) = shown_name(view, sidebar, i);
            clusters.clear();
            for unit in char::decode_utf16(name.iter().copied()) {
                let letter = unit.unwrap_or(char::REPLACEMENT_CHARACTER);
                clusters.push(Cluster {
                    units: letter.len_utf16() as u16,
                    width: self.letter_width(letter),
                });
            }
            needs.add(&name, &clusters, !below.is_empty() as usize);
        }
        needs.lines
    }

    fn letter_width(&mut self, letter: char) -> f32 {
        /// Of other scripts there are many more than are ever in one folder.
        const MOST: usize = 5000;
        let usual = self.letters.0.get(letter as usize).copied();
        if let Some(width) = usual
            .flatten()
            .or_else(|| self.letters.1.get(&letter).copied())
        {
            return width;
        }
        let mut units = [0; 2];
        let measured = self.measure(letter.encode_utf16(&mut units));
        let width = measured.map_or(0.0, |all| all.iter().map(|c| c.width).sum());
        match self.letters.0.get_mut(letter as usize) {
            Some(place) => *place = Some(width),
            None => {
                if self.letters.1.len() >= MOST {
                    self.letters.1.clear();
                }
                self.letters.1.insert(letter, width);
            }
        }
        width
    }

    /// A name over several lines. `below` gets a line of its own under it.
    fn name_layout(
        &mut self,
        p: Option<usize>,
        name: &[u16],
        below: &str,
        width: f32,
        max_lines: usize,
    ) -> Result<Name> {
        let clusters = self.measure(name)?;
        let own_line = !below.is_empty() as usize;
        let mut wrapped = names::wrap(
            name,
            &clusters,
            width,
            max_lines - own_line,
            self.fonts.ellipsis,
        );
        let own = wrapped.text.len();
        if own_line > 0 {
            wrapped.text.push(b'\n' as u16);
            wrapped.text.extend(below.encode_utf16());
            wrapped.lines += 1;
        }
        // Slightly wider than the wrapping width, for differences in letter spacing.
        let layout = unsafe {
            self.write
                .CreateTextLayout(&wrapped.text, &self.fonts.names, width + 4.0, 1e4)?
        };
        let mut name = Name {
            layout,
            lines: wrapped.lines,
            shortened: wrapped.shortened,
            marks: Vec::new(),
        };
        if let Some(p) = p {
            self.mark_words(p, &mut name, &wrapped.text, own)?;
        }
        Ok(name)
    }

    /// A name on one line, which ends in an ellipsis if there is no room for all of it.
    fn list_name(
        &mut self,
        p: usize,
        name: &[u16],
        columns: &[Shown],
        grid: &Grid,
    ) -> Result<Name> {
        let width = frame::list_name_width(columns, grid);
        let full: f32 = self.measure(name)?.iter().map(|c| c.width).sum();
        let mut out = Name {
            layout: self.cell(name, width)?,
            lines: 1,
            shortened: full > width,
            marks: Vec::new(),
        };
        self.mark_words(p, &mut out, name, name.len())?;
        // The end of it may have been left out.
        let end = if out.shortened {
            width - self.fonts.ellipsis
        } else {
            width
        };
        out.marks.retain(|m| m.x < end);
        out.marks.iter_mut().for_each(|m| m.w = m.w.min(end - m.x));
        Ok(out)
    }

    /// The width a column of the list needs for what is in it. In a big folder, only the longest
    /// names and what is on screen are measured, which may miss a name by a few letters.
    pub fn contents_width(
        &mut self,
        view: &View,
        sidebar: &Sidebar,
        details: &Details,
        column: Column,
    ) -> Result<f32> {
        const NAMES: usize = 60;
        let mut widest = self.text_width_in(title(column), &self.fonts.cells) + 28.0;
        let mut rows: Vec<usize> = view.grid.visible(view.scroll).collect();
        if column == Column::Name {
            rows.extend(view.items.longest(NAMES));
        }
        for i in rows {
            let facts = view.items.facts(i);
            let text: Cow<[u16]> = match column {
                Column::Name => shown_name(view, sidebar, i).0,
                Column::Date => system::date(facts.modified).encode_utf16().collect(),
                Column::Size if facts.kind == Kind::File || view.items.is_bin() => {
                    format::bytes(facts.size).encode_utf16().collect()
                }
                Column::Size => continue,
                // It has no column of its own.
                Column::Folder => continue,
                Column::Where => view.items.folder(i).into(),
                Column::Deleted => system::date(facts.modified).encode_utf16().collect(),
                Column::Created => system::date(facts.created).encode_utf16().collect(),
                read if read.is_read() => {
                    let text = details.text(&view.items.path(i), read, system::date_by_the_clock);
                    text.encode_utf16().collect()
                }
                _ => match known_type(view, i) {
                    Some(name) => name.to_vec().into(),
                    None => continue,
                },
            };
            let besides = if column == Column::Name {
                frame::name_besides(&view.grid)
            } else {
                CELL_BESIDES
            };
            let width: f32 = self.measure(&text)?.iter().map(|c| c.width).sum();
            widest = widest.max(width.ceil() + 1.0 + besides);
        }
        Ok(widest)
    }

    /// How far the full name of the selected item reaches below its place.
    /// In the list names stay on one line, as in File Explorer.
    pub fn select(
        &mut self,
        p: usize,
        view: &View,
        sidebar: &Sidebar,
        chosen: &Columns,
    ) -> Result<f32> {
        self.set_shape(p, &view.grid, chosen);
        let Some(i) = view
            .selected
            .filter(|_| !view.grid.list && !view.grid.cards)
        else {
            self.texts[p].full = None;
            return Ok(0.0);
        };
        if self.texts[p].full.as_ref().is_none_or(|f| f.0 != i) {
            let (name, below) = shown_name(view, sidebar, i);
            let full =
                self.name_layout(Some(p), &name, &below, view.grid.text_width(), usize::MAX)?;
            self.texts[p].full = Some((i, full));
        }
        let lines = self.texts[p].full.as_ref().map_or(0, |f| f.1.lines);
        Ok(lines.saturating_sub(view.grid.name_lines()) as f32 * line_height())
    }

    fn cell(&self, text: &[u16], width: f32) -> Result<IDWriteTextLayout> {
        unsafe {
            self.write
                .CreateTextLayout(text, &self.fonts.cells, width.max(0.0), list_row())
        }
    }

    /// The name of the folder of a result, on one line, and how wide it is. Those in the searched
    /// folder itself carry its name.
    fn folder_name(
        &self,
        folder: &[u16],
        searched: &Location,
        width: f32,
    ) -> Result<(IDWriteTextLayout, f32)> {
        let layout = if folder.is_empty() {
            let label = file_explorer::path::label(searched);
            self.cell(&label.encode_utf16().collect::<Vec<_>>(), width)?
        } else {
            self.cell(folder, width)?
        };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { layout.GetMetrics(&mut m)? };
        Ok((layout, m.width.min(width)))
    }

    /// Where the name of the folder of a result is, when the item is at `tile`.
    pub fn folder_place(&self, p: usize, i: usize, grid: &Grid, tile: Rect) -> Option<Rect> {
        let texts = &self.texts[p];
        let item = texts.items.get(&i)?;
        let width = item.folder.as_ref()?.1;
        if grid.list {
            return Some(Rect {
                x: tile.x + frame::name_left(grid),
                y: tile.y + tile.h / 2.0,
                w: width,
                h: line_height(),
            });
        }
        let full = texts.full.as_ref().filter(|f| f.0 == i);
        let lines = full.map_or(item.name.lines, |f| f.1.lines);
        Some(Rect {
            x: tile.x + (tile.w - width) / 2.0,
            y: tile.y + grid.text_top() + lines as f32 * line_height(),
            w: width,
            h: line_height(),
        })
    }

    /// Which part of a tile is highlighted: in the grid only as far down as its name goes, or the whole name if it is selected and
    /// longer than its place. Only there it can be pressed.
    pub fn marked_part(&self, p: usize, i: usize, grid: &Grid, tile: Rect) -> Rect {
        let texts = &self.texts[p];
        let Some(item) = texts.items.get(&i).filter(|_| !grid.list && !grid.cards) else {
            return tile;
        };
        let lines = (texts.reaches_below(i)).unwrap_or(item.name.lines);
        Rect {
            h: grid.fitted(lines),
            ..tile
        }
    }

    /// The item whose whole name reaches below its tile, over what is there.
    pub fn over_others(&self, p: usize) -> Option<usize> {
        let texts = &self.texts[p];
        let i = texts.full.as_ref()?.0;
        texts.reaches_below(i).map(|_| i)
    }

    /// Whether a place in a row of the list is on its picture or its name, and not beside them.
    pub fn on_name(&self, p: usize, i: usize, grid: &Grid, tile: Rect, x: f32) -> bool {
        const AIR: f32 = 4.0;
        let Some(item) = self.texts[p].items.get(&i) else {
            return true;
        };
        let mut m = DWRITE_TEXT_METRICS::default();
        let known = unsafe { item.name.layout.GetMetrics(&mut m) }.is_ok();
        !known || x < tile.x + frame::name_left(grid) + m.width + AIR
    }

    /// Draws that name, as something that can be clicked when the mouse is on it.
    fn folder(&self, p: usize, pane: &PaneScene, i: usize, tile: Rect) {
        let place = self.folder_place(p, i, &pane.view.grid, tile);
        let item = self.texts[p].items.get(&i);
        let (Some(r), Some((layout, _))) = (place, item.and_then(|item| item.folder.as_ref()))
        else {
            return;
        };
        let hot = pane.hover == Some(On::Folder(i));
        let t = &self.theme;
        let rgb = match (hot, pane.view.is_selected(i)) {
            (true, false) => t.text,
            (_, true) => t.dim_selected,
            _ => t.dim,
        };
        // Layouts are as high as a row, with their text in the middle.
        let y = self.snap(r.y + (r.h - list_row()) / 2.0);
        self.layout(layout, self.snap(r.x), y, rgb);
        if hot {
            let y = r.y + (r.h + line_height()) / 2.0 - 1.5;
            let line = Rect {
                y: self.snap(y),
                h: 1.0,
                ..r
            };
            self.fill(line, rgb);
        }
    }

    fn prepare(&mut self, scene: &Scene, p: usize, i: usize) -> Result<Prepared> {
        let pane = &scene.panes[p];
        let view = pane.view;
        let columns = self.texts[p].shape.1.clone();
        let facts = view.items.facts(i);
        let name = view.items.name(i);
        let (shown, below) = shown_name(view, scene.sidebar, i);
        let (icon, own_icon) = icon_of(pane.shown, &view.items, scene.sidebar, i);
        let mut out = Prepared {
            name: if view.grid.cards {
                self.card_name(&shown, view.grid.text_width())?
            } else if view.grid.list {
                self.list_name(p, &shown, &columns, &view.grid)?
            } else {
                self.name_layout(
                    Some(p),
                    &shown,
                    &below,
                    view.grid.text_width(),
                    view.grid.name_lines(),
                )?
            },
            icon,
            own_icon,
            cut: match &pane.shown.1 {
                place @ (Location::Folder(_) | Location::Bin) => {
                    let path = || path_in(place, &view.items.path(i));
                    pane.cut.is_some_and(|c| c.has(&path()))
                }
                _ => false,
            },
            hidden: facts.hidden,
            date: None,
            kind: None,
            size: None,
            more: Vec::new(),
            passing: false,
            folder: None,
        };
        if view.grid.cards {
            // Which folder a favourite is in, while there is room for that.
            let folder = listing::folder_of(name);
            if facts.kind.pinned() && !folder.is_empty() && out.name.lines == 1 {
                let layout = self.cell(listing::last_part(folder), view.grid.text_width())?;
                out.folder = Some((layout, 0.0));
            }
            return Ok(out);
        }
        if view.grid.below {
            // The last part says most, and the rest is one rest of the mouse away.
            let folder = listing::last_part(view.items.folder(i));
            let width = if view.grid.list {
                frame::list_name_width(&columns, &view.grid)
            } else {
                view.grid.text_width() + 4.0
            };
            out.folder = Some(self.folder_name(folder, &pane.shown.1, width)?);
        }
        if !view.grid.list {
            return Ok(out);
        }
        let utf16 = |s: String| s.encode_utf16().collect::<Vec<_>>();
        for (column, _, w) in columns {
            let w = w - CELL_BESIDES;
            match column {
                Column::Date => {
                    out.date = Some(self.cell(&utf16(system::date(facts.modified)), w)?)
                }
                Column::Size if facts.kind == Kind::File || view.items.is_bin() => {
                    let size = self.cell(&utf16(format::bytes(facts.size)), w)?;
                    unsafe { size.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)? };
                    out.size = Some(size);
                }
                Column::Where => {
                    let folder = self.cell(view.items.folder(i), w)?;
                    out.more.push((column, Some(folder)));
                }
                Column::Created | Column::Deleted => {
                    let time = match column {
                        Column::Created => facts.created,
                        _ => facts.modified,
                    };
                    let date = self.cell(&utf16(system::date(time)), w)?;
                    out.more.push((column, Some(date)));
                }
                Column::Type if facts.kind == Kind::Drive => {
                    let free = scene
                        .sidebar
                        .drive(name)
                        .map_or(String::new(), |d| d.free());
                    out.kind = Some(self.cell(&utf16(free), w)?);
                }
                Column::Type if facts.kind == Kind::Computer => {
                    out.kind = Some(self.cell(&[], w)?);
                }
                _ => {}
            }
        }
        Ok(out)
    }

    fn fill(&self, r: Rect, rgb: u32) {
        if theme::solidity(rgb) == 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.FillRectangle(&d2d(r), &self.brush);
        }
    }

    fn round(&self, r: Rect, radius: f32, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            let shape = D2D1_ROUNDED_RECT {
                rect: d2d(r),
                radiusX: radius,
                radiusY: radius,
            };
            self.context.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    fn stroke(&self, points: &[(f32, f32)], rgb: u32, width: f32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            for p in points.windows(2) {
                self.context.DrawLine(
                    at(p[0].0, p[0].1),
                    at(p[1].0, p[1].1),
                    &self.brush,
                    width,
                    None,
                );
            }
        }
    }

    fn text(&self, s: &str, format: &IDWriteTextFormat, r: Rect, rgb: u32) {
        let units: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.DrawText(
                &units,
                format,
                &d2d(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn text_width(&self, s: &str) -> f32 {
        self.text_width_in(s, &self.fonts.bar)
    }

    fn text_width_in(&self, s: &str, format: &IDWriteTextFormat) -> f32 {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self.write.CreateTextLayout(&units, format, 1e6, 100.0) {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    /// Draws something as far as it has appeared, a little beside its place until it is there.
    fn appearing<T>(&mut self, scene: &Scene, what: Fresh, draw: impl FnOnce(&mut Self) -> T) -> T {
        self.sheet_at.set(None);
        let seen = scene.appeared[what as usize];
        let out = if seen.solid >= 1.0 && seen.scale == 1.0 {
            draw(self)
        } else {
            self.half_there(scene, what, seen, draw)
        };
        self.sheets[what as usize] = self.sheet_at.take();
        out
    }

    fn half_there<T>(
        &mut self,
        scene: &Scene,
        what: Fresh,
        seen: Seen,
        draw: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let glints = scene.moves.tempo().is_some();
        self.fading |= glints;
        let around = match (what, scene.menu) {
            // From the corner that it hangs from.
            (Fresh::Menu, Some(menu)) => (menu.place.x, menu.place.y),
            _ => (scene.frame.width / 2.0, scene.frame.height / 2.0),
        };
        let asks = scene.asks();
        if glints && what == Fresh::Question && asks {
            self.veiled(scene, seen.solid);
            self.unveiled = true;
        }
        let everywhere = D2D_RECT_F {
            left: -1e6,
            top: -1e6,
            right: 1e6,
            bottom: 1e6,
        };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everywhere,
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
            maskTransform: Matrix3x2::identity(),
            opacity: seen.solid,
            ..Default::default()
        };
        unsafe {
            self.context.SetTransform(&Matrix3x2 {
                m11: seen.scale,
                m22: seen.scale,
                m31: around.0 * (1.0 - seen.scale),
                m32: around.1 * (1.0 - seen.scale) + seen.beside,
                ..Matrix3x2::identity()
            });
            self.context.PushLayer(&layer, None);
            let out = draw(self);
            self.context.PopLayer();
            self.context.SetTransform(&Matrix3x2::identity());
            self.unveiled = false;
            out
        }
    }

    /// What went away a moment ago gets smaller and fades.
    fn going(&mut self, scene: &Scene) {
        let Some(tempo) = scene.moves.tempo() else {
            self.gone.clear();
            return;
        };
        let lasts = glints::LEAVE * tempo.times() * slowly();
        let part = |g: &Gone| (g.since.elapsed().as_secs_f64() + glints::HEAD_START) / lasts;
        let there = |what: Fresh| match what {
            Fresh::Menu => scene.menu.is_some(),
            Fresh::Notice => scene.notice.is_some(),
            Fresh::Question => scene.asks(),
            Fresh::Card => scene.card.is_some(),
        };
        self.gone.retain(|g| part(g) < 1.0 && !there(g.what));
        let everywhere = rect(0.0, 0.0, scene.frame.width, scene.frame.height);
        for g in &self.gone {
            let (scale, solid) = glints::departs(part(g));
            if g.veil {
                self.veiled(scene, solid);
            }
            let pose = Pose {
                scale,
                around: middle(g.picture.1),
                beside: (0.0, 0.0),
                solid,
            };
            self.put(&g.picture, &pose, everywhere);
        }
        self.fading |= !self.gone.is_empty();
    }

    /// Draws something in another size around a point.
    fn grown<T>(&mut self, scale: f32, around: (f32, f32), draw: impl FnOnce(&mut Self) -> T) -> T {
        if scale == 1.0 {
            return draw(self);
        }
        let mut was = Matrix3x2::identity();
        unsafe {
            self.context.GetTransform(&mut was);
            let larger = Matrix3x2 {
                m11: scale,
                m22: scale,
                m31: around.0 * (1.0 - scale),
                m32: around.1 * (1.0 - scale),
                ..Matrix3x2::identity()
            };
            self.context.SetTransform(&(larger * was));
            let out = draw(self);
            self.context.SetTransform(&was);
            out
        }
    }

    // Moving ----------------------------------------------------------------

    /// Everything of a pane below its title.
    fn files_of(pane: &PaneScene) -> Rect {
        let a = &pane.area;
        Rect {
            y: a.title.y + a.title.h,
            h: a.note.h + a.header.h + a.items.h,
            ..a.title
        }
    }

    /// Draws a part of the window on a picture of its own. It has the ground below it, so that text looks the same as in the
    /// window itself, unless it is to be `bare`.
    fn cut_out(
        &mut self,
        scene: &Scene,
        part: Rect,
        spare: Option<Cutout>,
        bare: bool,
        draw: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Cutout> {
        let scale = self.dpi / 96.0;
        // Whole pixels, or everything would be blurred.
        let (x, y) = ((part.x * scale).floor(), (part.y * scale).floor());
        let across = ((part.x + part.w) * scale).ceil() - x;
        let down = ((part.y + part.h) * scale).ceil() - y;
        let place = rect(x / scale, y / scale, across / scale, down / scale);
        let mode = match bare {
            true => D2D1_ALPHA_MODE_PREMULTIPLIED,
            false => D2D1_ALPHA_MODE_IGNORE,
        };
        let fits = |s: &Cutout| s.1 == place && unsafe { s.0.GetPixelFormat() }.alphaMode == mode;
        let bitmap = match spare.filter(fits) {
            Some((bitmap, _)) => bitmap,
            None => unsafe {
                self.context.CreateBitmap(
                    D2D_SIZE_U {
                        width: across.max(1.0) as u32,
                        height: down.max(1.0) as u32,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: mode,
                        },
                        dpiX: self.dpi,
                        dpiY: self.dpi,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )?
            },
        };
        unsafe {
            let window = self.context.GetTarget()?;
            self.context.SetTarget(&bitmap);
            self.context
                .SetTransform(&Matrix3x2::translation(-place.x, -place.y));
            let text = self.context.GetTextAntialiasMode();
            if bare {
                self.context.Clear(None);
                // The other way needs to know what is behind the text.
                self.context
                    .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            } else {
                self.ground(scene);
            }
            let drawn = draw(self);
            self.context.SetTextAntialiasMode(text);
            self.context.SetTransform(&Matrix3x2::identity());
            self.context.SetTarget(&window);
            drawn?;
        }
        Ok((bitmap, place))
    }

    fn put(&self, cutout: &Cutout, pose: &Pose, room: Rect) {
        let to = pose.place(cutout.1);
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(room), D2D1_ANTIALIAS_MODE_ALIASED);
            let to = match pose.scale == 1.0 {
                true => Rect {
                    x: self.snap(to.x),
                    y: self.snap(to.y),
                    ..to
                },
                false => to,
            };
            self.context.DrawBitmap(
                &cutout.0,
                Some(&d2d(to)),
                pose.solid,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            self.context.PopAxisAlignedClip();
        }
    }

    /// Draws a part of a picture somewhere else, or in another size.
    fn piece(&self, cutout: &Cutout, part: Rect, to: Rect) {
        let (bitmap, place) = cutout;
        let same = part.w == to.w && part.h == to.h;
        let whole = |r: Rect| match same {
            true => Rect {
                x: self.snap(r.x),
                y: self.snap(r.y),
                ..r
            },
            false => r,
        };
        let (part, to) = (whole(part), whole(to));
        let from = Rect {
            x: part.x - place.x,
            y: part.y - place.y,
            ..part
        };
        if part.w > 0.0 && part.h > 0.0 {
            let how = D2D1_INTERPOLATION_MODE_LINEAR;
            let (from, to) = (d2d(from), d2d(to));
            unsafe {
                self.context
                    .DrawBitmap(bitmap, Some(&to), 1.0, how, Some(&from), None)
            };
        }
    }

    /// What of a pane stays where it is while its files move: all above them and beside them.
    fn around_files(&self, now: &Cutout, pane: &PaneScene) {
        let (room, area) = (Self::files_of(pane), pane.area.items);
        let above = Rect {
            h: area.y - room.y,
            ..room
        };
        self.piece(now, above, above);
        let grid = &pane.view.grid;
        let left = if grid.rows_only() {
            grid.tile(0, 0.0).x
        } else {
            0.0
        };
        for (x, end) in [(0.0, left), (grid.width, area.w)] {
            let beside = Rect {
                x: area.x + x,
                w: end - x,
                ..area
            };
            self.piece(now, beside, beside);
        }
    }

    /// The files on their way between list and grid. To the grid each tile flies with its name, from where its picture was. To the list
    /// only the pictures fly, as in Glint, and the names and columns are in their places at once.
    fn flying(&self, now: &Cutout, pane: &PaneScene, part: f32) {
        self.around_files(now, pane);
        let Some((old, scroll, from)) = pane.was else {
            return;
        };
        let (grid, area) = (&pane.view.grid, pane.area.items);
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(area), D2D1_ANTIALIAS_MODE_ALIASED)
        };
        let within = |r: Rect, area: &Rect| Rect {
            x: r.x + area.x,
            y: r.y + area.y,
            ..r
        };
        for k in grid.heads_visible(pane.view.scroll) {
            let head = within(grid.head(k, pane.view.scroll), &area);
            self.piece(now, head, head);
        }
        let mut pictures = Vec::new();
        for i in grid.visible(pane.view.scroll) {
            let cell = within(grid.tile(i, pane.view.scroll), &area);
            let was = within(old.tile(i, *scroll), from);
            let pose = glints::flown(picture_in(old, was), picture_in(grid, cell), part, area.h);
            if !grid.rows_only() {
                self.piece(now, cell, pose.place(cell));
                continue;
            }
            let end = cell.x + frame::name_left(grid) - 1.0;
            let start = cell.x + 6.0;
            let slice = |x: f32, w: f32| Rect { x, w, ..cell };
            if pane.view.is_selected(i) {
                self.marked(pane, cell, ROW_ROUND, 0.0);
            }
            for rest in [
                slice(cell.x, start - cell.x),
                slice(end, cell.x + cell.w - end),
            ] {
                self.piece(now, rest, rest);
            }
            pictures.push((slice(start, end - start), pose));
        }
        for (part, pose) in pictures {
            self.piece(now, part, pose.place(part));
        }
        unsafe { self.context.PopAxisAlignedClip() };
    }

    /// Files on their way to their places, because a few came or went. Each group lies over the end of the one above it.
    fn settling(&self, now: &Cutout, pane: &PaneScene, files: &Settle, left: f32) {
        self.around_files(now, pane);
        let (grid, area) = (&pane.view.grid, pane.area.items);
        let (scroll, shape) = (pane.view.scroll, files.shape());
        // What is told of is relative to the room for files.
        let whole = |r: &Rect| r.y >= 0.0 && r.y + r.h <= area.h;
        let clip = |r: Rect| unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(r), D2D1_ANTIALIAS_MODE_ALIASED)
        };
        // Nothing but files is taken out of a picture.
        let piece = |from: &Cutout, part: Rect, to: Rect| {
            let above = (-part.y).max(0.0);
            let h = part.h - above - (part.y + part.h - area.h).max(0.0);
            let on = |r: Rect| Rect {
                x: r.x + area.x,
                y: r.y + above + area.y,
                h,
                ..r
            };
            if h > 0.0 {
                self.piece(from, on(part), on(to));
            }
        };
        let was = |(at, top): (usize, f32)| shape.spots(at as f32, top).0;
        let groups: Vec<Moved> = files.groups(left).collect();
        let top = |g: &Moved| match g.k {
            Some(k) => grid.group_top(k, scroll) + g.off,
            None => g.off,
        };
        // Those on screen may be others by now, because the page was scrolled.
        let visible = grid.visible(scroll);
        let known = files.files();
        let near = known.start.min(visible.start)..known.end.max(visible.end).min(grid.count);
        let mut of: Vec<Vec<(usize, usize, Way)>> = vec![Vec::new(); groups.len()];
        for i in near {
            match files.file(i, left) {
                Some((g, at, way)) => of[g].push((i, at, way)),
                None => {
                    let r = grid.tile(i, scroll);
                    let below = grid.parts.as_ref().map_or(0, |parts| parts.of(i));
                    let below = files.below(below, left);
                    let to = Rect {
                        y: r.y + below,
                        ..r
                    };
                    clip(area);
                    piece(now, r, to);
                    unsafe { self.context.PopAxisAlignedClip() };
                }
            }
        }
        let head = |y: f32| Rect {
            y,
            h: shape.first.y,
            ..grid.head(0, 0.0)
        };
        for (g, group) in groups.iter().enumerate() {
            let begins = top(group);
            let end = files.end(left).unwrap_or(area.h);
            let ends = groups.get(g + 1).map_or(end, top).min(area.h);
            let room = Rect {
                y: area.y + begins.max(0.0),
                h: ends - begins.max(0.0),
                ..area
            };
            if room.h <= 0.0 {
                continue;
            }
            clip(room);
            if shape.first.y > 0.0 {
                let turns = group.k.filter(|_| files.folds());
                if let Some(k) = turns {
                    let r = head(begins);
                    let r = Rect {
                        x: r.x + area.x,
                        y: r.y + area.y,
                        h: grid.head(k, scroll).h,
                        ..r
                    };
                    self.heading(pane, k, r, files.was_folded(k).map(|was| (was, left)));
                }
                let rest = group.k.filter(|_| turns.is_none());
                let rest = rest.map(|k| head(grid.group_top(k, scroll)));
                if let (Some(before), Some(was)) = (&self.leaves, group.was)
                    && turns.is_none()
                    && rest.is_none_or(|r| !whole(&r))
                {
                    piece(before, head(was), head(begins));
                }
                if let Some(rest) = rest {
                    piece(now, rest, head(begins));
                }
            }
            // In the grid nothing is seen beside the ends of the rows.
            let across = Rect {
                x: area.x + shape.first.x,
                w: shape.right * shape.columns as f32,
                ..room
            };
            clip(across);
            if let Some(before) = &self.leaves {
                if let (None, Some(was)) = (group.k, group.was) {
                    let gone = Rect {
                        y: was + shape.first.y,
                        h: (area.h - was - shape.first.y).max(0.0),
                        ..area
                    };
                    let gone = Rect { x: 0.0, ..gone };
                    let to = Rect {
                        y: begins + shape.first.y,
                        ..gone
                    };
                    piece(before, gone, to);
                }
                for one in files.gone(left).filter(|one| one.group == g) {
                    let from = shape.slice(was(one.was), 0.0, one.seen);
                    let (to, over) = shape.spots(one.at, begins);
                    for to in [Some(to), over].into_iter().flatten() {
                        piece(before, from, shape.slice(to, 0.0, one.seen));
                    }
                }
            }
            for (i, _, way) in &of[g] {
                if let Way::Between(from, to) = *way {
                    let rest = shape.slice(grid.tile(*i, scroll), from, to);
                    let y = rest.y + group.off;
                    piece(now, rest, Rect { y, ..rest });
                }
            }
            for (i, at, way) in &of[g] {
                let Way::Off(off) = *way else {
                    continue;
                };
                let rest = grid.tile(*i, scroll);
                let (to, over) = shape.spots(*at as f32 + off, begins);
                for to in [Some(to), over].into_iter().flatten() {
                    // One that leaves the screen, or a part of it, is only in the picture from before.
                    if let (Some(before), Some(place)) = (&self.leaves, files.was(*i))
                        && !whole(&rest)
                    {
                        piece(before, was(place), to);
                    }
                    piece(now, rest, to);
                }
            }
            unsafe {
                self.context.PopAxisAlignedClip();
                self.context.PopAxisAlignedClip();
            }
        }
    }

    /// The room of the files of all panes together.
    fn all_files(scene: &Scene) -> Rect {
        let (first, last) = (
            &scene.panes[0].area,
            &scene.panes[scene.panes.len() - 1].area,
        );
        let end = (first.title.x + first.title.w).max(last.title.x + last.title.w);
        let x = first.title.x.min(last.title.x);
        let h = first.title.h + first.note.h + first.header.h + first.items.h;
        rect(x, first.title.y, end - x, h)
    }

    /// Keeps a picture of a menu or the like that is about to go away.
    fn take_sheet(&mut self, scene: &Scene, what: Fresh) -> Result<()> {
        const SHADOW: f32 = 24.0;
        let Some(r) = self.sheets[what as usize].take() else {
            return Ok(());
        };
        let (x, y) = ((r.x - SHADOW).max(0.0), (r.y - SHADOW).max(0.0));
        let part = Rect {
            x,
            y,
            w: (r.x + r.w + SHADOW).min(scene.frame.width) - x,
            h: (r.y + r.h + SHADOW).min(scene.frame.height) - y,
        };
        let wants = self.wants.len();
        self.unveiled = true;
        unsafe { self.context.BeginDraw() };
        let picture = self.cut_out(scene, part, None, true, |r| match what {
            Fresh::Menu => {
                if let Some(menu) = scene.menu {
                    r.menu(menu, 0, scene.hover);
                }
                Ok(())
            }
            Fresh::Notice => r.notice(scene),
            Fresh::Question => r.over(scene),
            Fresh::Card => r.card(scene),
        });
        unsafe { self.context.EndDraw(None, None)? };
        self.unveiled = false;
        self.sheet_at.set(None);
        self.wants.truncate(wants);
        self.gone.retain(|g| g.what != what);
        self.gone.push(Gone {
            what,
            picture: picture?,
            since: Instant::now(),
            veil: what == Fresh::Question,
        });
        self.fading = true;
        Ok(())
    }

    /// Keeps a picture of a part of the window as it is before it changes.
    pub fn take(&mut self, scene: &Scene, what: Taken) -> Result<()> {
        if let Taken::Sheet(what) = what {
            return self.take_sheet(scene, what);
        }
        self.leaves = None;
        let wants = self.wants.len();
        unsafe { self.context.BeginDraw() };
        let part = match what {
            Taken::Files(p) | Taken::Rows(p) => Some(Self::files_of(&scene.panes[p])),
            Taken::Tab => Some(Self::all_files(scene)),
            Taken::Preview => scene.preview.as_ref().map(|p| p.area),
            Taken::Sheet(_) => None,
        };
        let cutout = part.map(|part| {
            self.cut_out(
                scene,
                part,
                None,
                matches!(what, Taken::Files(_) | Taken::Tab),
                |r| match what {
                    Taken::Files(p) | Taken::Rows(p) => r.pane(scene, p),
                    Taken::Tab => (0..scene.panes.len()).try_for_each(|p| r.pane(scene, p)),
                    Taken::Preview => r.preview(scene),
                    Taken::Sheet(_) => Ok(()),
                },
            )
        });
        unsafe { self.context.EndDraw(None, None)? };
        // What it asked for is for something that goes away.
        self.wants.truncate(wants);
        self.leaves = cutout.transpose()?;
        Ok(())
    }

    /// Gives back the pictures.
    pub fn moves_end(&mut self) {
        (self.files_now, self.preview_now, self.leaves) = (None, None, None);
    }

    /// The files, or their picture while they move.
    fn files(&mut self, scene: &Scene, changed: bool) -> Result<()> {
        let mut out = Ok(());
        let which = match scene.moves.files() {
            None => 0..0,
            Some(Files::Tab { .. }) => 0..scene.panes.len(),
            Some(Files::Folder { pane, .. } | Files::Same { pane }) => {
                pane..(pane + 1).min(scene.panes.len())
            }
        };
        for p in 0..scene.panes.len() {
            if !which.contains(&p) {
                out = out.and(self.pane(scene, p));
            }
        }
        let divider = |r: &mut Self| {
            if let Some(space) = scene.frame.divider() {
                r.edge(space, scene.hover == Some(Hit::Divider));
            }
        };
        let Some(pose) = scene.moves.comes().filter(|_| !which.is_empty()) else {
            divider(self);
            return out;
        };
        let all = matches!(scene.moves.files(), Some(Files::Tab { .. }));
        let room = if all {
            Self::all_files(scene)
        } else {
            self.pane_title(&scene.panes[which.start]);
            Self::files_of(&scene.panes[which.start])
        };
        let p = which.start;
        let flies = scene.moves.flies();
        if changed || self.files_now.is_none() {
            let spare = self.files_now.take();
            let mut drawn = Ok(());
            let cutout = self.cut_out(scene, room, spare, flies.is_some(), |r| {
                for p in which {
                    drawn = std::mem::replace(&mut drawn, Ok(())).and(r.pane(scene, p));
                }
                if all {
                    divider(r);
                }
                Ok(())
            })?;
            out = out.and(drawn);
            self.files_now = Some(cutout);
        }
        if let Some(now) = &self.files_now {
            match (flies, scene.moves.settles()) {
                (Some((part, _)), _) => self.flying(now, &scene.panes[p], part),
                (_, Some((rows, left))) => self.settling(now, &scene.panes[p], rows, left),
                _ => self.put(now, &pose, room),
            }
        }
        // What was there before clears over the files that fly.
        let clears = flies.and_then(|f| f.1).map(|solid| Pose {
            scale: 1.0,
            around: (0.0, 0.0),
            beside: (0.0, 0.0),
            solid,
        });
        if let (Some(before), Some(pose)) = (&self.leaves, clears.or(scene.moves.leaves())) {
            self.put(before, &pose, room);
        }
        if !all {
            divider(self);
        }
        out
    }

    /// The preview, or its picture while it slides or other contents fade in.
    fn preview_moving(&mut self, scene: &Scene, changed: bool) -> Result<()> {
        let (slides, fades) = (scene.moves.previews(), scene.moves.fades());
        if slides == Some(false)
            && let Some((bitmap, place)) = self.leaves.clone()
            && let Some(pose) = scene.moves.slides(place.w)
        {
            self.put(&(bitmap, place), &pose, place);
            return Ok(());
        }
        let Some(area) = scene.preview.as_ref().map(|p| p.area) else {
            return Ok(());
        };
        if slides != Some(true) && fades >= 1.0 {
            return self.preview(scene);
        }
        if changed || self.preview_now.is_none() {
            let spare = self.preview_now.take();
            self.preview_now = Some(self.cut_out(scene, area, spare, false, |r| r.preview(scene))?);
        }
        let pose = scene.moves.slides(area.w).unwrap_or_else(|| {
            // Its ground is there already.
            self.fill(area, self.theme.pane);
            Pose {
                scale: 1.0,
                around: (0.0, 0.0),
                beside: (0.0, 0.0),
                solid: fades,
            }
        });
        if let Some(now) = &self.preview_now {
            self.put(now, &pose, area);
        }
        Ok(())
    }

    /// Draws the window. While something moves and nothing else has `changed`, the files are not drawn again; then it returns
    /// false.
    pub fn draw(&mut self, scene: &Scene, changed: bool) -> Result<bool> {
        let moves = scene.moves.files().is_some() || scene.moves.previews().is_some();
        let changed = changed || !moves;
        let started = Instant::now();
        let ms = || started.elapsed().as_secs_f64() * 1000.0;
        unsafe {
            self.context.BeginDraw();
            self.ground(scene);
            self.icons.next_frame();
            self.thumbs.next_frame();
            self.art.next_frame();
            (self.missing, self.unsure) = ((0, 0), false);
            if changed {
                self.unmeasured.clear();
                self.covers.clear();
                self.ahead.clear();
                self.art.looks.clear();
                self.fading = false;
            }
            self.glow(scene);
            self.named = None;
            let mut items = self.files(scene, changed);
            if changed {
                self.look_ahead(scene);
            }
            self.notice_places = None;
            items = items.and(self.preview_moving(scene, changed));
            let files = ms();
            self.sidebar(scene);
            self.status(scene);
            self.toolbar(scene);
            self.path_row(scene);
            self.title(scene);
            if let Some(r) = scene.ring {
                self.ring(r);
            }
            self.path_problem(scene);
            self.suggested(scene);
            if let Some(at) = scene.began {
                self.scroll_mark(at);
            }
            let said = self.name_problem(scene);
            self.going(scene);
            let said = said.and(self.appearing(scene, Fresh::Notice, |r| r.notice(scene)));
            if let Some(menu) = scene.menu {
                self.appearing(scene, Fresh::Menu, |r| r.menu(menu, 0, scene.hover));
            }
            let tip = self.appearing(scene, Fresh::Card, |r| r.card(scene));
            let tip = tip.and(self.tip(scene));
            let said = said.and(self.held(scene));
            let said = said.and(self.appearing(scene, Fresh::Question, |r| r.over(scene)));
            if let Some(stats) = scene.stats {
                self.figures(stats, &scene.frame)?;
            }
            let bars = ms();
            self.context.EndDraw(None, None)?;
            self.took = [files, bars - files, ms() - bars];
            items.and(tip).and(said)?;
            Ok(changed)
        }
    }

    /// How much light what the mouse is on has in this picture, and what it was on before.
    fn glow(&mut self, scene: &Scene) {
        let about = |p: usize| {
            let pane = scene.panes.get(p)?;
            Some((pane.shown.0, pane.view.items.len(), pane.order))
        };
        let about = [about(0), about(1)];
        let now = Instant::now();
        let fades = scene.glows && !self.theme.contrast;
        // The same numbers mean other files now.
        let same = std::mem::replace(&mut self.glow_in, about) == about;
        let tempo = scene.moves.tempo();
        let slowed = tempo.map_or(1.0, Tempo::times) * slowly();
        self.glow.paced(slowed as f32, tempo.is_some());
        self.glow_inside.paced(slowed as f32, tempo.is_some());
        let inside = scene.hover.and_then(inner);
        self.glow.next(now, scene.hover.map(outer), fades && same);
        self.glow_inside.next(now, inside, fades && same);
        self.fading |= self.glow.moves() || self.glow_inside.moves();
    }

    /// How much light something has that the mouse is on, or was a moment ago.
    fn light_of(&self, hit: Hit) -> f32 {
        match inner(hit) {
            Some(hit) => self.glow_inside.of(hit),
            None => self.glow.of(hit),
        }
    }

    /// The ground of what the mouse is on, with as much light as it has.
    fn lit(&self, r: Rect, radius: f32, rgb: u32, light: f32) {
        if light > 0.0 {
            self.round(r, radius, theme::part_of(rgb, light));
        }
    }

    /// The box with figures. Lines that are too long go on below.
    fn figures(&self, stats: &str, frame: &Frame) -> Result<()> {
        const WIDTH: f32 = 320.0;
        const PAD: f32 = 12.0;
        let format = &self.fonts.figures;
        let lines = stats.lines().map(|line| {
            let units: Vec<u16> = line.encode_utf16().collect();
            let mut size = DWRITE_TEXT_METRICS::default();
            unsafe {
                let layout = self
                    .write
                    .CreateTextLayout(&units, format, WIDTH - 2.0 * PAD, 1e6)?;
                layout.GetMetrics(&mut size)?;
                Ok((layout, size.height.ceil() + 4.0))
            }
        });
        let lines = lines.collect::<Result<Vec<_>>>()?;
        let h = lines.iter().map(|l| l.1).sum::<f32>() + PAD;
        let r = Rect {
            x: frame.width - WIDTH - 24.0,
            y: (frame.height - h - 40.0).max(frame::TOP),
            w: WIDTH,
            h,
        };
        self.round(r, 6.0, 0x000000);
        let mut y = r.y + PAD / 2.0;
        for (layout, h) in &lines {
            self.layout(layout, r.x + PAD, y, 0xE8E9EC);
            y += h;
        }
        Ok(())
    }

    /// Gives a frosted window its light.
    pub fn set_light(&mut self, light: Option<&Light>) {
        self.light = light.and_then(|l| {
            let picture = Picture {
                width: light::WIDTH as u32,
                height: light::HEIGHT as u32,
                pixels: l.pixels.clone(),
            };
            Some((self.bitmap(Some(&picture)).ok()??, l.part))
        });
    }

    /// What lies below everything else.
    fn ground(&self, scene: &Scene) {
        let t = &self.theme;
        let below = if t.frosted { light::CARBON } else { t.ground };
        unsafe { self.context.Clear(Some(&color(below))) };
        if !t.frosted {
            return;
        }
        let f = &scene.frame;
        if let Some((bitmap, part)) = &self.light {
            let all = Rect {
                w: f.width,
                h: f.height,
                ..Rect::default()
            };
            let how = D2D1_INTERPOLATION_MODE_LINEAR;
            unsafe {
                self.context
                    .DrawBitmap(bitmap, Some(&d2d(all)), *part, how, None, None);
            }
        }
        let side = f.sidebar();
        let files = Rect {
            x: side.x + side.w,
            y: side.y,
            w: f.width - side.x - side.w,
            h: side.h,
        };
        if t.light {
            let preview = scene.preview.as_ref().map_or(0.0, |p| p.area.w);
            let w = files.w - preview;
            return self.fill(Rect { w, ..files }, t.ground);
        }
        // One sheet for files and preview, with a round corner and a line where the bars meet it.
        let sheet = Rect {
            w: files.w + 20.0,
            h: files.h + 20.0,
            ..files
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(files), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        self.round(sheet, SHEET_CORNER, light::SHEET);
        self.outline_round(sheet, SHEET_CORNER, t.line);
        unsafe { self.context.PopAxisAlignedClip() };
    }

    /// A line between two parts of the window that can be dragged.
    pub(super) fn edge(&self, space: Rect, hot: bool) {
        let line = Rect {
            x: self.snap(space.x + (space.w - 1.0) / 2.0),
            w: 1.0,
            ..space
        };
        self.fill(
            line,
            if hot {
                self.theme.accent
            } else {
                self.theme.line
            },
        );
    }

    /// Shows where the keys are.
    fn ring(&self, r: Rect) {
        let inner = Rect {
            x: r.x + 0.5,
            y: r.y + 0.5,
            w: r.w - 1.0,
            h: r.h - 1.0,
        };
        self.outline_round(inner, chrome::ROUND, self.theme.text);
        self.outline_round(r, chrome::ROUND, self.theme.text);
    }

    /// The number of the last frame that was handed to the screen.
    pub fn frames(&self) -> u32 {
        unsafe { self.swap.GetLastPresentCount() }.unwrap_or(0)
    }

    /// The last frame that was really shown, if Windows tells.
    pub fn shown(&self) -> Option<motion::Shown> {
        let mut s = DXGI_FRAME_STATISTICS::default();
        unsafe { self.swap.GetFrameStatistics(&mut s) }.ok()?;
        (s.SyncQPCTime != 0).then_some(motion::Shown {
            frame: s.PresentCount,
            refresh: s.PresentRefreshCount,
            sync: s.SyncRefreshCount,
            ticks: s.SyncQPCTime,
        })
    }

    /// Shows the finished frame. Returns false if the window cannot be seen.
    pub fn present(&self) -> Result<bool> {
        let r = unsafe { self.swap.Present(1, DXGI_PRESENT(0)) };
        r.ok()?;
        Ok(r != windows::Win32::Foundation::DXGI_STATUS_OCCLUDED)
    }

    /// Whole pixels keep pictures and moving text crisp.
    fn snap(&self, v: f32) -> f32 {
        let scale = self.dpi / 96.0;
        (v * scale).round() / scale
    }

    /// The icon if Windows has answered; otherwise asks for it.
    /// `folder` is where items with an icon of their own are.
    fn find_icon(
        &mut self,
        folder: Option<&Location>,
        what: &What,
        size: f32,
    ) -> Option<Option<IconPicture>> {
        let icon = Icon {
            what: what.clone(),
            // Windows has no larger ones.
            pixels: ((size * self.dpi / 96.0).round() as u32).min(256),
        };
        match self.icons.get(&icon) {
            Some(ready) => Some(ready.clone()),
            None => {
                // One of another size is there at once.
                let other = self.other_icon(&icon);
                if self.resizing && other.is_some() {
                    return other;
                }
                let path = match (what, folder) {
                    (What::Place(p) | What::Pinned(p), _) => Some(p.clone()),
                    (What::Own(_, name), Some(Location::Folder(p))) => {
                        Some(p.join(listing::os_string(name)))
                    }
                    (What::Own(_, whole), Some(Location::Bin)) => {
                        Some(PathBuf::from(listing::os_string(whole)))
                    }
                    _ => None,
                };
                let want = Want::Icon(icon, path);
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
                other
            }
        }
    }

    /// The largest one of the same thing that is there in another size.
    fn other_icon(&mut self, icon: &Icon) -> Option<Option<IconPicture>> {
        let same = self.icons.keys().filter(|k| k.what == icon.what);
        let best = same.max_by_key(|k| k.pixels)?.clone();
        self.icons.get(&best).cloned()
    }

    /// Draws an icon if it is there.
    fn icon(&mut self, folder: Option<&Location>, what: &What, x: f32, y: f32, size: f32) {
        self.icon_seen(folder, what, (x, y), size, 1.0);
    }

    fn icon_seen(
        &mut self,
        folder: Option<&Location>,
        what: &What,
        (x, y): (f32, f32),
        size: f32,
        seen: f32,
    ) {
        // Folders are our own drawing, unless they have an icon of their own.
        if *what == What::Folder {
            let middle = (x + size / 2.0, y + size / 2.0);
            return self.shut_folder(art::folder_at(middle, size), seen);
        }
        let Some(ready) = self.find_icon(folder, what, size).filter(|_| seen > 0.0) else {
            return;
        };
        let r = Rect {
            x: self.snap(x),
            y: self.snap(y),
            w: size,
            h: size,
        };
        self.ready_icon(what, ready, r, seen);
    }

    /// Draws an icon in the grid, which stands on a line with what can be seen of it.
    fn standing_icon(
        &mut self,
        folder: Option<&Location>,
        what: &What,
        (middle, line): (f32, f32),
        size: f32,
        seen: f32,
    ) {
        let Some(ready) = self.find_icon(folder, what, size).filter(|_| seen > 0.0) else {
            return;
        };
        let below = ready.as_ref().map_or(0.0, |r| r.below);
        let r = Rect {
            x: self.snap(middle - size / 2.0),
            y: self.snap(line - size * (1.0 - below)),
            w: size,
            h: size,
        };
        self.ready_icon(what, ready, r, seen);
    }

    fn ready_icon(&mut self, what: &What, ready: Option<IconPicture>, r: Rect, seen: f32) {
        match ready {
            Some(ready) => unsafe {
                self.context.DrawBitmap(
                    &ready.bitmap,
                    Some(&d2d(r)),
                    seen,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            },
            None => self.plain_icon(what, r),
        }
    }

    /// Asks for the thumbnail of an item, unless it is there already or cannot be. Inside is nothing while it is not known whether
    /// files of this type have any.
    fn find_thumb(&mut self, pane: &PaneScene, i: usize) -> Option<Option<Thumb>> {
        let items = &pane.view.items;
        let facts = items.facts(i);
        let name = items.name(i);
        // Programs and shortcuts have icons of their own instead.
        let ext = match facts.kind {
            Kind::File if !facts.own_icon => folded_extension(name),
            Kind::PinnedFile | Kind::Recent if !listing::carries_icon(name) => {
                folded_extension(listing::last_part(name))
            }
            _ => return None,
        };
        if ext.is_empty() {
            return None;
        }
        let document = previews::kind(name) == previews::Kind::Pdf;
        match thumbs::known_type(&ext) {
            Some(true) => {}
            Some(false) if document => {}
            Some(false) => return None,
            None => {
                let want = Want::HasThumbs(ext);
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
                self.unsure = true;
                return Some(None);
            }
        }
        let path = path_in(&pane.shown.1, &items.path(i));
        let thumb = Thumb::new(&path, thumbs::shown_as(pane.view.grid.cards));
        let stamp = Stamp {
            modified: facts.modified,
            size: facts.size,
            room: self.art_room(&pane.view.grid),
        };
        let ready = self.thumbs.get_mut(&thumb);
        let there = ready.is_some_and(|ready| {
            let file = |s: &Stamp| (s.modified, s.size);
            let newer = file(&ready.stamp) > file(&stamp) && ready.stamp.room == stamp.room;
            if ready.left.is_some() && file(&ready.stamp) != file(&stamp) && ready.shown != 0 {
                // The file has changed since the folder was left.
                (ready.picture, ready.failed) = (None, false);
            } else if ready.left.is_none() && ready.shown != pane.shown.0 && newer {
                // The other pane shows it too, and knows it better. If each asked for its own, that would go on for ever.
                return true;
            }
            (ready.shown, ready.left) = (pane.shown.0, None);
            ready.stamp == stamp && !ready.trying
        });
        // An older one stays until the new one is there.
        if !there {
            self.missing.1 += 1;
            if thumbs::known_type(&ext) == Some(false) {
                self.covers.push(Cover {
                    thumb: thumb.clone(),
                    stamp,
                    path,
                });
            } else {
                self.wants.push(Want::Thumb(thumb.clone(), stamp, path));
            }
        }
        Some(Some(thumb))
    }

    /// The room for a picture in a tile, in real pixels.
    fn art_room(&self, grid: &Grid) -> (u32, u32) {
        let px = |v: f32| (v * self.dpi / 96.0).round() as u32;
        if grid.cards {
            return (px(grid::CARD_BOX), px(grid::CARD_BOX));
        }
        if grid.list {
            return (px(grid.list_box()), px(grid.list_icon()));
        }
        (px(grid.art_width()), px(grid.icon()))
    }

    /// Where a picture of this size goes in a tile.
    fn picture_place(&self, grid: &Grid, tile: Rect, w: f32, h: f32) -> Rect {
        let (x, y) = if grid.cards {
            // In the middle of the room before the name.
            let x = tile.x + grid::CARD_PAD + (grid::CARD_BOX - w) / 2.0;
            (x, tile.y + (tile.h - h) / 2.0)
        } else if grid.list {
            let x = tile.x + frame::picture_left() + (grid.list_box() - w) / 2.0;
            (x, tile.y + (tile.h - h) / 2.0)
        } else {
            // At the bottom, next to its name.
            let y = tile.y + grid::icon_top() + grid.icon() - h;
            (tile.x + (tile.w - w) / 2.0, y)
        };
        rect(self.snap(x), self.snap(y), w, h)
    }

    /// Stands where the picture of a photo or a video will be.
    fn quiet_tile(&self, grid: &Grid, tile: Rect, seen: f32) {
        let room = self.art_room(grid);
        let (w, h) = (room.0 as f32, room.1 as f32);
        let scale = self.dpi / 96.0;
        let high = h.min(w * 0.75);
        let r = self.picture_place(
            grid,
            tile,
            (high / 0.75).round() / scale,
            high.round() / scale,
        );
        self.round(r, corners(grid), theme::part_of(self.theme.tile, seen));
    }

    /// Draws the thumbnail of an item, or its icon if there is none. Returns where the thumbnail is. While that of a photo or a video
    /// is on its way, there is a quiet tile. `icon` is told how solid the icon is.
    fn thumb(
        &mut self,
        pane: &PaneScene,
        i: usize,
        tile: Rect,
        seen: f32,
        icon: impl FnOnce(&mut Self, f32),
    ) -> Option<Rect> {
        let grid = &pane.view.grid;
        let Some(thumb) = self.find_thumb(pane, i) else {
            icon(self, seen);
            return None;
        };
        let kind = previews::kind(pane.view.items.name(i));
        let quiet = matches!(kind, previews::Kind::Picture | previews::Kind::Video);
        let quiet = quiet && !self.theme.contrast;
        // One of a much smaller size does not stand in. Glint shows the icon until then, but the person likes the tile better.
        let room = self.art_room(grid);
        let ready = thumb.and_then(|thumb| self.thumbs.get_mut(&thumb));
        let ready = ready.filter(|r| r.stamp.room.1 * 4 >= room.1);
        let Some(ready) = ready.filter(|r| r.failed || r.picture.is_some()) else {
            if quiet {
                // Its icon is asked for all the same, in case it is needed.
                icon(self, 0.0);
                self.quiet_tile(grid, tile, seen);
            } else {
                icon(self, seen);
            }
            return None;
        };
        ready.came.take_if(|came| came.elapsed() >= FADE);
        let came = ready.came.map_or(1.0, |came| {
            came.elapsed().as_secs_f32() / FADE.as_secs_f32()
        });
        let stamp = ready.stamp;
        let quiet = quiet && !ready.failed_before;
        let picture = ready.picture.clone();
        // What was there goes in the second half, so that nothing dark shines through on the way.
        let left = seen * (2.0 - 2.0 * came).min(1.0);
        if came < 1.0 {
            self.fading = true;
            if quiet {
                self.quiet_tile(grid, tile, left);
            }
        }
        let Some((bitmap, w, h)) = picture else {
            icon(self, if quiet { seen * came } else { seen });
            return None;
        };
        let scale = self.dpi / 96.0;
        // One made for another size of tiles fills the new size, unless the picture is small.
        let room = self.art_room(&pane.view.grid);
        let (w, h) = (w as f32, h as f32);
        let mut factor = (room.0 as f32 / w).min(room.1 as f32 / h);
        if w < stamp.room.0 as f32 && h < stamp.room.1 as f32 {
            factor = factor.min(1.0);
        }
        // Rounding made one of the sides a little shorter than its share.
        let exact = room == stamp.room || (factor - 1.0).abs() * w.max(h) < 1.0;
        if exact {
            factor = 1.0;
        }
        let (w, h) = (w * factor / scale, h * factor / scale);
        let r = self.picture_place(grid, tile, w, h);
        if came < 1.0 && !quiet {
            icon(self, left);
        }
        self.picture(&bitmap, r, exact, corners(grid), seen * came);
        Some(r)
    }

    /// Draws a picture with round corners.
    fn picture(&self, bitmap: &ID2D1Bitmap1, r: Rect, exact: bool, radius: f32, seen: f32) {
        let size = unsafe { bitmap.GetPixelSize() };
        let how = if exact {
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        } else {
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
        };
        let place = Matrix3x2 {
            m11: r.w / size.width.max(1) as f32,
            m12: 0.0,
            m21: 0.0,
            m22: r.h / size.height.max(1) as f32,
            m31: r.x,
            m32: r.y,
        };
        let radius = radius.min(r.w / 4.0).min(r.h / 4.0);
        let shape = D2D1_ROUNDED_RECT {
            rect: d2d(r),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.paint.SetBitmap(bitmap);
            self.paint.SetInterpolationMode1(how);
            self.paint.SetOpacity(seen);
            self.paint.SetTransform(&place);
            self.context.FillRoundedRectangle(&shape, &self.paint);
            // The brush must not keep the picture in memory.
            self.paint.SetBitmap(None);
        }
    }

    /// The thin line inside a picture, so that one in the colour of the ground has an end too.
    fn picture_edge(&self, r: Rect, radius: f32, selected: bool) {
        let (rgb, part) = if selected {
            (self.theme.text, 0.72)
        } else {
            self.theme.edge
        };
        unsafe { self.brush.SetOpacity(part) };
        self.outline_round(r, radius.min(r.w / 4.0).min(r.h / 4.0), rgb);
        unsafe { self.brush.SetOpacity(1.0) };
    }

    /// For when Windows has no icon to give.
    fn plain_icon(&mut self, what: &What, r: Rect) {
        let part = |x: f32, y: f32, w: f32, h: f32| Rect {
            x: r.x + x * r.w,
            y: r.y + y * r.h,
            w: w * r.w,
            h: h * r.h,
        };
        let radius = r.w * 0.06;
        match what {
            What::Folder | What::Place(_) | What::Pinned(_) => {
                let middle = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                self.shut_folder(art::folder_at(middle, r.w), 1.0);
            }
            What::Drive(_) | What::Computer => {
                self.round(part(0.02, 0.3, 0.96, 0.4), radius, DRIVE)
            }
            What::Type(_) | What::Own(..) => self.round(part(0.15, 0.02, 0.7, 0.96), radius, PAPER),
        }
    }

    /// How long a video is, on its thumbnail, if that is large enough.
    fn length(&mut self, scene: &Scene, pane: &PaneScene, i: usize, picture: Rect) {
        const LEAST: f32 = 64.0;
        let items = &pane.view.items;
        if picture.w < LEAST || previews::kind(items.name(i)) != previews::Kind::Video {
            return;
        }
        let name = PathBuf::from(listing::os_string(&items.path(i)));
        let facts = items.facts(i);
        let which = Which {
            path: match &pane.shown.1 {
                Location::Folder(folder) => folder.join(name),
                _ => name,
            },
            modified: facts.modified,
            size: facts.size,
        };
        let Some(known) = scene.measures.get(&which) else {
            return self.unmeasured.push(which);
        };
        if known.seconds <= 0.0 {
            return;
        }
        let text = previews::clock(known.seconds);
        let w = self.text_width_in(&text, &self.fonts.cells).ceil() + 9.0;
        let h = line_height();
        let r = Rect {
            x: self.snap(picture.x + picture.w - w - 6.0),
            y: self.snap(picture.y + picture.h - h - 6.0),
            w,
            h,
        };
        // The same on every picture, and in every theme.
        self.round(r, 3.0, theme::veil(0, 80));
        let r = Rect { x: r.x + 4.0, ..r };
        self.text(&text, &self.fonts.cells, r, 0xFFFFFF);
    }

    /// Icon and columns of one item; the name goes at the returned place.
    fn item(&mut self, scene: &Scene, p: usize, i: usize, r: Rect) -> (f32, f32) {
        let pane = &scene.panes[p];
        let grid = &pane.view.grid;
        if grid.cards {
            return self.home_card(p, pane, i, r);
        }
        let list = grid.list;
        if let Some(item) = self.texts[p].items.get_mut(&i).filter(|item| item.passing) {
            item.passing = false;
            item.more.retain(|m| !m.0.is_read());
        }
        let prepared = &self.texts[p].items[&i];
        let mut what = prepared.icon.clone();
        let own_icon = prepared.own_icon.clone();
        let seen = match (prepared.cut, prepared.hidden) {
            (true, _) => 0.45,
            (_, true) => 0.5,
            _ => 1.0,
        };
        let Rect { x, y, w: size, .. } = picture_in(grid, r);
        // Icons are smaller than thumbnails in the grid, and stand on the line of the folders.
        let small = match list {
            true => size,
            false => self.snap(grid.small_icon()),
        };
        if let Some(own) = own_icon
            && let Some(Some(_)) = self.find_icon(Some(&pane.shown.1), &own, small)
        {
            what = own;
        }
        let folder = if list {
            art::folder_at((x + size / 2.0, y + size / 2.0), size * 1.08)
        } else {
            // It stands on the same line as the pictures.
            let place = art::folder_at((x + size / 2.0, 0.0), size * 0.84);
            Rect {
                y: y + size - place.h,
                ..place
            }
        };
        // In Glint's way the picture grows a little below the mouse.
        let on_it = Hit::Pane(p, On::Item(i));
        let grows = match scene.moves.tempo().filter(|_| !list) {
            None => 1.0,
            Some(_) if scene.pressed && scene.hover == Some(on_it) => glints::PRESS,
            Some(_) => 1.0 + (glints::LIFT - 1.0) * self.light_of(on_it),
        };
        self.grown(grows, (x + size / 2.0, y + size / 2.0), |s| {
            let mut is_small = false;
            if s.item_folder(pane, i, &what, folder, seen) {
                // Nothing else belongs on it.
            } else {
                let place = &pane.shown.1;
                let picture = s.thumb(pane, i, r, seen, |r, seen| match list {
                    true => r.icon_seen(Some(place), &what, (x, y), size, seen),
                    false => {
                        let foot = (x + size / 2.0, y + size);
                        r.standing_icon(Some(place), &what, foot, small, seen);
                    }
                });
                is_small = !list && picture.is_none();
                if let Some(at) = picture {
                    let marked = pane.active && pane.view.is_selected(i);
                    s.picture_edge(at, corners(grid), marked);
                    if !list {
                        s.length(scene, pane, i, at);
                    }
                }
            }
            if is_shortcut(pane.view.items.name(i)) {
                let part = if is_small { small } else { size };
                s.shortcut_mark(x + (size - part) / 2.0, y + size - part, part);
            }
        });
        if !list {
            let x = r.x + (r.w - grid.text_width() - 4.0) / 2.0;
            return (x, r.y + grid.text_top());
        }
        let columns = self.texts[p].shape.1.clone();
        self.type_cell(p, pane, i, &columns);
        self.read_cells(p, pane, i, &columns);
        let left = r.x - grid::LIST_MARGIN + frame::CELL_PAD;
        let y = r.y + (r.h - list_row()) / 2.0;
        let rgb = if pane.view.is_selected(i) {
            self.theme.dim_selected
        } else {
            self.theme.dim
        };
        let item = &self.texts[p].items[&i];
        for (column, x, _) in columns {
            let cell = match column {
                Column::Date => &item.date,
                Column::Type => &item.kind,
                Column::Size => &item.size,
                Column::Name | Column::Folder => continue,
                more => match item.more.iter().find(|m| m.0 == more) {
                    Some((_, cell)) => cell,
                    None => continue,
                },
            };
            if let Some(cell) = cell {
                self.layout(cell, left + x, y, rgb);
            }
        }
        // With a folder below it, the name stands a little higher.
        let up = if grid.below { 8.0 } else { 0.0 };
        (r.x + frame::name_left(&pane.view.grid), y - up)
    }

    /// One of the places or favourites on Home.
    fn home_card(&mut self, p: usize, pane: &PaneScene, i: usize, r: Rect) -> (f32, f32) {
        let prepared = &self.texts[p].items[&i];
        let what = prepared.icon.clone();
        let own = prepared.own_icon.clone();
        let box_x = r.x + grid::CARD_PAD;
        let middle = (box_x + grid::CARD_BOX / 2.0, r.y + r.h / 2.0);
        let is_place = matches!(what, What::Place(_));
        let place = self.theme.place;
        match &what {
            What::Place(path) => {
                self.usual_folder(path, middle, Size::Large, place);
            }
            What::Computer => self.glyph(glyph::PC, Size::Large, middle, place),
            _ => {
                let size = grid::CARD_ICON;
                let mut what = what;
                if let Some(own) = own
                    && let Some(Some(_)) = self.find_icon(Some(&pane.shown.1), &own, size)
                {
                    what = own;
                }
                let at = (middle.0 - size / 2.0, middle.1 - size / 2.0);
                let place = &pane.shown.1;
                let thumb = self.thumb(pane, i, r, 1.0, |r, seen| {
                    r.icon_seen(Some(place), &what, at, size, seen)
                });
                if let Some(at) = thumb {
                    self.picture_edge(at, 4.0, false);
                }
            }
        }
        let x = box_x + grid::CARD_BOX + 11.0;
        let item = &self.texts[p].items[&i];
        let below = item.folder.is_some() || is_place;
        let lines = item.name.lines.max(1 + below as usize) as f32;
        let y = self.snap(r.y + (r.h - lines * card_line()) / 2.0);
        if let Some((folder, _)) = &item.folder {
            // Its layout is as high as a row, with the text in the middle.
            let y = y + card_line() - (list_row() - card_line()) / 2.0;
            self.layout(folder, x, self.snap(y), self.theme.dim);
        }
        if let Some(count) = pane.counts.get(i).filter(|_| is_place) {
            let line = Rect {
                x,
                y: self.snap(y + card_line()),
                w: r.x + r.w - x - grid::CARD_PAD,
                h: card_line(),
            };
            self.text(count, &self.fonts.cells, line, self.theme.dim);
        }
        (x, y)
    }

    /// A name on Home, over up to two lines.
    fn card_name(&mut self, name: &[u16], width: f32) -> Result<Name> {
        let format = self.fonts.card.clone();
        let clusters = self.measure_in(name, &format)?;
        let wrapped = names::wrap(name, &clusters, width, 2, self.fonts.ellipsis * 1.1);
        let layout = unsafe {
            self.write
                .CreateTextLayout(&wrapped.text, &format, width + 4.0, 1e4)?
        };
        Ok(Name {
            layout,
            lines: wrapped.lines,
            shortened: wrapped.shortened,
            marks: Vec::new(),
        })
    }

    /// Names of types come from Windows a moment later.
    fn type_cell(&mut self, p: usize, pane: &PaneScene, i: usize, columns: &[Shown]) {
        let Some(&(_, _, w)) = columns.iter().find(|c| c.0 == Column::Type) else {
            return;
        };
        if self.texts[p].items[&i].kind.is_some() {
            return;
        }
        match known_type(pane.view, i) {
            Some(name) => {
                let cell = self.cell(&name, w - CELL_BESIDES).ok();
                if let Some(item) = self.texts[p].items.get_mut(&i) {
                    item.kind = cell;
                }
            }
            None => {
                let want = Want::TypeName(type_of(pane.view, i));
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
            }
        }
    }

    /// What is in the files themselves comes a little later, too.
    fn read_cells(&mut self, p: usize, pane: &PaneScene, i: usize, columns: &[Shown]) {
        let items = &pane.view.items;
        let mut path = None;
        for &(column, _, w) in columns.iter().filter(|c| c.0.is_read()) {
            let there = self.texts[p].items.get(&i);
            if items.kind(i) != Kind::File
                || there.is_none_or(|item| item.more.iter().any(|m| m.0 == column))
            {
                continue;
            }
            let path = path.get_or_insert_with(|| items.path(i));
            let value = pane.details.value(path, column);
            let known = pane.details.knows(path, &items.facts(i));
            if !known && value.is_none() {
                continue;
            }
            let text = pane.details.text(path, column, system::date_by_the_clock);
            let text: Vec<u16> = text.encode_utf16().collect();
            let cell = value.and_then(|_| self.cell(&text, w - CELL_BESIDES).ok());
            if let Some(cell) = &cell
                && matches!(column, Column::Length | Column::Rate)
            {
                let _ = unsafe { cell.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING) };
            }
            if let Some(item) = self.texts[p].items.get_mut(&i) {
                item.more.push((column, cell));
                // It was changed since it was read, so there may be something else soon.
                item.passing |= !known;
            }
        }
    }

    fn shortcut_mark(&self, x: f32, y: f32, icon: f32) {
        let s = (icon * 0.34).max(8.0);
        let (x, y) = (x, y + icon - s);
        self.round(Rect { x, y, w: s, h: s }, s * 0.2, 0xF4F6F9);
        let p = |px: f32, py: f32| (x + px * s, y + py * s);
        let blue = 0x1F6FB2;
        self.stroke(&[p(0.25, 0.75), p(0.72, 0.28)], blue, s * 0.12);
        self.stroke(
            &[p(0.38, 0.26), p(0.74, 0.26), p(0.74, 0.62)],
            blue,
            s * 0.12,
        );
    }

    fn layout(&self, text: &IDWriteTextLayout, x: f32, y: f32, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.DrawTextLayout(
                at(x, y),
                text,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Everything of one pane, which never draws outside its own area.
    fn pane(&mut self, scene: &Scene, p: usize) -> Result<()> {
        let pane = &scene.panes[p];
        let area = pane.area;
        self.state_buttons[p] = None;
        if area.title.w <= 0.0 {
            return Ok(());
        }
        let whole = Rect {
            h: area.title.h + area.note.h + area.header.h + area.items.h,
            // Files on their way are still seen where the preview comes in.
            w: pane.was.map_or(area.title.w, |w| w.2.w.max(area.title.w)),
            ..area.title
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(whole), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        // Files that are scrolled out of sight would shine through what is above them.
        let below = Rect {
            y: area.items.y,
            h: area.items.h,
            ..whole
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(below), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let items = match &pane.state {
            Some(state) => self.state(pane, p, state),
            None => self.items(scene, p),
        };
        unsafe { self.context.PopAxisAlignedClip() };
        if let Some(frame) = pane.frame {
            let accent = self.theme.accent;
            unsafe {
                self.context
                    .PushAxisAlignedClip(&d2d(area.items), D2D1_ANTIALIAS_MODE_ALIASED);
                self.brush.SetOpacity(0.18);
                self.fill(frame, accent);
                self.brush.SetOpacity(1.0);
            }
            self.outline_square(frame, accent);
            unsafe { self.context.PopAxisAlignedClip() };
        }
        self.header(pane);
        self.note(pane);
        self.pane_title(pane);
        if let Some(thumb) = pane.thumb {
            let light = self.light_of(Hit::Pane(pane.n, On::Scrollbar));
            self.scroll_thumb(thumb, light);
        }
        unsafe { self.context.PopAxisAlignedClip() };
        items
    }

    fn scroll_thumb(&self, thumb: Rect, light: f32) {
        let rgb = theme::mix(self.theme.dim, self.theme.faint, light);
        self.round(thumb, thumb.w / 2.0, rgb);
    }

    /// The width of the button in what is said about a search.
    pub fn note_button(&self, text: Option<Text>) -> f32 {
        text.map_or(0.0, |s| {
            (self.text_width_in(s.now(), &self.fonts.cells) + 20.0).ceil()
        })
    }

    /// How a search goes, with a button.
    fn note(&self, pane: &PaneScene) {
        let area = pane.area.note;
        let Some((said, button)) = pane.note.as_ref().filter(|_| area.h > 0.0) else {
            return;
        };
        let t = &self.theme;
        self.fill(area, t.side);
        let line = Rect {
            y: area.y + area.h - 1.0,
            h: 1.0,
            ..area
        };
        self.fill(line, t.line);
        let (text, place) = pane.area.note_parts(self.note_button(*button));
        self.text(said, &self.fonts.cells, text, t.dim);
        if let Some(words) = button.filter(|_| place.w > 0.0) {
            let hot = pane.hover == Some(On::NoteButton);
            if hot {
                self.round(place, 4.0, t.hover_side);
            }
            self.outline_round(place, 4.0, t.line2);
            let r = Rect {
                x: place.x + 10.0,
                w: place.w - 10.0,
                ..place
            };
            let rgb = if hot { t.on_hover } else { t.text };
            self.text(words.now(), &self.fonts.cells, r, rgb);
        }
    }

    /// What is said in place of files.
    fn state(&mut self, pane: &PaneScene, p: usize, state: &State) -> Result<()> {
        let area = pane.area.items;
        let t = self.theme;
        let State::Says {
            icon,
            title,
            text,
            button,
        } = state
        else {
            self.waiting(pane);
            return Ok(());
        };
        const WIDEST: f32 = 340.0;
        const BUTTON: f32 = 32.0;
        let all = area.w + frame::SCROLLBAR;
        let w = (all - 48.0).clamp(40.0, WIDEST);
        let units: Vec<u16> = text.encode_utf16().collect();
        let below = unsafe {
            self.write
                .CreateTextLayout(&units, &self.fonts.centred, w, 1000.0)?
        };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { below.GetMetrics(&mut m)? };
        let button_h = if button.is_some() { 16.0 + BUTTON } else { 0.0 };
        let h = 36.0 + 8.0 + 24.0 + 8.0 + m.height + button_h;
        let middle = area.x + all / 2.0;
        let mut y = self.snap(area.y + ((area.h - h) / 2.0).max(8.0));
        self.glyph(*icon, Size::Huge, (middle, y + 18.0), t.faint);
        y += 44.0;
        let wide = self
            .text_width_in(title, &self.fonts.strong[3])
            .min(all - 16.0);
        let place = Rect {
            x: middle - wide / 2.0,
            y,
            w: wide + 1.0,
            h: 24.0,
        };
        self.text(title, &self.fonts.strong[3], place, t.text);
        y += 32.0;
        self.layout(&below, self.snap(middle - w / 2.0), y, t.dim);
        y += m.height + 16.0;
        if let Some(words) = button {
            let w = (self.text_width(words.now()) + 28.0).ceil();
            let r = Rect {
                x: self.snap(middle - w / 2.0),
                y: self.snap(y),
                w,
                h: BUTTON,
            };
            let hot = pane.hover == Some(On::StateButton);
            self.word_button(words.now(), r, hot, true);
            self.state_buttons[p] = Some(r);
        }
        Ok(())
    }

    /// Grey shapes where the files will be.
    fn waiting(&self, pane: &PaneScene) {
        const MOST: usize = 40;
        let area = pane.area.items;
        let grid = Grid {
            count: MOST,
            groups: [0, 0],
            cards: false,
            hint: false,
            parts: None,
            ..pane.view.grid.clone()
        };
        let rgb = self.theme.hover;
        for i in grid.visible(0.0) {
            let r = grid.tile(i, 0.0);
            let (x, y) = (area.x + r.x, area.y + r.y);
            let bar = |x: f32, y: f32, w: f32, h: f32, radius: f32| {
                self.round(Rect { x, y, w, h }, radius, rgb)
            };
            if grid.list {
                let (w, h) = (grid.list_box() - 2.0, grid.list_icon());
                let left = frame::picture_left() + 1.0;
                bar(x + left, y + (r.h - h) / 2.0, w, h, 3.0);
                let w = 90.0 + (i * 37 % 110) as f32;
                bar(
                    x + frame::name_left(&grid),
                    y + r.h / 2.0 - 5.0,
                    w,
                    10.0,
                    3.0,
                );
            } else {
                let icon = grid.icon();
                let w = icon * 0.8;
                bar(x + (r.w - w) / 2.0, y + grid::icon_top(), w, icon, 6.0);
                let w = r.w * 0.6;
                bar(x + (r.w - w) / 2.0, y + grid.text_top() + 3.0, w, 10.0, 3.0);
            }
        }
    }

    /// Which folder it shows, and whether it is the active one.
    fn pane_title(&mut self, pane: &PaneScene) {
        let r = pane.area.title;
        if r.h == 0.0 {
            return;
        }
        let t = self.theme;
        self.fill(r, if pane.active { t.shell } else { t.side });
        if pane.active {
            self.fill(Rect { h: 2.0, ..r }, t.accent);
        }
        let line = Rect {
            y: r.y + r.h - 1.0,
            h: 1.0,
            ..r
        };
        self.fill(line, t.line);
        let rgb = if pane.active { t.text } else { t.dim };
        let y = r.y + r.h / 2.0;
        let x = r.x + 12.0;
        self.tab_icon(&pane.icon, (x + 8.0, y), rgb);
        let cross = pane.area.cross();
        let text = Rect {
            x: x + 24.0,
            w: (cross.x - x - 28.0).max(0.0),
            ..r
        };
        let format = if pane.active {
            &self.fonts.strong[1]
        } else {
            &self.fonts.bar
        };
        self.text(&pane.title, format, text, rgb);
        let light = self.light_of(Hit::Pane(pane.n, On::Close));
        self.lit(cross, 4.0, t.hover_shell, light);
        let rgb = theme::mix(t.on_hover, t.dim, light);
        let at = (cross.x + cross.w / 2.0, cross.y + cross.h / 2.0);
        self.glyph(glyph::CLOSE, Size::Small, at, rgb);
    }

    /// The ground of something selected. Returns the colour for the text on it.
    /// `there` is less than 1 while that ground fades in.
    fn mark(&self, pane: &PaneScene, r: Rect, round: f32, light: f32, there: f32) -> u32 {
        unsafe { self.brush.SetOpacity(there) };
        let rgb = self.marked(pane, r, round, light);
        unsafe { self.brush.SetOpacity(1.0) };
        rgb
    }

    fn marked(&self, pane: &PaneScene, r: Rect, round: f32, light: f32) -> u32 {
        let t = &self.theme;
        if !pane.active {
            self.round(r, round, t.selected_off);
            return self.on_mark(pane);
        }
        self.round(r, round, theme::blend(t.selected_hover, t.selected, light));
        if !pane.view.grid.rows_only() {
            self.outline_round(r, round, t.selected_line);
        }
        self.on_mark(pane)
    }

    /// The colour of text on that ground.
    fn on_mark(&self, pane: &PaneScene) -> u32 {
        let t = &self.theme;
        match pane.active || t.contrast {
            true => t.on_selected,
            false => t.text,
        }
    }

    /// A line around the item that the keys are at, once they have been used.
    fn keys_at(&self, pane: &PaneScene, i: usize, r: Rect, round: f32) {
        if pane.keys && pane.active && pane.view.selected == Some(i) {
            self.outline_round(r, round, self.theme.text);
        }
    }

    fn items(&mut self, scene: &Scene, p: usize) -> Result<()> {
        let pane = &scene.panes[p];
        let view = pane.view;
        let area = pane.area.items;
        self.set_shape(p, &view.grid, pane.chosen);
        // Whole pixels keep text crisp while scrolling.
        let scale = self.dpi as f64 / 96.0;
        let scroll = (view.scroll * scale).round() / scale;
        let visible = view.grid.visible(scroll);
        let keep = visible.start.saturating_sub(visible.len())..visible.end + visible.len();
        // While groups are folded or opened, some go through the window whose places before or after are not in it.
        let was = pane.was.filter(|_| scene.moves.folds() == Some(p));
        let was = was.filter(|w| {
            let count = |grid: &Grid| grid.parts.as_ref().map(|p| p.all.len());
            count(&w.0) == count(&view.grid)
        });
        let passing = was.map_or(Vec::new(), |w| passing(w, &view.grid, &visible));
        self.texts[p]
            .items
            .retain(|i, _| keep.contains(i) || passing.contains(i));

        let whole = |v: f32| ((v as f64 * scale).round() / scale) as f32;
        let left = 1.0 - scene.moves.part();
        // How far a heading still is from its place, and the files below it.
        let away = |k: usize| {
            was.map_or(0.0, |(grid, before, _)| {
                (grid.head(k, *before).y - view.grid.head(k, scroll).y) * left
            })
        };
        let part_of = |i: usize| view.grid.parts.as_ref().map_or(0, |parts| parts.of(i));
        let place = |i| {
            let mut r = view.grid.tile(i, scroll);
            r.x += area.x;
            r.y += area.y;
            if was.is_some() {
                r.y = whole(r.y + away(part_of(i)));
            } else if let Some((grid, scroll, area)) = pane.was
                && scene.moves.previews().is_some()
                && i < grid.count
            {
                let from = grid.tile(i, *scroll);
                r.x = whole(r.x + (from.x + area.x - r.x) * left);
                r.y = whole(r.y + (from.y + area.y - r.y) * left);
            }
            r
        };
        let t = self.theme;
        let round = if view.grid.rows_only() {
            ROW_ROUND
        } else {
            8.0
        };
        // Then only the pictures fly, and what is highlighted behind them stays.
        let bare = view.grid.rows_only() && scene.moves.flies().is_some();
        if view.grid.cards {
            let [places, favourites, recent] = view.grid.titles(scroll);
            let groups = view.items.groups();
            let pinned = groups[0] < groups[1];
            for (mut r, words, shown) in [
                (places, words::controls::PLACES.now(), groups[0] > 0),
                (
                    favourites,
                    words::controls::FAVOURITES.now(),
                    pinned || view.grid.hint,
                ),
                (
                    recent,
                    words::controls::RECENT.now(),
                    groups[1] < view.items.len(),
                ),
            ] {
                r.x += area.x;
                r.y += area.y;
                if shown {
                    self.text(words, &self.fonts.strong[2], r, t.text);
                }
            }
        }
        if let Some((grid, before, _)) = was {
            self.folded_files(scene, pane, grid, *before);
        }
        let eased = self.eased(scene, p, &visible);
        let mut on_top = None;
        let missing = self.missing.1;
        let comes = |i: usize| {
            let k = part_of(i);
            was.is_some_and(|(grid, ..)| grid.parts.as_ref().is_some_and(|p| p.all[k].folded))
        };
        for i in visible.chain(passing) {
            if !self.texts[p].items.contains_key(&i) {
                let prepared = self.prepare(scene, p, i)?;
                self.texts[p].items.insert(i, prepared);
            }
            let mut r = place(i);
            let fresh = comes(i);
            if fresh {
                r.y = whole(r.y - LIFTS * left);
            }
            let layer = fresh.then(|| self.see_through(1.0 - left));
            let selected = view.is_selected(i);
            let there = eased.iter().find(|e| e.0 == i).map_or(1.0, |e| e.1);
            let texts = &self.texts[p];
            // The box for renaming shows the whole name, and nothing of it may look out below.
            let renaming = pane.rename.as_ref().is_some_and(|r| r.i == i);
            if view.selected == Some(i)
                && !renaming
                && texts.items[&i].name.shortened
                && texts.full.as_ref().is_some_and(|f| f.0 == i)
            {
                on_top = Some((i, r));
                self.solid(layer);
                continue;
            }
            let hot = pane.hover.and_then(On::item) == Some(i);
            let light = self.light_of(Hit::Pane(p, On::Item(i)));
            let part = self.marked_part(p, i, &view.grid, r);
            let mut rgb = match self.texts[p].items[&i].hidden {
                true => t.dim,
                false => t.text,
            };
            if bare {
                rgb = if selected { self.on_mark(pane) } else { rgb };
            } else if selected {
                rgb = self.mark(pane, part, round, light, there);
            } else if light > 0.0 {
                let on_it = self.hovered(part, round, light, t.text);
                rgb = if rgb == t.text { on_it } else { rgb };
            }
            self.keys_at(pane, i, part, round);
            let (x, y) = self.item(scene, p, i, r);
            let name = &self.texts[p].items[&i].name;
            if !renaming {
                self.layout(&name.layout, x, y, rgb);
                self.draw_marks(name, x, y, selected || (hot && !t.contrast));
            }
            if view.grid.below {
                self.folder(p, pane, i, r);
            }
            self.star(p, pane, i, r);
            self.tick(pane, i, r);
            self.solid(layer);
        }
        let heads = view.grid.heads_visible(scroll);
        let others = was.map_or(0..0, |(grid, before, _)| grid.heads_visible(*before));
        let others = others.filter(|k| !heads.contains(k));
        for k in heads.clone().chain(others) {
            let mut r = view.grid.head(k, scroll);
            r.x += area.x;
            r.y = whole(r.y + area.y + away(k));
            let turned = was
                .and_then(|(grid, ..)| grid.parts.as_ref())
                .map(|p| p.all[k].folded);
            self.heading(pane, k, r, turned.map(|t| (t, left)));
        }
        if view.grid.hint {
            let mut r = view.grid.hint_place(scroll);
            r.x += area.x;
            r.y += area.y;
            self.text(
                words::controls::NO_FAVOURITES.now(),
                &self.fonts.hint,
                r,
                t.dim,
            );
        }
        if !view.grid.list && !view.grid.cards {
            self.missing.0 += self.missing.1 - missing;
        }
        // Last, because it covers the row below.
        if let Some((i, r)) = on_top {
            let part = self.marked_part(p, i, &view.grid, r);
            // Nothing may shine through.
            self.round(part, round, t.solid);
            let rgb = self.mark(pane, part, round, 0.0, 1.0);
            self.keys_at(pane, i, part, round);
            let (x, y) = self.item(scene, p, i, r);
            if let Some((_, full)) = &self.texts[p].full {
                self.layout(&full.layout, x, y, rgb);
                self.draw_marks(full, x, y, true);
            }
            if view.grid.below {
                self.folder(p, pane, i, place(i));
            }
            self.star(p, pane, i, place(i));
            self.tick(pane, i, place(i));
        }
        if let Some(rename) = &pane.rename {
            self.name_field(pane, rename, place(rename.i))?;
        }
        Ok(())
    }

    /// In Glint's way the ground of rows that were selected a moment ago fades in: which they are, and how much of it is there.
    fn eased(&mut self, scene: &Scene, p: usize, visible: &Range<usize>) -> Vec<(usize, f32)> {
        let pane = &scene.panes[p];
        let chosen = &mut self.chosen[p];
        let Some(tempo) = scene.moves.tempo().filter(|_| pane.view.grid.rows_only()) else {
            *chosen = Chosen::default();
            return Vec::new();
        };
        let of = Some((pane.shown.0, pane.view.items.len(), pane.order));
        let now: Vec<(usize, bool)> = visible
            .clone()
            .map(|i| (i, pane.view.is_selected(i)))
            .collect();
        if chosen.of != of || pane.view.count_selected() > glints::MOST_EASED {
            chosen.fresh.clear();
        } else {
            // Only what could be seen before, and was not selected then.
            let was = |i: usize| chosen.before.contains(&(i, false));
            let fresh = now.iter().filter(|&&(i, selected)| selected && was(i));
            let fresh: Vec<_> = fresh.map(|&(i, _)| (i, Instant::now())).collect();
            chosen.fresh.extend(fresh);
        }
        (chosen.of, chosen.before) = (of, now);
        let lasts = glints::FAST * tempo.times() * slowly();
        let part = |at: Instant| (at.elapsed().as_secs_f64() + glints::HEAD_START) / lasts;
        chosen.fresh.retain(|f| part(f.1) < 1.0);
        let there = chosen.fresh.iter();
        let there: Vec<_> = there
            .map(|&(i, at)| (i, glints::arrives(tempo, part(at)).1))
            .collect();
        self.fading |= !there.is_empty();
        there
    }

    /// What is drawn until `solid` is only so far to be seen.
    fn see_through(&self, seen: f32) {
        let everywhere = D2D_RECT_F {
            left: -1e6,
            top: -1e6,
            right: 1e6,
            bottom: 1e6,
        };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everywhere,
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
            maskTransform: Matrix3x2::identity(),
            opacity: seen,
            ..Default::default()
        };
        unsafe { self.context.PushLayer(&layer, None) };
    }

    fn solid(&self, layer: Option<()>) {
        if layer.is_some() {
            unsafe { self.context.PopLayer() };
        }
    }

    /// The files of the groups that were just folded, on the picture that was taken of them before.
    fn folded_files(&self, scene: &Scene, pane: &PaneScene, before: &Grid, scroll: f64) {
        let (Some(picture), Some(pose)) = (&self.leaves, scene.moves.folded()) else {
            return;
        };
        let (Some(old), Some(new)) = (&before.parts, &pane.view.grid.parts) else {
            return;
        };
        let area = pane.area.items;
        for k in before.heads_visible(scroll).start.saturating_sub(1)..old.all.len() {
            if old.all[k].folded || !new.all[k].folded {
                continue;
            }
            let head = before.head(k, scroll);
            let top = (head.y + head.h).max(0.0);
            if top >= area.h {
                break;
            }
            let next = (k + 1 < old.all.len()).then(|| before.head(k + 1, scroll).y);
            // The next heading comes up over them.
            let above = (k + 1 < old.all.len()).then(|| {
                let (from, to) = (
                    before.head(k + 1, scroll).y,
                    pane.view.grid.head(k + 1, pane.view.scroll).y,
                );
                to + (from - to) * (1.0 - scene.moves.part())
            });
            let end = next
                .unwrap_or(area.h)
                .min(above.unwrap_or(area.h))
                .min(area.h);
            let room = Rect {
                y: area.y + top,
                w: before.width,
                h: (end - top).max(0.0),
                ..area
            };
            self.put(picture, &pose, room);
        }
    }

    /// The heading of a group. `turns` says which way its arrow was, and how much of the way from there is left.
    fn heading(&self, pane: &PaneScene, k: usize, r: Rect, turns: Option<(bool, f32)>) {
        let t = &self.theme;
        let Some(part) = pane.view.grid.parts.as_ref().and_then(|p| p.all.get(k)) else {
            return;
        };
        let light = self.light_of(Hit::Pane(pane.n, On::Heading(k)));
        let rgb = self.hovered(r, 5.0, light, t.text);
        let dim = if t.contrast && light > 0.0 {
            t.text
        } else {
            t.dim
        };
        let y = r.y + r.h / 2.0;
        let middle = (r.x + 8.0 + bar::ARROW / 2.0, y);
        let code = if part.folded {
            glyph::RIGHT
        } else {
            glyph::DOWN
        };
        let angle = match turns {
            Some((before, left)) if before != part.folded => {
                90.0 * left * if part.folded { 1.0 } else { -1.0 }
            }
            _ => 0.0,
        };
        if angle != 0.0 {
            let (sin, cos) = angle.to_radians().sin_cos();
            let turned = Matrix3x2 {
                m11: cos,
                m12: sin,
                m21: -sin,
                m22: cos,
                m31: middle.0 - middle.0 * cos + middle.1 * sin,
                m32: middle.1 - middle.0 * sin - middle.1 * cos,
            };
            unsafe { self.context.SetTransform(&turned) };
        }
        self.glyph(code, Size::Small, middle, dim);
        if angle != 0.0 {
            unsafe { self.context.SetTransform(&Matrix3x2::identity()) };
        }
        let words = part.label.text();
        let x = r.x + 8.0 + bar::ARROW + 8.0;
        let count = format::grouped(part.count);
        let number = self.text_width_in(&count, &self.fonts.cells).ceil() + 1.0;
        let room = (r.x + r.w - x - 8.0 - number - 8.0).max(0.0);
        let width = self.text_width_in(&words, &self.fonts.strong[2]).ceil() + 1.0;
        let name = Rect {
            x,
            w: width.min(room),
            ..r
        };
        self.text(&words, &self.fonts.strong[2], name, rgb);
        let beside = Rect {
            x: x + name.w + 8.0,
            w: number,
            ..r
        };
        self.text(&count, &self.fonts.cells, beside, dim);
    }

    /// Asks for thumbnails that are not on screen yet.
    fn find_ahead(&mut self, pane: &PaneScene, items: impl Iterator<Item = usize>) {
        let asked = self.wants.len();
        for i in items {
            self.find_thumb(pane, i);
        }
        let new = self.wants.iter().skip(asked);
        self.ahead.extend(new.filter_map(|want| match want {
            Want::Thumb(thumb, ..) => Some((thumb.clone(), pane.shown.0)),
            _ => None,
        }));
    }

    /// Thumbnails that come into view soon. Glint asks for nothing until something moved, and then for one screen in that direction, the nearest first, even while some
    /// on screen are missing. Those come first all the same.
    ///
    /// Adapted from Glint (`file_grid/ahead.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see `licences/glint.txt`.
    fn look_ahead(&mut self, scene: &Scene) {
        const MOST: usize = 160;
        for (p, pane) in scene.panes.iter().enumerate() {
            let grid = &pane.view.grid;
            let context = (
                pane.shown.0,
                pane.view.items.len(),
                grid.columns(),
                self.art_room(grid),
            );
            let before = &mut self.heads[p];
            if before.context != context {
                *before = Head {
                    context,
                    scroll: pane.view.scroll,
                    down: None,
                };
                continue;
            }
            let moved = pane.view.scroll - before.scroll;
            before.scroll = pane.view.scroll;
            if moved.abs() > 0.5 {
                before.down = Some(moved > 0.0);
            }
            let Some(down) = before.down.filter(|_| !grid.cards) else {
                continue;
            };
            let seen = grid.visible(pane.view.scroll);
            // The cache has room for them.
            let room = context.3.0 as usize * context.3.1 as usize * 4;
            let room = AHEAD_LIMIT / room.max(LEAST_THUMB) / scene.panes.len();
            let many = seen.len().min(MOST).min(room.saturating_sub(seen.len()));
            let last = pane.view.items.len();
            if down {
                self.find_ahead(pane, seen.end.min(last)..(seen.end + many).min(last));
            } else {
                self.find_ahead(pane, (seen.start.saturating_sub(many)..seen.start).rev());
            }
        }
    }

    /// Those that are only near the screen, for whoever loads them.
    pub fn near(&self) -> Near {
        self.ahead.keys().cloned().collect::<HashSet<_>>().into()
    }

    /// The titles of the columns, above a list only.
    fn header(&self, pane: &PaneScene) {
        let area = pane.area.header;
        if area.h == 0.0 {
            return;
        }
        let t = &self.theme;
        if !t.frosted {
            self.fill(area, t.ground);
        }
        for (column, x, w) in frame::columns(pane.view.grid.width, pane.chosen) {
            let r = Rect {
                x: area.x + x,
                y: area.y + 2.0,
                w: w - 1.0,
                h: area.h - 5.0,
            };
            let light = self.light_of(Hit::Pane(pane.n, On::Column(column)));
            let mut rgb = self.hovered(r, 4.0, light, t.dim);
            let line = Rect {
                x: self.snap(area.x + x + w - 1.0),
                y: area.y + 8.0,
                w: 1.0,
                h: area.h - 17.0,
            };
            let used = pane.dragged == Some(column) || pane.hover == Some(On::Line(column));
            self.fill(line, if used { t.accent } else { t.line2 });
            let title = title(column);
            let chosen = pane.order.filter(|o| o.by == column);
            if chosen.is_some() && light == 0.0 {
                rgb = t.text;
            }
            let arrow = if chosen.is_some() { 16.0 } else { 0.0 };
            let room = r.w - 2.0 * frame::CELL_PAD;
            let wide = self
                .text_width_in(title, &self.fonts.cells)
                .min(room - arrow);
            // Of the sizes too, although the numbers stand at the right.
            let text = Rect {
                x: r.x + frame::CELL_PAD,
                w: wide + 1.0,
                ..r
            };
            self.text(title, &self.fonts.cells, text, rgb);
            if let Some(order) = chosen {
                let code = if order.descending {
                    glyph::DOWN
                } else {
                    glyph::UP_SMALL
                };
                let at = (text.x + wide + 10.0, r.y + r.h / 2.0);
                self.glyph(code, Size::Small, at, rgb);
            }
        }
        let edge = Rect {
            y: area.y + area.h - 1.0,
            h: 1.0,
            ..area
        };
        self.fill(edge, t.line);
    }

    fn edit_layout(&self, text: &[u16]) -> Result<IDWriteTextLayout> {
        unsafe {
            self.write
                .CreateTextLayout(text, &self.fonts.bar, 1e6, 32.0)
        }
    }

    /// Draws a text being edited, in one of the boxes for that. Only while keys go there does it
    /// have a caret and a selection.
    fn edit(
        &mut self,
        r: Rect,
        field: &Field,
        typing: bool,
        caret: bool,
        which: usize,
    ) -> Result<()> {
        let layout = self.edit_layout(field.text())?;
        let stops = self.edit_stops(&layout, field.text().len())?;
        let x_of = |position: usize| {
            let after = stops.partition_point(|s| s.0 <= position);
            stops[after - 1].1
        };
        let room = r.w - 2.0 * EDIT_PAD;
        let end = x_of(field.text().len());
        let at_caret = x_of(field.caret());
        self.edit_scroll[which] = self.edit_scroll[which]
            .clamp(at_caret - room, at_caret.max(0.0))
            .clamp(0.0, (end - room).max(0.0));
        let left = r.x + EDIT_PAD - self.edit_scroll[which];
        let clip = Rect {
            x: r.x + EDIT_PAD - 2.0,
            w: room + 4.0,
            ..r
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let chosen = field.selection();
        let mark = (typing && !chosen.is_empty()).then(|| {
            let (from, to) = (x_of(chosen.start), x_of(chosen.end));
            Rect {
                x: left + from,
                y: r.y + 5.0,
                w: to - from,
                h: r.h - 10.0,
            }
        });
        self.markable(&layout, left, r.y, mark);
        if typing && caret {
            let line = Rect {
                x: self.snap(left + at_caret),
                y: r.y + 6.0,
                w: 1.0,
                h: r.h - 12.0,
            };
            self.fill(line, self.theme.text);
        }
        unsafe { self.context.PopAxisAlignedClip() };
        Ok(())
    }

    /// The position in the text being edited that is nearest to the mouse.
    /// `left` is where the text starts, when it is not scrolled.
    pub fn edit_hit(&self, which: usize, left: f32, field: &Field, x: f32) -> usize {
        let x = x - left + self.edit_scroll[which];
        let stops = self
            .edit_layout(field.text())
            .and_then(|l| self.edit_stops(&l, field.text().len()))
            .unwrap_or_default();
        let near = |s: &(usize, f32)| (s.1 - x).abs();
        let nearest = stops.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        nearest.map_or(0, |s| s.0)
    }

    /// Every place the caret can be: the position in the text and how far from its start.
    fn edit_stops(&self, layout: &IDWriteTextLayout, len: usize) -> Result<Vec<(usize, f32)>> {
        let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); len];
        let mut count = 0;
        if len > 0 {
            unsafe { layout.GetClusterMetrics(Some(&mut clusters), &mut count)? };
        }
        let mut stops = vec![(0, 0.0)];
        let (mut at, mut x) = (0, 0.0);
        for c in &clusters[..count as usize] {
            at += c.length as usize;
            x += c.width;
            stops.push((at, x));
        }
        Ok(stops)
    }

    fn outline_square(&self, r: Rect, rgb: u32) {
        let (x, y) = (self.snap(r.x), self.snap(r.y));
        let (right, below) = (self.snap(r.x + r.w), self.snap(r.y + r.h));
        for (x, y, w, h) in [
            (x, y, right - x, 1.0),
            (x, below - 1.0, right - x, 1.0),
            (x, y, 1.0, below - y),
            (right - 1.0, y, 1.0, below - y),
        ] {
            self.fill(Rect { x, y, w, h }, rgb);
        }
    }

    /// Text that may be marked in one place.
    fn markable(&self, layout: &IDWriteTextLayout, x: f32, y: f32, mark: Option<Rect>) {
        let t = &self.theme;
        if let Some(mark) = mark.filter(|_| !t.contrast) {
            self.fill(mark, t.found);
        }
        self.layout(layout, x, y, t.text);
        // In contrast themes the marked letters have a colour of their own.
        if let Some(mark) = mark.filter(|_| t.contrast) {
            unsafe {
                self.context
                    .PushAxisAlignedClip(&d2d(mark), D2D1_ANTIALIAS_MODE_ALIASED);
            }
            self.fill(mark, t.selected);
            self.layout(layout, x, y, t.on_selected);
            unsafe { self.context.PopAxisAlignedClip() };
        }
    }

    /// A line of one unit inside the edge of a shape with round corners.
    /// The box for selecting: empty for the item below the mouse, and with a tick for all that are selected.
    fn tick(&self, pane: &PaneScene, i: usize, tile: Rect) {
        let selected = pane.view.is_selected(i);
        let here = pane.rename.is_none() && pane.hover.and_then(On::item) == Some(i);
        let Some(r) = (pane.view.grid.tick(tile)).filter(|_| selected || here) else {
            return;
        };
        let t = &self.theme;
        let r = Rect {
            x: self.snap(r.x),
            y: self.snap(r.y),
            w: self.snap(r.w),
            h: self.snap(r.h),
        };
        let part = r.w / 18.0;
        let radius = 5.0 * part;
        if !selected {
            let line = 1.5;
            unsafe { self.brush.SetOpacity(if t.contrast { 1.0 } else { 0.9 }) };
            self.round(r, radius, t.solid);
            unsafe { self.brush.SetOpacity(if t.contrast { 1.0 } else { 0.7 }) };
            self.line_round(r, radius, t.text, line);
            unsafe { self.brush.SetOpacity(1.0) };
            return;
        }
        let (ground, tick) = match pane.active || t.contrast {
            true => (t.accent, t.on_accent),
            false => (t.dim, t.solid),
        };
        self.round(r, radius, ground);
        if t.contrast {
            // The ground of what is selected has the same colour there.
            self.line_round(r, radius, t.on_selected, 1.5);
        }
        let points = [(5.0, 9.4), (7.9, 12.2), (13.1, 6.4)];
        let points = points.map(|(x, y)| (r.x + x * part, r.y + y * part));
        self.stroke(&points, tick, 1.8 * part);
    }

    /// The star of the item below the mouse, filled when that is a favourite.
    fn star(&self, p: usize, pane: &PaneScene, i: usize, tile: Rect) {
        let here = pane.rename.is_none() && pane.hover.and_then(On::item) == Some(i);
        let Some(on) = pane.star.filter(|_| here) else {
            return;
        };
        let t = &self.theme;
        let names = pane.area.items.x + frame::names_end(&self.texts[p].shape.1);
        let r = pane.view.grid.star(tile, names);
        // It may lie on a picture or on the end of a name.
        let hot = pane.hover == Some(On::Star(i));
        self.round(r, 5.0, t.menu);
        if hot {
            self.outline_round(r, 5.0, if t.contrast { t.selected } else { t.menu_line });
        }
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + 0.5);
        let points: Vec<_> = star_points().map(|(a, b)| (x + a, y + b)).collect();
        if on {
            self.fill_star(&points, t.star);
        }
        let rgb = match (on, hot) {
            (true, _) => t.star,
            (_, true) => t.text,
            _ => t.dim,
        };
        self.stroke(&points, rgb, 1.1);
    }

    fn fill_star(&self, points: &[(f32, f32)], rgb: u32) {
        let at = |p: &(f32, f32)| Vector2 { x: p.0, y: p.1 };
        let filled = || -> Result<()> {
            unsafe {
                let shape = self.context.GetFactory()?.CreatePathGeometry()?;
                let outline = shape.Open()?;
                outline.BeginFigure(at(&points[0]), D2D1_FIGURE_BEGIN_FILLED);
                points[1..].iter().for_each(|p| outline.AddLine(at(p)));
                outline.EndFigure(D2D1_FIGURE_END_CLOSED);
                outline.Close()?;
                self.brush.SetColor(&color(rgb));
                self.context.FillGeometry(&shape, &self.brush, None);
            }
            Ok(())
        };
        // Without it, the outline still has the colour.
        let _ = filled();
    }

    /// The ground of what the mouse is on, among the files. Gives the colour of its text. Contrast themes have no softer
    /// colour than that of what is selected, so there it is only a line around it. `rest` is the colour without the mouse.
    fn hovered(&self, r: Rect, radius: f32, light: f32, rest: u32) -> u32 {
        let t = &self.theme;
        if light == 0.0 {
            return rest;
        }
        if t.contrast {
            self.outline_round(r, radius, t.selected);
            return t.text;
        }
        self.lit(r, radius, t.hover, light);
        theme::mix(t.on_hover, rest, light)
    }

    fn outline_round(&self, r: Rect, radius: f32, rgb: u32) {
        // Whole pixels, or the line gets blurred.
        self.line_round(r, radius, rgb, self.snap(1.0).max(96.0 / self.dpi));
    }

    fn line_round(&self, r: Rect, radius: f32, rgb: u32, one: f32) {
        let (x, y) = (self.snap(r.x), self.snap(r.y));
        let shape = D2D1_ROUNDED_RECT {
            rect: d2d(Rect {
                x: x + one / 2.0,
                y: y + one / 2.0,
                w: self.snap(r.x + r.w) - x - one,
                h: self.snap(r.y + r.h) - y - one,
            }),
            radiusX: radius - one / 2.0,
            radiusY: radius - one / 2.0,
        };
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context
                .DrawRoundedRectangle(&shape, &self.brush, one, None);
        }
    }
}

/// The names of the fonts for text and for pictures. Those of Windows 11 may be missing elsewhere.
fn fonts(write: &IDWriteFactory) -> (PCWSTR, PCWSTR) {
    let mut installed = None;
    let _ = unsafe { write.GetSystemFontCollection(&mut installed, false) };
    let has = |name: PCWSTR| {
        let mut found = BOOL(0);
        let mut index = 0;
        let asked = installed
            .as_ref()
            .map(|all: &IDWriteFontCollection| unsafe {
                all.FindFamilyName(name, &mut index, &mut found)
            });
        asked.is_some_and(|r| r.is_ok()) && found.as_bool()
    };
    let first = |new: PCWSTR, old: PCWSTR| if has(new) { new } else { old };
    (
        first(w!("Segoe UI Variable Text"), w!("Segoe UI")),
        first(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")),
    )
}

/// Between the lines of a card on Home.
fn card_line() -> f32 {
    grid::line_height() + 1.0
}

fn star_points() -> impl Iterator<Item = (f32, f32)> {
    const SIZE: f32 = 6.5;
    (0..=10).map(|n| {
        let size = if n % 2 == 0 { SIZE } else { SIZE * 0.42 };
        let angle = n as f32 * std::f32::consts::PI / 5.0;
        (size * angle.sin(), -size * angle.cos())
    })
}

/// The items that were on screen before groups were folded or opened, still are in the list, and no longer are on screen.
fn passing(
    (grid, scroll, _): &(Grid, f64, Rect),
    now: &Grid,
    visible: &std::ops::Range<usize>,
) -> Vec<usize> {
    let (Some(old), Some(new)) = (&grid.parts, &now.parts) else {
        return Vec::new();
    };
    let there = |i: usize| {
        let k = old.of(i);
        let i = i - old.all[k].start + new.all[k].start;
        (i < new.end(k) && !visible.contains(&i)).then_some(i)
    };
    grid.visible(*scroll).filter_map(there).collect()
}

/// Drives show their own name rather than just the letter, and in the grid their free space.
/// The usual folders have a name in the user's language.
pub fn shown_name<'a>(view: &'a View, sidebar: &Sidebar, i: usize) -> (Cow<'a, [u16]>, String) {
    let below = |drive: Option<&Drive>| match drive {
        Some(d) if !view.grid.list && !view.grid.cards => d.free(),
        _ => String::new(),
    };
    let drive = (view.items.kind(i) == Kind::Drive).then(|| sidebar.drive(view.items.name(i)));
    (title_of(&view.items, sidebar, i), below(drive.flatten()))
}

/// What an item is called on screen.
pub fn title_of<'a>(items: &'a Listing, sidebar: &Sidebar, i: usize) -> Cow<'a, [u16]> {
    let name = items.name(i);
    let title = match items.kind(i) {
        Kind::Place => {
            let place = sidebar.place(name);
            place.map(|p| p.name.encode_utf16().collect())
        }
        Kind::PinnedFolder | Kind::PinnedFile | Kind::Recent => {
            return listing::last_part(name).into();
        }
        Kind::Drive => {
            let drive = sidebar.drive(name);
            drive.map(|d| d.title().encode_utf16().collect())
        }
        _ => None,
    };
    title.map_or(name.into(), Cow::Owned)
}

/// The icon of an item, and a better one to show as soon as it is there.
pub fn icon_of(
    shown: &(u64, Location),
    items: &Listing,
    sidebar: &Sidebar,
    i: usize,
) -> (What, Option<What>) {
    let facts = items.facts(i);
    let name = items.name(i);
    let icon = match facts.kind {
        Kind::Drive => What::Drive(
            sidebar
                .drive(name)
                .map_or(file_explorer::sidebar::DriveKind::Fixed, |d| d.kind),
        ),
        Kind::Place => What::Place(PathBuf::from(listing::os_string(name))),
        Kind::Computer => What::Computer,
        Kind::PinnedFolder => What::Folder,
        Kind::PinnedFile | Kind::Recent => What::Type(folded_extension(listing::last_part(name))),
        // It may only have a name in another language, and then it is a folder like all others.
        Kind::Folder => What::Folder,
        _ if facts.own_icon => What::Own(shown.0, items.path(i).into_owned()),
        Kind::File => What::Type(folded_extension(name)),
    };
    let own = facts.kind == Kind::PinnedFolder
        || matches!(facts.kind, Kind::PinnedFile | Kind::Recent) && listing::carries_icon(name);
    let own = own.then(|| What::Pinned(PathBuf::from(listing::os_string(name))));
    let of_folder = facts.kind == Kind::Folder && facts.own_icon;
    let own = match of_folder {
        true => Some(What::Own(shown.0, items.path(i).into_owned())),
        false => own,
    };
    (icon, own)
}

pub fn folded_extension(name: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    sort::fold_into(listing::extension(name), &mut out);
    out
}

fn is_shortcut(name: &[u16]) -> bool {
    folded_extension(name)
        .iter()
        .copied()
        .eq("lnk".encode_utf16())
}

pub fn title(column: Column) -> &'static str {
    match column {
        Column::Name => words::common::NAME.now(),
        Column::Folder => words::common::FOLDER.now(),
        Column::Date => words::common::CHANGED.now(),
        Column::Type => words::common::TYPE.now(),
        Column::Size => words::common::SIZE.now(),
        Column::Created => words::columns::CREATED.now(),
        Column::Where => words::bin::WHERE.now(),
        Column::Deleted => words::bin::DELETED_ON.now(),
        Column::Length => words::columns::LENGTH.now(),
        Column::Pixels => words::columns::PIXELS.now(),
        Column::Taken => words::columns::TAKEN.now(),
        Column::Artist => words::columns::ARTIST.now(),
        Column::Album => words::columns::ALBUM.now(),
        Column::Title => words::columns::TITLE.now(),
        Column::Rate => words::columns::RATE.now(),
    }
}

/// The key of an item's type: its extension, or `None` for folders.
pub fn type_of(view: &View, i: usize) -> Option<Vec<u16>> {
    match view.items.kind(i) {
        Kind::File => Some(folded_extension(view.items.name(i))),
        Kind::PinnedFile | Kind::Recent => {
            Some(folded_extension(listing::last_part(view.items.name(i))))
        }
        _ => None,
    }
}

pub fn known_type(view: &View, i: usize) -> Option<Arc<[u16]>> {
    shell::known_type(type_of(view, i).as_deref())
}
