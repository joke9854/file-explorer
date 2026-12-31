//! All colours of the program, in dark, light and the contrast themes of Windows. Everything that is drawn takes them
//! from here, so another accent or theme needs no change anywhere else. A colour is 0xRRGGBB, and in the frosted themes the
//! byte above says how much of what is below shines through: 0 for nothing, which is what all others have.

use crate::choices::{self, Accent};

/// The accents that are used when Windows does not tell its own.
pub const ACCENT_DARK: u32 = 0x4CC2FF;
pub const ACCENT_LIGHT: u32 = 0x005FB8;

/// What Windows is set to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub light: bool,
    /// The accent in the shade that Windows uses on a dark and on a light ground.
    pub accent: Option<(u32, u32)>,
    pub contrast: Option<Contrast>,
    /// The wallpaper gives the window light.
    pub frosted: bool,
    /// Animations are turned off.
    pub still: bool,
}

impl Look {
    /// With what the person chose instead. A contrast theme of Windows always wins.
    pub fn with(self, theme: choices::Theme, accent: Accent) -> Look {
        use choices::Theme::*;
        Look {
            light: match theme {
                Windows => self.light,
                Dark | FrostedDark => false,
                Light | FrostedLight => true,
            },
            frosted: matches!(theme, FrostedDark | FrostedLight),
            accent: match own_accent(accent) {
                // Darker on light ground, where it would hardly be seen.
                Some(rgb) => Some((rgb, mix(rgb, 0, 0.62))),
                None => self.accent,
            },
            ..self
        }
    }
}

impl Look {
    /// Whether what Windows shows is to be light. Contrast themes have colours of their own there too.
    pub fn for_windows(&self) -> Option<bool> {
        self.contrast.is_none().then_some(self.light)
    }
}

/// The colour of an accent of ours.
pub fn own_accent(accent: Accent) -> Option<u32> {
    Some(match accent {
        Accent::Windows => return None,
        Accent::Amber => 0xFFB454,
        Accent::Green => 0x7ED492,
        Accent::Pink => 0xF59AC0,
        Accent::Violet => 0xC3A6FF,
    })
}

/// The colours of a contrast theme. Nothing else may be used there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contrast {
    pub ground: u32,
    pub text: u32,
    pub selected: u32,
    pub on_selected: u32,
    pub off: u32,
    pub link: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub light: bool,
    pub contrast: bool,
    pub frosted: bool,
    pub accent: u32,
    pub on_accent: u32,
    /// Behind the tabs.
    pub behind: u32,
    /// The active tab, which is raised above what is behind it.
    pub tab: u32,
    /// The path row, toolbar and status line.
    pub shell: u32,
    pub side: u32,
    /// Below the files.
    pub ground: u32,
    /// What must hide what is below it, on the ground.
    pub solid: u32,
    /// Below text in the preview.
    pub paper: u32,
    pub pane: u32,
    /// Between the sidebar and the files, and below the toolbar.
    pub seam: u32,
    pub field: u32,
    pub field_line: u32,
    pub menu: u32,
    pub menu_line: u32,
    pub line: u32,
    pub line2: u32,
    pub text: u32,
    pub dim: u32,
    /// Small icons, never text.
    pub faint: u32,
    /// What cannot be used now.
    pub off: u32,
    /// Below the mouse, on each of the surfaces.
    pub hover: u32,
    pub hover_shell: u32,
    pub hover_side: u32,
    pub hover_behind: u32,
    pub hover_menu: u32,
    pub hover_field: u32,
    /// The text on these three. The same as elsewhere, except in contrast themes.
    pub on_hover: u32,
    pub press: u32,
    /// A button for something that is turned on, and the place in the sidebar where we are.
    pub on: u32,
    pub on_side: u32,
    /// The icon of either.
    pub on_icon: u32,
    pub on_place: u32,
    /// The star of a favourite.
    pub star: u32,
    pub selected: u32,
    pub selected_hover: u32,
    pub selected_line: u32,
    /// Below the letters that were looked for.
    pub found: u32,
    /// Selected in the pane that is not active.
    pub selected_off: u32,
    pub on_selected: u32,
    /// The second line of something selected.
    pub dim_selected: u32,
    /// Icons in the sidebar and on Home.
    pub place: u32,
    pub bad: u32,
    /// The line inside every picture, and how much of it covers what is below.
    pub edge: (u32, f32),
    /// In the place of a picture that is on its way.
    pub tile: u32,
    pub shadow: f32,
}

