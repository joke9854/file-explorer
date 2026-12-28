//! Tells how long compressing takes, and which part of it. Only when a commit message contains [packing]. `scripts/packing.ps1` also puts
//! this file into an older version and takes turns with it, so it may only use what both have.

use std::os::windows::process::CommandExt;

use super::*;

/// Bytes that nothing can make smaller, as in a photo.
fn photo(length: usize, mut seed: u64) -> Vec<u8> {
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

fn photos(folder: &Path, bytes: usize) {
    fs::create_dir_all(folder).unwrap();
    for n in 0..bytes / (8 << 20) {
        let ending = if n % 2 == 0 { "jpg" } else { "mp4" };
        let file = folder.join(format!("{n}.{ending}"));
        fs::write(file, photo(8 << 20, n as u64 + 1)).unwrap();
    }
}

/// What does get smaller: the libraries of Windows, up to so many bytes.
fn programs(folder: &Path, most: u64) {
    fs::create_dir_all(folder).unwrap();
    let mut bytes = 0;
    for entry in fs::read_dir(r"C:\Windows\System32").unwrap().flatten() {
        let size = entry.metadata().map_or(0, |m| m.len());
        let dll = entry.path().extension().is_some_and(|e| e == "dll");
        if dll && size > 0 && bytes < most {
            bytes += fs::copy(entry.path(), folder.join(entry.file_name())).unwrap_or(0);
        }
    }
}

/// 7-Zip as somebody would start it, in the folder that everything lies in.
fn by_hand(seven: &Path, folder: &Path, words: &[&str], archive: &Path, what: &str) {
    let done = Command::new(seven)
        .args(["a", "-y"])
        .args(words)
        .args([archive.as_os_str(), OsStr::new(what)])
        .current_dir(folder)
        // Without a window.
        .creation_flags(0x0800_0000)
        .output()
        .unwrap();
    assert!(done.status.success(), "{what} {words:?}");
}

#[test]
#[ignore = "takes minutes and gigabytes"]
fn how_long_packing_takes() {
    let who = std::env::var("PACKING").unwrap_or_default();
    let seven = seven::find().expect("7-Zip");
    let room = Room::new();
    photos(&room.0.join("photos"), 2 << 30);
    programs(&room.0.join("programs"), 1 << 30);
    photos(&room.0.join(r"mixed\photos"), 1 << 30);
    programs(&room.0.join(r"mixed\programs"), 1 << 30);
    for round in 0..2 {
        for from in ["photos", "programs", "mixed"] {
            for (kind, fast, stored) in [
                (
                    Kind::Zip,
                    ["-tzip", "-mcu=on", "-mx=1"],
                    ["-tzip", "-mcu=on", "-mx=0"],
                ),
                (
                    Kind::SevenZip,
                    ["-t7z", "-mx=1", "-bd"],
                    ["-t7z", "-mx=0", "-bd"],
                ),
            ] {
                let title = format!("x{}", kind.ending());
                let say = |what: &str, since: Instant, size: u64| {
                    let (took, mb) = (since.elapsed().as_secs_f32(), size >> 20);
                    println!(
                        "PACKING|{from} {}|{who} {what}|{took:.2}|{mb}",
                        kind.ending()
                    );
                };
                let size = |path: &Path| fs::metadata(path).unwrap().len();
                let path = room.0.join(from);
                let work = room.work();
                let archive = work.path.join(OUT).join(&title);
                let since = Instant::now();
                work.pack(
                    &[path16(&path)],
                    kind,
                    Level::Fastest,
                    &title,
                    seven::find(),
                )
                .unwrap();
                say("all", since, size(&archive));
                let since = Instant::now();
                seven.list(&archive).unwrap();
                say("only the list afterwards", since, 0);
                let since = Instant::now();
                let mut found = Found::default();
                found.add(long(&path), from.into(), &work.path).unwrap();
                say("only the walk before", since, 0);
                work.remove();
                if who != "now" {
                    continue;
                }
                let hand = room.0.join(format!("hand{round}{}", kind.ending()));
                let since = Instant::now();
                by_hand(seven.program(), &room.0, &fast, &hand, from);
                say("by hand", since, size(&hand));
                fs::remove_file(&hand).unwrap();
                if from == "mixed" {
                    let since = Instant::now();
                    by_hand(seven.program(), &room.0, &fast, &hand, r"mixed\programs");
                    say("only the first run", since, size(&hand));
                    let since = Instant::now();
                    by_hand(seven.program(), &room.0, &stored, &hand, r"mixed\photos");
                    say("only the second run", since, size(&hand));
                    fs::remove_file(&hand).unwrap();
                }
            }
        }
    }
}
