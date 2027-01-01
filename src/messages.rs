//! What the window and its helper say to each other. The helper is another process of this program,
//! which opens pictures, documents and videos for the preview pane, so that a damaged file or a bad
//! codec can at worst end the helper. Nothing it says is trusted: whatever does not add up is `None`.

use std::io::{self, Read, Write};

use crate::menu::Own;
use crate::programs::{Known, Offer};

/// Pixels of four bytes: blue, green, red and alpha, already multiplied by alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

/// What the window asks for. `ticket` comes back with the answer. A new file replaces the last one.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A picture that fits in this room, in real pixels, but is never enlarged.
    Picture {
        ticket: u64,
        path: Vec<u16>,
        room: (u32, u32),
    },
    /// The size and length of a video or sound.
    Facts {
        ticket: u64,
        path: Vec<u16>,
    },
    /// The size and length of a file that is not shown in the pane. These are answered one after the other.
    Measure {
        ticket: u64,
        /// Whether it is a picture, and not a video or sound.
        picture: bool,
        path: Vec<u16>,
    },
    /// What a file says about itself, for the columns of a list. Several are answered at a time, in any order.
    Detail {
        ticket: u64,
        picture: bool,
        path: Vec<u16>,
    },
    /// The first page of a document as a thumbnail that fits in this room. In one row with `Measure`, and answered with
    /// `Picture` or `Failed`.
    Cover {
        ticket: u64,
        path: Vec<u16>,
        room: (u32, u32),
    },
    Document {
        ticket: u64,
        path: Vec<u16>,
    },
    /// Pages of the open document with this width, the most urgent first. Replaces the last list.
    Pages {
        ticket: u64,
        width: u32,
        pages: Vec<u32>,
    },
    Play {
        ticket: u64,
        path: Vec<u16>,
        room: (u32, u32),
        volume: f32,
        /// Whether it is a video, and not only sound.
        video: bool,
    },
    /// The room for the video has changed.
    Room(u32, u32),
    Pause(bool),
    Seek(f64),
    Volume(f32),
    /// The last frame is on screen, and the next one may come.
    Taken,
    /// Nothing is needed any more: let go of all files.
    Stop,
}

/// What a file says about itself. Zero or empty for whatever it does not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub size: (u32, u32),
    pub seconds: f64,
    /// By the clock where it was, in Windows' unit.
    pub taken: u64,
    /// Thousandths of pictures a second.
    pub rate: u32,
    pub artist: Vec<u16>,
    pub album: Vec<u16>,
    pub title: Vec<u16>,
}

/// Why something cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Damaged,
    Password,
    /// Windows has nothing that understands it.
    Unknown,
    TooLarge,
    /// It is only online, and opening it would download it.
    Online,
    /// It is gone, or may not be read.
    Unreadable,
    /// A sound, and nothing to hear it with.
    Silent,
    /// Windows has nothing that decodes the sound or the video in it.
    Lacks(Codec),
}

/// How the sound or the video in a file is made, as far as Windows often has nothing for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Ac3,
    Eac3,
    Ac4,
    TrueHd,
    Dts,
    Hevc,
    Av1,
    Vp9,
    Mpeg2,
}

/// Every one, with the numbers that Windows has for it and the name that people know.
const CODECS: [(Codec, &[u128], &str); 9] = [
    (
        Codec::Ac3,
        &[
            0xE06D802C_DB46_11CF_B4D1_00805F6CBBEA,
            0x00002000_0000_0010_8000_00AA00389B71,
        ],
        "Dolby Digital",
    ),
    (
        Codec::Eac3,
        &[0xA7FB87AF_2D02_42FB_A4D4_05CD93843BDD],
        "Dolby Digital Plus",
    ),
    (
        Codec::Ac4,
        &[0x0000AC40_0000_0010_8000_00AA00389B71],
        "Dolby AC-4",
    ),
    (
        Codec::TrueHd,
        &[0xEB27CEC4_163E_4CA3_8B74_8E25F91B517E],
        "Dolby TrueHD",
    ),
    (
        Codec::Dts,
        &[
            0x00002001_0000_0010_8000_00AA00389B71,
            0x00000008_0000_0010_8000_00AA00389B71,
            0xE06D8033_DB46_11CF_B4D1_00805F6CBBEA,
            0xA2E58EB7_0FA9_48BB_A40C_FA0E156D0645,
            0x45B37C1B_8C70_4E59_A7BE_A1E42C81C80D,
            0xC2FE6F0A_4E3C_4DF1_9B60_50863091E4B9,
        ],
        "DTS",
    ),
    (
        Codec::Hevc,
        &[
            0x43564548_0000_0010_8000_00AA00389B71,
            0x53564548_0000_0010_8000_00AA00389B71,
            0x35363248_0000_0010_8000_00AA00389B71,
        ],
        "HEVC (H.265)",
    ),
    (Codec::Av1, &[0x31305641_0000_0010_8000_00AA00389B71], "AV1"),
    (Codec::Vp9, &[0x30395056_0000_0010_8000_00AA00389B71], "VP9"),
    (
        Codec::Mpeg2,
        &[0xE06D8026_DB46_11CF_B4D1_00805F6CBBEA],
        "MPEG-2",
    ),
];