/// A colour of which so many of 100 parts are seen, and the rest of what is below.
pub const fn veil(rgb: u32, percent: u32) -> u32 {
    (255 - (percent * 255 + 50) / 100) << 24 | rgb
}

/// Nothing at all.
const CLEAR: u32 = veil(0, 0);

/// How solid a colour is, from 0 to 1.
pub fn solidity(rgb: u32) -> f32 {
    1.0 - (rgb >> 24) as f32 / 255.0
}

/// How a colour looks on another one that is solid.
pub fn over(veil: u32, below: u32) -> u32 {
    mix(veil, below, solidity(veil))
}

/// `part` of one colour over another. Both are taken as solid.
pub fn mix(over: u32, below: u32, part: f32) -> u32 {
    let one = |shift: u32| {
        let (a, b) = (
            (over >> shift & 0xFF) as f32,
            (below >> shift & 0xFF) as f32,
        );
        ((a * part + b * (1.0 - part)).round() as u32) << shift
    };
    one(16) | one(8) | one(0)
}

/// A colour on its way to another one, which may both let something through.
pub fn blend(to: u32, from: u32, part: f32) -> u32 {
    let clear = |c: u32| (c >> 24) as f32;
    let clear = clear(to) * part + clear(from) * (1.0 - part);
    (clear.round() as u32) << 24 | mix(to, from, part)
}

/// Only so much of a colour.
pub fn part_of(rgb: u32, part: f32) -> u32 {
    let clear = 255.0 * (1.0 - solidity(rgb) * part.clamp(0.0, 1.0));
    (clear.round() as u32) << 24 | rgb & 0xFFFFFF
}

/// How bright a colour looks, from 0 to 1.
pub fn brightness(rgb: u32) -> f32 {
    let one = |shift: u32| {
        let c = (rgb >> shift & 0xFF) as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0)
}

/// How well one colour can be told from another: 1 is not at all, 4.5 is good for text, and 21 is the most.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (brightness(a), brightness(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The accent, made lighter or darker until it can be seen on this ground.
fn readable(accent: u32, ground: u32, least: f32) -> u32 {
    let towards = if brightness(ground) < 0.18 {
        0xFFFFFF
    } else {
        0
    };
    let steps = (0..=20).map(|n| mix(towards, accent, n as f32 / 20.0));
    steps
        .into_iter()
        .find(|&c| contrast(c, ground) >= least)
        .unwrap_or(towards)
}

impl Theme {
    pub fn new(look: &Look) -> Self {
        let accent = Self::usual_accent(look);
        match (look.contrast, look.light, look.frosted) {
            (Some(c), ..) => Self::contrasting(&c),
            (None, false, false) => Self::dark(accent),
            (None, true, false) => Self::bright(accent),
            (None, false, true) => Self::carbon(accent),
            (None, true, true) => Self::glass(accent),
        }
    }

    /// Frosted and dark: the window itself is plain, and everything on it a thin white veil, so that the light runs
    /// on below.
    fn carbon(accent: u32) -> Self {
        let usual = Self::dark(accent);
        let accent = usual.accent;
        let white = |percent| veil(0xF5F5FF, percent);
        let (hover, on) = (white(6), white(11));
        Theme {
            frosted: true,
            behind: CLEAR,
            tab: white(15),
            shell: CLEAR,
            side: CLEAR,
            ground: CLEAR,
            solid: 0x1D1E1F,
            paper: veil(0, 20),
            pane: CLEAR,
            seam: CLEAR,
            field: white(8),
            field_line: white(9),
            menu: 0x232427,
            menu_line: white(13),
            line: white(8),
            line2: white(20),
            text: 0xF7F7F8,
            dim: 0xB9B9BE,
            faint: 0x94949B,
            off: 0x73737A,
            hover,
            hover_shell: hover,
            hover_side: hover,
            hover_behind: hover,
            hover_menu: hover,
            hover_field: on,
            on_hover: 0xF7F7F8,
            press: white(14),
            on,
            on_side: on,
            selected: veil(accent, 22),
            selected_hover: veil(accent, 30),
            selected_line: veil(accent, 45),
            found: veil(accent, 40),
            selected_off: white(9),
            on_selected: 0xF7F7F8,
            dim_selected: 0xD0D0D4,
            edge: (0xFFFFFF, 0.15),
            tile: white(8),
            shadow: 0.5,
            ..usual
        }
    }

