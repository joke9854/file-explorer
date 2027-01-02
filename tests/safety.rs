//! Only one place in the program may change the files of the person: `src/win/files.rs`. This looks
//! through the source, so that nobody adds a second one without noticing. `src/win/archiver.rs` writes new files, but only
//! in a folder that it has made itself, and only with the calls that are listed here. The same goes for `src/win/installer.rs`,
//! which puts the program itself in its place and removes it.

use std::fs;
use std::path::{Path, PathBuf};

/// Whatever can create, change, move or delete files.
const CHANGES: [&str; 33] = [
    "fs::write",
    "fs::remove",
    "fs::rename",
    "fs::create",
    "fs::copy",
    "fs::hard_link",
    "fs::soft_link",
    "fs::set_permissions",
    "File::create",
    "File::options",
    "OpenOptions",
    "set_len",
    "set_times",
    "symlink_file",
    "symlink_dir",
    "DirBuilder",
    "DeleteFile",
    "MoveFile",
    "CopyFile",
    "ReplaceFile",
    "RemoveDirectory",
    "CreateDirectory",
    "SetFileAttributes",
    "SetFileInformationByHandle",
    "SetFileTime",
    "IFileOperation",
    "SHFileOperation",
    "SHEmptyRecycleBin",
    "InvokeCommand",
    "GENERIC_WRITE",
    "FILE_GENERIC_WRITE",
    "STGM_WRITE",
    // A shortcut.
    ".Save(",
];

/// All that `win/archiver.rs` does with files, line by line. Whoever changes this list has to look whether it still
/// stays in its folder. `path` is its own folder there or the place of a new file below it.
const WORK: &[&str] = &[
    "use std::fs::{self, File, OpenOptions};",
    "use std::os::windows::fs::{MetadataExt, OpenOptionsExt};",
    "SetFileAttributesW,",
    "fn alone() -> OpenOptions {",
    "let mut how = OpenOptions::new();",
    "fs::create_dir(&path).map_err(own::unwritten)?;",
    "unsafe { SetFileAttributesW(&hidden, FILE_ATTRIBUTE_HIDDEN) }",
    "fs::create_dir(path.join(OUT))?;",
    "let _ = fs::remove_file(path.join(talk::MARK));",
    "let _ = fs::remove_dir(&path);",
    "let emptied = fs::remove_dir_all(path.join(OUT));",
    "if emptied && (fs::remove_dir_all(path).is_ok() || !path.exists()) {",
    "let _ = fs::remove_dir(&path);",
    "fs::create_dir(self.to.join(path)).map_err(own::unwritten)",
    "let file = File::create_new(&path).map_err(own::unwritten)?;",
    "let _ = fs::write(beside(&path, ZONE), zone);",
    "fs::create_dir(&to).map_err(own::unwritten)?;",
    "let _ = fs::remove_dir_all(&to);",
    "let out = File::create_new(to).map_err(own::unwritten)?;",
    "fs::write(&list, text).map_err(own::unwritten)?;",
];

/// The same for `win/installer.rs`: only the fixed names in its `Places`, a folder only when it is empty, and nothing through a link.
/// The one other folder it makes is a new one for temporary files, with a name that nobody can know before.
const INSTALLS: &[&str] = &[
    "use std::os::windows::fs::{MetadataExt, OpenOptionsExt};",
    "There::File => fs::remove_file(path).map_err(|e| about(path, e)),",
    "let mut file = File::create_new(path)?;",
    "fs::create_dir(&places.programs).map_err(|e| about(&places.programs, e))?;",
    "fs::create_dir(&places.folder).map_err(|e| about(&places.folder, e))?;",
    "let _ = fs::remove_dir(&places.folder);",
    "fs::rename(&places.fresh, &places.program).map_err(|e| about(&places.program, e))?;",
    "file.Save(&HSTRING::from(places.shortcut.as_path()), true)",
    // Only to see whether another program has it open. Nothing is written.
    "match File::options().write(true).share_mode(0).open(path) {",
    "let _ = fs::remove_dir(&places.folder);",
    "let _ = fs::remove_dir(&places.kept);",
    "fs::create_dir(&folder).map_err(|e| about(&folder, e))?;",
];

fn sources(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, all);
        } else if path.extension().is_some_and(|e| e == "rs") {
            all.push(path);
        }
    }
}

/// The lines of a file that are neither comments nor tests.
fn code(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let end = text.find("#[cfg(test)]\nmod tests {");
    let text = &text[..end.unwrap_or(text.len())];
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|l| !l.starts_with("//"));
    lines.map(str::to_owned).collect()
}

