//! What the window and the process for archives say to each other. That process is another one of this program. It gets one
//! order, tells how far it is, and waits when it is done until the window has moved everything to its place. When the window
//! closes its end of the pipe, also because it is gone, it cleans up and ends.

use std::io::{self, Read, Write};

use super::take::Count;
use super::{Fault, KINDS, Kind, LEVELS, Level};

type Path = Vec<u16>;

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Pack {
        /// The new folder that it makes and may write to. Everything ends up in the folder `OUT` in it.
        work: Path,
        items: Vec<Path>,
        kind: Kind,
        level: Level,
        /// The name of the archive, with its ending.
        name: String,
        /// Whether 7-Zip may be used.
        seven: bool,
    },
    Unpack {
        work: Path,
        /// What is in the first one goes to the folder "0" in `OUT`, and so on.
        archives: Vec<Path>,
        seven: bool,
    },
    /// Removes what one that crashed has left.
    Clean { work: Path },
}

/// The folder in the working folder for what is meant for the person.
pub const OUT: &str = "out";

#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// Of so many bytes so many are done. The second is 0 if nobody knows.
    Going(u64, u64),
    /// This archive could not be taken out. The others go on.
    Bad(u32, Fault),
    /// Everything that worked lies in `OUT`. It waits now.
    Done {
        count: Count,
        by_seven: bool,
        /// When something was packed: how many bytes of how many were not made smaller, because they are already.
        stored: (u64, u64),
    },
    Failed(Fault),
    /// It crashed: the place in the code and the message.
    Crashed(String, String),
}

/// Longer than any path or list of names that makes sense.
const LONGEST: u32 = 64 << 20;

fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn put(to: &mut Vec<u8>, n: u64) {
    to.extend(n.to_le_bytes());
}

fn put_path(to: &mut Vec<u8>, path: &[u16]) {
    put(to, path.len() as u64);
    path.iter().for_each(|u| to.extend(u.to_le_bytes()));
}

fn put_paths(to: &mut Vec<u8>, all: &[Path]) {
    put(to, all.len() as u64);
    all.iter().for_each(|p| put_path(to, p));
}

fn put_text(to: &mut Vec<u8>, text: &str) {
    put(to, text.len() as u64);
    to.extend(text.as_bytes());
}

fn get(from: &mut impl Read) -> io::Result<u64> {
    let mut all = [0; 8];
    from.read_exact(&mut all)?;
    Ok(u64::from_le_bytes(all))
}

fn get_bytes(from: &mut impl Read, len: u64) -> io::Result<Vec<u8>> {
    if len > LONGEST as u64 {
        return Err(bad());
    }
    let mut all = Vec::new();
    // It grows with what really comes, whatever was announced.
    from.take(len).read_to_end(&mut all)?;
    if all.len() as u64 != len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(all)
}

fn get_path(from: &mut impl Read) -> io::Result<Path> {
    let len = get(from)?.checked_mul(2).ok_or_else(bad)?;
    let bytes = get_bytes(from, len)?;
    let (units, _) = bytes.as_chunks();
    Ok(units.iter().map(|u| u16::from_le_bytes(*u)).collect())
}

fn get_paths(from: &mut impl Read) -> io::Result<Vec<Path>> {
    let len = get(from)?;
    if len > LONGEST as u64 {
        return Err(bad());
    }
    (0..len).map(|_| get_path(from)).collect()
}

fn get_text(from: &mut impl Read) -> io::Result<String> {
    let len = get(from)?;
    String::from_utf8(get_bytes(from, len)?).map_err(|_| bad())
}

fn place<T: PartialEq>(all: &[T], one: &T) -> u64 {
    all.iter().position(|a| a == one).unwrap_or(0) as u64
}

fn placed<T: Copy>(all: &[T], n: u64) -> io::Result<T> {
    let one = usize::try_from(n).ok().and_then(|n| all.get(n));
    one.copied().ok_or_else(bad)
}

impl Order {
    pub fn work(&self) -> &Path {
        match self {
            Order::Pack { work, .. } | Order::Unpack { work, .. } | Order::Clean { work } => work,
        }
    }

