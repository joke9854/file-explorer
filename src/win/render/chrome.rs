//! Drawing everything around the files: the bars, the sidebar, the menus of our own buttons, tips and cards.

use super::*;
use file_explorer::art::Place;
use file_explorer::bar::{self, Act, Menu, Row, Tool};
use file_explorer::choices::Icons;
use file_explorer::frame::rect;
use file_explorer::lift::{self, Lift};
use file_explorer::menu::Own;
use file_explorer::number::Number;
use file_explorer::popup::{Archive, Sub};
use file_explorer::programs::Known;
use file_explorer::sidebar::{DriveKind, Mark, Section, TITLE_ABOVE};
use file_explorer::words;

/// Pictures from the font for icons that comes with Windows.
pub mod glyph {
    pub const ADD: u16 = 0xE710;
    pub const CUT: u16 = 0xE8C6;
    pub const COPY: u16 = 0xE8C8;
    pub const PASTE: u16 = 0xE77F;
    pub const RENAME: u16 = 0xE8AC;
    pub const DELETE: u16 = 0xE74D;
    pub const UNDO: u16 = 0xE7A7;
    pub const MORE: u16 = 0xE712;
    pub const SORT: u16 = 0xE8CB;
    pub const DOWN: u16 = 0xE70D;
    pub const UP_SMALL: u16 = 0xE70E;
    pub const RIGHT: u16 = 0xE76C;
    pub const BACK: u16 = 0xE72B;
    pub const FORWARD: u16 = 0xE72A;
    pub const UP: u16 = 0xE74A;
    pub const REFRESH: u16 = 0xE72C;
    pub const NEW_FOLDER: u16 = 0xE8F4;
    pub const STAR: u16 = 0xE734;
    pub const SELECT_ALL: u16 = 0xE8B3;
    pub const HIDDEN: u16 = 0xED1A;
    pub const SEEN: u16 = 0xE890;
    pub const PEOPLE: u16 = 0xE716;
    pub const LENS: u16 = 0xE721;
    pub const CLOSE: u16 = 0xE8BB;
    pub const MINIMIZE: u16 = 0xE921;
    pub const MAXIMIZE: u16 = 0xE922;
    pub const RESTORE: u16 = 0xE923;
    /// Out of the Recycle Bin.
    pub const BRING_BACK: u16 = 0xE777;
    pub const HOME: u16 = 0xE80F;
    pub const FOLDER: u16 = 0xE8B7;
    pub const FILE: u16 = 0xE8A5;
    pub const GRID: u16 = 0xF0E2;
    pub const LIST: u16 = 0xEA37;
    pub const CHECK: u16 = 0xE73E;
    pub const WARNING: u16 = 0xE7BA;
    pub const LOCK: u16 = 0xE72E;
    pub const UNLOCK: u16 = 0xE785;
    pub const PC: u16 = 0xEC4E;
    pub const DRIVE: u16 = 0xEDA2;
    pub const USB: u16 = 0xE88E;
    pub const NETWORK: u16 = 0xE8CE;
    pub const DISC: u16 = 0xE958;
    pub const DESKTOP: u16 = 0xE7F4;
    pub const DOWNLOADS: u16 = 0xE896;
    pub const DOCUMENTS: u16 = 0xE8A5;
    pub const PICTURES: u16 = 0xE8B9;
    pub const MUSIC: u16 = 0xE8D6;
    pub const VIDEOS: u16 = 0xE714;
    pub const COLOUR: u16 = 0xE790;
    pub const SETTINGS: u16 = 0xE713;
    pub const MENU: u16 = 0xE8FD;
    pub const BELOW: u16 = 0xE74B;
    pub const OPEN: u16 = 0xE8E5;
    pub const WINDOW: u16 = 0xE737;
    pub const PROGRAMS: u16 = 0xE71D;
    pub const FOLDER_OPEN: u16 = 0xE838;
    pub const LINK: u16 = 0xE71B;
    pub const SHARE: u16 = 0xE72D;
    pub const INFO: u16 = 0xE946;
    pub const SHIELD: u16 = 0xEA18;
    pub const EJECT: u16 = 0xF847;
    pub const CANCEL: u16 = 0xE711;
    pub const MOUSE: u16 = 0xE962;
    pub const ARCHIVE: u16 = 0xF012;
    pub const MOVE_TO: u16 = 0xE8DE;
    pub const OPTIONS: u16 = 0xE9E9;
}

/// The sizes of those pictures.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Size {
    Small,
    Usual,
    /// What is in the sidebar.
    Side,
    Large,
    Huge,
}
pub const GLYPH_SIZES: [f32; 5] = [10.0, 16.0, 20.0, 24.0, 36.0];
/// How wide a plain folder is in the sidebar. It fills more of its box than the others, so that with less it looks as large.
const SIDE_FOLDER: f32 = 18.0;

/// The button that closes the window, as everywhere in Windows.
pub const CLOSE: u32 = 0xC42B1C;
/// How round buttons, fields and rows are.
pub const ROUND: f32 = 5.0;
pub const EDIT_PAD: f32 = 10.0;
/// Around a part of the path, and between two of them.
pub const PART_PAD: f32 = 7.0;
pub const PART_GAP: f32 = 16.0;
/// Before the first part.
pub const PART_LEFT: f32 = 4.0;
const PART_HEIGHT: f32 = 26.0;

pub enum TabIcon {
    Lens,
    /// Home, the Recycle Bin and the usual folders, as in the sidebar.
    Place(Place),
    Icon(What),
}

/// A text that explains something, with its key.
pub struct TipScene<'a> {
    pub text: &'a [u16],
    pub key: &'static str,
    /// What it is about: a button, or the place of the mouse without any size.
    pub about: Rect,
}

/// What is known about the file below the mouse.
/// How large the ring is that turns, and how much room it takes before a text.
const RING: f32 = 12.0;
pub(super) const RING_ROOM: f32 = 18.0;

pub struct CardScene<'a> {
    pub name: &'a [u16],
    pub facts: &'a [(&'static str, String)],
    /// What else can be done, and with what.
    pub how: Option<(&'static str, &'static str)>,
    /// The size is still being counted.
    pub ring: bool,
    /// It will change its size, for which there is room from the beginning.
    pub weighs: bool,
    pub at: (f32, f32),
}

/// The line at the bottom of the window.
#[derive(Default)]
pub struct StatusScene {
    /// Folders and files.
    pub counts: Option<(usize, usize)>,
    /// How many are selected, and what is said about them.
    pub selected: Option<(String, String)>,
    pub text: Option<String>,
    /// Whether the size of pictures can be changed: with a grid. `None` where there is only one way to show things.
    pub views: Option<bool>,
}

/// The icon of a place in one colour.
pub fn glyph_of(place: Place) -> u16 {
    match place {
        Place::Home => glyph::HOME,
        Place::Desktop => glyph::DESKTOP,
        Place::Downloads => glyph::DOWNLOADS,
        Place::Documents => glyph::DOCUMENTS,
        Place::Pictures => glyph::PICTURES,
        Place::Music => glyph::MUSIC,
        Place::Videos => glyph::VIDEOS,
        Place::Drive => glyph::DRIVE,
        Place::Stick => glyph::USB,
        Place::Bin | Place::FullBin => glyph::DELETE,
    }
}

fn tool_glyph(tool: Tool) -> u16 {
    match tool {
        Tool::New => glyph::ADD,
        Tool::Restore => glyph::BRING_BACK,
        Tool::Cut => glyph::CUT,
        Tool::Copy => glyph::COPY,
        Tool::Paste => glyph::PASTE,
        Tool::Rename => glyph::RENAME,
        Tool::Delete => glyph::DELETE,
        Tool::Undo => glyph::UNDO,
        Tool::More => glyph::MORE,
        Tool::Sort => glyph::SORT,
        // These are drawn with lines.
        Tool::Group | Tool::Dual | Tool::Preview => 0,
    }
}

