//! Drawing the window for the settings.

use super::chrome::{ROUND, Size, glyph};
use super::*;
use crate::win::emblem;
use crate::win::settings::{FOLDERS, PLACES};
use file_explorer::settings::{
    self as places, Control, Focus, Hit, PAGES, Page, Samples, TITLE, Window,
};

fn page_glyph(page: Page) -> u16 {
    match page {
        Page::Look => glyph::COLOUR,
        Page::Files => glyph::FILE,
        Page::Order => glyph::SORT,
        Page::Start => glyph::HOME,
        Page::Windows => glyph::WINDOW,
        Page::Menu => glyph::MENU,
        Page::Mouse => glyph::MOUSE,
    }
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

pub struct SettingsScene<'a> {
    pub title: &'a str,
    pub pages: &'a [&'a str],
    pub window: &'a Window,
    pub hover: Option<Hit>,
    pub pressed: bool,
    /// Whether the keys were used last, so that a line shows where they are.
    pub keys: bool,
    pub focused: bool,
}

impl Renderer {
    /// Finds the places of everything, which depend on how wide the words are.
    pub fn arrange_settings(&self, window: &mut Window, pages: &[&str]) {
        window.arrange(
            pages,
            &places::Measure {
                bar: &|s| self.text_width_in(s, &self.fonts.bar),
                small: &|s| self.text_width_in(s, &self.fonts.cells),
            },
        );
    }

