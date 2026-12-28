//! ZIP and TAR without 7-Zip, with the crates `zip` and `tar`. Both only see streams.

use std::io::{self, BufReader, BufWriter, Read, Seek, Write};

use flate2::read::MultiGzDecoder;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::take::{Entry, Take};
use super::{Fault, Kind, Level, Result, Time, civil, to_unix};

/// Turns bytes that are not UTF-8 into letters as old programs on this PC wrote them.
pub type Letters<'a> = &'a dyn Fn(&[u8]) -> String;

fn letters(bytes: &[u8], old: Letters) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => old(bytes),
    }
}

// Reading -------------------------------------------------------------------

fn zip_fault(e: ZipError) -> Fault {
    match e {
        ZipError::Io(e) => super::take::damaged(e),
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) | ZipError::InvalidPassword => {
            Fault::Password
        }
        ZipError::UnsupportedArchive(_) | ZipError::CompressionMethodNotSupported(_) => {
            Fault::NeedsSeven
        }
        _ => Fault::Damaged,
    }
}

/// `total` is told how many bytes there will be.
pub fn unzip(
    from: impl Read + Seek,
    old: Letters,
    take: &mut Take,
    total: &mut dyn FnMut(u64),
) -> Result<()> {
    let mut archive = ZipArchive::new(BufReader::new(from)).map_err(zip_fault)?;
    let mut all = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index_data(i).map_err(zip_fault)?;
        let method = entry.compression();
        let ours = [CompressionMethod::Stored, CompressionMethod::Deflated].contains(&method);
        if entry.encrypted() {
            return Err(Fault::Password);
        }
        if !ours && !entry.is_dir() {
            return Err(Fault::NeedsSeven);
        }
        let time = entry.last_modified().map_or(Time::None, |t| {
            let date = [t.year() as u32, t.month() as u32, t.day() as u32];
            let time = [t.hour() as u32, t.minute() as u32, t.second() as u32];
            Time::local(date, time, 0)
        });
        all.push(Entry {
            path: letters(entry.name_raw(), old),
            folder: entry.is_dir(),
            link: entry.is_symlink(),
            size: Some(entry.size()),
            // The crate compares it itself.
            crc: None,
            time,
            locked: false,
        });
    }
    total(take.check(&all)?);
    for (i, entry) in all.iter().enumerate() {
        if entry.folder || entry.link {
            take.one(
                &Entry {
                    size: Some(0),
                    ..entry.clone()
                },
                &mut io::empty(),
            )?;
            continue;
        }
        let mut file = archive.by_index(i).map_err(zip_fault)?;
        take.one(entry, &mut file)?;
        // Only at its end the checksum is compared. More than was announced is a lie.
        if super::take::read(&mut file, &mut [0])? != 0 {
            return Err(Fault::Damaged);
        }
    }
    Ok(())
}

/// A TAR as it comes, whatever it was packed in. Its list is only known at the end.
pub fn untar(from: impl Read, old: Letters, take: &mut Take) -> Result<()> {
    let mut archive = tar::Archive::new(from);
    let mut some = false;
    for entry in archive.entries().map_err(super::take::damaged)? {
        let mut entry = entry.map_err(super::take::damaged)?;
        let kind = entry.header().entry_type();
        // Only tells something about the others.
        if kind.is_pax_global_extensions() {
            continue;
        }
        let ordinary = kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse();
        let time = entry
            .header()
            .mtime()
            .ok()
            .and_then(|t| i64::try_from(t).ok());
        let path = letters(&entry.path_bytes(), old);
        // Before there was a mark for folders, their names ended like this.
        let folder = kind.is_dir() || ordinary && path.ends_with('/');
        let one = Entry {
            path,
            folder,
            link: !folder && !ordinary,
            size: Some(if ordinary { entry.size() } else { 0 }),
            crc: None,
            time: time.map_or(Time::None, Time::unix),
            locked: false,
        };
        some = true;
        take.one(&one, &mut entry)?;
    }
    some.then_some(()).ok_or(Fault::Empty)
}

/// What is in a GZ file.
pub fn gunzip<'a>(from: impl Read + 'a) -> impl Read + 'a {
    MultiGzDecoder::new(BufReader::new(from))
}

// Writing -------------------------------------------------------------------

/// Something to put into an archive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Its path in the archive, with `/` between the names.
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// The same moment twice: by the clock on the wall, and in the world.
    pub times: (u64, u64),
}

/// Whether a ZIP keeps it as large as it is.
pub fn only_stores(level: Level, item: &Item) -> bool {
    level != Level::Smallest && !item.folder && super::is_small(&item.name)
}