    pub fn send(&self, to: &mut impl Write) -> io::Result<()> {
        let mut out = Vec::new();
        match self {
            Order::Pack {
                work,
                items,
                kind,
                level,
                name,
                seven,
            } => {
                put(&mut out, 0);
                put_path(&mut out, work);
                put_paths(&mut out, items);
                put(&mut out, place(&KINDS, kind));
                put(&mut out, place(&LEVELS, level));
                put_text(&mut out, name);
                put(&mut out, *seven as u64);
            }
            Order::Unpack {
                work,
                archives,
                seven,
            } => {
                put(&mut out, 1);
                put_path(&mut out, work);
                put_paths(&mut out, archives);
                put(&mut out, *seven as u64);
            }
            Order::Clean { work } => {
                put(&mut out, 2);
                put_path(&mut out, work);
            }
        }
        to.write_all(&out)?;
        to.flush()
    }

    pub fn receive(from: &mut impl Read) -> io::Result<Order> {
        let what = get(from)?;
        let work = get_path(from)?;
        Ok(match what {
            0 => Order::Pack {
                work,
                items: get_paths(from)?,
                kind: placed(&KINDS, get(from)?)?,
                level: placed(&LEVELS, get(from)?)?,
                name: get_text(from)?,
                seven: get(from)? == 1,
            },
            1 => Order::Unpack {
                work,
                archives: get_paths(from)?,
                seven: get(from)? == 1,
            },
            2 => Order::Clean { work },
            _ => return Err(bad()),
        })
    }
}

fn put_fault(out: &mut Vec<u8>, fault: &Fault) {
    let (number, text, more) = match fault {
        Fault::Damaged => (0, "", 0),
        Fault::Password => (1, "", 0),
        Fault::NoRoom => (2, "", 0),
        Fault::NeedsSeven => (3, "", 0),
        Fault::Unknown => (4, "", 0),
        Fault::Memory => (5, "", 0),
        Fault::Unread(name, more) => (6, name.as_str(), *more),
        Fault::Changed(name) => (7, name.as_str(), 0),
        Fault::Name(name) => (8, name.as_str(), 0),
        Fault::Twins(name) => (9, name.as_str(), 0),
        Fault::Denied => (10, "", 0),
        Fault::Empty => (11, "", 0),
        Fault::Stopped => (12, "", 0),
        Fault::Online(name) => (14, name.as_str(), 0),
        Fault::Other(why) => (13, why.as_str(), 0),
    };
    put(out, number);
    put_text(out, text);
    put(out, more);
}

fn get_fault(from: &mut impl Read) -> io::Result<Fault> {
    let (number, text, more) = (get(from)?, get_text(from)?, get(from)?);
    Ok(match number {
        0 => Fault::Damaged,
        1 => Fault::Password,
        2 => Fault::NoRoom,
        3 => Fault::NeedsSeven,
        4 => Fault::Unknown,
        5 => Fault::Memory,
        6 => Fault::Unread(text, more),
        7 => Fault::Changed(text),
        8 => Fault::Name(text),
        9 => Fault::Twins(text),
        10 => Fault::Denied,
        11 => Fault::Empty,
        12 => Fault::Stopped,
        13 => Fault::Other(text),
        14 => Fault::Online(text),
        _ => return Err(bad()),
    })
}

impl Say {
    pub fn send(&self, to: &mut impl Write) -> io::Result<()> {
        let mut out = Vec::new();
        match self {
            Say::Going(done, all) => [0, *done, *all].iter().for_each(|&n| put(&mut out, n)),
            Say::Bad(which, fault) => {
                put(&mut out, 1);
                put(&mut out, *which as u64);
                put_fault(&mut out, fault);
            }
            Say::Done {
                count: c,
                by_seven,
                stored,
            } => {
                let all = [c.files, c.folders, c.links, c.outside, c.renamed];
                put(&mut out, 2);
                all.iter().for_each(|&n| put(&mut out, n));
                put(&mut out, *by_seven as u64);
                put(&mut out, stored.0);
                put(&mut out, stored.1);
            }
            Say::Failed(fault) => {
                put(&mut out, 3);
                put_fault(&mut out, fault);
            }
            Say::Crashed(place, message) => {
                put(&mut out, 4);
                put_text(&mut out, place);
                put_text(&mut out, message);
            }
        }
        to.write_all(&out)?;
        to.flush()
    }

