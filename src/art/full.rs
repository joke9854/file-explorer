//! Icons of places in full colour, 20 by 20. Home, Documents, Pictures and Videos are from the Fluent UI System Icons,
//! Copyright (c) 2020 Microsoft Corporation, MIT licence; see `licences/fluent-icons.txt`. The others are drawn for this program.

use super::{Fill, Shape};

pub const HOME: &[Shape] = &[
    Shape {
        path: "M7 11h6v6H7z",
        fill: Fill::Along {
            from: (10.0, 11.0),
            to: (6.63, 18.49),
            stops: &[(0.0, 0x944600, 1.0), (1.0, 0xCD8E02, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M11 3.38a1.5 1.5 0 0 0-2 0L3.5 8.33c-.32.28-.5.69-.5 1.11v6.06c0 .82.67 1.5 1.5 1.5H8v-5.5c0-.28.22-.5.5-.5h3c.28 0 .5.22.5.5V17h3.5c.83 0 1.5-.68 1.5-1.5V9.44c0-.42-.18-.83-.5-1.11z",
        fill: Fill::Along {
            from: (4.34, 2.32),
            to: (18.07, 13.48),
            stops: &[(0.0, 0xFFD394, 1.0), (1.0, 0xFFB357, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M10.64 2.24a1 1 0 0 0-1.28 0l-7.03 6.1a.93.93 0 0 0-.09 1.34c.36.4.97.43 1.37.08L10 4.22l6.39 5.54a1 1 0 0 0 1.37-.08c.35-.4.31-.99-.09-1.34z",
        fill: Fill::Along {
            from: (7.41, 0.1),
            to: (10.93, 9.6),
            stops: &[(0.0, 0xFF921F, 1.0), (1.0, 0xEB4824, 1.0)],
        },
        seen: 1.0,
        even: true,
    },
    Shape {
        path: "M9.36 2.24a1 1 0 0 1 1.28 0l7.03 6.1c.4.35.44.95.09 1.34a1 1 0 0 1-1.37.08L10 4.22 3.61 9.76a1 1 0 0 1-1.37-.08.93.93 0 0 1 .09-1.34z",
        fill: Fill::Along {
            from: (7.41, 0.1),
            to: (10.93, 9.6),
            stops: &[(0.0, 0xFF921F, 1.0), (1.0, 0xEB4824, 1.0)],
        },
        seen: 1.0,
        even: true,
    },
];
pub const DOCUMENTS: &[Shape] = &[
    Shape {
        path: "m10 2 2 4 4 2v8.5c0 .83-.67 1.5-1.5 1.5h-9A1.5 1.5 0 0 1 4 16.5v-13C4 2.67 4.67 2 5.5 2z",
        fill: Fill::Along {
            from: (12.4, 2.0),
            to: (13.78, 15.48),
            stops: &[(0.0, 0x6CE0FF, 1.0), (1.0, 0x4894FE, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "m10 2 2 4 4 2v8.5c0 .83-.67 1.5-1.5 1.5h-9A1.5 1.5 0 0 1 4 16.5v-13C4 2.67 4.67 2 5.5 2z",
        fill: Fill::Round {
            place: [-6.5, 7.275, -4.273, -3.818, 16.514, 2.489],
            stops: &[(0.36, 0x4A43CB, 1.0), (1.0, 0x4A43CB, 0.0)],
        },
        seen: 0.5,
        even: false,
    },
    Shape {
        path: "M10.01 6.5V2l6 6h-4.5a1.5 1.5 0 0 1-1.5-1.5",
        fill: Fill::Along {
            from: (13.0, 4.5),
            to: (11.5, 7.0),
            stops: &[(0.0, 0x9FF0F9, 1.0), (1.0, 0xB3E0FF, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M6.5 10a.5.5 0 0 0 0 1h7a.5.5 0 0 0 0-1zm0 2a.5.5 0 0 0 0 1h7a.5.5 0 0 0 0-1zm0 2a.5.5 0 0 0 0 1h7a.5.5 0 0 0 0-1z",
        fill: Fill::Along {
            from: (14.0, 17.0),
            to: (9.4, 6.51),
            stops: &[(0.0, 0x9DEAFF, 1.0), (1.0, 0xFFFFFF, 1.0)],
        },
        seen: 0.9,
        even: false,
    },
];
pub const PICTURES: &[Shape] = &[
    Shape {
        path: "M6 3a3 3 0 0 0-3 3v8a3 3 0 0 0 3 3h8a3 3 0 0 0 3-3V6a3 3 0 0 0-3-3z",
        fill: Fill::Round {
            place: [23.998, 30.376, -27.629, 21.828, -2.502, -4.874],
            stops: &[(0.34, 0x0FAFFF, 1.0), (0.53, 0x367AF2, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "m16.12 16.12-5.24-5.24a1.25 1.25 0 0 0-1.76 0l-5.24 5.24A3 3 0 0 0 6 17h8a3 3 0 0 0 2.12-.88",
        fill: Fill::Along {
            from: (8.25, 10.52),
            to: (9.71, 17.34),
            stops: &[(0.0, 0xB3E0FF, 1.0), (1.0, 0x8CD0FF, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M11 7.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0z",
        fill: Fill::Along {
            from: (11.9, 5.67),
            to: (13.0, 9.61),
            stops: &[(0.0, 0xFDFDFD, 1.0), (1.0, 0xB3E0FF, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
];
pub const VIDEOS: &[Shape] = &[
    Shape {
        path: "M16.04 14.78 14 13.38 9.2 9.79 13.4 7l2.64-1.78c.83-.57 1.96.02 1.96 1.03v7.5c0 1-1.13 1.6-1.96 1.03",
        fill: Fill::Round {
            place: [3.001, 12.0, -25.195, 6.301, 14.005, 4.001],
            stops: &[
                (0.08, 0xF08AF4, 1.0),
                (0.34, 0x9C6CFE, 1.0),
                (1.0, 0x4E44DB, 1.0),
            ],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M16.04 14.78 14 13.38 9.2 9.79 13.4 7l2.64-1.78c.83-.57 1.96.02 1.96 1.03v7.5c0 1-1.13 1.6-1.96 1.03",
        fill: Fill::Along {
            from: (11.64, 10.0),
            to: (17.99, 9.76),
            stops: &[(0.0, 0x312A9A, 1.0), (1.0, 0x312A9A, 0.0)],
        },
        seen: 0.75,
        even: false,
    },
    Shape {
        path: "M2 7a3 3 0 0 1 3-3h5a3 3 0 0 1 3 3v6a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3z",
        fill: Fill::Round {
            place: [12.658, 12.702, -26.689, 26.596, -0.0, 4.501],
            stops: &[
                (0.0, 0xF08AF4, 1.0),
                (0.34, 0x9C6CFE, 1.0),
                (1.0, 0x4E44DB, 1.0),
            ],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M3 12c0-1.1.9-2 2-2h5a2 2 0 1 1 0 4H5a2 2 0 0 1-2-2",
        fill: Fill::Along {
            from: (2.8, 10.0),
            to: (4.15, 15.34),
            stops: &[(0.0, 0x3B148A, 1.0), (1.0, 0x4B20A0, 1.0)],
        },
        seen: 0.5,
        even: false,
    },
    Shape {
        path: "M5 11a1 1 0 1 0 0 2h2a1 1 0 1 0 0-2z",
        fill: Fill::Flat(0xBABAFF),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M10 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2",
        fill: Fill::Flat(0xBABAFF),
        seen: 1.0,
        even: false,
    },
];
pub const DESKTOP: &[Shape] = &[
    Shape {
        path: "M4.4 3h11.2a2.4 2.4 0 0 1 2.4 2.4v8.7a2.4 2.4 0 0 1 -2.4 2.4h-11.2a2.4 2.4 0 0 1 -2.4 -2.4v-8.7a2.4 2.4 0 0 1 2.4 -2.4z",
        fill: Fill::Along {
            from: (3.0, 3.0),
            to: (17.0, 16.0),
            stops: &[
                (0.0, 0x4FE3E8, 1.0),
                (0.5, 0x1CA7EC, 1.0),
                (1.0, 0x1466C9, 1.0),
            ],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M2 13.2h16v.9a2.4 2.4 0 0 1-2.4 2.4H4.4A2.4 2.4 0 0 1 2 14.1z",
        fill: Fill::Flat(0x0B3F86),
        seen: 0.75,
        even: false,
    },
    Shape {
        path: "M7.4 14.2h0.7a0.4 0.4 0 0 1 0.4 0.4v0.5a0.4 0.4 0 0 1 -0.4 0.4h-0.7a0.4 0.4 0 0 1 -0.4 -0.4v-0.5a0.4 0.4 0 0 1 0.4 -0.4z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M9.65 14.2h0.7a0.4 0.4 0 0 1 0.4 0.4v0.5a0.4 0.4 0 0 1 -0.4 0.4h-0.7a0.4 0.4 0 0 1 -0.4 -0.4v-0.5a0.4 0.4 0 0 1 0.4 -0.4z",
        fill: Fill::Flat(0x9FE6FF),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M11.9 14.2h0.7a0.4 0.4 0 0 1 0.4 0.4v0.5a0.4 0.4 0 0 1 -0.4 0.4h-0.7a0.4 0.4 0 0 1 -0.4 -0.4v-0.5a0.4 0.4 0 0 1 0.4 -0.4z",
        fill: Fill::Flat(0x9FE6FF),
        seen: 1.0,
        even: false,
    },
];
pub const DOWNLOADS: &[Shape] = &[
    Shape {
        path: "M3.6 12.5a1.1 1.1 0 0 1 1.1 1.1v1.2c0 .5.4.9.9.9h8.8c.5 0 .9-.4.9-.9v-1.2a1.1 1.1 0 0 1 2.2 0v1.2a3.1 3.1 0 0 1-3.1 3.1H5.6a3.1 3.1 0 0 1-3.1-3.1v-1.2a1.1 1.1 0 0 1 1.1-1.1z",
        fill: Fill::Along {
            from: (10.0, 12.0),
            to: (10.0, 18.0),
            stops: &[(0.0, 0x3CC98B, 1.0), (1.0, 0x0B7F55, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M8.8 3.2a1.2 1.2 0 0 1 2.4 0v6l1.75-1.75a1.2 1.2 0 0 1 1.7 1.7l-3.8 3.8a1.2 1.2 0 0 1-1.7 0l-3.8-3.8a1.2 1.2 0 0 1 1.7-1.7L8.8 9.2z",
        fill: Fill::Along {
            from: (10.0, 2.0),
            to: (10.0, 13.0),
            stops: &[(0.0, 0x5FE3A1, 1.0), (1.0, 0x12A36B, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
];
pub const MUSIC: &[Shape] = &[
    Shape {
        path: "M2 10a8 8 0 1 0 16 0a8 8 0 1 0 -16 0z",
        fill: Fill::Along {
            from: (3.0, 3.0),
            to: (17.0, 17.0),
            stops: &[
                (0.0, 0xFF6FA3, 1.0),
                (0.55, 0xF2566B, 1.0),
                (1.0, 0xF58A3C, 1.0),
            ],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M13.2 5.3a.7.7 0 0 0-.86-.68l-4 .95a.7.7 0 0 0-.54.68v4.9a1.9 1.9 0 1 0 1.2 1.77V8.35l3-.7v2.5a1.9 1.9 0 1 0 1.2 1.77z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 1.0,
        even: false,
    },
];
pub const DRIVE: &[Shape] = &[
    Shape {
        path: "M4.3 5.2A2 2 0 0 1 6.2 3.8h7.6a2 2 0 0 1 1.9 1.4L18 11H2z",
        fill: Fill::Along {
            from: (10.0, 4.0),
            to: (10.0, 11.0),
            stops: &[(0.0, 0xE4E9EE, 1.0), (1.0, 0xB4BDC7, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M2 11h16v3.2a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z",
        fill: Fill::Along {
            from: (10.0, 10.0),
            to: (10.0, 16.0),
            stops: &[(0.0, 0x97A3B0, 1.0), (1.0, 0x6C7885, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M4.7 12.9h5.6a0.7 0.7 0 0 1 0.7 0.7v0a0.7 0.7 0 0 1 -0.7 0.7h-5.6a0.7 0.7 0 0 1 -0.7 -0.7v0a0.7 0.7 0 0 1 0.7 -0.7z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 0.45,
        even: false,
    },
    Shape {
        path: "M14.15 13.6a1.05 1.05 0 1 0 2.1 0a1.05 1.05 0 1 0 -2.1 0z",
        fill: Fill::Flat(0x4FE08A),
        seen: 1.0,
        even: false,
    },
];
pub const STICK: &[Shape] = &[
    Shape {
        path: "M7 2.5h6a.8.8 0 0 1 .8.8V8H6.2V3.3a.8.8 0 0 1 .8-.8z",
        fill: Fill::Flat(0xC9D1D9),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M8.2 4.3h0.8a0.3 0.3 0 0 1 0.3 0.3v1.2a0.3 0.3 0 0 1 -0.3 0.3h-0.8a0.3 0.3 0 0 1 -0.3 -0.3v-1.2a0.3 0.3 0 0 1 0.3 -0.3z",
        fill: Fill::Flat(0x56626E),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M11 4.3h0.8a0.3 0.3 0 0 1 0.3 0.3v1.2a0.3 0.3 0 0 1 -0.3 0.3h-0.8a0.3 0.3 0 0 1 -0.3 -0.3v-1.2a0.3 0.3 0 0 1 0.3 -0.3z",
        fill: Fill::Flat(0x56626E),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M4.5 8.8a1.3 1.3 0 0 1 1.3-1.3h8.4a1.3 1.3 0 0 1 1.3 1.3V15a2.8 2.8 0 0 1-2.8 2.8H7.3A2.8 2.8 0 0 1 4.5 15z",
        fill: Fill::Along {
            from: (4.0, 4.0),
            to: (16.0, 16.0),
            stops: &[(0.0, 0x7FD6FF, 1.0), (1.0, 0x2F7FE0, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M8.65 13.8h2.7a0.65 0.65 0 0 1 0.65 0.65v0a0.65 0.65 0 0 1 -0.65 0.65h-2.7a0.65 0.65 0 0 1 -0.65 -0.65v0a0.65 0.65 0 0 1 0.65 -0.65z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 0.8,
        even: false,
    },
];
pub const BIN: &[Shape] = &[
    Shape {
        path: "M4.2 7h11.6l-1 9.4a1.8 1.8 0 0 1-1.8 1.6H7a1.8 1.8 0 0 1-1.8-1.6z",
        fill: Fill::Along {
            from: (5.0, 6.0),
            to: (14.0, 18.0),
            stops: &[(0.0, 0xB9D3E6, 1.0), (1.0, 0x6F93B3, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M7.2 9.6h1.1l.4 5.8H7.8zM11.7 9.6h1.1l-.6 5.8h-.9z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 0.55,
        even: false,
    },
    Shape {
        path: "M3.8 5.8h12.4a.8.8 0 0 1 .8.8v.4a.8.8 0 0 1-.8.8H3.8a.8.8 0 0 1-.8-.8v-.4a.8.8 0 0 1 .8-.8z",
        fill: Fill::Flat(0xAFC8DC),
        seen: 1.0,
        even: false,
    },
];
pub const FULL_BIN: &[Shape] = &[
    Shape {
        path: "M5.6 7L4.9 3.6l4-1.9 2 2.2V7z",
        fill: Fill::Flat(0xE6ECF2),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M8.6 7l1.6-4.2 4.9.7L14.4 7z",
        fill: Fill::Flat(0xF7C250),
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M4.2 7h11.6l-1 9.4a1.8 1.8 0 0 1-1.8 1.6H7a1.8 1.8 0 0 1-1.8-1.6z",
        fill: Fill::Along {
            from: (5.0, 6.0),
            to: (14.0, 18.0),
            stops: &[(0.0, 0xB9D3E6, 1.0), (1.0, 0x6F93B3, 1.0)],
        },
        seen: 1.0,
        even: false,
    },
    Shape {
        path: "M7.2 9.6h1.1l.4 5.8H7.8zM11.7 9.6h1.1l-.6 5.8h-.9z",
        fill: Fill::Flat(0xFFFFFF),
        seen: 0.55,
        even: false,
    },
    Shape {
        path: "M3.8 5.8h12.4a.8.8 0 0 1 .8.8v.4a.8.8 0 0 1-.8.8H3.8a.8.8 0 0 1-.8-.8v-.4a.8.8 0 0 1 .8-.8z",
        fill: Fill::Flat(0xAFC8DC),
        seen: 1.0,
        even: false,
    },
];