/// `open` gives the contents of the item with this number. `told` hears how many bytes are done.
pub struct Pack<'a> {
    pub level: Level,
    pub open: &'a mut dyn FnMut(usize) -> Result<Box<dyn Read>>,
    pub told: &'a mut dyn FnMut(u64) -> Result<()>,
}

/// What went wrong while reading must not be taken for what goes wrong while writing, so it is kept here.
struct Exact<'a, 'b> {
    from: Box<dyn Read>,
    left: u64,
    done: &'a mut u64,
    told: &'a mut (dyn FnMut(u64) -> Result<()> + 'b),
    fault: &'a mut Option<Fault>,
    name: &'a str,
}

impl Read for Exact<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = buffer.len().min(self.left.try_into().unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let result = match self.from.read(&mut buffer[..most]) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
            Err(_) => Err(Fault::Unread(self.name.into(), 1)),
            // It has become shorter since the list was made.
            Ok(0) => Err(Fault::Changed(self.name.into())),
            Ok(n) => {
                self.left -= n as u64;
                *self.done += n as u64;
                (self.told)(*self.done).map(|()| n)
            }
        };
        result.map_err(|fault| {
            *self.fault = Some(fault);
            io::Error::other("stopped")
        })
    }
}

/// What the drive says when writing fails. `denied` and `full` are known by their numbers elsewhere.
pub fn unwritten(e: io::Error) -> Fault {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge => {
            Fault::NoRoom
        }
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Fault::Denied,
        io::ErrorKind::OutOfMemory => Fault::Memory,
        _ => Fault::Other(e.to_string()),
    }
}

impl Pack<'_> {
    pub fn write(&mut self, kind: Kind, to: impl Write + Seek, all: &[Item]) -> Result<()> {
        match kind {
            Kind::Zip => self.zip(to, all),
            Kind::Tar => self.tar(to, all),
            Kind::SevenZip => Err(Fault::NeedsSeven),
        }
    }

    fn zip(&mut self, to: impl Write + Seek, all: &[Item]) -> Result<()> {
        let wrong = |e: ZipError| match e {
            ZipError::Io(e) => unwritten(e),
            other => Fault::Other(other.to_string()),
        };
        let mut out = ZipWriter::new(BufWriter::with_capacity(256 << 10, to));
        let level = match self.level {
            Level::Fastest => 1,
            Level::Normal => 6,
            Level::Smallest => 9,
        };
        let mut done = 0;
        for (i, item) in all.iter().enumerate() {
            let how = SimpleFileOptions::default()
                .last_modified_time(dos_time(item.times.0))
                // Also for one that turns out larger when it is made "smaller".
                .large_file(item.size >= 0xF000_0000);
            if item.folder {
                out.add_directory(item.name.as_str(), how).map_err(wrong)?;
                continue;
            }
            let how = match only_stores(self.level, item) {
                true => how.compression_method(CompressionMethod::Stored),
                false => how
                    .compression_method(CompressionMethod::Deflated)
                    .compression_level(Some(level)),
            };
            let from = (self.open)(i)?;
            out.start_file(item.name.as_str(), how).map_err(wrong)?;
            let mut fault = None;
            let mut from = BufReader::with_capacity(
                256 << 10,
                Exact {
                    from,
                    left: item.size,
                    done: &mut done,
                    told: &mut *self.told,
                    fault: &mut fault,
                    name: &item.name,
                },
            );
            let copied = io::copy(&mut from, &mut out);
            drop(from);
            match (fault, copied) {
                (Some(fault), _) => return Err(fault),
                (None, copied) => copied.map_err(unwritten)?,
            };
        }
        out.finish().map_err(wrong)?.flush().map_err(unwritten)
    }

    fn tar(&mut self, to: impl Write, all: &[Item]) -> Result<()> {
        let mut out = tar::Builder::new(BufWriter::with_capacity(256 << 10, to));
        let mut done = 0;
        for (i, item) in all.iter().enumerate() {
            let mut header = tar::Header::new_gnu();
            header.set_mtime(to_unix(item.times.1).max(0) as u64);
            header.set_uid(0);
            header.set_gid(0);
            if item.folder {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o755);
                header.set_size(0);
                let name = format!("{}/", item.name);
                let added = out.append_data(&mut header, name, io::empty());
                added.map_err(unwritten)?;
                continue;
            }
            header.set_entry_type(tar::EntryType::Regular);
            header.set_mode(0o644);
            header.set_size(item.size);
            let mut fault = None;
            let from = Exact {
                from: (self.open)(i)?,
                left: item.size,
                done: &mut done,
                told: &mut *self.told,
                fault: &mut fault,
                name: &item.name,
            };
            // It copies in small steps by itself, and each of them would be one request to the drive.
            let from = BufReader::with_capacity(256 << 10, from);
            let copied = out.append_data(&mut header, &item.name, from);
            match (fault, copied) {
                (Some(fault), _) => return Err(fault),
                (None, copied) => copied.map_err(unwritten)?,
            }
        }
        let mut out = out.into_inner().map_err(unwritten)?;
        out.flush().map_err(unwritten)
    }
}