    /// Frosted and light: white veils on a bright, blurred wallpaper.
    fn glass(accent: u32) -> Self {
        let usual = Self::bright(accent);
        let accent = readable(accent, 0xDCE4E8, 4.5);
        let ink = |percent| veil(0x1B3A4A, percent);
        let white = |percent| veil(0xFFFFFF, percent);
        let (hover, on) = (ink(7), ink(10));
        Theme {
            frosted: true,
            accent,
            on_accent: Self::on(accent, 0xFFFFFF),
            behind: crate::light::BEHIND,
            tab: white(64),
            shell: white(64),
            side: white(66),
            ground: white(83),
            solid: 0xF3F8FA,
            paper: white(66),
            pane: white(70),
            seam: ink(13),
            field: white(66),
            field_line: ink(30),
            menu: 0xF7FBFC,
            menu_line: ink(20),
            line: ink(13),
            line2: ink(26),
            text: 0x10191E,
            dim: 0x3B484F,
            faint: 0x56646B,
            off: 0x7B8990,
            hover,
            hover_shell: hover,
            hover_side: hover,
            hover_behind: hover,
            hover_menu: hover,
            hover_field: white(80),
            on_hover: 0x10191E,
            press: ink(13),
            on,
            on_side: on,
            selected: veil(accent, 19),
            selected_hover: veil(accent, 27),
            selected_line: veil(accent, 50),
            found: veil(accent, 40),
            selected_off: ink(12),
            on_selected: 0x10191E,
            dim_selected: 0x3B484F,
            place: accent,
            on_icon: accent,
            on_place: accent,
            edge: (0x1B3A4A, 0.17),
            tile: ink(8),
            shadow: 0.25,
            ..usual
        }
    }

    /// For a window of its own beside the main one, which gets no light.
    pub fn plain(self) -> Self {
        let (ground, side) = match (self.frosted, self.light) {
            (false, _) => return self,
            (true, false) => (0x1B1D1D, 0x161818),
            (true, true) => (0xF4FAFC, 0xEAF2F5),
        };
        Theme {
            ground,
            behind: ground,
            side,
            ..self
        }
    }

    fn dark(accent: u32) -> Self {
        let (ground, shell, side, menu) = (0x191919, 0x2B2B2B, 0x202020, 0x2C2C2C);
        let (behind, field) = (0x1C1C1C, 0x1F1F1F);
        let accent = readable(accent, shell, 4.0);
        let hover = |below| mix(0xFFFFFF, below, 0x12 as f32 / 255.0);
        let on = |below| mix(0xFFFFFF, below, 0x1A as f32 / 255.0);
        let selected = mix(accent, ground, 0.24);
        Theme {
            light: false,
            contrast: false,
            frosted: false,
            accent,
            on_accent: Self::on(accent, 0x00131F),
            behind,
            shell,
            side,
            ground,
            tab: shell,
            solid: ground,
            paper: ground,
            seam: 0x353535,
            pane: 0x202020,
            field,
            field_line: 0x454545,
            menu,
            menu_line: 0x474747,
            line: 0x353535,
            line2: 0x4A4A4A,
            text: 0xFFFFFF,
            dim: 0xC2C2C2,
            faint: 0x8B8B8B,
            off: 0x6E6E6E,
            hover: hover(ground),
            hover_shell: hover(shell),
            hover_side: hover(side),
            hover_behind: hover(behind),
            hover_menu: hover(menu),
            hover_field: hover(field),
            on_hover: 0xFFFFFF,
            press: mix(0xFFFFFF, shell, 0x1F as f32 / 255.0),
            on: on(shell),
            on_side: on(side),
            selected,
            selected_hover: mix(0xFFFFFF, selected, 0.12),
            selected_line: mix(accent, ground, 0.62),
            found: mix(accent, field, 0.4),
            selected_off: 0x363636,
            on_selected: 0xFFFFFF,
            dim_selected: 0xC2C2C2,
            place: mix(accent, 0xFFFFFF, 0.8),
            on_icon: mix(accent, 0xFFFFFF, 0.8),
            on_place: mix(accent, 0xFFFFFF, 0.8),
            star: 0xF2C14E,
            bad: 0xFF99A4,
            edge: (0xFFFFFF, 0.2),
            tile: 0x333333,
            shadow: 0.45,
        }
    }