#[test]
fn only_one_place_changes_files() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = Vec::new();
    sources(&src, &mut all);
    assert!(all.len() > 30, "the source was not found");
    let mut found_there = 0;
    let mut entries_run = 0;
    let mut in_work = Vec::new();
    let mut installs = Vec::new();
    for path in all {
        let name = path.strip_prefix(&src).unwrap().to_str().unwrap();
        let name = name.replace('\\', "/");
        // The tests of that place only work in folders of their own.
        if [
            "win/files/tests.rs",
            "win/files/tests/speed.rs",
            "win/archiver/tests.rs",
            "win/installer/tests.rs",
            "win/archiver/tests/packing.rs",
        ]
        .contains(&name.as_str())
        {
            continue;
        }
        for line in code(&path) {
            let changes = CHANGES.iter().any(|c| line.contains(c));
            match name.as_str() {
                "win/files.rs" => found_there += usize::from(changes),
                "win/archiver.rs" if changes => in_work.push(line.clone()),
                "win/installer.rs" if changes => installs.push(line.clone()),
                // The settings of the program itself, and the report of a measurement.
                "win/store.rs" => {}
                // What the person chose in the right-click menu, and only if it is none of our own entries.
                "win/menu/maker.rs" if line.starts_with("let _ = menu.from.InvokeCommand(") => {
                    entries_run += 1;
                }
                _ => assert!(!changes, "{name} may not change files: {line}"),
            }
            // And only the window may ask that place to do something.
            let asks = line.contains("files::ready");
            assert!(!asks || name == "win/works.rs", "{name}: {line}");
        }
    }
    assert!(found_there > 0, "this test no longer finds anything");
    // Everything there goes through `IFileOperation`, except emptying the Recycle Bin, a name that Windows only takes written out in full, and new files. None of
    // them replaces anything: the last number of the second is 0, and the third only makes what is not there. The mark of the internet is
    // the only thing in a file that is there already which is written or taken away, and whether it is hidden the only mark of it that changes.
    let files = code(&src.join("win/files.rs"));
    let direct = files
        .iter()
        .filter(|l| CHANGES.iter().any(|c| l.contains(c)));
    let direct: Vec<_> = direct.filter(|l| !l.contains("IFileOperation")).collect();
    assert_eq!(
        direct,
        [
            "use std::os::windows::fs::{MetadataExt, OpenOptionsExt};",
            // Emptying the Recycle Bin, after a question.
            "let result = bin::on_drive(|root| unsafe { SHEmptyRecycleBinW(owner, root, quietly) });",
            "unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }.map_err(|e| {",
            // `write_new`: only a file that was not there, and it goes again, by its handle, if it could not be finished.
            "let mut how = File::options();",
            "how.access_mode(FILE_GENERIC_WRITE.0 | DELETE.0);",
            // `open_mark`: the mark of the internet and no other part of a file, whose date stays.
            "let mut how = File::options();",
            "let _ = unsafe { SetFileTime(HANDLE(file.as_raw_handle()), None, None, Some(&same)) };",
            // `goes_when_closed`: deletes what is open.
            "let gone = FILE_DISPOSITION_INFO { DeleteFile: 1 };",
            "unsafe { SetFileInformationByHandle(handle, FileDispositionInfo, gone, size) }",
            // `put_mark`: the file itself is only read, and a mark only made where there is none.
            "let mut how = File::options();",
            "let mut part = match open_mark(&m.path, FILE_GENERIC_WRITE.0 | DELETE.0, true) {",
            // `mark_hidden`: nothing but the marks of a file or folder, whose dates and contents stay.
            "SetFileInformationByHandle(handle, FileBasicInfo, (&raw const new).cast(), size)",
        ]
    );
    let count = |what: &str| files.iter().filter(|l| l.contains(what)).count();
    assert_eq!(count("how.open(part(path))"), 1);
    // What is deleted that way is a new file that could not be finished, a mark that is taken off, and one that could not be finished.
    assert_eq!(count("goes_when_closed("), 1 + 3);
    let new = files.iter().filter(|l| l.contains(".create_new(true)"));
    assert_eq!(new.count(), 1, "a new file may not replace one");
    assert_eq!(in_work, WORK, "what it does with files has changed");
    assert_eq!(
        installs, INSTALLS,
        "what installing does with files has changed"
    );
    assert_eq!(entries_run, 1, "one place runs entries of the menu");
    // There, our own entries are sorted out right before.
    let maker = code(&src.join("win/menu/maker.rs")).join(" ");
    let (before, _) = maker.split_once("menu.from.InvokeCommand(").unwrap();
    let ours = "if let Some(own) = Own::of(&verb(&menu.from, offset), menu.folder) { return ";
    assert!(
        before.contains(ours),
        "our own entries must not be run by Windows"
    );
}

