//! These compress and extract real files, but only in new folders of their own below the folder for temporary files, or on the
//! small drive that `scripts/files.ps1` makes. Where 7-Zip is installed everything is tried with it and without it, and what one
//! makes is read by the other as well.

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::AtomicU32;

use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_OFFLINE;

use super::*;

/// A folder to play in. It goes at the end, also when a test fails.
struct Room(PathBuf);

impl Room {
    fn at(base: &Path) -> Room {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let n = LAST.fetch_add(1, Relaxed);
        let name = format!("file-explorer-archives-{}-{n}", std::process::id());
        let path = base.join(name);
        fs::create_dir(&path).expect("a new folder");
        Room(path)
    }

    fn new() -> Room {
        let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
        Room::at(Path::new(&short(&temporary)))
    }

    fn work(&self) -> Work {
        static LAST: AtomicU32 = AtomicU32::new(1);
        let name = talk::work_name(LAST.fetch_add(1, Relaxed) as u128);
        Work::new(&self.0.join(name)).expect("a working folder")
    }

    /// Writes files with these contents. Names that end with a slash are folders.
    fn put(&self, all: &[(&str, &[u8])]) {
        for (name, bytes) in all {
            let path = long(&self.0).join(name.replace('/', "\\"));
            if name.ends_with('/') {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(long(&self.0));
    }
}

/// With 7-Zip, if it is there, and without.
fn ways() -> Vec<bool> {
    let there = seven::find().is_some();
    // Without it there, half of this would silently not be tested.
    assert!(there || std::env::var_os("GITHUB_ACTIONS").is_none());
    if there {
        vec![true, false]
    } else {
        vec![false]
    }
}

fn way(by_seven: bool) -> Option<Seven> {
    by_seven.then(seven::find).flatten()
}

fn path16(path: &Path) -> Vec<u16> {
    wide(path.as_os_str())
}

/// What is in a folder: names with "/", contents, and when they were changed.
fn tree(folder: &Path) -> BTreeMap<String, (Option<Vec<u8>>, SystemTime)> {
    fn add(at: &Path, before: &str, all: &mut BTreeMap<String, (Option<Vec<u8>>, SystemTime)>) {
        for entry in fs::read_dir(at).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{before}{}", entry.file_name().to_str().unwrap());
            let m = entry.metadata().unwrap();
            if m.is_dir() {
                add(&entry.path(), &format!("{name}/"), all);
                all.insert(name + "/", (None, SystemTime::UNIX_EPOCH));
            } else {
                let bytes = fs::read(entry.path()).unwrap();
                all.insert(name, (Some(bytes), m.modified().unwrap()));
            }
        }
    }
    let mut all = BTreeMap::new();
    add(&long(folder), "", &mut all);
    all
}

fn names(folder: &Path) -> Vec<String> {
    tree(folder).into_keys().collect()
}

fn unpacked(work: &Work, archive: &Path, by_seven: bool) -> Result<(PathBuf, Count)> {
    match work.unpack(&[path16(archive)], way(by_seven))? {
        Say::Done {
            count,
            by_seven: used,
        } => {
            assert_eq!(used, by_seven);
            Ok((work.path.join(OUT).join("0"), count))
        }
        other => panic!("{other:?}"),
    }
}

/// An archive with any names at all, as somebody else could have made it.
fn crafted(kind: Kind, to: &Path, all: &[(&str, &'static [u8])]) {
    if kind == Kind::Tar {
        // The library refuses to write bad names, so they are put in by hand.
        let mut tar = tar::Builder::new(File::create_new(to).unwrap());
        for (name, bytes) in all {
            let mut head = tar::Header::new_gnu();
            head.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            head.set_mode(0o644);
            head.set_size(bytes.len() as u64);
            head.set_cksum();
            tar.append(&head, *bytes).unwrap();
        }
        tar.finish().unwrap();
        return;
    }
    let items: Vec<Item> = all
        .iter()
        .map(|(name, bytes)| Item {
            name: name.to_string(),
            folder: false,
            size: bytes.len() as u64,
            times: (134_000_000_000_000_000, 134_000_000_000_000_000),
        })
        .collect();
    let mut open = |i: usize| Ok(Box::new(all[i].1) as Box<dyn Read>);
    let mut pack = Pack {
        level: Level::Fastest,
        open: &mut open,
        told: &mut |_| Ok(()),
    };
    pack.write(kind, File::create_new(to).unwrap(), &items)
        .unwrap();
}

const NAMES: [&str; 17] = [
    "plain.txt",
    "perch\u{e9} \u{e8}.txt",
    "perche\u{301} e\u{300}.txt",
    "both \u{e8}.txt",
    "both e\u{300}.txt",
    "日本語.txt",
    "kana \u{30ac} \u{30ab}\u{3099}.txt",
    "ohm \u{2126} \u{212a}.txt",
    "Ελληνικά.txt",
    "smile \u{1f600}.txt",
    " spaces 'and' %more% [x] {y}.txt",
    "-minus @at.txt",
    "@list.txt",
    "no ending",
    ".dot",
    "two  spaces;semi,comma.txt",
    "e\u{300}/inside e\u{300}.txt",
];

#[test]
fn everything_comes_back_as_it_was() {
    let room = Room::new();
    let large: Vec<u8> = (0..700_000u32)
        .flat_map(|n| (n.wrapping_mul(2_654_435_761) >> 7).to_le_bytes())
        .collect();
    let deep = format!("{}/deep.txt", ["a folder with a long name"; 12].join("/"));
    let mut all: Vec<(&str, &[u8])> = NAMES.iter().map(|n| (*n, n.as_bytes())).collect();
    all.extend([
        ("empty.bin", &[][..]),
        ("large.bin", &large),
        ("empty folder/", &[]),
        ("more/empty folder/", &[]),
        (deep.as_str(), b"deep"),
    ]);
    let all: Vec<(String, &[u8])> = all
        .into_iter()
        .map(|(n, b)| (format!("from/{n}"), b))
        .collect();
    let all: Vec<(&str, &[u8])> = all.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    room.put(&all);
    let from = room.0.join("from");
    let before = tree(&from);
    // Everything in the folder by itself, as if it was selected there.
    let items: Vec<Vec<u16>> = fs::read_dir(&from)
        .unwrap()
        .map(|e| path16(&e.unwrap().path()))
        .collect();
    for by_seven in ways() {
        for kind in archive_kinds(by_seven) {
            for level in file_explorer::archive::LEVELS {
                let work = room.work();
                let title = format!("日本 {kind:?}{}", kind.ending());
                let said = work.pack(&items, kind, level, &title, way(by_seven));
                let Ok(Say::Done { count, .. }) = said else {
                    panic!("{by_seven} {kind:?}: {said:?}");
                };
                assert_eq!(count.files, 20, "{kind:?}");
                let archive = work.path.join(OUT).join(&title);
                for reader in ways() {
                    if kind == Kind::SevenZip && !reader {
                        continue;
                    }
                    let about = format!("made {by_seven}, read {reader}, {kind:?} {level:?}");
                    let other = room.work();
                    let (to, count) = unpacked(&other, &archive, reader).expect(&about);
                    assert_eq!((count.files, count.renamed), (20, 0), "{about}");
                    let after = tree(&to);
                    let (a, b): (Vec<_>, Vec<_>) =
                        (before.keys().collect(), after.keys().collect());
                    assert_eq!(a, b, "{about}");
                    for (name, (bytes, time)) in &before {
                        let (there, then) = &after[name];
                        assert!(bytes == there, "{about}: {name}");
                        let apart = then.duration_since(*time).unwrap_or_else(|e| e.duration());
                        assert!(apart <= Duration::from_secs(2), "{about}: {name} {apart:?}");
                    }
                    other.remove();
                }
                let path = work.path.clone();
                work.remove();
                assert!(!path.exists());
            }
        }
    }
    assert_eq!(tree(&from), before);
    assert_eq!(names(&room.0).len(), before.len() + 1, "nothing stays");
}

fn archive_kinds(by_seven: bool) -> Vec<Kind> {
    let all = file_explorer::archive::KINDS.into_iter();
    all.filter(|&k| by_seven || k != Kind::SevenZip).collect()
}

#[test]
fn items_from_several_folders_go_into_one_archive() {
    let room = Room::new();
    room.put(&[
        ("a/one.txt", b"1"),
        ("b/two/three.txt", b"3"),
        ("c/One.txt", b"x"),
    ]);
    let at = |p: &str| path16(&room.0.join(p));
    for by_seven in ways() {
        for kind in archive_kinds(by_seven) {
            let work = room.work();
            let title = format!("all{}", kind.ending());
            let items = [at(r"a\one.txt"), at(r"b\two")];
            work.pack(&items, kind, Level::Fastest, &title, way(by_seven))
                .unwrap();
            let archive = work.path.join(OUT).join(&title);
            let other = room.work();
            let reader = by_seven && kind == Kind::SevenZip;
            let (to, _) = unpacked(&other, &archive, reader).unwrap();
            assert_eq!(names(&to), ["one.txt", "two/", "two/three.txt"]);
            other.remove();
            // They would replace each other when it is extracted.
            let items = [at(r"a\one.txt"), at(r"c\One.txt")];
            let said = work.pack(&items, kind, Level::Fastest, "no", way(by_seven));
            assert!(matches!(said, Err(Fault::Twins(_))), "{said:?}");
            work.remove();
        }
    }
}

#[test]
fn links_are_left_out_and_counted() {
    let room = Room::new();
    room.put(&[
        ("from/a.txt", b"a"),
        ("from/only/", b""),
        ("else/secret.txt", b"s"),
    ]);
    let link = |at: &str| {
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([room.0.join(at), room.0.join("else")])
            .output();
        let there = room.0.join(at).symlink_metadata();
        made.is_ok() && there.is_ok_and(|m| m.file_type().is_symlink())
    };
    if !link(r"from\link") || !link(r"from\only\link") {
        // Wine cannot make them.
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none());
        return;
    }
    for by_seven in ways() {
        for kind in archive_kinds(by_seven) {
            let work = room.work();
            let title = format!("links{}", kind.ending());
            let from = [path16(&room.0.join("from"))];
            let said = work.pack(&from, kind, Level::Fastest, &title, way(by_seven));
            let Ok(Say::Done { count, .. }) = said else {
                panic!("{said:?}");
            };
            assert_eq!((count.files, count.links), (1, 2));
            let archive = work.path.join(OUT).join(&title);
            let other = room.work();
            let reader = by_seven && kind == Kind::SevenZip;
            let (to, _) = unpacked(&other, &archive, reader).unwrap();
            let there = names(&to);
            assert!(!there.iter().any(|n| n.contains("secret")), "{there:?}");
            assert!(there.contains(&"from/a.txt".into()), "{there:?}");
            other.remove();
            work.remove();
        }
    }
    assert_eq!(fs::read(room.0.join(r"else\secret.txt")).unwrap(), b"s");
}

#[test]
fn harmful_names_stay_in_the_folder() {
    let room = Room::new();
    let all: [(&str, &[u8]); 10] = [
        ("good.txt", b"0"),
        ("../../out.txt", b"1"),
        ("C:/drive.txt", b"3"),
        ("/root.txt", b"4"),
        ("Case.txt", b"5"),
        ("case.txt", b"6"),
        ("CON", b"7"),
        ("nul.txt", b"8"),
        ("dot.", b"9"),
        ("stream.txt:hidden", b"10"),
    ];
    for kind in [Kind::Zip, Kind::Tar] {
        let archive = room.0.join(format!("bad{}", kind.ending()));
        crafted(kind, &archive, &all);
        let mut results = Vec::new();
        for by_seven in ways() {
            let work = room.work();
            let (to, count) = unpacked(&work, &archive, by_seven).unwrap();
            let there = names(&to);
            assert!(
                count.outside >= 1,
                "{kind:?} {by_seven}: {count:?} {there:?}"
            );
            let contents = tree(&to).into_values().filter_map(|v| v.0);
            let mut contents: Vec<_> = contents.collect();
            contents.sort();
            // Both of the twins are there, and none has the other's content.
            assert!(contents.contains(&b"5".to_vec()) && contents.contains(&b"6".to_vec()));
            assert_eq!(contents.len() as u64, count.files);
            assert_eq!(count.files + count.outside, 10, "{there:?}");
            work.remove();
            results.push(there);
        }
        assert!(results.windows(2).all(|w| w[0] == w[1]), "{results:#?}");
        fs::remove_file(archive).unwrap();
    }
    // 7-Zip takes "\" for a letter if the archive was made on Linux, and we never do. Both stay in the folder.
    let archive = room.0.join("back.zip");
    crafted(
        Kind::Zip,
        &archive,
        &[(r"..\..\back.txt", b"2"), ("a.txt", b"a")],
    );
    for by_seven in ways() {
        let work = room.work();
        let (to, _) = unpacked(&work, &archive, by_seven).unwrap();
        assert!(names(&to).contains(&"a.txt".into()));
        work.remove();
    }
    assert_eq!(names(&room.0), ["back.zip"]);
}

#[test]
fn a_bad_archive_ends_with_a_reason() {
    let room = Room::new();
    let mut large = vec![0u8; 300_000];
    let mut n = 1u32;
    for b in &mut large {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *b = (n >> 24) as u8;
    }
    room.put(&[("from/a.bin", &large), ("from/b.txt", b"b")]);
    let from = [path16(&room.0.join("from"))];
    for by_seven in ways() {
        for kind in archive_kinds(by_seven) {
            let work = room.work();
            let title = format!("x{}", kind.ending());
            work.pack(&from, kind, Level::Fastest, &title, way(by_seven))
                .unwrap();
            let good = fs::read(work.path.join(OUT).join(&title)).unwrap();
            let bad = room.0.join(&title);
            let fault = |bytes: &[u8]| {
                fs::write(&bad, bytes).unwrap();
                let other = room.work();
                let said = unpacked(&other, &bad, by_seven).map(|_| ());
                // Not even half of it is handed over.
                assert!(names(&other.path.join(OUT)).is_empty(), "{kind:?}");
                other.remove();
                said
            };
            let about = format!("{kind:?} {by_seven}");
            assert_eq!(
                fault(&good[..good.len() / 2]),
                Err(Fault::Damaged),
                "{about}"
            );
            assert_eq!(
                fault(b"This is no archive at all."),
                Err(Fault::Damaged),
                "{about}"
            );
            // A TAR has no checksum of what is in it.
            if kind != Kind::Tar {
                let mut wrong = good.clone();
                wrong[150_000] ^= 0x55;
                assert_eq!(fault(&wrong), Err(Fault::Damaged), "{about}");
            }
            fs::remove_file(&bad).unwrap();
            work.remove();
        }
    }
    // Several at once: the good one is there, the other one is said.
    let (good, bad) = (room.0.join("good.zip"), room.0.join("bad.zip"));
    crafted(Kind::Zip, &good, &[("a.txt", b"a")]);
    fs::write(&bad, b"no").unwrap();
    for by_seven in ways() {
        let work = room.work();
        let both = [path16(&bad), path16(&good)];
        work.unpack(&both, way(by_seven)).unwrap();
        assert_eq!(names(&work.path.join(OUT)), ["1/", "1/a.txt"]);
        work.remove();
    }
}

#[test]
fn a_password_is_never_waited_for() {
    let Some(program) = seven::find().map(|s| s.program().to_path_buf()) else {
        return;
    };
    let room = Room::new();
    room.put(&[("secret.txt", b"nobody shall read this")]);
    for (name, how) in [("a.zip", "-tzip"), ("b.7z", "-t7z"), ("c.7z", "-mhe=on")] {
        let archive = room.0.join(name);
        let made = Command::new(&program)
            .args(["a", "-psesame", how])
            .arg(&archive)
            .arg(room.0.join("secret.txt"))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        for by_seven in [true, false] {
            let work = room.work();
            let began = Instant::now();
            let said = unpacked(&work, &archive, by_seven).map(|_| ());
            let expected = match by_seven || name.ends_with("zip") {
                true => Fault::Password,
                false => Fault::NeedsSeven,
            };
            assert_eq!(said, Err(expected), "{name} {by_seven}");
            assert!(began.elapsed() < Duration::from_secs(10));
            work.remove();
        }
    }
}

#[test]
fn the_mark_of_the_internet_is_handed_on() {
    let room = Room::new();
    let archive = room.0.join("from the internet.zip");
    crafted(
        Kind::Zip,
        &archive,
        &[("run.exe", b"MZ"), ("in/a.txt", b"a")],
    );
    let mark = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.zip\r\n";
    let read = |p: &Path| fs::read_to_string(beside(p, ZONE));
    if fs::write(beside(&archive, ZONE), mark).is_err() || read(&archive).is_err() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none());
        return;
    }
    if !names(&room.0).iter().all(|n| !n.contains(':')) {
        return; // Wine makes a second file of it.
    }
    for by_seven in ways() {
        let work = room.work();
        let (to, _) = unpacked(&work, &archive, by_seven).unwrap();
        for file in ["run.exe", r"in\a.txt"] {
            let said = read(&to.join(file)).unwrap();
            assert_eq!(said, "[ZoneTransfer]\r\nZoneId=3\r\n");
        }
        work.remove();
    }
}