    pub fn receive(from: &mut impl Read) -> io::Result<Say> {
        Ok(match get(from)? {
            0 => Say::Going(get(from)?, get(from)?),
            1 => {
                let which = get(from)?.try_into().map_err(|_| bad())?;
                Say::Bad(which, get_fault(from)?)
            }
            2 => Say::Done {
                count: Count {
                    files: get(from)?,
                    folders: get(from)?,
                    links: get(from)?,
                    outside: get(from)?,
                    renamed: get(from)?,
                },
                by_seven: get(from)? == 1,
                stored: (get(from)?, get(from)?),
            },
            3 => Say::Failed(get_fault(from)?),
            4 => Say::Crashed(get_text(from)?, get_text(from)?),
            _ => return Err(bad()),
        })
    }
}

// The working folder --------------------------------------------------------

/// Its name begins like this, and then come 32 digits by chance.
const WORK: &str = ".comet-";
/// The file in it that says that it is ours. While it is in use, nobody else can open it.
pub const MARK: &str = "comet-unfinished.txt";

pub fn work_name(chance: u128) -> String {
    format!("{WORK}{chance:032x}")
}

/// Whether a folder can be one of ours at all.
pub fn is_work(name: &str) -> bool {
    let digits = name.strip_prefix(WORK).unwrap_or_default();
    digits.len() == 32
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What is in the mark: the name that the folder had when it was made, and its number on the drive. Both must still be right
/// before anything is removed. A copy of it, or one with another name, is no longer ours.
pub fn mark(name: &str, number: &str) -> String {
    format!(
        "Comet keeps unfinished files here while it compresses or extracts, and removes them itself.\r\n{name}\r\n{number}\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Path {
        s.encode_utf16().collect()
    }

    #[test]
    fn orders_and_answers_arrive_as_they_were() {
        let orders = [
            Order::Pack {
                work: w(r"C:\x\.comet-1"),
                items: vec![w(r"C:\x\è 日"), vec![0xD800, 0x41]],
                kind: Kind::SevenZip,
                level: Level::Smallest,
                name: "è 😀.7z".into(),
                seven: true,
            },
            Order::Unpack {
                work: w("w"),
                archives: vec![w("a"), w("b")],
                seven: false,
            },
            Order::Clean { work: w("w") },
        ];
        let mut bytes = Vec::new();
        orders.iter().for_each(|o| o.send(&mut bytes).unwrap());
        let mut from = &bytes[..];
        for order in &orders {
            assert_eq!(&Order::receive(&mut from).unwrap(), order);
        }
        assert!(Order::receive(&mut from).is_err());
        let count = Count {
            files: 1,
            folders: 2,
            links: 3,
            outside: 4,
            renamed: 5,
        };
        let mut says = vec![
            Say::Going(5, u64::MAX),
            Say::Done {
                count,
                by_seven: true,
                stored: (6, 7),
            },
        ];
        let name = || "è".to_owned();
        says.push(Say::Crashed(name(), name()));
        says.extend(
            [
                Fault::Damaged,
                Fault::Password,
                Fault::NoRoom,
                Fault::NeedsSeven,
                Fault::Unknown,
                Fault::Memory,
                Fault::Unread(name(), 3),
                Fault::Changed(name()),
                Fault::Name(name()),
                Fault::Twins(name()),
                Fault::Online(name()),
                Fault::Denied,
                Fault::Empty,
                Fault::Stopped,
                Fault::Other(name()),
            ]
            .into_iter()
            .flat_map(|f| [Say::Bad(7, f.clone()), Say::Failed(f)]),
        );
        let mut bytes = Vec::new();
        says.iter().for_each(|s| s.send(&mut bytes).unwrap());
        let mut from = &bytes[..];
        for say in &says {
            assert_eq!(&Say::receive(&mut from).unwrap(), say);
        }
    }

    #[test]
    fn nonsense_is_refused() {
        for bytes in [&[9; 40][..], &[0xFF; 200], &[1, 0, 0]] {
            assert!(Order::receive(&mut &bytes[..]).is_err());
            assert!(Say::receive(&mut &bytes[..]).is_err());
        }
    }

    #[test]
    fn only_our_names_are_ours() {
        assert!(is_work(&work_name(0)) && is_work(&work_name(u128::MAX)));
        for name in ["", ".comet-", ".comet-12", "comet", ".comet-zz", "Photos"] {
            assert!(!is_work(name));
        }
        assert!(!is_work(&(work_name(1) + "0")));
        assert!(!is_work(&work_name(u128::MAX).to_uppercase()));
    }
}