/// Only one place may see keys that are typed into other programs, and it can neither write nor send anything.
#[test]
fn only_one_place_sees_the_keys_of_other_programs() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = Vec::new();
    sources(&src, &mut all);
    let mut found = 0;
    for path in all {
        let there = path.ends_with("win/keys.rs");
        for line in code(&path) {
            let sees = ["WH_KEYBOARD_LL", "WH_JOURNAL", "RegisterRawInput"];
            let sees = sees.iter().any(|s| line.contains(s));
            assert!(!sees || there, "{}: {line}", path.display());
            found += usize::from(sees);
            let tells = [
                "fs::", "File", "store::", "print", "net::", "Command", "Reg",
            ];
            // The only thing that it registers is the key that stands for Win+E.
            let tells = tells
                .iter()
                .any(|t| line.replace("RegisterHotKey", "").contains(t));
            assert!(!there || !tells, "{line}");
        }
    }
    assert_eq!(found, 1);
    let watch = code(&src.join("win_key.rs"));
    assert!(!watch.iter().any(|l| l.starts_with("use ")));
}

/// Whatever can change the registry of Windows.
const REGISTRY: [&str; 10] = [
    "RegSet",
    "RegCreate",
    "RegDelete",
    "RegRename",
    "RegRestore",
    "RegReplace",
    "RegLoad",
    "RegCopy",
    "SHSetValue",
    "SHDelete",
];

/// Being used in place of Windows Explorer can be switched off exactly only if one place writes what that takes.
#[test]
fn only_one_place_changes_the_registry() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = Vec::new();
    sources(&src, &mut all);
    let mut found = 0;
    for path in all {
        let there = path.ends_with("win/in_place.rs");
        for line in code(&path) {
            let changes = REGISTRY.iter().any(|c| line.contains(c));
            assert!(!changes || there, "{}: {line}", path.display());
            found += usize::from(changes);
            // Only for this person, never for the whole PC.
            assert!(!there || !line.contains("LOCAL_MACHINE"), "{line}");
        }
    }
    assert!(found > 0, "this test no longer finds anything");
}

/// What looks like a sentence or a label belongs in `src/words.rs`, where it is in every language.
#[test]
fn texts_for_the_person_are_in_one_place() {
    // Measurements, notes about crashes, and names that Windows knows things by.
    const OTHERS: &[&str] = &[
        "Segoe ",
        "Performed DropEffect",
        "Logical Performed",
        "Preferred DropEffect",
        "Software",
        "Thumbnails that failed",
        "Gliding: ",
        "Moving: ",
        "Ctrl+",
        "Alt+",
        "Esc",
        "Italiano",
        "English",
        "FileExplorer",
        "Consolas",
        "OperationStatusWindow",
        "Temp",
        "LOCALAPPDATA",
        "SystemRoot",
        "NoRecentDocsHistory",
        "Start_TrackDocs",
        "PackagedCom",
        "AppxManifest",
        "GetDpiForMonitor",
        "CreateRandomAccessStream",
        "DropDescription",
        "DragSourceHelperFlags",
        "DragWindow",
        "System.Photo",
        "AccentPalette",
        "SystemDrive",
        "Web\\Wallpaper",
        "AppsUseLightTheme",
        "TaskbarCreated",
        "CometWaiting",
        "Local\\",
        "CurrentBuild",
        "Directory",
        "Drive",
        "Path",
        "Can't allocate",
        "Unsupported Method",
        "ZoneId=",
        "Programs",
        "Comet.lnk",
        "TaskDialogIndirect",
        "NtQueryInformationProcess",
        "NtQueryInformationFile",
        // How programs register new files.
        "ShellNew",
        "FileName",
        "Data",
        "Command",
        "Handler",
        "MenuText",
        "ItemName",
        "NullFile",
        // A format on the clipboard.
        "FileGroupDescriptorW",
    ];
    // The box with figures.
    const FIGURES: [&str; 8] = [
        "Version {}",
        "Last folder on screen",
        "Last archive: {by}",
        "Last folder counted",
        "Programs for the menu",
        "Pictures of the last folder",
        "Movement: {movement}",
        "Read for columns: {}",
    ];
    let mut all = Vec::new();
    sources(Path::new("src/win"), &mut all);
    let mut found = Vec::new();
    for path in all.iter().filter(|p| !p.ends_with("tests.rs")) {
        for line in code(path) {
            for text in line.split('"').skip(1).step_by(2) {
                // Names in capitals or with a capital inside are not ours.
                let mut start = text.chars();
                let label = match start.next() {
                    Some('“') => true,
                    Some(c) => {
                        c.is_uppercase()
                            && start.next().is_some_and(|c| c.is_lowercase() || c == ' ')
                    }
                    None => false,
                };
                let other = OTHERS.iter().chain(&FIGURES).any(|o| text.starts_with(o));
                if label && !other {
                    found.push(format!("{}: {text}", path.display()));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