#[test]
fn names_from_a_mac_and_absurd_sizes() {
    let room = Room::new();
    let archive = room.0.join("mac.zip");
    crafted(
        Kind::Zip,
        &archive,
        &[("perch\u{e9} 日本.txt", b"1"), ("b.txt", b"2")],
    );
    let good = fs::read(&archive).unwrap();
    let heads = |bytes: &[u8], sign: &[u8]| -> Vec<usize> {
        let all = bytes.windows(4).enumerate();
        all.filter(|w| w.1 == sign).map(|w| w.0).collect()
    };
    // Without the sign that the names are UTF-8, as a Mac leaves them.
    let mut mac = good.clone();
    for at in heads(&good, b"PK\x03\x04") {
        mac[at + 7] &= !8;
    }
    for at in heads(&good, b"PK\x01\x02") {
        mac[at + 9] &= !8;
    }
    assert_ne!(mac, good);
    fs::write(&archive, &mac).unwrap();
    for by_seven in ways() {
        let work = room.work();
        let (to, _) = unpacked(&work, &archive, by_seven).unwrap();
        assert_eq!(names(&to), ["b.txt", "perch\u{e9} 日本.txt"], "{by_seven}");
        work.remove();
    }
    // 4 GB each, it says in both places, and there are many of them.
    let many: Vec<String> = (0..20_000).map(|n| format!("{n}.txt")).collect();
    let many: Vec<(&str, &'static [u8])> = many.iter().map(|n| (n.as_str(), &b"1"[..])).collect();
    let bomb = room.0.join("bomb.zip");
    crafted(Kind::Zip, &bomb, &many);
    let mut bytes = fs::read(&bomb).unwrap();
    for at in heads(&bytes, b"PK\x01\x02") {
        bytes[at + 24..at + 28].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
    }
    for at in heads(&bytes, b"PK\x03\x04") {
        bytes[at + 22..at + 26].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
    }
    fs::write(&bomb, bytes).unwrap();
    for by_seven in ways() {
        let work = room.work();
        let said = unpacked(&work, &bomb, by_seven).map(|_| ());
        assert_eq!(said, Err(Fault::NoRoom), "{by_seven}");
        work.remove();
    }
}

#[test]
fn a_full_drive_is_said_and_left_clean() {
    // Only 100 MB, made by `scripts/files.ps1`.
    let Some(drive) = std::env::var_os("FILE_EXPLORER_TEST_DRIVE") else {
        return;
    };
    let room = Room::new();
    let file = File::create_new(room.0.join("zeros.bin")).unwrap();
    file.set_len(300 << 20).unwrap();
    drop(file);
    let zeros = [path16(&room.0.join("zeros.bin"))];
    let small = Room::at(Path::new(&drive));
    let before = free(&small.0).unwrap().0;
    for by_seven in ways() {
        let work = small.work();
        let said = work.pack(&zeros, Kind::Tar, Level::Fastest, "z.tar", way(by_seven));
        assert_eq!(said.map(|_| ()), Err(Fault::NoRoom), "tar {by_seven}");
        work.remove();
        // How large it is, is known before, or, with GZIP, only when it is full.
        let work = room.work();
        work.pack(&zeros, Kind::Zip, Level::Fastest, "z.zip", None)
            .unwrap();
        let gz = room.0.join("zeros.bin.gz");
        let mut out =
            flate2::write::GzEncoder::new(File::create(&gz).unwrap(), flate2::Compression::fast());
        io::copy(&mut File::open(room.0.join("zeros.bin")).unwrap(), &mut out).unwrap();
        out.finish().unwrap();
        for archive in [work.path.join(OUT).join("z.zip"), gz] {
            let other = small.work();
            let said = unpacked(&other, &archive, by_seven).map(|_| ());
            assert_eq!(said, Err(Fault::NoRoom), "{} {by_seven}", archive.display());
            let (left, all) = free(&small.0).unwrap();
            assert!(left >= kept_free(all), "only {left} is left");
            other.remove();
        }
        work.remove();
    }
    let after = free(&small.0).unwrap().0;
    assert!(before.abs_diff(after) < 2 << 20, "{before} {after}");
}

#[test]
fn what_is_only_online_is_not_opened() {
    let room = Room::new();
    room.put(&[("from/a.txt", b"a"), ("from/away.zip", b"PK")]);
    let away = room.0.join(r"from\away.zip");
    let path = HSTRING::from(away.as_os_str());
    // Windows lets anybody say so of a file.
    unsafe { SetFileAttributesW(&path, FILE_ATTRIBUTE_OFFLINE) }.unwrap();
    if !only_online(fs::metadata(&away).unwrap().file_attributes()) {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none());
        return;
    }
    for by_seven in ways() {
        let work = room.work();
        let from = [path16(&room.0.join("from"))];
        let said = work.pack(&from, Kind::Zip, Level::Fastest, "x.zip", way(by_seven));
        let expected = Fault::Online("from/away.zip".into());
        assert_eq!(said.map(|_| ()), Err(expected));
        let said = unpacked(&work, &away, by_seven).map(|_| ());
        assert_eq!(said, Err(Fault::Online("away.zip".into())));
        work.remove();
    }
}