impl Codec {
    /// By the number that Windows has for it.
    pub fn of(kind: u128) -> Option<Codec> {
        let found = CODECS.iter().find(|c| c.1.contains(&kind));
        found.map(|c| c.0)
    }

    pub fn name(self) -> &'static str {
        CODECS.iter().find(|c| c.0 == self).map_or("", |c| c.2)
    }

    fn number(self) -> u8 {
        CODECS.iter().position(|c| c.0 == self).unwrap_or(0) as u8
    }

    fn numbered(n: u8) -> Option<Codec> {
        CODECS.get(n as usize).map(|c| c.0)
    }
}

/// What the helper answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Tell {
    /// It is there and listens.
    Ready,
    /// It has begun with this.
    Began(u64),
    Picture {
        ticket: u64,
        /// The real size, upright.
        full: (u32, u32),
        pixels: Pixels,
    },
    /// Zero for whatever is not known.
    Facts {
        ticket: u64,
        size: (u32, u32),
        seconds: f64,
    },
    /// The answer to `Measure`. Zero for whatever is not known.
    Measured {
        ticket: u64,
        size: (u32, u32),
        seconds: f64,
    },
    /// The answer to `Ask::Detail`, always.
    Detail {
        ticket: u64,
        said: Detail,
    },
    /// The document is open. The shape of a page is its height divided by its width.
    Document {
        ticket: u64,
        pages: u32,
        first: f32,
    },
    Shapes {
        ticket: u64,
        from: u32,
        shapes: Vec<f32>,
    },
    Page {
        ticket: u64,
        page: u32,
        /// The width that was asked for. The page has fewer pixels if it would be too large.
        width: u32,
        pixels: Pixels,
    },
    Frame {
        ticket: u64,
        pixels: Pixels,
    },
    Playing {
        ticket: u64,
        at: f64,
        seconds: f64,
        playing: bool,
        video: bool,
        /// Memory for graphics that the helper uses, in bytes.
        graphics: u64,
    },
    /// The video plays without its sound, for which Windows has nothing. It may not know what kind it is.
    Mute {
        ticket: u64,
        codec: Option<Codec>,
    },
    Failed {
        ticket: u64,
        why: Why,
        /// What Windows said, for measurements.
        code: u32,
    },
    /// It is about to end because of a mistake in the program. The place in the code, and the message.
    Crashed(Vec<u16>, Vec<u16>),
}

/// What the window asks the process that makes the right-click menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAsk {
    /// Whether what Windows shows is to be light, or as Windows has it.
    Light(Option<bool>),
    /// What programs have for usual things, so that all of them can be chosen in the settings. Nothing is run.
    Learn,
    /// Make a menu, but do not show it yet.
    Make {
        ticket: u64,
        paths: Vec<Vec<u16>>,
        /// It is for the empty place in the folder, which is the only path.
        inside: bool,
        /// With the entries that Windows shows while Shift is held.
        more: bool,
        /// Where it will be, as its pictures have the size for that screen.
        x: i32,
        y: i32,
    },
    /// Show it here on the screen, as Windows does.
    Show { ticket: u64, x: i32, y: i32 },
    /// Tell what is in one of its menus, by its number.
    Inner { ticket: u64, menu: u32 },
    /// Run an entry. What it opens may appear near this place.
    Run {
        ticket: u64,
        entry: Pick,
        x: i32,
        y: i32,
        shift: bool,
        control: bool,
    },
}

/// An entry that was chosen in our own menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Number(u32),
    Known(Known),
}