    fn bright(accent: u32) -> Self {
        let (ground, shell, side, menu) = (0xFFFFFF, 0xF7F7F7, 0xF3F3F3, 0xFBFBFB);
        let (behind, field) = (0xE6E6E6, 0xFFFFFF);
        let accent = readable(accent, shell, 4.0);
        let hover = |below| mix(0, below, 0x0D as f32 / 255.0);
        let on = |below| mix(0, below, 0x12 as f32 / 255.0);
        let selected = mix(accent, ground, 0.15);
        Theme {
            light: true,
            contrast: false,
            frosted: false,
            accent,
            on_accent: Self::on(accent, 0xFFFFFF),
            behind,
            shell,
            side,
            ground,
            tab: shell,
            solid: ground,
            paper: ground,
            seam: 0xE2E2E2,
            pane: 0xFAFAFA,
            field,
            field_line: 0xC4C4C4,
            menu,
            menu_line: 0xD0D0D0,
            line: 0xE2E2E2,
            line2: 0xCFCFCF,
            text: 0x1A1A1A,
            dim: 0x5A5A5A,
            faint: 0x777777,
            off: 0xA4A4A4,
            hover: hover(ground),
            hover_shell: hover(shell),
            hover_side: hover(side),
            hover_behind: hover(behind),
            hover_menu: hover(menu),
            hover_field: hover(field),
            on_hover: 0x1A1A1A,
            press: mix(0, shell, 0x17 as f32 / 255.0),
            on: on(shell),
            on_side: on(side),
            selected,
            selected_hover: mix(0x1A1A1A, selected, 0.12),
            selected_line: mix(accent, ground, 0.6),
            found: mix(accent, field, 0.4),
            selected_off: 0xE5E5E5,
            on_selected: 0x1A1A1A,
            dim_selected: 0x5A5A5A,
            place: accent,
            on_icon: accent,
            on_place: accent,
            star: 0xA86A00,
            bad: 0xC42B1C,
            edge: (0, 0.14),
            tile: 0xE8E8E8,
            shadow: 0.2,
        }
    }

    /// The accent that Windows is set to, as it is used in the dark or the light theme.
    pub fn usual_accent(look: &Look) -> u32 {
        match look.light {
            true => look.accent.map_or(ACCENT_LIGHT, |a| a.1),
            false => look.accent.map_or(ACCENT_DARK, |a| a.0),
        }
    }

    /// Only the few colours of the theme, side by side as Windows itself uses them. Surfaces are told apart by lines.
    fn contrasting(c: &Contrast) -> Self {
        Theme {
            light: brightness(c.ground) > 0.18,
            contrast: true,
            frosted: false,
            accent: c.selected,
            on_accent: c.on_selected,
            behind: c.ground,
            shell: c.ground,
            side: c.ground,
            ground: c.ground,
            pane: c.ground,
            tab: c.selected,
            solid: c.ground,
            paper: c.ground,
            seam: c.text,
            field: c.ground,
            field_line: c.text,
            menu: c.ground,
            menu_line: c.text,
            line: c.text,
            line2: c.text,
            text: c.text,
            dim: c.text,
            faint: c.text,
            off: c.off,
            hover: c.selected,
            hover_shell: c.selected,
            hover_side: c.selected,
            hover_behind: c.selected,
            hover_menu: c.selected,
            hover_field: c.selected,
            on_hover: c.on_selected,
            press: c.selected,
            on: c.selected,
            on_side: c.selected,
            selected: c.selected,
            selected_hover: c.selected,
            selected_line: c.text,
            found: mix(c.selected, c.ground, 0.4),
            selected_off: c.selected,
            on_selected: c.on_selected,
            dim_selected: c.on_selected,
            place: c.text,
            on_icon: c.on_selected,
            on_place: c.on_selected,
            star: c.selected,
            bad: c.link,
            edge: (c.text, 1.0),
            tile: c.ground,
            shadow: 0.0,
        }
    }