#[test]
fn a_locked_file_is_named() {
    let room = Room::new();
    room.put(&[("from/a.txt", b"a"), ("from/busy.txt", b"b")]);
    let held = alone().open(room.0.join(r"from\busy.txt")).unwrap();
    let from = [path16(&room.0.join("from"))];
    for by_seven in ways() {
        let work = room.work();
        let said = work.pack(&from, Kind::Zip, Level::Fastest, "x.zip", way(by_seven));
        let expected = Fault::Unread("from/busy.txt".into(), 1);
        assert_eq!(said.map(|_| ()), Err(expected), "{by_seven}");
        work.remove();
    }
    drop(held);
}

#[test]
fn only_folders_that_are_ours_are_removed() {
    let room = Room::new();
    let work = room.work();
    let path = work.path.clone();
    fs::write(path.join(OUT).join("half.zip"), b"half").unwrap();
    // Somebody works in it.
    clean(&path);
    assert!(path.join(OUT).join("half.zip").exists());
    // That process was ended.
    drop(work.mark);
    clean(&path);
    assert!(!path.exists());

    // The same name, but not our mark, a mark of another folder, or none at all.
    let other = room.work();
    let mark = fs::read(other.path.join(talk::MARK));
    assert!(mark.is_err(), "nobody else reads it meanwhile");
    let copied = talk::mark(&name(&other.path), &number(&other.path));
    for (n, mark) in [Some("anything"), Some(copied.as_str()), None]
        .iter()
        .enumerate()
    {
        let strange = room.0.join(talk::work_name(1000 + n as u128));
        fs::create_dir(&strange).unwrap();
        fs::write(strange.join("precious.txt"), b"mine").unwrap();
        if let Some(mark) = mark {
            fs::write(strange.join(talk::MARK), mark).unwrap();
        }
        clean(&strange);
        assert_eq!(fs::read(strange.join("precious.txt")).unwrap(), b"mine");
    }
    // Any other name is not even looked at.
    let named = room.0.join("Documents");
    fs::create_dir(&named).unwrap();
    fs::write(
        named.join(talk::MARK),
        talk::mark("Documents", &number(&named)),
    )
    .unwrap();
    clean(&named);
    assert!(named.exists());
    other.remove();
    // One that is there already is never taken over.
    let again = room.0.join(talk::work_name(5000));
    fs::create_dir(&again).unwrap();
    assert!(Work::new(&again).is_err());
    assert!(again.exists());
}