/// To the process that makes thumbnails of photos: make this one, and have Windows keep it.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoAsk {
    pub ticket: u64,
    /// The largest width and height.
    pub size: u32,
    pub path: Vec<u16>,
}

/// Its answer. The picture itself is only sent when it was made from a part of the photo. Otherwise Windows has it then.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoTell {
    pub ticket: u64,
    pub made: bool,
    pub picture: Option<Pixels>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuTell {
    /// With what is in it, and what of that we know. That is left out of the list.
    Made(u64, Vec<Known>, Vec<Offer>),
    /// What is in one of its menus.
    Inner(u64, u32, Vec<Offer>),
    /// Windows cannot make a menu for this, or has no such entry.
    Failed(u64),
    /// An entry that the window does itself was chosen, and whether Shift was held.
    Own(u64, Own, bool),
    /// Another entry begins, and after that `Closed` comes when it is done.
    Runs(u64),
    /// It is over.
    Closed(u64),
    /// As for the other helper.
    Crashed(Vec<u16>, Vec<u16>),
    /// What is in the menu for a usual thing of this name, for the settings.
    Learned(Vec<u16>, Vec<Offer>),
    /// That was all of them.
    LearnedAll,
}

/// No message is longer. A picture that fills a screen of 8K has 130 MB, but no pane is that large.
const MOST: usize = 96 << 20;

struct Out(Vec<u8>);