/// The pictures in the menus. What can only be chosen has a check mark and no picture.
fn act_glyph(act: Act) -> Option<u16> {
    Some(match act {
        Act::NewFolder => glyph::NEW_FOLDER,
        Act::NewFile(_) => glyph::FILE,
        Act::FoldAll(true) => glyph::RIGHT,
        Act::FoldAll(false) => glyph::DOWN,
        Act::LikeAll => glyph::UNDO,
        Act::Favourite => glyph::STAR,
        Act::SelectAll => glyph::SELECT_ALL,
        Act::Refresh => glyph::REFRESH,
        Act::Hidden => glyph::HIDDEN,
        Act::Weigh => glyph::DRIVE,
        Act::Settings | Act::Programs => glyph::SETTINGS,
        Act::Own(own) => match own {
            Own::Open => glyph::OPEN,
            Own::OpenTab => glyph::WINDOW,
            Own::Rename => glyph::RENAME,
            Own::Delete => glyph::DELETE,
            Own::Cut => glyph::CUT,
            Own::Copy => glyph::COPY,
            Own::Paste => glyph::PASTE,
            Own::NewFolder => glyph::NEW_FOLDER,
            Own::Undo => glyph::UNDO,
            Own::Restore => glyph::BRING_BACK,
            Own::Redo => return None,
        },
        Act::Known(known) => match known {
            Known::OpenWith => glyph::PROGRAMS,
            Known::Admin => glyph::SHIELD,
            Known::Eject => glyph::EJECT,
            Known::Share => glyph::SHARE,
            Known::Properties => glyph::INFO,
        },
        Act::Archive(what) => match what {
            Archive::Pack(_) => glyph::ARCHIVE,
            Archive::Here => glyph::FOLDER_OPEN,
            Archive::Own => glyph::NEW_FOLDER,
            Archive::PackMore | Archive::UnpackMore => glyph::OPTIONS,
        },
        Act::EmptyBin => glyph::DELETE,
        Act::OpenPlace | Act::OpenBin | Act::ShowIn => glyph::FOLDER_OPEN,
        Act::OpenTab => glyph::WINDOW,
        Act::CopyPath => glyph::LINK,
        Act::Enclose => glyph::NEW_FOLDER,
        Act::Unblock => glyph::UNLOCK,
        Act::Hide(true) => glyph::HIDDEN,
        Act::Hide(false) => glyph::SEEN,
        Act::WhoUses => glyph::PEOPLE,
        Act::Pin => glyph::STAR,
        Act::View(false) => glyph::GRID,
        Act::View(true) => glyph::LIST,
        Act::Whole => glyph::MENU,
        Act::NewTab => glyph::ADD,
        Act::CloseTab(_) => glyph::CANCEL,
        Act::Sub(sub) => match sub {
            Sub::Pack => glyph::ARCHIVE,
            Sub::Unpack => glyph::MOVE_TO,
            Sub::New => glyph::ADD,
            Sub::Sort => glyph::SORT,
            Sub::OpenWith => glyph::PROGRAMS,
            Sub::Programs => glyph::MORE,
            Sub::Columns => glyph::LIST,
            Sub::Group | Sub::Theirs(_) => return None,
        },
        _ => return None,
    })
}

pub(super) fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn inset(r: Rect, by: f32) -> Rect {
    Rect {
        x: r.x + by,
        y: r.y + by,
        w: (r.w - 2.0 * by).max(0.0),
        h: (r.h - 2.0 * by).max(0.0),
    }
}

impl Renderer {
    /// One picture of the icon font, around a point.
    pub(super) fn glyph(&self, code: u16, size: Size, (x, y): (f32, f32), rgb: u32) {
        let n = GLYPH_SIZES[size as usize];
        let mut kept = self.laid_out.borrow_mut();
        let layout = kept.entry((code, size)).or_insert_with(|| {
            let format = &self.fonts.glyphs[size as usize];
            unsafe { self.write.CreateTextLayout(&[code], format, n, n) }.ok()
        });
        if let Some(layout) = layout {
            // Its box starts at a whole pixel, or its lines would be blurred.
            let place = at(self.snap(x - n / 2.0), self.snap(y - n / 2.0));
            unsafe {
                self.brush.SetColor(&color(rgb));
                self.context.DrawTextLayout(
                    place,
                    &*layout,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
    }

    /// The ground of a button, by whether the mouse is on it. Returns the colour for what is on it.
    fn button_ground(&self, scene: &Scene, hit: Hit, r: Rect, usable: bool, hover: u32) -> u32 {
        let t = &self.theme;
        if !usable {
            return t.off;
        }
        if scene.pressed && scene.hover == Some(hit) {
            self.round(r, ROUND, t.press);
            return t.on_hover;
        }
        let light = self.light_of(hit);
        self.lit(r, ROUND, hover, light);
        theme::mix(t.on_hover, t.text, light)
    }

    /// The soft shadow of what lies above the rest.
    pub(super) fn shadow(&self, r: Rect, radius: f32) {
        const STEPS: i32 = 9;
        if self.theme.shadow == 0.0 {
            return;
        }
        unsafe {
            self.brush
                .SetOpacity(self.theme.shadow / STEPS as f32 * 0.8);
        }
        for n in 0..STEPS {
            let grow = 12.0 - n as f32 * 2.0;
            let around = Rect {
                y: r.y + 5.0 - grow,
                ..inset(r, -grow)
            };
            self.round(around, radius + grow.max(0.0), 0x000000);
        }
        unsafe { self.brush.SetOpacity(1.0) };
    }

    /// The ground of a menu, a tip or a card, with its shadow.
    pub(super) fn sheet(&self, r: Rect, radius: f32) {
        let all = match self.sheet_at.get() {
            None => r,
            // A menu with one beside it.
            Some(s) => {
                let (x, y) = (s.x.min(r.x), s.y.min(r.y));
                Rect {
                    x,
                    y,
                    w: (s.x + s.w).max(r.x + r.w) - x,
                    h: (s.y + s.h).max(r.y + r.h) - y,
                }
            }
        };
        self.sheet_at.set(Some(all));
        self.shadow(r, radius);
        self.round(r, radius, self.theme.menu);
        self.outline_round(r, radius, self.theme.menu_line);
    }

    /// The title bar with the tabs.
    pub(super) fn title(&mut self, scene: &Scene) {
        let strip = &scene.strip;
        let whole = Rect {
            w: scene.frame.width,
            h: TITLE,
            ..Rect::default()
        };
        self.fill(whole, self.theme.behind);
        let room = strip.room();
        let clip = |r: Rect| unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(r), D2D1_ANTIALIAS_MODE_ALIASED);
        };
        // Its shadow reaches further than the tabs, also over the row below.
        clip(Rect {
            x: room.x - 8.0,
            y: 0.0,
            w: room.w + 16.0,
            h: TITLE + lift::BELOW,
        });
        let mut raised = strip.tab(scene.tab);
        if let Some(left) = scene.tab_left {
            raised.x = left;
        }
        (raised.x, raised.w) = scene.moves.raised((raised.x, raised.w));
        raised.x = self.snap(raised.x);
        self.raised(raised);
        unsafe { self.context.PopAxisAlignedClip() };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(room), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        // The shown one is last, because it covers the others while it is dragged.
        let others = (0..strip.count).filter(|&i| i != scene.tab);
        for i in others.chain([scene.tab]) {
            let mut r = strip.tab(i);
            r.x = self.snap(r.x + scene.moves.tab(i, r.x));
            if i == scene.tab && scene.tab_left.is_some() {
                r = raised;
            }
            if r.x < room.x + room.w && r.x + r.w > room.x {
                self.tab(scene, i, r);
            }
        }
        if let (Some((title, icon, x, w)), Some((scale, solid))) =
            (scene.closed, scene.moves.closed())
        {
            let r = Rect {
                x: *x,
                w: *w,
                ..room
            };
            self.closed_tab(title, icon, r, scale, solid);
        }
        unsafe { self.context.PopAxisAlignedClip() };

        let t = self.theme;
        let quiet = if scene.focused { t.text } else { t.dim };
        let mut plus = strip.plus();
        plus.x += scene.moves.plus(plus.x);
        let light = self.light_of(Hit::Title(Part::New));
        self.lit(plus, ROUND, t.hover_behind, light);
        let rgb = theme::mix(t.on_hover, t.dim, light);
        self.glyph(glyph::ADD, Size::Usual, middle(plus), rgb);

        let maximize = if scene.maximized {
            glyph::RESTORE
        } else {
            glyph::MAXIMIZE
        };
        let buttons = [
            (Part::Minimize, glyph::MINIMIZE),
            (Part::Maximize, maximize),
            (Part::Close, glyph::CLOSE),
        ];
        for (n, (part, code)) in buttons.into_iter().enumerate() {
            let r = strip.button(n);
            let light = self.light_of(Hit::Title(part));
            let (ground, on_it) = match part {
                Part::Close => (CLOSE, 0xFFFFFF),
                _ => (t.hover_behind, t.on_hover),
            };
            if light > 0.0 {
                self.fill(r, theme::part_of(ground, light));
            }
            let rgb = theme::mix(on_it, quiet, light);
            self.glyph(code, Size::Small, middle(r), rgb);
        }
    }

    /// The shape of the active tab, which lies above the rest.
    fn raised(&mut self, r: Rect) {
        let t = self.theme;
        if t.contrast {
            return self.round(r, lift::RADIUS, t.selected);
        }
        self.round(r, lift::RADIUS, t.tab);
        let made = (self.dpi, t.light);
        if self.lift.as_ref().is_none_or(|l| l.0 != made) {
            let l = Lift::new(TAB, self.dpi / 96.0, t.light);
            let picture = Picture {
                width: l.width as u32,
                height: l.height as u32,
                pixels: l.pixels,
            };
            let Ok(Some(bitmap)) = self.bitmap(Some(&picture)) else {
                return;
            };
            self.lift = Some((made, bitmap, l.end as f32));
        }
        let Some((_, bitmap, end)) = &self.lift else {
            return;
        };
        let size = unsafe { bitmap.GetSize() };
        let unit = 96.0 / self.dpi;
        let all = Rect {
            x: r.x - lift::AROUND,
            y: r.y - lift::AROUND,
            w: r.w + 2.0 * lift::AROUND,
            h: size.height * unit,
        };
        let ends = (end * unit).min(all.w / 2.0);
        // The two ends as they are, and what is between them stretched.
        let parts = [
            (all.x, ends, 0.0, *end),
            (
                all.x + ends,
                all.w - 2.0 * ends,
                *end,
                size.width - 2.0 * end,
            ),
            (all.x + all.w - ends, ends, size.width - end, *end),
        ];
        for (x, w, from, wide) in parts {
            let to = d2d(Rect { x, w, ..all });
            let from = d2d(rect(from, 0.0, wide, size.height));
            unsafe {
                self.context.DrawBitmap(
                    bitmap,
                    Some(&to),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&from),
                    None,
                );
            }
        }
    }