/// Bytes that nothing can make smaller, as in a photo.
fn noise(length: usize, mut seed: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(length + 8);
    while out.len() < length {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.extend(seed.to_le_bytes());
    }
    out.truncate(length);
    out
}

#[test]
fn photos_are_stored_and_the_rest_is_made_smaller() {
    let room = Room::new();
    let photo = noise(20 << 20, 7);
    let text = b"the same again and again ".repeat(100_000);
    room.put(&[
        ("from/a.jpg", &photo),
        ("from/in/perch\u{e9} b.JPG", &photo),
        ("from/in/c.txt", &text),
        ("from/empty/", b""),
    ]);
    let before = tree(&room.0.join("from"));
    for by_seven in ways() {
        for kind in [Kind::Zip, Kind::SevenZip] {
            if kind == Kind::SevenZip && !by_seven {
                continue;
            }
            let work = room.work();
            let title = format!("x{}", kind.ending());
            let from = [path16(&room.0.join("from"))];
            work.pack(&from, kind, Level::Fastest, &title, way(by_seven))
                .unwrap();
            let archive = work.path.join(OUT).join(&title);
            let size = fs::metadata(&archive).unwrap().len();
            // The photos as they are, and next to nothing for the text.
            let photos = 2 * photo.len() as u64;
            assert!(size > photos && size < photos + (1 << 20), "{size}");
            for reader in ways().into_iter().filter(|r| *r || kind == Kind::Zip) {
                let other = room.work();
                let (to, _) = unpacked(&other, &archive, reader).unwrap();
                let after = tree(&to.join("from"));
                assert!(
                    after.keys().eq(before.keys()),
                    "{kind:?} {by_seven} {reader}"
                );
                let contents = |t: &BTreeMap<String, (Option<Vec<u8>>, SystemTime)>| {
                    t.values().map(|v| v.0.clone()).collect::<Vec<_>>()
                };
                assert!(contents(&after) == contents(&before));
                other.remove();
            }
            work.remove();
        }
    }
}