/// ZIP knows the years 1980 to 2107. Others become the nearest one.
fn dos_time(ticks: u64) -> DateTime {
    let [y, m, d, h, min, s] = civil(ticks);
    let first = || DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0);
    let last = || DateTime::from_date_and_time(2107, 12, 31, 23, 59, 58);
    let time = match y {
        ..1980 => first(),
        1980..=2107 => {
            let [m, d, h, min, s] = [m, d, h, min, s].map(|n| n as u8);
            DateTime::from_date_and_time(y as u16, m, d, h, min, s)
        }
        _ => last(),
    };
    time.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::super::take::tests::{Kept, take};
    use super::*;

    const NAMES: [&str; 12] = [
        "plain.txt",
        "perch\u{e9} \u{e8}.txt",
        "perche\u{301} e\u{300}.txt",
        "both \u{e8}.txt",
        "both e\u{300}.txt",
        "日本語.txt",
        "kana \u{30ac} \u{30ab}\u{3099}.txt",
        "ohm \u{2126} \u{212a}.txt",
        "smile \u{1f600}.txt",
        " spaces 'and' %more% [x] {y}.txt",
        "-minus @at.txt",
        "e\u{300}/inside e\u{300}.txt",
    ];

    fn local(date: [u32; 3], time: [u32; 3]) -> u64 {
        match Time::local(date, time, 0) {
            Time::Local(t) => t,
            _ => panic!(),
        }
    }

    fn old(bytes: &[u8]) -> String {
        bytes.iter().map(|&b| b as char).collect()
    }

    fn pack(kind: Kind, all: &[Item], content: &[&'static [u8]]) -> Result<Vec<u8>> {
        let mut out = Cursor::new(Vec::new());
        let mut open = |i: usize| Ok(Box::new(content[i % content.len()]) as Box<dyn Read>);
        let mut pack = Pack {
            level: Level::Fastest,
            open: &mut open,
            told: &mut |_| Ok(()),
        };
        pack.write(kind, &mut out, all)?;
        Ok(out.into_inner())
    }

    fn unpack(
        kind: Kind,
        bytes: &[u8],
        kept: &mut Kept,
    ) -> (Result<()>, super::super::take::Count) {
        take(kept, |t| match kind {
            Kind::Zip => unzip(Cursor::new(bytes), &old, t, &mut |_| {}),
            _ => untar(bytes, &old, t),
        })
    }

    fn some() -> Vec<Item> {
        let time = local([2026, 7, 14], [9, 8, 6]);
        let mut all: Vec<Item> = NAMES
            .iter()
            .map(|name| Item {
                name: name.to_string(),
                folder: false,
                size: 5,
                times: (time, time),
            })
            .collect();
        all.push(Item {
            name: "empty 日".into(),
            folder: true,
            ..all[0].clone()
        });
        all.push(Item {
            name: "deep/".repeat(80) + "end.txt",
            ..all[0].clone()
        });
        all
    }

    #[test]
    fn there_and_back() {
        for kind in [Kind::Zip, Kind::Tar] {
            let all = some();
            let bytes = pack(kind, &all, &[b"hello"]).unwrap();
            let mut kept = Kept::default();
            let (result, count) = unpack(kind, &bytes, &mut kept);
            assert_eq!(result, Ok(()), "{kind:?}");
            assert_eq!((count.renamed, count.outside, count.links), (0, 0, 0));
            let files: Vec<_> = kept.files.iter().map(|f| f.0.replace('\\', "/")).collect();
            let wanted: Vec<_> = all.iter().filter(|i| !i.folder).map(|i| &i.name).collect();
            assert_eq!(files.iter().collect::<Vec<_>>(), wanted);
            assert!(kept.folders.contains(&"empty 日".to_owned()));
            assert!(kept.files.iter().all(|f| f.1 == b"hello"));
            let wanted = match kind {
                Kind::Zip => Time::Local(all[0].times.0),
                _ => Time::World(all[0].times.1),
            };
            assert_eq!(kept.files[0].2, wanted);
        }
    }

    #[test]
    fn damage_is_noticed() {
        // It cannot be made smaller, so every byte of it counts.
        static NOISE: [u8; 4096] = {
            let (mut all, mut x, mut i) = ([0; 4096], 1_u32, 0);
            while i < 4096 {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                all[i] = (x >> 24) as u8;
                i += 1;
            }
            all
        };
        let item = Item {
            name: "noise".into(),
            size: 4096,
            ..Item::default()
        };
        let bytes = pack(Kind::Zip, std::slice::from_ref(&item), &[&NOISE]).unwrap();
        let mut bad = bytes.clone();
        bad[2000] ^= 0x10;
        assert!(unpack(Kind::Zip, &bytes, &mut Kept::default()).0.is_ok());
        let result = unpack(Kind::Zip, &bad, &mut Kept::default()).0;
        assert_eq!(result, Err(Fault::Damaged));
        for kind in [Kind::Zip, Kind::Tar] {
            let bytes = pack(kind, std::slice::from_ref(&item), &[&NOISE]).unwrap();
            let result = unpack(kind, &bytes[..2500], &mut Kept::default()).0;
            assert_eq!(result, Err(Fault::Damaged), "{kind:?}");
            let nothing = unpack(kind, b"no archive at all", &mut Kept::default()).0;
            assert!(nothing.is_err());
        }
    }

    #[test]
    fn a_file_that_changes_meanwhile() {
        let item = |size| Item {
            name: "log".into(),
            size,
            ..Item::default()
        };
        for kind in [Kind::Zip, Kind::Tar] {
            let shorter = pack(kind, &[item(6)], &[b"hello"]);
            assert_eq!(shorter, Err(Fault::Changed("log".into())), "{kind:?}");
            // Of one that has grown it takes what was there at the start.
            let bytes = pack(kind, &[item(3)], &[b"hello"]).unwrap();
            let mut kept = Kept::default();
            assert!(unpack(kind, &bytes, &mut kept).0.is_ok());
            assert_eq!(kept.files[0].1, b"hel");
        }
    }

    #[test]
    fn stopping_and_a_full_drive() {
        let item = Item {
            name: "a".into(),
            size: 5,
            ..Item::default()
        };
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl Seek for Full {
            fn seek(&mut self, _: io::SeekFrom) -> io::Result<u64> {
                Ok(0)
            }
        }
        for kind in [Kind::Zip, Kind::Tar] {
            let mut open = |_| Ok(Box::new(&b"hello"[..]) as Box<dyn Read>);
            let mut pack = Pack {
                level: Level::Normal,
                open: &mut open,
                told: &mut |_| Err(Fault::Stopped),
            };
            let result = pack.write(kind, Cursor::new(Vec::new()), std::slice::from_ref(&item));
            assert_eq!(result, Err(Fault::Stopped));
            let mut go_on = |_| Ok(());
            pack.told = &mut go_on;
            assert_eq!(
                pack.write(kind, Full, std::slice::from_ref(&item)),
                Err(Fault::NoRoom)
            );
            let mut closed = |_| Err(Fault::Unread("a".into(), 1));
            pack.open = &mut closed;
            let result = pack.write(kind, Cursor::new(Vec::new()), std::slice::from_ref(&item));
            assert_eq!(result, Err(Fault::Unread("a".into(), 1)));
        }
    }

    #[test]
    fn links_in_a_tar_are_left_out() {
        let mut out = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        out.append_link(&mut header, "link", "/etc").unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_size(2);
        out.append_data(&mut header, "link/x", &b"hi"[..]).unwrap();
        let bytes = out.into_inner().unwrap();
        let mut kept = Kept::default();
        let (result, count) = unpack(Kind::Tar, &bytes, &mut kept);
        assert_eq!((result, count.links, count.files), (Ok(()), 1, 1));
        assert_eq!(kept.files[0].0, r"link\x");
    }

    #[test]
    fn a_small_archive_with_huge_contents_is_refused_before_it_starts() {
        let item = Item {
            name: "zeros".into(),
            size: 50 << 20,
            ..Item::default()
        };
        let mut out = Cursor::new(Vec::new());
        let mut open = |_| Ok(Box::new(io::repeat(0)) as Box<dyn Read>);
        let mut pack = Pack {
            level: Level::Fastest,
            open: &mut open,
            told: &mut |_| Ok(()),
        };
        pack.write(Kind::Zip, &mut out, &[item]).unwrap();
        let bytes = out.into_inner();
        assert!(bytes.len() < 1 << 20);
        let mut kept = Kept {
            free: Some(10 << 20),
            ..Kept::default()
        };
        assert_eq!(unpack(Kind::Zip, &bytes, &mut kept).0, Err(Fault::NoRoom));
        assert!(kept.files.is_empty() && kept.folders.is_empty());
    }
}