    pub fn draw_settings(&mut self, scene: &SettingsScene) -> Result<()> {
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(self.theme.ground)));
            self.settings_page(scene);
            self.settings_pages(scene);
            self.settings_title(scene);
            self.settings_list(scene);
            self.context.EndDraw(None, None)
        }
    }

    fn settings_title(&self, scene: &SettingsScene) {
        let bar = Rect {
            w: scene.window.size.0,
            h: TITLE,
            ..Rect::default()
        };
        let hot = scene.hover == Some(Hit::Close);
        self.small_title(scene.title, bar, scene.window.cross(), scene.focused, hot);
    }

    /// The title of a small window, with the cross that closes it.
    pub(super) fn small_title(
        &self,
        title: &str,
        bar: Rect,
        cross: Rect,
        focused: bool,
        hot: bool,
    ) {
        let t = self.theme;
        self.fill(bar, t.behind);
        let rgb = if focused { t.text } else { t.dim };
        let side = self.snap(16.0);
        let icon = Rect {
            x: self.snap(22.0 - side / 2.0),
            y: self.snap((TITLE - side) / 2.0),
            w: side,
            h: side,
        };
        let picture = emblem::picture((side * self.dpi / 96.0).round() as u32);
        match self.bitmap(picture.as_ref()) {
            Ok(Some(bitmap)) => unsafe {
                let how = D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
                self.context
                    .DrawBitmap(&bitmap, Some(&d2d(icon)), 1.0, how, None, None);
            },
            _ => self.glyph(glyph::SETTINGS, Size::Usual, (22.0, TITLE / 2.0), rgb),
        }
        let text = Rect {
            x: 40.0,
            w: (cross.x - 40.0).max(0.0),
            ..bar
        };
        self.text(title, &self.fonts.bar, text, rgb);
        if hot {
            self.fill(cross, chrome::CLOSE);
        }
        let rgb = if hot { 0xFFFFFF } else { rgb };
        self.glyph(glyph::CLOSE, Size::Small, middle(cross), rgb);
    }

    fn settings_pages(&self, scene: &SettingsScene) {
        let (t, w) = (self.theme, scene.window);
        let side = Rect {
            x: 0.0,
            y: TITLE,
            w: w.nav,
            h: w.size.1 - TITLE,
        };
        self.fill(side, t.side);
        self.fill(
            Rect {
                x: w.nav - 1.0,
                w: 1.0,
                ..side
            },
            t.line,
        );
        for (&page, word) in PAGES.iter().zip(scene.pages) {
            let r = w.nav_row(page);
            let ground = Rect { h: r.h - 1.0, ..r };
            let (here, hot) = (w.page == page, scene.hover == Some(Hit::Page(page)));
            let (mut rgb, mut icon) = (t.text, t.place);
            if here || hot {
                self.round(ground, ROUND, if here { t.on_side } else { t.hover_side });
                rgb = t.on_hover;
                icon = if here || t.contrast { t.on_place } else { icon };
            }
            let y = r.y + r.h / 2.0;
            self.glyph(page_glyph(page), Size::Usual, (r.x + 20.0, y), icon);
            let text = Rect {
                x: r.x + places::NAV_WORD,
                w: r.w - places::NAV_WORD,
                ..r
            };
            self.text(word, &self.fonts.bar, text, rgb);
            if here && scene.keys && w.focus == Focus::Pages {
                self.ring(ground);
            }
        }
    }

    fn settings_page(&mut self, scene: &SettingsScene) {
        let (t, w) = (self.theme, scene.window);
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(w.view()), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let title = PAGES.iter().position(|&p| p == w.page);
        let title = title.map_or("", |i| scene.pages[i]);
        self.text(title, &self.fonts.heading, w.seen(w.heading), t.text);
        for (line, r) in &w.said {
            self.text(line, &self.fonts.bar, w.seen(*r), t.text);
        }
        for (i, (row, p)) in w.rows.iter().zip(&w.placed).enumerate() {
            if !row.head.is_empty() {
                self.text(&row.head, &self.fonts.strong[1], w.seen(p.head), t.text);
            }
            let all = w.seen(p.all);
            self.fill(
                Rect {
                    y: self.snap(all.y),
                    h: 1.0,
                    ..all
                },
                t.line,
            );
            if let Control::Ordered { .. } = row.control {
                let (x, y) = (all.x + 5.0, all.y + all.h / 2.0);
                let dragged = w.drag.is_some_and(|d| d.row == i);
                let hot = dragged || scene.hover == Some(Hit::Grip(i));
                let rgb = if hot { t.text } else { t.faint };
                for (n, m) in (0..6).map(|n| ((n % 2) as f32, (n / 2) as f32 - 1.0)) {
                    let dot = Rect {
                        x: x + n * 4.0,
                        y: y + m * 4.0 - 1.0,
                        w: 2.0,
                        h: 2.0,
                    };
                    self.fill(dot, rgb);
                }
            }
            for (line, r) in &p.title {
                self.text(line, &self.fonts.bar, w.seen(*r), t.text);
            }
            for (line, r) in &p.text {
                self.text(line, &self.fonts.cells, w.seen(*r), t.dim);
            }
            let parts: Vec<Rect> = p.parts.iter().map(|&r| w.seen(r)).collect();
            let hot = match scene.hover {
                Some(Hit::Row(row, part)) if row == i => Some(part),
                _ => None,
            };
            let ring = scene.keys && w.open.is_none() && w.focus == Focus::Row(i);
            self.control(&row.control, w.seen(p.control), &parts, hot, scene.pressed);
            let on = match &row.control {
                Control::Cards { on, .. } => Some(p.parts[*on]),
                _ => None,
            };
            for (word, r) in &p.words {
                let marked = on.is_some_and(|on| on.contains(r.x + 1.0, r.y + 1.0));
                let hovered = hot.is_some_and(|n| p.parts[n].contains(r.x + 1.0, r.y + 1.0));
                let rgb = if marked || hovered {
                    t.on_hover
                } else {
                    t.text
                };
                self.text(word, &self.fonts.button, w.seen(*r), rgb);
            }
            if ring {
                // Outside of it, where the line can be seen on any colour.
                let r = w.seen(p.control);
                self.ring(Rect {
                    x: r.x - 3.0,
                    y: r.y - 3.0,
                    w: r.w + 6.0,
                    h: r.h + 6.0,
                });
            }
        }
        if let Some(line) = w.drop_line() {
            self.round(line, 1.0, t.accent);
        }
        if let Some(thumb) = w.thumb() {
            self.scroll_thumb(thumb, 0.0);
        }
        unsafe { self.context.PopAxisAlignedClip() };
    }

    /// A control. `hot` is the part below the mouse.
    pub(super) fn control(
        &mut self,
        c: &Control,
        r: Rect,
        parts: &[Rect],
        hot: Option<usize>,
        pressed: bool,
    ) {
        let t = self.theme;
        let hover = mix_hover(&t, pressed);
        match c {
            Control::Parts { words, on, .. } => {
                for (n, (word, &part)) in words.iter().zip(parts).enumerate() {
                    let chosen = n == *on;
                    let mut rgb = t.text;
                    if chosen || hot == Some(n) {
                        self.part_ground(r, part, if chosen { t.accent } else { hover });
                        rgb = if chosen { t.on_accent } else { t.on_hover };
                    }
                    if n > 0 && !chosen && n - 1 != *on {
                        let line = Rect { w: 1.0, ..part };
                        self.fill(line, t.line2);
                    }
                    self.text(word, &self.fonts.button, part, rgb);
                }
                self.outline_round(r, ROUND, t.line2);
            }
            Control::Cards { on, show, .. } => {
                for (n, &part) in parts.iter().enumerate() {
                    let chosen = n == *on;
                    if chosen || hot == Some(n) {
                        self.round(part, ROUND, if chosen { t.on } else { hover });
                    }
                    self.outline_round(part, ROUND, if chosen { t.accent } else { t.line2 });
                    if chosen {
                        let inner = Rect {
                            x: part.x + 1.0,
                            y: part.y + 1.0,
                            w: part.w - 2.0,
                            h: part.h - 2.0,
                        };
                        self.outline_round(inner, ROUND - 1.0, t.accent);
                    }
                    let (x, y) = (part.x + part.w / 2.0, part.y + places::CARD_TOP);
                    match show {
                        Samples::Folders => {
                            let r = art::folder_at((x, 0.0), places::FOLDER);
                            let y = y + show.height() - r.h;
                            self.sample_folder(FOLDERS[n].0, Rect { y, ..r });
                        }
                        Samples::Places => {
                            let all = [Place::Home, Place::Pictures, Place::Music, Place::Drive];
                            for (i, place) in all.into_iter().enumerate() {
                                let at = (x + (i as f32 - 1.5) * 27.0, y + show.height() / 2.0);
                                let rgb = if chosen && t.contrast {
                                    t.on_place
                                } else {
                                    t.place
                                };
                                self.place_in(PLACES[n].0, place, at, Size::Usual, rgb);
                            }
                        }
                    }
                }
            }
            Control::Picker { words, on } => {
                let ground = if hot.is_some() { hover } else { t.field };
                self.round(r, ROUND, ground);
                self.outline_round(r, ROUND, t.field_line);
                let rgb = if hot.is_some() { t.on_hover } else { t.text };
                let text = Rect {
                    x: r.x + places::PICKER_PAD,
                    w: r.w - places::PICKER_PAD - places::PICKER_ARROW,
                    ..r
                };
                self.text(&words[*on], &self.fonts.bar, text, rgb);
                let at = (r.x + r.w - 15.0, r.y + r.h / 2.0);
                self.glyph(glyph::DOWN, Size::Small, at, rgb);
            }
            Control::Swatches { colours, on } => {
                for (n, (&rgb, &part)) in colours.iter().zip(parts).enumerate() {
                    self.round(part, part.w / 2.0, rgb);
                    if hot == Some(n) {
                        self.outline_round(part, part.w / 2.0, t.text);
                    }
                    if n == *on {
                        let dark = theme::brightness(rgb) > 0.18;
                        let mark = if dark { 0 } else { 0xFFFFFF };
                        self.glyph(glyph::CHECK, Size::Small, middle(part), mark);
                    }
                }
            }
            Control::Ordered { on, up, down } => {
                for (n, (can, code)) in [(*up, glyph::UP), (*down, glyph::BELOW)].iter().enumerate()
                {
                    let hot = *can && hot == Some(n);
                    if hot {
                        self.round(parts[n], ROUND, hover);
                    }
                    let rgb = match (can, hot) {
                        (false, _) => t.off,
                        (_, true) => t.on_hover,
                        _ => t.text,
                    };
                    self.glyph(*code, Size::Small, middle(parts[n]), rgb);
                }
                let hot = hot.filter(|&n| n == 2);
                if let Some(on) = on {
                    self.control(&Control::Switch(*on), parts[2], &[], hot, pressed);
                }
            }
            Control::Switch(on) => {
                let round = r.h / 2.0;
                let knob = if *on {
                    self.round(r, round, t.accent);
                    t.on_accent
                } else {
                    if hot.is_some() {
                        self.round(r, round, hover);
                    }
                    self.outline_round(r, round, t.faint);
                    if hot.is_some() { t.on_hover } else { t.dim }
                };
                let x = if *on { r.x + r.w - 16.0 } else { r.x + 4.0 };
                let spot = Rect {
                    x,
                    y: r.y + 4.0,
                    w: 12.0,
                    h: 12.0,
                };
                self.round(spot, 6.0, knob);
            }
            Control::NoSwitch => {
                self.outline_round(r, r.h / 2.0, t.off);
                let spot = Rect {
                    x: r.x + 4.0,
                    y: r.y + 4.0,
                    w: 12.0,
                    h: 12.0,
                };
                self.round(spot, 6.0, t.off);
            }
            Control::Size { list, size, typed } => {
                let x = places::knob(parts[0], *list, *size);
                self.slider(parts[0], x, if hot == Some(0) { 1.0 } else { 0.0 });
                self.number(parts[1], &size.to_string(), typed.as_ref(), hot == Some(1));
            }
            Control::Button { word, usable } => {
                let hot = hot.is_some() && *usable;
                if hot {
                    self.round(r, ROUND, hover);
                }
                self.outline_round(r, ROUND, t.line2);
                let rgb = match (usable, hot) {
                    (false, _) => t.off,
                    (_, true) => t.on_hover,
                    _ => t.text,
                };
                self.text(word, &self.fonts.button, r, rgb);
            }
        }
    }

    /// The ground of one of several choices beside each other. Only the ends of the whole are round.
    fn part_ground(&self, whole: Rect, part: Rect, rgb: u32) {
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(part), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        self.round(whole, ROUND, rgb);
        unsafe { self.context.PopAxisAlignedClip() };
    }

    /// The choices of the picker that is open.
    fn settings_list(&self, scene: &SettingsScene) {
        let w = scene.window;
        let (Some(open), Some(list)) = (w.open, w.list()) else {
            return;
        };
        let Control::Picker { words, on } = &w.rows[open.row].control else {
            return;
        };
        let entries: Vec<Rect> = (0..words.len()).map(|n| w.entry(n)).collect();
        self.choices(words, *on, Some(open.chosen), list, &entries);
    }

    /// The list of a picker. `marked` is the one below the mouse or the keys.
    pub(super) fn choices(
        &self,
        words: &[String],
        on: usize,
        marked: Option<usize>,
        list: Rect,
        entries: &[Rect],
    ) {
        let t = self.theme;
        self.sheet(list, 7.0);
        for (n, (word, &r)) in words.iter().zip(entries).enumerate() {
            let mut rgb = t.text;
            if marked == Some(n) {
                self.round(r, 4.0, t.hover_menu);
                rgb = t.on_hover;
            }
            if n == on {
                let at = (r.x + 15.0, r.y + r.h / 2.0);
                self.glyph(glyph::CHECK, Size::Small, at, rgb);
            }
            let text = Rect {
                x: r.x + places::LIST_WORD - 4.0,
                w: r.w - places::LIST_WORD + 4.0,
                ..r
            };
            self.text(word, &self.fonts.bar, text, rgb);
        }
    }
}

fn mix_hover(t: &Theme, pressed: bool) -> u32 {
    if pressed { t.press } else { t.hover }
}