/// Tells how long compressing takes, and which part of it. Only when a commit message contains [look packing].
#[test]
#[ignore = "takes minutes and gigabytes"]
fn how_long_packing_takes() {
    let Some(program) = seven::find() else {
        panic!("this needs 7-Zip")
    };
    let room = Room::new();
    let folder = |name: &str| {
        let path = room.0.join(name);
        fs::create_dir(&path).unwrap();
        path
    };
    let photos = folder("photos");
    for n in 0..250 {
        fs::write(photos.join(format!("{n}.jpg")), noise(4 << 20, n + 1)).unwrap();
    }
    for n in 0..2 {
        fs::write(photos.join(format!("{n}.mp4")), noise(500 << 20, n + 900)).unwrap();
    }
    let programs = folder("programs");
    let mut bytes = 0;
    for entry in fs::read_dir(r"C:\Windows\System32").unwrap().flatten() {
        let size = entry.metadata().map_or(0, |m| m.len());
        let dll = entry.path().extension().is_some_and(|e| e == "dll");
        if dll && size > 0 && bytes < 1 << 30 {
            bytes += fs::copy(entry.path(), programs.join(entry.file_name())).unwrap_or(0);
        }
    }
    // One large file, which a ZIP cannot share among processors.
    let single = folder("single");
    let mut one = File::create(single.join("one.db")).unwrap();
    for entry in fs::read_dir(&programs).unwrap().flatten() {
        io::copy(&mut File::open(entry.path()).unwrap(), &mut one).unwrap();
    }
    drop(one);
    let mut lines = Vec::new();
    for (what, from) in [
        ("2 GB of photos and videos", &photos),
        ("1 GB of programs", &programs),
        ("one file of 1 GB", &single),
    ] {
        for kind in [Kind::Zip, Kind::SevenZip] {
            let mut all: BTreeMap<&str, Vec<f32>> = BTreeMap::new();
            for _ in 0..3 {
                let mut note = |name, since: Instant| {
                    all.entry(name)
                        .or_default()
                        .push(since.elapsed().as_secs_f32());
                };
                let work = room.work();
                let list = room.0.join("list.txt");
                let name = from.file_name().unwrap().to_str().unwrap();
                fs::write(&list, tell::list_file([name].into_iter())).unwrap();
                for (way, priority) in [("by hand", 0), ("by hand, below normal", 0x4000)] {
                    let to = room.0.join("by-hand");
                    let since = Instant::now();
                    let done = Command::new(program.program())
                        .args(tell::pack(kind, Level::Fastest, false, &short(&list)))
                        .arg(&to)
                        .current_dir(&room.0)
                        .creation_flags(priority | 0x0800_0000)
                        .output()
                        .unwrap();
                    assert!(done.status.success());
                    note(way, since);
                    let made = [to.with_extension("zip"), to.with_extension("7z"), to];
                    made.iter().for_each(|m| drop(fs::remove_file(m)));
                }
                let since = Instant::now();
                let mut found = Found::default();
                found.add(long(from), name.into(), &work.path).unwrap();
                note("ours: only looking for the files", since);
                let title = format!("x{}", kind.ending());
                let since = Instant::now();
                let items = [path16(from)];
                work.pack(&items, kind, Level::Fastest, &title, seven::find())
                    .unwrap();
                note("ours: all", since);
                let since = Instant::now();
                program.list(&work.path.join(OUT).join(&title)).unwrap();
                note("ours: only reading the list afterwards", since);
                work.remove();
                if kind == Kind::Zip {
                    let work = room.work();
                    let since = Instant::now();
                    work.pack(&items, kind, Level::Fastest, &title, None)
                        .unwrap();
                    note("ours: all, without 7-Zip", since);
                    work.remove();
                }
            }
            for (name, mut took) in all {
                took.sort_by(f32::total_cmp);
                lines.push(format!(
                    "{what}, {}, {name}: {:.1} s ({:.1} to {:.1})",
                    kind.ending(),
                    took[1],
                    took[0],
                    took[2]
                ));
            }
        }
    }
    println!("::notice title=Compressing::{}", lines.join("%0A"));
}