impl Out {
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u64(mut self, v: u64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f32(self, v: f32) -> Self {
        self.u32(v.to_bits())
    }
    fn f64(self, v: f64) -> Self {
        self.u64(v.to_bits())
    }
    fn pair(self, v: (u32, u32)) -> Self {
        self.u32(v.0).u32(v.1)
    }
    fn path(mut self, v: &[u16]) -> Self {
        self = self.u32(v.len() as u32);
        self.0.extend(v.iter().flat_map(|u| u.to_le_bytes()));
        self
    }
    fn numbers(mut self, v: impl ExactSizeIterator<Item = u32>) -> Self {
        self = self.u32(v.len() as u32);
        self.0.extend(v.flat_map(|u| u.to_le_bytes()));
        self
    }
    fn pixels(mut self, v: &Pixels) -> Self {
        self = self.u32(v.width).u32(v.height);
        self.0.extend(&v.bytes);
        self
    }
    fn words(self, v: &str) -> Self {
        self.path(&v.encode_utf16().collect::<Vec<_>>())
    }
    fn offers(self, all: &[Offer]) -> Self {
        all.iter().fold(self.u32(all.len() as u32), |out, o| {
            let out = out.u32(o.number).words(&o.title).words(&o.verb);
            let out = out.u8(o.grey as u8).u8(o.ticked as u8).u8(o.menu as u8);
            match &o.picture {
                Some(p) => out.u8(1).pixels(p),
                None => out.u8(0),
            }
        })
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (first, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*first)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn flag(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_bits(self.u32()?);
        v.is_finite().then_some(v)
    }
    fn f64(&mut self) -> Option<f64> {
        let v = f64::from_bits(self.u64()?);
        v.is_finite().then_some(v)
    }
    fn pair(&mut self) -> Option<(u32, u32)> {
        Some((self.u32()?, self.u32()?))
    }
    fn path(&mut self) -> Option<Vec<u16>> {
        let bytes = self.u32()? as usize * 2;
        let (units, rest) = self.0.split_at_checked(bytes)?;
        self.0 = rest;
        let units = units.as_chunks::<2>().0.iter();
        Some(units.map(|u| u16::from_le_bytes(*u)).collect())
    }
    fn numbers(&mut self) -> Option<Vec<u32>> {
        let count = self.u32()? as usize;
        if count > self.0.len() / 4 {
            return None;
        }
        (0..count).map(|_| self.u32()).collect()
    }
    fn words(&mut self) -> Option<String> {
        Some(String::from_utf16_lossy(&self.path()?))
    }
    fn offers(&mut self) -> Option<Vec<Offer>> {
        (0..self.u32()?).map(|_| self.offer()).collect()
    }
    fn offer(&mut self) -> Option<Offer> {
        Some(Offer {
            number: self.u32()?,
            title: self.words()?,
            verb: self.words()?,
            grey: self.flag()?,
            ticked: self.flag()?,
            menu: self.flag()?,
            picture: match self.flag()? {
                true => Some(self.small()?),
                false => None,
            },
        })
    }
    /// A picture for a menu, with more after it.
    fn small(&mut self) -> Option<Pixels> {
        let (width, height) = self.pair()?;
        let sides = 1..=crate::programs::LARGEST;
        if !sides.contains(&width) || !sides.contains(&height) {
            return None;
        }
        let (bytes, rest) = self.0.split_at_checked((width * height * 4) as usize)?;
        self.0 = rest;
        Some(Pixels {
            width,
            height,
            bytes: bytes.to_vec(),
        })
    }
    /// Always the last part of a message.
    fn pixels(&mut self) -> Option<Pixels> {
        let (width, height) = self.pair()?;
        let bytes = std::mem::take(&mut self.0);
        // No graphics card takes more than this.
        let sides = 1..=16_384;
        let sound = sides.contains(&width)
            && sides.contains(&height)
            && width as usize * height as usize * 4 == bytes.len();
        sound.then(|| Pixels {
            width,
            height,
            bytes: bytes.to_vec(),
        })
    }
}

pub trait Message: Sized {
    fn encode(&self) -> Vec<u8>;
    fn decode(bytes: &[u8]) -> Option<Self>;

    fn send(&self, to: &mut impl Write) -> io::Result<()> {
        let bytes = self.encode();
        to.write_all(&(bytes.len() as u32).to_le_bytes())?;
        to.write_all(&bytes)?;
        to.flush()
    }

    fn receive(from: &mut impl Read) -> io::Result<Self> {
        let mut length = [0; 4];
        from.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length) as usize;
        let bad = || io::Error::from(io::ErrorKind::InvalidData);
        if length > MOST {
            return Err(bad());
        }
        let mut bytes = Vec::new();
        from.take(length as u64).read_to_end(&mut bytes)?;
        Self::decode(&bytes).ok_or_else(bad)
    }
}

impl Message for MenuAsk {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new());
        match self {
            MenuAsk::Make {
                ticket,
                paths,
                inside,
                more,
                x,
                y,
            } => {
                let out = out.u8(0).u64(*ticket).u8(*inside as u8).u8(*more as u8);
                let out = out.pair((*x as u32, *y as u32));
                let out = out.u32(paths.len() as u32);
                paths.iter().fold(out, |out, path| out.path(path))
            }
            MenuAsk::Show { ticket, x, y } => out.u8(1).u64(*ticket).pair((*x as u32, *y as u32)),
            MenuAsk::Learn => out.u8(4),
            MenuAsk::Light(light) => out.u8(5).u8(light.map_or(2, u8::from)),
            MenuAsk::Inner { ticket, menu } => out.u8(2).u64(*ticket).u32(*menu),
            MenuAsk::Run {
                ticket,
                entry,
                x,
                y,
                shift,
                control,
            } => {
                let out = out.u8(3).u64(*ticket).pair((*x as u32, *y as u32));
                let out = out.u8(*shift as u8).u8(*control as u8);
                match entry {
                    Pick::Number(number) => out.u8(0).u32(*number),
                    Pick::Known(known) => out.u8(1).u8(known.number()),
                }
            }
        }
        .0
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(match b.u8()? {
            0 => MenuAsk::Make {
                ticket: b.u64()?,
                inside: b.flag()?,
                more: b.flag()?,
                x: b.u32()? as i32,
                y: b.u32()? as i32,
                paths: {
                    let count = b.u32()?;
                    (0..count).map(|_| b.path()).collect::<Option<_>>()?
                },
            },
            1 => MenuAsk::Show {
                ticket: b.u64()?,
                x: b.u32()? as i32,
                y: b.u32()? as i32,
            },
            4 => MenuAsk::Learn,
            5 => MenuAsk::Light(match b.u8()? {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            }),
            2 => MenuAsk::Inner {
                ticket: b.u64()?,
                menu: b.u32()?,
            },
            3 => MenuAsk::Run {
                ticket: b.u64()?,
                x: b.u32()? as i32,
                y: b.u32()? as i32,
                shift: b.flag()?,
                control: b.flag()?,
                entry: match b.u8()? {
                    0 => Pick::Number(b.u32()?),
                    1 => Pick::Known(Known::numbered(b.u8()?)?),
                    _ => return None,
                },
            },
            _ => return None,
        })
    }
}