    /// Text on the accent: the usual one if it can be read there.
    fn on(accent: u32, usual: u32) -> u32 {
        if contrast(accent, usual) >= 4.5 {
            usual
        } else if brightness(accent) > 0.18 {
            0
        } else {
            0xFFFFFF
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choices::ACCENTS;

    fn all() -> Vec<Theme> {
        // The accents that Windows offers, from yellow to black, and more.
        let accents = [
            0xFFB900, 0xE74856, 0x0078D4, 0x0099BC, 0x7A7574, 0x10893E, 0x000000, 0xFFFFFF,
            0x8E8CD8, 0x00FF00, 0x0000FF,
        ];
        let mut out = vec![Theme::new(&Look::default())];
        for accent in accents {
            for light in [false, true] {
                out.push(Theme::new(&Look {
                    light,
                    accent: Some((accent, accent)),
                    ..Look::default()
                }));
            }
        }
        for accent in ACCENTS {
            for theme in [choices::Theme::Dark, choices::Theme::Light] {
                out.push(Theme::new(&Look::default().with(theme, accent)));
            }
        }
        out
    }

    #[test]
    fn colours_of_the_design() {
        let dark = Theme::new(&Look::default());
        assert_eq!(dark.accent, 0x4CC2FF);
        assert_eq!(dark.selected, 0x254250);
        assert_eq!(dark.selected_line, 0x3982A8);
        assert_eq!(dark.hover, 0x292929);
        assert_eq!(dark.hover_shell, 0x3A3A3A);
        assert_eq!(dark.on, 0x414141);
        assert_eq!(dark.place, 0x70CEFF);
        let light = Theme::new(&Look {
            light: true,
            ..Look::default()
        });
        assert_eq!(light.accent, 0x005FB8);
        assert_eq!(light.selected, 0xD9E7F4);
        assert_eq!(light.selected_line, 0x669FD4);
        assert_eq!(light.on_accent, 0xFFFFFF);
    }

    #[test]
    fn text_can_be_read_with_any_accent() {
        for t in all() {
            let grounds = [t.behind, t.shell, t.side, t.ground, t.pane, t.field, t.menu];
            for ground in grounds {
                assert!(contrast(t.text, ground) > 7.0);
                assert!(contrast(t.dim, ground) > 4.5);
                assert!(contrast(t.bad, ground) > 4.5);
            }
            let hovers = [t.hover, t.hover_shell, t.hover_side, t.hover_menu];
            for ground in hovers.into_iter().chain([t.on, t.on_side, t.press]) {
                assert!(contrast(t.on_hover, ground) > 7.0);
            }
            for ground in [t.selected, t.selected_hover, t.selected_off] {
                assert!(contrast(t.on_selected, ground) > 4.5, "{t:?}");
            }
            assert!(contrast(t.dim_selected, t.selected) > 3.9, "{t:?}");
            assert!(contrast(t.on_accent, t.accent) > 4.5, "{t:?}");
            assert!(contrast(t.accent, t.shell) >= 4.0);
        }
    }

    #[test]
    fn contrast_themes_use_only_their_own_colours() {
        let c = Contrast {
            ground: 0x2D3236,
            text: 0xFFFFFF,
            selected: 0xA1BFDE,
            on_selected: 0x212D3B,
            off: 0xA6A6A6,
            link: 0x70EBDE,
        };
        let look = Look {
            contrast: Some(c),
            light: true,
            ..Look::default()
        };
        let t = Theme::new(&look);
        assert!(!t.light);
        assert_eq!((t.ground, t.text), (c.ground, c.text));
        assert_eq!((t.selected, t.on_selected), (c.selected, c.on_selected));
        assert_eq!((t.hover, t.on_hover), (c.selected, c.on_selected));
        assert!(contrast(t.line, t.ground) > 7.0);
    }

    #[test]
    fn mixing() {
        assert_eq!(mix(0xFFFFFF, 0, 0.0), 0);
        assert_eq!(mix(0xFFFFFF, 0, 1.0), 0xFFFFFF);
        assert_eq!(mix(0xFF0000, 0x0000FF, 0.5), 0x800080);
        assert_eq!(contrast(0, 0xFFFFFF).round(), 21.0);
    }

    #[test]
    fn colours_on_their_way() {
        assert_eq!(part_of(0x123456, 1.0), 0x123456);
        assert_eq!(part_of(0x123456, 0.0), 0xFF12_3456);
        assert!((solidity(part_of(veil(0xFFFFFF, 40), 0.5)) - 0.2).abs() < 0.01);
        let (a, b) = (veil(0xFFFFFF, 40), 0x000000);
        assert_eq!((blend(a, b, 1.0), blend(a, b, 0.0)), (a, b));
        assert!((solidity(blend(a, b, 0.5)) - 0.7).abs() < 0.01);
    }
}