    fn tab(&mut self, scene: &Scene, i: usize, r: Rect) {
        let t = self.theme;
        let shown = i == scene.tab;
        let light = self.light_of(Hit::Title(Part::Tab(i)));
        let lit = if scene.focused {
            scene.moves.lit(i, scene.tab)
        } else {
            0.0
        };
        let mut rgb = theme::mix(t.text, t.dim, lit);
        if shown && t.contrast {
            rgb = t.on_selected;
        } else if !shown {
            self.lit(r, lift::RADIUS, t.hover_behind, light);
            rgb = theme::mix(t.on_hover, rgb, light);
        }
        let (title, icon) = &scene.tabs[i];
        self.tab_text(title, icon, r, rgb);
        let cross = Strip::cross(r);
        let light = self.light_of(Hit::Title(Part::Cross(i)));
        self.lit(cross, 4.0, t.press, light);
        self.glyph(glyph::CLOSE, Size::Small, middle(cross), rgb);
    }

    /// A tab that was closed, on its way out.
    fn closed_tab(&mut self, title: &str, icon: &TabIcon, r: Rect, scale: f32, solid: f32) {
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: d2d(r),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
            maskTransform: Matrix3x2::identity(),
            opacity: solid,
            ..Default::default()
        };
        let (x, y) = middle(r);
        unsafe {
            self.context.SetTransform(&Matrix3x2 {
                m11: scale,
                m22: scale,
                m31: x * (1.0 - scale),
                m32: y * (1.0 - scale),
                ..Matrix3x2::identity()
            });
            self.context.PushLayer(&layer, None);
            self.tab_text(title, icon, r, self.theme.dim);
            self.context.PopLayer();
            self.context.SetTransform(&Matrix3x2::identity());
        }
    }

    /// The icon in a tab or the title of a pane.
    pub(super) fn tab_icon(&mut self, icon: &TabIcon, middle: (f32, f32), rgb: u32) {
        let what = match icon {
            TabIcon::Lens => return self.glyph(glyph::LENS, Size::Usual, middle, rgb),
            TabIcon::Place(place) => return self.place_icon(*place, middle, Size::Usual, rgb),
            TabIcon::Icon(what) => what,
        };
        match what {
            What::Drive(kind) => self.drive_icon(*kind, middle, Size::Usual, rgb),
            What::Computer => self.glyph(glyph::PC, Size::Usual, middle, rgb),
            _ => self.icon(None, what, middle.0 - 8.0, middle.1 - 8.0, 16.0),
        }
    }

    fn drive_icon(&mut self, kind: DriveKind, middle: (f32, f32), size: Size, rgb: u32) {
        let place = match kind {
            DriveKind::Fixed => Place::Drive,
            DriveKind::Removable => Place::Stick,
            // These two have no drawing in colour.
            DriveKind::Network => return self.glyph(glyph::NETWORK, size, middle, rgb),
            DriveKind::Disc => return self.glyph(glyph::DISC, size, middle, rgb),
        };
        self.place_icon(place, middle, size, rgb);
    }

    /// The icon of a usual folder. The person's own one has none, and is a folder like others.
    pub(super) fn usual_folder(
        &mut self,
        path: &std::path::Path,
        middle: (f32, f32),
        size: Size,
        rgb: u32,
    ) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(place) = Place::of(&name) {
            return self.place_icon(place, middle, size, rgb);
        }
        if self.art.places == Icons::One || self.theme.contrast {
            return self.glyph(glyph::FOLDER, size, middle, rgb);
        }
        let wide = match size {
            Size::Side => SIDE_FOLDER,
            _ => GLYPH_SIZES[size as usize] * 1.08,
        };
        self.shut_folder(super::art::folder_at(middle, wide), 1.0);
    }

    fn tab_text(&mut self, title: &str, icon: &TabIcon, r: Rect, rgb: u32) {
        let left = r.x + 11.0;
        let y = r.y + r.h / 2.0;
        self.tab_icon(icon, (left + 8.0, y), rgb);
        let cross = Strip::cross(r);
        let text = Rect {
            x: left + 24.0,
            w: (cross.x - 4.0 - left - 24.0).max(0.0),
            ..r
        };
        self.text(title, &self.fonts.bar, text, rgb);
    }

    /// The row with the path and the search.
    pub(super) fn path_row(&mut self, scene: &Scene) {
        let t = self.theme;
        let row = Rect {
            y: TITLE,
            w: scene.frame.width,
            h: frame::PATH_ROW,
            ..Rect::default()
        };
        self.fill(row, t.shell);
        for (n, hit, code, usable) in [
            (0, Hit::Back, glyph::BACK, scene.can_back),
            (1, Hit::Forward, glyph::FORWARD, scene.can_forward),
            (2, Hit::Up, glyph::UP, scene.can_up),
            (3, Hit::Refresh, glyph::REFRESH, true),
        ] {
            let r = scene.frame.button(n);
            let rgb = self.button_ground(scene, hit, r, usable, t.hover_shell);
            self.glyph(code, Size::Usual, middle(r), rgb);
        }
        self.path_bar(scene);
        self.search(scene);
    }

    /// A box to type in. In use it has a line in the accent colour around it.
    pub(super) fn field(&self, r: Rect, light: f32, used: bool) {
        let t = &self.theme;
        let light = if used { 0.0 } else { light };
        self.round(r, ROUND, theme::blend(t.hover_field, t.field, light));
        self.outline_round(r, ROUND, if used { t.accent } else { t.field_line });
        if used {
            let line = Rect {
                x: r.x + ROUND / 2.0,
                y: r.y + r.h - 2.0,
                w: r.w - ROUND,
                h: 2.0,
            };
            self.fill(line, t.accent);
        }
    }

    fn path_bar(&mut self, scene: &Scene) {
        let t = self.theme;
        let r = scene.path;
        if r.w < 20.0 {
            return;
        }
        let editing = matches!(scene.bar, PathBar::Edit { .. });
        self.field(r, self.light_of(Hit::Path), editing);
        match &scene.bar {
            PathBar::Parts { parts, places } => {
                if places.first().is_some_and(|p| p.0 > 0) && !scene.frame.short_path() {
                    let hidden = Rect {
                        x: r.x + 11.0,
                        w: 14.0,
                        ..r
                    };
                    self.text("…", &self.fonts.bar, hidden, t.dim);
                }
                for &(i, p) in *places {
                    let last = i + 1 == parts.len();
                    let all = matches!(scene.moves.files(), Some(Files::Tab { .. }));
                    let solid = if last || all {
                        scene.moves.fades()
                    } else {
                        1.0
                    };
                    unsafe { self.brush.SetOpacity(solid) };
                    let mut rgb = if last { t.text } else { t.dim };
                    let light = self.light_of(Hit::Part(i));
                    if light > 0.0 {
                        let r = Rect {
                            y: p.y + (p.h - PART_HEIGHT) / 2.0,
                            h: PART_HEIGHT,
                            ..p
                        };
                        self.lit(r, 4.0, t.hover_field, light);
                        rgb = theme::mix(t.on_hover, rgb, light);
                    }
                    let text = Rect {
                        x: p.x + PART_PAD,
                        w: p.w - 2.0 * PART_PAD + 1.0,
                        ..p
                    };
                    self.text(&parts[i].0, &self.fonts.bar, text, rgb);
                    if !last {
                        let at = (p.x + p.w + PART_GAP / 2.0, p.y + p.h / 2.0);
                        self.glyph(glyph::RIGHT, Size::Small, at, t.faint);
                    }
                    unsafe { self.brush.SetOpacity(1.0) };
                }
            }
            PathBar::Edit { field, caret, .. } => {
                let _ = self.edit(r, field, true, *caret, PATH_BAR);
            }
        }
    }

    /// Why a path cannot be opened, below the path.
    pub(super) fn path_problem(&self, scene: &Scene) {
        let PathBar::Edit {
            problem: Some(problem),
            ..
        } = &scene.bar
        else {
            return;
        };
        let r = scene.path;
        let below = Rect {
            x: r.x,
            y: r.y + r.h + 4.0,
            w: self.text_width(problem) + 26.0,
            h: 32.0,
        };
        self.sheet(below, ROUND);
        let text = Rect {
            x: below.x + 12.0,
            w: below.w - 24.0,
            ..below
        };
        self.text(problem, &self.fonts.bar, text, self.theme.bad);
    }

    /// Where scrolling with the middle button began, with the two ways it can go.
    pub(super) fn scroll_mark(&self, (x, y): (f32, f32)) {
        const SIZE: f32 = 30.0;
        let place = Rect {
            x: x - SIZE / 2.0,
            y: y - SIZE / 2.0,
            w: SIZE,
            h: SIZE,
        };
        self.sheet(place, SIZE / 2.0);
        self.glyph(glyph::UP_SMALL, Size::Small, (x, y - 6.0), self.theme.text);
        self.glyph(glyph::DOWN, Size::Small, (x, y + 6.0), self.theme.text);
    }

    /// The folders that begin as the path that is being typed.
    pub(super) fn suggested(&self, scene: &Scene) {
        let PathBar::Edit {
            suggested: Some((all, list)),
            ..
        } = &scene.bar
        else {
            return;
        };
        let t = self.theme;
        self.sheet(list.all, 8.0);
        for (i, r) in list.rows() {
            let light = match all.chosen() == Some(i) {
                true => 1.0,
                false => self.light_of(Hit::Suggested(Some(i))),
            };
            self.lit(r, 4.0, t.hover_menu, light);
            let rgb = theme::mix(t.on_hover, t.text, light);
            let middle = (r.x + bar::ROW_PAD + bar::CHECK / 2.0, r.y + r.h / 2.0);
            self.glyph(glyph::FOLDER, Size::Usual, middle, rgb);
            let left = bar::ROW_PAD + bar::CHECK + bar::CHECK_GAP;
            let text = Rect {
                x: r.x + left,
                w: r.w - left - bar::ROW_PAD,
                ..r
            };
            self.text(
                &file_explorer::suggest::text(all.name(i)),
                &self.fonts.bar,
                text,
                rgb,
            );
        }
        if let Some(thumb) = list.thumb(all.len()) {
            self.scroll_thumb(thumb, 0.0);
        }
    }

    fn search(&mut self, scene: &Scene) {
        let t = self.theme;
        let parts = scene.frame.search();
        let search = &scene.search;
        let lens = (parts.field.x + 18.0, parts.field.y + parts.field.h / 2.0);
        if scene.frame.search_is_button() {
            let rgb = self.button_ground(scene, Hit::Search, parts.field, true, t.hover_shell);
            return self.glyph(glyph::LENS, Size::Usual, lens, rgb);
        }
        self.field(parts.field, self.light_of(Hit::Search), search.typing);
        self.glyph(glyph::LENS, Size::Usual, lens, t.dim);
        let text = search.field.map_or(&[][..], |f| f.text());
        if text.is_empty() {
            let hint = Rect {
                w: parts.field.x + parts.field.w - 8.0 - parts.text.x,
                ..parts.text
            };
            self.text(&search.hint, &self.fonts.bar, hint, t.dim);
        }
        if let Some(field) = search.field {
            let room = Rect {
                // As the text in the path bar, it keeps some distance from the edges.
                x: parts.text.x - EDIT_PAD,
                w: parts.text.w + 2.0 * EDIT_PAD,
                ..parts.text
            };
            let _ = self.edit(room, field, search.typing, search.caret, SEARCH);
        }
        if !text.is_empty() {
            let light = self.light_of(Hit::SearchCross);
            self.lit(parts.cross, 4.0, t.hover_shell, light);
            let rgb = theme::mix(t.on_hover, t.dim, light);
            self.glyph(glyph::CLOSE, Size::Small, middle(parts.cross), rgb);
        }
    }

    /// The row of buttons for files.
    pub(super) fn toolbar(&mut self, scene: &Scene) {
        let t = self.theme;
        let row = scene.frame.tools();
        self.fill(row, t.shell);
        let below = Rect {
            y: row.y + row.h - 1.0,
            h: 1.0,
            ..row
        };
        self.fill(below, t.seam);
        for &x in &scene.tools.lines {
            let line = Rect {
                x: self.snap(x),
                y: row.y + (row.h - 1.0 - 18.0) / 2.0,
                w: 1.0,
                h: 18.0,
            };
            self.fill(line, t.line2);
        }
        for button in &scene.tools.buttons {
            let (tool, r) = (button.tool, button.place);
            let usable = scene.usable.contains(&tool);
            let on = usable
                && match tool {
                    Tool::Dual => scene.panes.len() > 1,
                    Tool::Preview => scene.preview_open,
                    Tool::Group => scene
                        .panes
                        .iter()
                        .any(|p| p.active && p.order.is_some_and(|o| o.group.is_some())),
                    _ => false,
                };
            let open = scene.menu.is_some_and(|m| m.of == Some(tool));
            if on || open {
                self.round(r, ROUND, if open { t.press } else { t.on });
            }
            let mut rgb = if open { t.on_hover } else { t.text };
            if !(on && self.light_of(Hit::Tool(tool)) == 0.0) && !open {
                rgb = self.button_ground(scene, Hit::Tool(tool), r, usable, t.hover_shell);
            }
            let icon_rgb = if on { t.on_icon } else { rgb };
            let y = r.y + r.h / 2.0;
            let x = match (button.word, tool.opens()) {
                (true, _) => r.x + bar::PAD + bar::ICON / 2.0,
                (false, true) => r.x + 6.0 + bar::ICON / 2.0,
                _ => r.x + r.w / 2.0,
            };
            match tool {
                Tool::Group => self.groups_icon(x, y, icon_rgb),
                Tool::Dual | Tool::Preview => self.panes_icon(tool == Tool::Dual, x, y, icon_rgb),
                _ => self.glyph(tool_glyph(tool), Size::Usual, (x, y), icon_rgb),
            }
            if button.word {
                let text = Rect {
                    x: r.x + 2.0 * bar::PAD + bar::ICON,
                    w: r.w,
                    ..r
                };
                self.text(
                    tool_word(tool, scene.sort_word, scene.group_word),
                    &self.fonts.bar,
                    text,
                    rgb,
                );
            }
            if tool.opens() {
                let pad = if button.word { bar::PAD } else { 6.0 };
                let x = r.x + r.w - pad - bar::ARROW / 2.0;
                let rgb = match usable {
                    true if t.contrast => rgb,
                    true => t.dim,
                    false => t.off,
                };
                self.glyph(glyph::DOWN, Size::Small, (x, y), rgb);
            }
        }
    }

    /// Two headings, each with a line below it.
    fn groups_icon(&self, x: f32, y: f32, rgb: u32) {
        for (from, wide, below) in [
            (-7.0, 6.0, -6.0),
            (-3.0, 10.0, -2.0),
            (-7.0, 6.0, 2.0),
            (-3.0, 10.0, 6.0),
        ] {
            let line = Rect {
                x: self.snap(x + from),
                y: self.snap(y + below),
                w: wide,
                h: 1.0,
            };
            self.fill(line, rgb);
        }
    }

    /// A window with two halves, or with something at its right.
    fn panes_icon(&self, halves: bool, x: f32, y: f32, rgb: u32) {
        let r = Rect {
            x: self.snap(x - 8.0),
            y: self.snap(y - 7.0),
            w: 16.0,
            h: 14.0,
        };
        self.outline_round(r, 2.5, rgb);
        let line = Rect {
            x: self.snap(r.x + if halves { 7.5 } else { 9.0 }),
            y: r.y,
            w: 1.0,
            h: r.h,
        };
        self.fill(line, rgb);
    }

    /// The widths of the words on the buttons.
    pub fn words(&self, sort: &str, group: &str, bin: bool) -> bar::Words {
        let w = |tool| self.text_width(tool_word(tool, sort, group));
        bar::Words {
            new: w(if bin { Tool::Restore } else { Tool::New }),
            sort: w(Tool::Sort),
            group: w(Tool::Group),
            dual: w(Tool::Dual),
            preview: w(Tool::Preview),
        }
    }

    pub(super) fn sidebar(&mut self, scene: &Scene) {
        let t = self.theme;
        let area = scene.frame.sidebar();
        if area.w == 0.0 {
            return;
        }
        self.fill(area, t.side);
        let edge = Rect {
            x: area.x + area.w - 1.0,
            w: 1.0,
            ..area
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(area), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let heading = |r: Rect| Rect {
            x: r.x + 10.0,
            y: r.y + TITLE_ABOVE,
            w: r.w - 20.0,
            h: 18.0,
        };
        // While something slides, it is still on its way from where it was.
        let away = |mark: &dyn Fn() -> Mark, y: f32| {
            scene.side.slides.as_ref().map_or(0.0, |(before, part)| {
                let mark = mark();
                let was = before.iter().find(|b| b.0 == mark);
                was.map_or(0.0, |w| (w.1 - y) * part)
            })
        };
        self.fading |= scene.side.slides.is_some();
        let layout = scene.sidebar.layout(area.w);
        for (section, mut r) in layout.titles {
            let words = match section {
                Section::Places => words::controls::PLACES,
                Section::Favourites => words::controls::FAVOURITES,
                // It is one of the spots.
                Section::Drives => continue,
            };
            r.y += area.y + away(&|| (section, None), r.y);
            let light = self.light_of(Hit::SideTitle(section));
            let rgb = theme::mix(t.text, t.dim, light);
            self.text(words.now(), &self.fonts.cells, heading(r), rgb);
        }
        for (spot, mut r) in layout.spots {
            r.y += area.y + away(&|| scene.sidebar.mark(spot), r.y);
            if r.y > area.y + area.h || r.y + r.h < area.y {
                continue;
            }
            let bar = scene.sidebar;
            let here = match (spot, scene.here) {
                (Spot::Home, Location::Home)
                | (Spot::Drives, Location::Drives)
                | (Spot::Bin, Location::Bin) => true,
                (Spot::Place(i), Location::Folder(p)) => bar.places[i].path == *p,
                (Spot::Favourite(i), Location::Folder(p)) => {
                    bar.favourites[i].path == listing::wide(p.as_os_str())
                }
                (Spot::Drive(i), Location::Folder(p)) => {
                    p.as_os_str() == bar.drives[i].root.as_str()
                }
                _ => false,
            };
            let ground = if spot == Spot::Drives {
                Rect {
                    y: r.y + TITLE_ABOVE - 4.0,
                    h: 26.0,
                    ..r
                }
            } else {
                r
            };
            let (mut rgb, mut place_rgb) = (t.text, t.place);
            let light = self.light_of(Hit::Side(spot));
            if here {
                self.round(ground, ROUND, t.on_side);
                if t.contrast {
                    (rgb, place_rgb) = (t.on_selected, t.on_place);
                }
            } else if light > 0.0 {
                self.lit(ground, ROUND, t.hover_side, light);
                rgb = theme::mix(t.on_hover, t.text, light);
                if t.contrast {
                    place_rgb = t.on_hover;
                }
            }
            let icon = r.x + 20.0;
            let text = Rect {
                x: r.x + 40.0,
                w: r.w - 48.0,
                ..r
            };
            let y = r.y + r.h / 2.0;
            match spot {
                Spot::Home => {
                    self.place_icon(Place::Home, (icon, y), Size::Side, place_rgb);
                    self.text(words::common::HOME.now(), &self.fonts.bar, text, rgb);
                }
                Spot::Place(i) => {
                    let place = &bar.places[i];
                    self.usual_folder(&place.path, (icon, y), Size::Side, place_rgb);
                    self.text(&place.name, &self.fonts.bar, text, rgb);
                }
                Spot::Bin => {
                    self.place_icon(bar.bin_icon(), (icon, y), Size::Side, place_rgb);
                    self.text(words::common::BIN.now(), &self.fonts.bar, text, rgb);
                }
                Spot::Favourite(i) => {
                    self.shut_folder(super::art::folder_at((icon, y), SIDE_FOLDER), 1.0);
                    let name = listing::last_part(&bar.favourites[i].path);
                    let name = String::from_utf16_lossy(name);
                    self.text(&name, &self.fonts.bar, text, rgb);
                }
                Spot::Drives => {
                    let rgb = if here {
                        rgb
                    } else {
                        theme::mix(t.on_hover, t.dim, light)
                    };
                    let words = words::common::THIS_PC.now();
                    self.text(words, &self.fonts.cells, heading(r), rgb);
                }
                Spot::Drive(i) => {
                    let drive = &bar.drives[i];
                    let line = |y: f32, h: f32| Rect {
                        y: r.y + y,
                        h,
                        w: r.w - 50.0,
                        ..text
                    };
                    self.drive_icon(drive.kind, (icon, r.y + 16.0), Size::Side, place_rgb);
                    self.text(&drive.title(), &self.fonts.bar, line(7.0, 18.0), rgb);
                    if let Some(used) = drive.used() {
                        self.meter(line(29.0, 3.0), used);
                    }
                    let below = line(34.0, 16.0);
                    self.text(&drive.free_of(), &self.fonts.cells, below, t.dim);
                }
            }
        }
        unsafe { self.context.PopAxisAlignedClip() };
        if let Some(y) = scene.side.line {
            let line = Rect {
                x: area.x + 8.0,
                y: self.snap(area.y + y - 1.0),
                w: area.w - 16.0,
                h: 2.0,
            };
            self.round(line, 1.0, t.accent);
        }
        let hot = scene.side.edge || scene.hover == Some(Hit::SideEdge);
        self.fill(edge, if hot { t.accent } else { t.seam });
    }

    /// How full a drive is. Less than a tenth free is worth a warning.
    fn meter(&self, r: Rect, used: f32) {
        self.round(r, r.h / 2.0, self.theme.line2);
        let part = Rect { w: r.w * used, ..r };
        let rgb = if used > 0.9 {
            self.theme.bad
        } else {
            self.theme.accent
        };
        self.round(part, r.h / 2.0, rgb);
    }

    /// The line at the bottom of the window.
    pub(super) fn status(&mut self, scene: &Scene) {
        let t = self.theme;
        let r = scene.frame.status();
        let status = &scene.status;
        self.fill(r, t.shell);
        self.fill(Rect { h: 1.0, ..r }, t.line);
        let y = r.y + 0.5 + r.h / 2.0;
        let mut x = r.x + 13.0;
        let room = match status.views {
            Some(_) => scene.frame.views()[0].x - 8.0,
            None => r.x + r.w - 8.0,
        };
        unsafe {
            let clip = Rect {
                w: (room - r.x).max(0.0),
                ..r
            };
            self.context
                .PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let place = |x: f32, w: f32| Rect {
            x,
            y: r.y + 1.0,
            w,
            h: r.h - 1.0,
        };
        if let Some((folders, files)) = status.counts {
            for (code, n) in [(glyph::FOLDER, folders), (glyph::FILE, files)] {
                self.glyph(code, Size::Usual, (x + 8.0, y), t.dim);
                let number = format::grouped(n);
                let w = self.text_width_in(&number, &self.fonts.cells) + 1.0;
                self.text(&number, &self.fonts.cells, place(x + 21.0, w), t.dim);
                x += 21.0 + w + 13.0;
            }
        }
        if let Some((selected, rest)) = &status.selected {
            let w = self.text_width_in(selected, &self.fonts.strong[0]) + 1.0;
            self.text(selected, &self.fonts.strong[0], place(x, w), t.text);
            let more = self.text_width_in(rest, &self.fonts.cells) + 1.0;
            self.text(rest, &self.fonts.cells, place(x + w - 1.0, more), t.dim);
            x += w + more + 13.0;
        }
        if let Some(text) = &status.text {
            self.text(
                text,
                &self.fonts.cells,
                place(x, (room - x).max(0.0)),
                t.dim,
            );
        }
        unsafe { self.context.PopAxisAlignedClip() };
        let Some(list) = status.views else { return };
        for (n, code) in [glyph::GRID, glyph::LIST].into_iter().enumerate() {
            let r = scene.frame.views()[n];
            let on = list == (n == 1);
            if on {
                self.round(r, 4.0, t.on);
            }
            let light = self.light_of(Hit::View(n == 1));
            let rgb = if on {
                t.on_icon
            } else {
                self.lit(r, 4.0, t.hover_shell, light);
                theme::mix(t.on_hover, t.dim, light)
            };
            self.glyph(code, Size::Usual, middle(r), rgb);
        }
        let Some(grid) = scene.panes.iter().find(|p| p.active).map(|p| &p.view.grid) else {
            return;
        };
        let (list, size) = (grid.list, grid.size());
        let (Some(s), Some(r)) = (scene.frame.slider(), scene.frame.size_box()) else {
            return;
        };
        if let Some(x) = scene.frame.knob(grid::part_of_slider(list, size)) {
            self.slider(s, x, self.light_of(Hit::Slider));
        }
        // The size, which opens a menu.
        let light = self.light_of(Hit::Size);
        self.lit(r, 4.0, t.hover_shell, light);
        let rgb = theme::mix(t.on_hover, t.dim, light);
        self.text_middle(&size.to_string(), r, rgb);
    }

    /// A slider with the middle of its knob at `x`.
    pub(super) fn slider(&self, s: Rect, x: f32, light: f32) {
        let t = &self.theme;
        let y = self.snap(s.y + s.h / 2.0);
        let line = Rect {
            y: y - 1.0,
            h: 2.0,
            ..s
        };
        self.round(line, 1.0, t.line2);
        let half = 6.0 + light;
        let knob = Rect {
            x: x - half,
            y: y - half,
            w: 2.0 * half,
            h: 2.0 * half,
        };
        self.round(knob, half, t.accent);
    }

    /// Small text in the middle of a place.
    fn text_middle(&self, text: &str, r: Rect, rgb: u32) {
        let w = self.text_width_in(text, &self.fonts.cells);
        let x = self.snap(r.x + (r.w - w) / 2.0);
        self.text(text, &self.fonts.cells, Rect { x, w: w + 1.0, ..r }, rgb);
    }

    /// A field with a number. While it is typed, all of it is marked or the caret stands after it.
    pub(super) fn number(&self, r: Rect, text: &str, typed: Option<&Number>, hot: bool) {
        let t = &self.theme;
        self.field(r, if hot { 1.0 } else { 0.0 }, typed.is_some());
        let shown = typed.map_or(text, Number::text);
        let w = self.text_width(shown);
        let at = Rect {
            x: self.snap(r.x + (r.w - w) / 2.0),
            w: w + 1.0,
            ..r
        };
        let mark = Rect {
            y: self.snap(r.y + 6.0),
            h: r.h - 12.0,
            ..at
        };
        let mut rgb = if hot && typed.is_none() {
            t.on_hover
        } else {
            t.text
        };
        match typed {
            Some(n) if n.whole() => {
                self.fill(mark, t.accent);
                rgb = t.on_accent;
            }
            Some(_) => self.fill(
                Rect {
                    x: at.x + w,
                    w: 1.0,
                    ..mark
                },
                t.text,
            ),
            None => {}
        }
        self.text(shown, &self.fonts.bar, at, rgb);
    }

    /// How wide a menu has to be for the widest of its rows, each with its own key.
    pub fn menu_words(&self, rows: &[Row]) -> f32 {
        let wide = |row: &Row| match row {
            Row::Number(text) => self.text_width(text).ceil() + bar::NUMBER.0 - bar::CHECK_GAP,
            // They begin where the pictures of the others are.
            Row::Title(text) => self.text_width_in(text, &self.fonts.cells).ceil() - bar::CHECK,
            Row::Entry {
                act,
                text,
                key,
                small: false,
                ..
            } => {
                let beside = match (act, *key) {
                    (Act::Sub(_), _) => bar::KEY_GAP + bar::TO_ANOTHER,
                    (_, "") => 0.0,
                    _ => bar::KEY_GAP + self.text_width_in(key, &self.fonts.cells).ceil(),
                };
                act.room_for(self.text_width(text).ceil() + 1.0 + beside)
            }
            _ => 0.0,
        };
        rows.iter().map(wide).fold(0.0, f32::max)
    }

    pub(super) fn menu(&self, menu: &Menu, depth: usize, hover: Option<Hit>) {
        self.sheet(menu.place, 8.0);
        let shown = menu.shown();
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(shown), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        for (i, (row, r)) in menu.rows.iter().zip(menu.rows_at()).enumerate() {
            if r.y + r.h > shown.y && r.y < shown.y + shown.h {
                // The keys choose at once, wherever the mouse is.
                let hit = Hit::Entry(depth, i);
                let light = match (menu.chosen == Some(i), hover == Some(hit)) {
                    (chosen, on_it) if chosen == on_it => self.light_of(hit),
                    (true, _) => 1.0,
                    _ => 0.0,
                };
                match (row, &menu.number) {
                    (Row::Number(text), Some(number)) => {
                        let (w, h) = bar::NUMBER;
                        let field = Rect {
                            x: r.x + r.w - w - bar::ROW_PAD,
                            y: r.y + (r.h - h) / 2.0,
                            w,
                            h,
                        };
                        let words = Rect {
                            x: r.x + bar::ROW_PAD,
                            w: field.x - r.x - bar::ROW_PAD,
                            ..r
                        };
                        self.text(text, &self.fonts.bar, words, self.theme.text);
                        self.number(field, "", Some(number), false);
                    }
                    _ => self.menu_row(row, r, light),
                }
            }
        }
        unsafe { self.context.PopAxisAlignedClip() };
        // What cannot be seen is said by an arrow at the edge.
        let (above, below) = menu.more();
        let x = menu.place.x + menu.place.w / 2.0;
        for (more, y, code) in [
            (above, shown.y + 4.0, glyph::UP_SMALL),
            (below, shown.y + shown.h - 4.0, glyph::DOWN),
        ] {
            if more {
                let ground = Rect {
                    x: menu.place.x + 1.0,
                    y: y - 8.0,
                    w: menu.place.w - 2.0,
                    h: 16.0,
                };
                self.fill(ground, self.theme.menu);
                self.glyph(code, Size::Small, (x, y), self.theme.dim);
            }
        }
        if let Some((_, inner)) = &menu.inner {
            self.menu(inner, depth + 1, hover);
        }
    }

    fn menu_row(&self, row: &Row, r: Rect, light: f32) {
        let t = &self.theme;
        let (act, text, key, check, enabled, small) = match row {
            Row::Number(_) => return,
            Row::Line => {
                let line = Rect {
                    y: self.snap(r.y + r.h / 2.0),
                    h: 1.0,
                    ..r
                };
                return self.fill(line, t.menu_line);
            }
            Row::Title(text) => {
                let text_at = Rect {
                    x: r.x + bar::ROW_PAD,
                    w: r.w - 2.0 * bar::ROW_PAD,
                    ..r
                };
                return self.text(text, &self.fonts.cells, text_at, t.dim);
            }
            Row::Entry {
                act,
                text,
                key,
                check,
                enabled,
                small,
            } => (*act, text, *key, *check, *enabled, *small),
        };
        let (mut rgb, mut dim) = (t.text, t.dim);
        if !enabled {
            (rgb, dim) = (t.off, t.off);
        } else if light > 0.0 {
            self.lit(r, 4.0, t.hover_menu, light);
            (rgb, dim) = (
                theme::mix(t.on_hover, t.text, light),
                theme::mix(t.on_hover, t.dim, light),
            );
        }
        let y = r.y + r.h / 2.0;
        let x = match small {
            true => r.x + r.w / 2.0,
            false => r.x + bar::ROW_PAD + bar::CHECK / 2.0,
        };
        let theirs = match act {
            Act::Theirs(number) | Act::Sub(Sub::Theirs(number)) => self.menu_pictures.get(&number),
            _ => None,
        };
        // What is on has a check mark instead of its icon.
        match (act, act_glyph(act)) {
            _ if check == Some(true) => self.glyph(glyph::CHECK, Size::Usual, (x, y), rgb),
            (Act::Dual | Act::Preview, _) => self.panes_icon(act == Act::Dual, x, y, rgb),
            (Act::OpenOther, _) => self.panes_icon(true, x, y, rgb),
            (Act::Sub(Sub::Group), _) => self.groups_icon(x, y, rgb),
            (_, Some(code)) => self.glyph(code, Size::Usual, (x, y), rgb),
            _ => {}
        }
        if let Some(bitmap) = theirs.filter(|_| check != Some(true)) {
            let to = Rect {
                x: self.snap(x - 8.0),
                y: self.snap(y - 8.0),
                w: 16.0,
                h: 16.0,
            };
            unsafe {
                self.context.DrawBitmap(
                    bitmap,
                    Some(&d2d(to)),
                    if enabled { 1.0 } else { 0.4 },
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
        }
        if small {
            return;
        }
        let left = r.x + bar::ROW_PAD + bar::CHECK + bar::CHECK_GAP;
        let mut end = r.x + r.w - bar::ROW_PAD;
        if matches!(act, Act::Sub(_)) {
            self.glyph(glyph::RIGHT, Size::Small, (end - 4.0, y), dim);
            end -= bar::TO_ANOTHER;
        }
        let w = self.text_width_in(key, &self.fonts.cells).ceil();
        let right = Rect {
            x: end - w,
            w: w + 1.0,
            ..r
        };
        // A longer name ends a little before what is at the right.
        let gap = if right.x < r.x + r.w - bar::ROW_PAD {
            8.0
        } else {
            0.0
        };
        let room = Rect {
            x: left,
            w: (right.x - left - gap).max(0.0),
            ..r
        };
        self.text(text, &self.fonts.bar, room, rgb);
        self.text(key, &self.fonts.cells, right, dim);
    }

    /// A text that explains something, below what it is about.
    pub(super) fn tip(&mut self, scene: &Scene) -> Result<()> {
        const PAD: f32 = 8.0;
        let Some(tip) = &scene.tip else {
            return Ok(());
        };
        let full: f32 = self.measure(tip.text)?.iter().map(|c| c.width).sum();
        let key = match tip.key {
            "" => 0.0,
            key => self.text_width_in(key, &self.fonts.cells).ceil() + 10.0,
        };
        let most = (scene.frame.width - 4.0 * PAD - key).clamp(40.0, 420.0);
        let width = (full + 1.0).min(most).ceil();
        let text = self.name_layout(None, tip.text, "", width, usize::MAX)?;
        unsafe {
            text.layout
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?
        };
        let (w, h) = (
            width + key + 2.0 * PAD,
            text.lines as f32 * line_height() + 8.0,
        );
        let about = tip.about;
        let near_mouse = about.w == 0.0;
        let below = about.y + about.h + if near_mouse { 20.0 } else { 6.0 };
        let left = if near_mouse {
            about.x + 8.0
        } else {
            about.x + (about.w - w) / 2.0
        };
        let r = Rect {
            x: self.snap(left.min(scene.frame.width - w - 4.0).max(4.0)),
            y: self.snap(if below + h > scene.frame.height {
                (about.y - h - 6.0).max(0.0)
            } else {
                below
            }),
            w,
            h,
        };
        self.sheet(r, 4.0);
        let (x, y) = (r.x + PAD, r.y + 4.0);
        self.layout(&text.layout, x, y, self.theme.text);
        let place = Rect {
            x: x + width + 10.0,
            y,
            w: key,
            h: line_height(),
        };
        self.text(tip.key, &self.fonts.cells, place, self.theme.dim);
        Ok(())
    }

    /// Turns while something is being counted. `y` is its middle.
    pub(super) fn turning(&self, x: f32, y: f32) {
        const STEPS: usize = 12;
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed();
        let round = if self.calm { 2400 } else { 1000 };
        let turn = now.map_or(0.0, |t| (t.as_millis() % round) as f32 / round as f32);
        let middle = (x + RING / 2.0, y);
        let radius = RING / 2.0 - 1.0;
        let arc = |from: f32, part: f32, steps: usize| {
            let at = |i| {
                let angle = (from + part * i as f32 / steps as f32) * std::f32::consts::TAU;
                (
                    middle.0 + radius * angle.sin(),
                    middle.1 - radius * angle.cos(),
                )
            };
            (0..=steps).map(at).collect::<Vec<_>>()
        };
        self.stroke(&arc(0.0, 1.0, 3 * STEPS), self.theme.menu_line, 1.7);
        self.stroke(&arc(turn, 0.25, STEPS), self.theme.accent, 1.7);
    }

    /// What is known about a file, near the mouse.
    pub(super) fn card(&mut self, scene: &Scene) -> Result<()> {
        const PAD: f32 = 13.0;
        let row = line_height() + 2.0;
        let key_height = line_height() + 4.0;
        let Some(card) = &scene.card else {
            return Ok(());
        };
        let t = self.theme;
        let most = (scene.frame.width - 12.0 - 2.0 * PAD).clamp(60.0, 374.0);
        let width = |r: &Self, s: &str| r.text_width_in(s, &r.fonts.cells).ceil() + 1.0;
        let label = card.facts.iter().map(|f| width(self, f.0));
        let label = label.fold(0.0, f32::max) + 14.0;
        // While a folder is counted, the card keeps its width.
        let counted = card.weighs.then(|| {
            let widest = words::sizes::SO_FAR.with(format::bytes(888 << 20));
            label + RING_ROOM + width(self, &widest)
        });
        let facts = card.facts.iter().map(|f| label + width(self, &f.1));
        let facts = facts.chain(counted);
        let facts = facts.fold(0.0, f32::max);
        let how = card.how.map(|(does, with)| {
            let (does, with) = (width(self, does), width(self, with));
            (does, with, does + with + 20.0)
        });
        let name: f32 = self.measure(card.name)?.iter().map(|c| c.width).sum();
        let how_wide = how.map_or(0.0, |h| h.2);
        let inner = (name * 1.08 + 2.0)
            .max(facts)
            .max(how_wide)
            .min(most)
            .ceil();
        let title = self.name_layout(None, card.name, "", inner, 8)?;
        unsafe {
            title
                .layout
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let all = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: u32::MAX,
            };
            title
                .layout
                .SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, all)?;
        }
        let names = title.lines as f32 * line_height();
        let mut h = 10.0 + names + 6.0 + card.facts.len() as f32 * row + 11.0;
        if how.is_some() {
            h += key_height + 14.0;
        }
        let w = inner + 2.0 * PAD;
        let (x, y) = card.at;
        let below = y + 20.0;
        let r = Rect {
            x: self.snap((x + 12.0).min(scene.frame.width - w - 6.0).max(6.0)),
            y: self.snap(if below + h > scene.frame.height - 6.0 {
                (y - h - 8.0).max(6.0)
            } else {
                below
            }),
            w,
            h,
        };
        self.sheet(r, 8.0);
        let mut y = r.y + 10.0;
        self.layout(&title.layout, r.x + PAD, y, t.text);
        y += names + 6.0;
        for (what, value) in card.facts {
            let line = |x: f32, w: f32| Rect {
                x: r.x + PAD + x,
                y,
                w,
                h: row,
            };
            self.text(what, &self.fonts.cells, line(0.0, label), t.dim);
            let mut room = line(label, inner - label + 1.0);
            if card.ring && *what == words::common::SIZE.now() {
                self.turning(room.x, room.y + row / 2.0);
                room.x += RING_ROOM;
                room.w -= RING_ROOM;
            }
            self.text(value, &self.fonts.cells, room, t.text);
            y += row;
        }
        if let (Some((does, with)), Some((_, w, _))) = (card.how, how) {
            y += 8.0;
            self.fill(
                Rect {
                    x: r.x + PAD,
                    y: self.snap(y),
                    w: inner,
                    h: 1.0,
                },
                t.menu_line,
            );
            let key = Rect {
                x: r.x + PAD,
                y: y + 7.0,
                w: w + 10.0,
                h: key_height,
            };
            self.outline_round(key, 3.0, t.menu_line);
            let text = Rect {
                x: key.x + 5.0,
                w: key.w,
                ..key
            };
            self.text(with, &self.fonts.cells, text, t.text);
            let rest = Rect {
                x: key.x + key.w + 8.0,
                w: inner,
                ..key
            };
            self.text(does, &self.fonts.cells, rest, t.dim);
        }
        Ok(())
    }

    /// A button with words, such as the one of a message. Returns nothing; its place is the caller's.
    pub(super) fn word_button(&self, text: &str, r: Rect, hot: bool, primary: bool) {
        let t = &self.theme;
        let rgb = if primary {
            self.round(r, ROUND, t.accent);
            if hot && !t.contrast {
                unsafe { self.brush.SetOpacity(0.12) };
                self.round(r, ROUND, t.on_accent);
                unsafe { self.brush.SetOpacity(1.0) };
            }
            t.on_accent
        } else {
            if hot {
                self.round(r, ROUND, t.hover_menu);
            }
            self.outline_round(r, ROUND, t.line2);
            if hot { t.on_hover } else { t.text }
        };
        let w = self.text_width(text).min(r.w);
        let place = Rect {
            x: r.x + (r.w - w) / 2.0,
            w: w + 1.0,
            ..r
        };
        self.text(text, &self.fonts.bar, place, rgb);
    }
}

fn tool_word<'a>(tool: Tool, sort: &'a str, group: &'a str) -> &'a str {
    match tool {
        Tool::New => words::controls::NEW.now(),
        Tool::Restore => words::bin::RESTORE.now(),
        Tool::Sort => sort,
        Tool::Group => group,
        Tool::Dual => words::common::TWO_PANES.now(),
        Tool::Preview => words::common::PREVIEW.now(),
        _ => "",
    }
}
