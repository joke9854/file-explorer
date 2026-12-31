//! Icons of places as lines in colour, 24 by 24, from Lucide (lucide.dev). Copyright (c) 2026 Lucide Icons and Contributors,
//! ISC licence; see `licences/lucide.txt`. On light ground the colours are mixed with a dark blue.

/// The colour on dark and on light ground, and the lines.
pub struct Lines {
    pub dark: u32,
    pub light: u32,
    pub paths: &'static [&'static str],
}

pub const HOME: Lines = Lines {
    dark: 0xFFB84D,
    light: 0xA07B4C,
    paths: &[
        "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8",
        "M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    ],
};
pub const DESKTOP: Lines = Lines {
    dark: 0x4CB8FF,
    light: 0x3C7AAA,
    paths: &[
        "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2z",
        "M8 21L16 21",
        "M12 17L12 21",
    ],
};
pub const DOWNLOADS: Lines = Lines {
    dark: 0x3DDC97,
    light: 0x368F6F,
    paths: &[
        "M12 15V3",
        "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
        "m7 10 5 5 5-5",
    ],
};
pub const DOCUMENTS: Lines = Lines {
    dark: 0xA9B7C9,
    light: 0x6E798B,
    paths: &[
        "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
        "M14 2v5a1 1 0 0 0 1 1h5",
        "M10 9H8",
        "M16 13H8",
        "M16 17H8",
    ],
};
pub const PICTURES: Lines = Lines {
    dark: 0xC79BFF,
    light: 0x8069AA,
    paths: &[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z",
        "M7 9a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z",
        "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21",
    ],
};
pub const MUSIC: Lines = Lines {
    dark: 0xFF8FA8,
    light: 0xA16378,
    paths: &[
        "M21 16V3a1 1 0 0 0-1.28-.96l-10 2.917a1 1 0 0 0-.72.96V19",
        "M15 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z",
        "M3 19a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z",
    ],
};
pub const VIDEOS: Lines = Lines {
    dark: 0x8F9DFF,
    light: 0x5F6AAA,
    paths: &[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z",
        "M9 9.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997A1 1 0 0 1 9 14.996z",
    ],
};
pub const DRIVE: Lines = Lines {
    dark: 0x9FB3C8,
    light: 0x68778A,
    paths: &[
        "M10 16h.01",
        "M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z",
        "M21.946 12.013H2.054",
        "M6 16h.01",
    ],
};
pub const STICK: Lines = Lines {
    dark: 0x54D3D6,
    light: 0x408992,
    paths: &[
        "M9 7a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z",
        "M3 20a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z",
        "M4.7 19.3 19 5",
        "m21 3-3 1 2 2Z",
        "M9.26 7.68 5 12l2 5",
        "m10 14 5 2 3.5-3.5",
        "m18 12 1-1 1 1-1 1Z",
    ],
};
/// Both are drawn for this program, in the way of the others.
pub const BIN: Lines = Lines {
    dark: 0x9DB4C8,
    light: 0x5F7488,
    paths: &[
        "M3 8h18",
        "M5 8l1.3 12.2a2 2 0 0 0 2 1.8h7.4a2 2 0 0 0 2-1.8L19 8",
    ],
};
pub const FULL_BIN: Lines = Lines {
    dark: 0x9DB4C8,
    light: 0x5F7488,
    paths: &[
        "M3 8h18",
        "M5 8l1.3 12.2a2 2 0 0 0 2 1.8h7.4a2 2 0 0 0 2-1.8L19 8",
        "M7.5 8L6.6 4.4l4.2-1.9 2.4 2.7 3.9-1.6L16.6 8",
        "M10 12.5l.4 5",
        "M14 12.5l-.4 5",
    ],
};