impl Message for PhotoAsk {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new()).u64(self.ticket).u32(self.size);
        out.path(&self.path).0
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(PhotoAsk {
            ticket: b.u64()?,
            size: b.u32()?,
            path: b.path()?,
        })
    }
}

impl Message for PhotoTell {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new()).u64(self.ticket).u8(self.made as u8);
        match &self.picture {
            Some(p) => out.u8(1).pixels(p).0,
            None => out.u8(0).0,
        }
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(PhotoTell {
            ticket: b.u64()?,
            made: b.flag()?,
            picture: match b.flag()? {
                true => Some(b.pixels()?),
                false => None,
            },
        })
    }
}

impl Message for MenuTell {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new());
        match self {
            MenuTell::Made(ticket, known, offers) => {
                let out = out.u8(0).u64(*ticket).u8(known.len() as u8);
                let out = known.iter().fold(out, |out, k| out.u8(k.number()));
                out.offers(offers)
            }
            MenuTell::Inner(ticket, menu, offers) => {
                out.u8(6).u64(*ticket).u32(*menu).offers(offers)
            }
            MenuTell::Failed(ticket) => out.u8(1).u64(*ticket),
            MenuTell::Own(ticket, own, shift) => {
                out.u8(2).u64(*ticket).u8(own.number()).u8(*shift as u8)
            }
            MenuTell::Runs(ticket) => out.u8(3).u64(*ticket),
            MenuTell::Closed(ticket) => out.u8(4).u64(*ticket),
            MenuTell::Crashed(place, message) => out.u8(5).path(place).path(message),
            MenuTell::Learned(name, offers) => out.u8(7).path(name).offers(offers),
            MenuTell::LearnedAll => out.u8(8),
        }
        .0
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(match b.u8()? {
            0 => MenuTell::Made(
                b.u64()?,
                {
                    let count = b.u8()?;
                    let known = (0..count).map(|_| Known::numbered(b.u8()?));
                    known.collect::<Option<_>>()?
                },
                b.offers()?,
            ),
            1 => MenuTell::Failed(b.u64()?),
            2 => MenuTell::Own(b.u64()?, Own::numbered(b.u8()?)?, b.flag()?),
            3 => MenuTell::Runs(b.u64()?),
            4 => MenuTell::Closed(b.u64()?),
            5 => MenuTell::Crashed(b.path()?, b.path()?),
            6 => MenuTell::Inner(b.u64()?, b.u32()?, b.offers()?),
            7 => MenuTell::Learned(b.path()?, b.offers()?),
            8 => MenuTell::LearnedAll,
            _ => return None,
        })
    }
}

impl Message for Ask {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new());
        match self {
            Ask::Picture { ticket, path, room } => out.u8(0).u64(*ticket).pair(*room).path(path),
            Ask::Facts { ticket, path } => out.u8(1).u64(*ticket).path(path),
            Ask::Document { ticket, path } => out.u8(2).u64(*ticket).path(path),
            Ask::Pages {
                ticket,
                width,
                pages,
            } => {
                let out = out.u8(3).u64(*ticket).u32(*width);
                out.numbers(pages.iter().copied())
            }
            Ask::Play {
                ticket,
                path,
                room,
                volume,
                video,
            } => {
                let out = out.u8(4).u64(*ticket).pair(*room).f32(*volume);
                out.u8(*video as u8).path(path)
            }
            Ask::Room(w, h) => out.u8(5).pair((*w, *h)),
            Ask::Pause(yes) => out.u8(6).u8(*yes as u8),
            Ask::Seek(to) => out.u8(7).f64(*to),
            Ask::Volume(v) => out.u8(8).f32(*v),
            Ask::Taken => out.u8(9),
            Ask::Stop => out.u8(10),
            Ask::Measure {
                ticket,
                picture,
                path,
            } => out.u8(11).u64(*ticket).u8(*picture as u8).path(path),
            Ask::Cover { ticket, path, room } => out.u8(12).u64(*ticket).pair(*room).path(path),
            Ask::Detail {
                ticket,
                picture,
                path,
            } => out.u8(13).u64(*ticket).u8(*picture as u8).path(path),
        }
        .0
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(match b.u8()? {
            0 => Ask::Picture {
                ticket: b.u64()?,
                room: b.pair()?,
                path: b.path()?,
            },
            1 => Ask::Facts {
                ticket: b.u64()?,
                path: b.path()?,
            },
            2 => Ask::Document {
                ticket: b.u64()?,
                path: b.path()?,
            },
            3 => Ask::Pages {
                ticket: b.u64()?,
                width: b.u32()?,
                pages: b.numbers()?,
            },
            4 => Ask::Play {
                ticket: b.u64()?,
                room: b.pair()?,
                volume: b.f32()?,
                video: b.flag()?,
                path: b.path()?,
            },
            5 => Ask::Room(b.u32()?, b.u32()?),
            6 => Ask::Pause(b.flag()?),
            7 => Ask::Seek(b.f64()?),
            8 => Ask::Volume(b.f32()?),
            9 => Ask::Taken,
            10 => Ask::Stop,
            11 => Ask::Measure {
                ticket: b.u64()?,
                picture: b.flag()?,
                path: b.path()?,
            },
            12 => Ask::Cover {
                ticket: b.u64()?,
                room: b.pair()?,
                path: b.path()?,
            },
            13 => Ask::Detail {
                ticket: b.u64()?,
                picture: b.flag()?,
                path: b.path()?,
            },
            _ => return None,
        })
    }
}

/// The number of `Why::Lacks`, which has another one behind it.
const LACKS: u8 = 100;
const WHYS: [Why; 7] = [
    Why::Damaged,
    Why::Password,
    Why::Unknown,
    Why::TooLarge,
    Why::Online,
    Why::Unreadable,
    Why::Silent,
];

impl Message for Tell {
    fn encode(&self) -> Vec<u8> {
        let out = Out(Vec::new());
        match self {
            Tell::Ready => out.u8(0),
            Tell::Began(ticket) => out.u8(1).u64(*ticket),
            Tell::Picture {
                ticket,
                full,
                pixels,
            } => out.u8(2).u64(*ticket).pair(*full).pixels(pixels),
            Tell::Facts {
                ticket,
                size,
                seconds,
            } => out.u8(3).u64(*ticket).pair(*size).f64(*seconds),
            Tell::Measured {
                ticket,
                size,
                seconds,
            } => out.u8(11).u64(*ticket).pair(*size).f64(*seconds),
            Tell::Document {
                ticket,
                pages,
                first,
            } => out.u8(4).u64(*ticket).u32(*pages).f32(*first),
            Tell::Shapes {
                ticket,
                from,
                shapes,
            } => {
                let out = out.u8(5).u64(*ticket).u32(*from);
                out.numbers(shapes.iter().map(|s| s.to_bits()))
            }
            Tell::Page {
                ticket,
                page,
                width,
                pixels,
            } => {
                let out = out.u8(6).u64(*ticket).u32(*page).u32(*width);
                out.pixels(pixels)
            }
            Tell::Frame { ticket, pixels } => out.u8(7).u64(*ticket).pixels(pixels),
            Tell::Playing {
                ticket,
                at,
                seconds,
                playing,
                video,
                graphics,
            } => {
                let out = out.u8(8).u64(*ticket).f64(*at).f64(*seconds);
                out.u8(*playing as u8).u8(*video as u8).u64(*graphics)
            }
            Tell::Failed { ticket, why, code } => {
                let (why, codec) = match why {
                    Why::Lacks(codec) => (LACKS, codec.number()),
                    _ => (WHYS.iter().position(|w| w == why).unwrap_or(0) as u8, 0),
                };
                out.u8(9).u64(*ticket).u8(why).u8(codec).u32(*code)
            }
            Tell::Mute { ticket, codec } => {
                let codec = codec.map_or(u8::MAX, Codec::number);
                out.u8(13).u64(*ticket).u8(codec)
            }
            Tell::Crashed(place, message) => out.u8(10).path(place).path(message),
            Tell::Detail { ticket, said } => {
                let out = out.u8(12).u64(*ticket).pair(said.size).f64(said.seconds);
                let out = out.u64(said.taken).u32(said.rate);
                out.path(&said.artist).path(&said.album).path(&said.title)
            }
        }
        .0
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut b = In(bytes);
        Some(match b.u8()? {
            0 => Tell::Ready,
            1 => Tell::Began(b.u64()?),
            2 => Tell::Picture {
                ticket: b.u64()?,
                full: b.pair()?,
                pixels: b.pixels()?,
            },
            3 => Tell::Facts {
                ticket: b.u64()?,
                size: b.pair()?,
                seconds: b.f64()?,
            },
            4 => Tell::Document {
                ticket: b.u64()?,
                pages: b.u32()?,
                first: b.f32()?,
            },
            5 => Tell::Shapes {
                ticket: b.u64()?,
                from: b.u32()?,
                shapes: b.numbers()?.into_iter().map(f32::from_bits).collect(),
            },
            6 => Tell::Page {
                ticket: b.u64()?,
                page: b.u32()?,
                width: b.u32()?,
                pixels: b.pixels()?,
            },
            7 => Tell::Frame {
                ticket: b.u64()?,
                pixels: b.pixels()?,
            },
            8 => Tell::Playing {
                ticket: b.u64()?,
                at: b.f64()?,
                seconds: b.f64()?,
                playing: b.flag()?,
                video: b.flag()?,
                graphics: b.u64()?,
            },
            9 => Tell::Failed {
                ticket: b.u64()?,
                why: match (b.u8()?, b.u8()?) {
                    (LACKS, codec) => Why::Lacks(Codec::numbered(codec)?),
                    (why, _) => *WHYS.get(why as usize)?,
                },
                code: b.u32()?,
            },
            10 => Tell::Crashed(b.path()?, b.path()?),
            11 => Tell::Measured {
                ticket: b.u64()?,
                size: b.pair()?,
                seconds: b.f64()?,
            },
            13 => Tell::Mute {
                ticket: b.u64()?,
                codec: match b.u8()? {
                    u8::MAX => None,
                    n => Some(Codec::numbered(n)?),
                },
            },
            12 => Tell::Detail {
                ticket: b.u64()?,
                said: Detail {
                    size: b.pair()?,
                    seconds: b.f64()?,
                    taken: b.u64()?,
                    rate: b.u32()?,
                    artist: b.path()?,
                    album: b.path()?,
                    title: b.path()?,
                },
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same<M: Message + PartialEq + std::fmt::Debug>(messages: Vec<M>) {
        let mut pipe = Vec::new();
        for m in &messages {
            m.send(&mut pipe).unwrap();
        }
        let mut read = &pipe[..];
        for m in &messages {
            assert_eq!(&M::receive(&mut read).unwrap(), m);
        }
        assert!(M::receive(&mut read).is_err());
        // Cut off or changed anywhere, a message is refused or means something else, no more.
        for m in &messages {
            let bytes = m.encode();
            for n in 0..bytes.len() {
                let _ = M::decode(&bytes[..n]);
                for new in [0, 1, 127, 255] {
                    let mut bad = bytes.clone();
                    bad[n] = new;
                    let _ = M::decode(&bad);
                }
            }
        }
    }

    #[test]
    fn the_menu() {
        let paths = vec![vec![67, 58, 92], vec![67, 0xD800]];
        let offer = Offer {
            number: 7,
            title: "Öffnen 😀".into(),
            verb: "x".into(),
            picture: Some(Pixels {
                width: 2,
                height: 1,
                bytes: vec![9; 8],
            }),
            ..Offer::default()
        };
        let line = Offer::default();
        let offers = vec![
            offer.clone(),
            line,
            Offer {
                menu: true,
                ..offer
            },
        ];
        same(vec![
            MenuAsk::Make {
                ticket: 7,
                paths,
                inside: true,
                more: false,
                x: -30,
                y: 40,
            },
            MenuAsk::Show {
                ticket: 8,
                x: -1500,
                y: 20,
            },
            MenuAsk::Inner { ticket: 9, menu: 3 },
            MenuAsk::Light(Some(false)),
            MenuAsk::Light(Some(true)),
            MenuAsk::Light(None),
            MenuAsk::Run {
                ticket: 9,
                entry: Pick::Number(70_000),
                x: -4,
                y: 5,
                shift: true,
                control: false,
            },
            MenuAsk::Run {
                ticket: 10,
                entry: Pick::Known(Known::Properties),
                x: 4,
                y: 5,
                shift: false,
                control: true,
            },
        ]);
        same(vec![
            MenuTell::Made(1, vec![Known::Share, Known::Properties], offers.clone()),
            MenuTell::Made(1, Vec::new(), Vec::new()),
            MenuTell::Inner(1, 2, offers.clone()),
            MenuTell::Learned(vec![97, 98], offers),
            MenuTell::LearnedAll,
            MenuTell::Failed(2),
            MenuTell::Own(3, Own::Delete, true),
            MenuTell::Runs(4),
            MenuTell::Closed(5),
            MenuTell::Crashed(vec![1, 2], vec![]),
        ]);
    }

    #[test]
    fn everything_arrives_as_it_was_sent() {
        let path: Vec<u16> = vec![67, 58, 92, 0xD800, 0x65E5];
        let ticket = u64::MAX - 5;
        same(vec![PhotoAsk {
            ticket,
            size: 256,
            path: path.clone(),
        }]);
        let small = Pixels {
            width: 2,
            height: 1,
            bytes: (0..8).collect(),
        };
        let tell = |picture| PhotoTell {
            ticket,
            made: true,
            picture,
        };
        same(vec![tell(None), tell(Some(small))]);
        same(vec![
            Ask::Picture {
                ticket,
                path: path.clone(),
                room: (400, 300),
            },
            Ask::Facts {
                ticket,
                path: path.clone(),
            },
            Ask::Measure {
                ticket,
                picture: true,
                path: path.clone(),
            },
            Ask::Cover {
                ticket,
                path: path.clone(),
                room: (96, 48),
            },
            Ask::Detail {
                ticket,
                picture: false,
                path: path.clone(),
            },
            Ask::Document {
                ticket,
                path: path.clone(),
            },
            Ask::Pages {
                ticket,
                width: 400,
                pages: vec![3, 4, 2],
            },
            Ask::Play {
                ticket,
                path: path.clone(),
                room: (1, 2),
                volume: 0.5,
                video: true,
            },
            Ask::Room(5, 6),
            Ask::Pause(true),
            Ask::Seek(12.5),
            Ask::Volume(0.25),
            Ask::Taken,
            Ask::Stop,
        ]);
        let pixels = Pixels {
            width: 2,
            height: 3,
            bytes: (0..24).collect(),
        };
        let mut tells = vec![
            Tell::Ready,
            Tell::Began(ticket),
            Tell::Picture {
                ticket,
                full: (4000, 3000),
                pixels: pixels.clone(),
            },
            Tell::Facts {
                ticket,
                size: (1920, 1080),
                seconds: 61.5,
            },
            Tell::Measured {
                ticket,
                size: (4000, 3000),
                seconds: 0.0,
            },
            Tell::Detail {
                ticket,
                said: Detail {
                    size: (1920, 1080),
                    seconds: 61.5,
                    taken: 1 << 57,
                    rate: 29_970,
                    artist: path.clone(),
                    album: vec![],
                    title: path.clone(),
                },
            },
            Tell::Document {
                ticket,
                pages: 7,
                first: 1.414,
            },
            Tell::Shapes {
                ticket,
                from: 1,
                shapes: vec![1.0, 0.7],
            },
            Tell::Page {
                ticket,
                page: 3,
                width: 400,
                pixels: pixels.clone(),
            },
            Tell::Frame { ticket, pixels },
            Tell::Playing {
                ticket,
                at: 1.5,
                seconds: 9.0,
                playing: true,
                video: false,
                graphics: 5 << 30,
            },
        ];
        tells.extend(WHYS.map(|why| Tell::Failed {
            ticket,
            why,
            code: 0xC00D4E84,
        }));
        tells.extend(CODECS.map(|c| Tell::Failed {
            ticket,
            why: Why::Lacks(c.0),
            code: 1,
        }));
        tells.extend(
            [None, Some(Codec::Ac3), Some(Codec::Mpeg2)].map(|codec| Tell::Mute { ticket, codec }),
        );
        tells.push(Tell::Crashed(vec![1, 2], vec![]));
        same(tells);
    }

    #[test]
    fn lies_are_refused() {
        let page = |width, height, bytes: usize| {
            let pixels = Pixels {
                width,
                height,
                bytes: vec![0; bytes],
            };
            Tell::decode(&Tell::Frame { ticket: 1, pixels }.encode())
        };
        assert!(page(10, 10, 400).is_some());
        assert!(page(10, 11, 400).is_none() && page(0, 10, 0).is_none());
        assert!(page(1 << 31, 1 << 31, 0).is_none() && page(100_000, 1, 400_000).is_none());
        let nan = Tell::Facts {
            ticket: 1,
            size: (1, 1),
            seconds: f64::NAN,
        };
        assert_eq!(Tell::decode(&nan.encode()), None);
        assert!(Tell::receive(&mut &[255u8; 100][..]).is_err());
        assert!(
            Ask::decode(&[3, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 255, 255, 255, 255]).is_none()
        );
    }
}
