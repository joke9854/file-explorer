//! Installing the program for one person, and removing it again: what is said about it in the registry, and which file does what.
//! `win/` does it to the real Windows.
//!
//! The file that installs is the same program under another name, so what is installed is exactly what was tested.

use crate::in_place::{self, Program, Registry, Switches, Value};

/// Where Windows looks for the list of installed programs of this person.
pub const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Comet";

/// How the program is told to remove itself.
pub const REMOVE: &str = "--remove";

const FOLDER: &str = "InstallLocation";
const VERSION: &str = "DisplayVersion";

/// Whether a program with this name is there to install. A browser may have put a number behind it.
pub fn is_setup(file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    let rest = name.strip_prefix("comet-setup");
    let rest = rest.and_then(|r| r.strip_suffix(".exe"));
    rest.is_some_and(|r| !r.contains(|c: char| c.is_alphabetic()))
}

/// The first word after the program on a command line.
pub fn first_word(command_line: &str) -> &str {
    let line = command_line.trim_start();
    let rest = match line.strip_prefix('"') {
        Some(line) => line.split_once('"').map_or("", |(_, rest)| rest),
        None => line.split_once(char::is_whitespace).map_or("", |(_, r)| r),
    };
    rest.split_whitespace().next().unwrap_or_default()
}

/// What is installed already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub folder: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    New,
    Newer,
    /// The same version once more, which repairs it.
    Again,
    Older,
}

/// The numbers of a version. Whatever is no number counts as the oldest.
fn numbers(version: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (to, part) in out.iter_mut().zip(version.split('.')) {
        *to = part.parse().unwrap_or(0);
    }
    out
}

pub fn kind(there: Option<&Installed>, version: &str) -> Kind {
    match there.map(|t| numbers(version).cmp(&numbers(&t.version))) {
        None => Kind::New,
        Some(std::cmp::Ordering::Greater) => Kind::Newer,
        Some(std::cmp::Ordering::Equal) => Kind::Again,
        Some(std::cmp::Ordering::Less) => Kind::Older,
    }
}

fn values(name: &str, path: &str, version: &str, bytes: u64) -> Option<Vec<(&'static str, Value)>> {
    let (folder, _) = path.rsplit_once('\\')?;
    let kilobytes = u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX);
    // What says how to remove it comes first: an entry that was interrupted can then still be used.
    Some(vec![
        (
            "UninstallString",
            Value::text(&format!("\"{path}\" {REMOVE}")),
        ),
        ("DisplayName", Value::text(name)),
        ("DisplayIcon", Value::text(&format!("\"{path}\",0"))),
        ("Publisher", Value::text(name)),
        (FOLDER, Value::text(folder)),
        (VERSION, Value::text(version)),
        ("EstimatedSize", Value::number(kilobytes)),
        ("NoModify", Value::number(1)),
        ("NoRepair", Value::number(1)),
    ])
}

/// What Windows knows to be installed.
pub fn installed(registry: &dyn Registry) -> Option<Installed> {
    let text = |name: &str| registry.value(ENTRY, name)?.as_text();
    let folder = text(FOLDER).filter(|f| in_place::is_path(f))?;
    let version = text(VERSION).unwrap_or_default();
    Some(Installed { folder, version })
}

/// Puts the program in the list of Windows. `path` is where it is now.
pub fn enter(
    registry: &mut dyn Registry,
    name: &str,
    path: &str,
    version: &str,
    bytes: u64,
) -> bool {
    values(name, path, version, bytes).is_some_and(|all| {
        all.iter()
            .all(|(name, value)| registry.set(ENTRY, name, value))
    })
}

/// Takes it out again. What somebody else wrote there stays, and the key with it.
pub fn leave(registry: &mut dyn Registry) -> bool {
    // How to remove it goes last, so that one can try again.
    let names = values("", r"C:\", "", 0).into_iter().flatten().rev();
    for (name, _) in names {
        if registry.value(ENTRY, name).is_some() && !registry.remove(ENTRY, name) {
            return false;
        }
    }
    if registry.exists(ENTRY) {
        registry.remove_empty(ENTRY);
    }
    true
}

/// If a copy in another place is used instead of Windows Explorer, that becomes this one, with the same switches.
pub fn use_here(registry: &mut dyn Registry, program: &Program) -> bool {
    let mut now = in_place::state(registry);
    if now
        .path
        .as_ref()
        .is_none_or(|p| in_place::same(p, &program.path))
    {
        return true;
    }
    // What the person switched off in Windows is not taken out.
    now.on.start |= now.start_refused;
    in_place::apply(registry, program, now.on)
}

/// Puts back everything that was changed to be used instead of Windows Explorer, unless that is another copy of the program.
/// Where none is named, there may still be something left, such as waiting beside the clock.
pub fn give_back(registry: &mut dyn Registry, program: &Program) -> bool {
    let other = in_place::state(registry).path;
    let other = other.is_some_and(|p| !in_place::same(&p, &program.path));
    other || in_place::apply(registry, program, Switches::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::in_place::Switch;
    use crate::in_place::tests::Fake;

    const HERE: &str = r"C:\Users\Zoë\AppData\Local\Programs\Comet\comet.exe";

    fn program(path: &str) -> Program {
        Program {
            path: path.into(),
            title: "Open in Comet".into(),
        }
    }

    #[test]
    fn the_first_word_says_what_a_process_is_for() {
        for (line, word) in [
            (r#""C:\A b\comet.exe" --wait --settings x"#, "--wait"),
            (r"C:\comet.exe  --menu-helper", "--menu-helper"),
            (r#""C:\A b\comet.exe""#, ""),
            (r"C:\comet.exe", ""),
            (r#""C:\comet.exe" "D:\--wait""#, r#""D:\--wait""#),
            ("", ""),
        ] {
            assert_eq!(first_word(line), word, "{line}");
        }
    }

    #[test]
    fn only_the_name_for_it_installs() {
        for yes in [
            "comet-setup.exe",
            "Comet-Setup.EXE",
            "comet-setup (2).exe",
            "comet-setup-0.8.12.exe",
        ] {
            assert!(is_setup(yes), "{yes}");
        }
        for no in [
            "comet.exe",
            "comet (1).exe",
            "setup.exe",
            "comet-setup.exe.bak",
            "comet-setup",
        ] {
            assert!(!is_setup(no), "{no}");
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let there = |version: &str| Installed {
            folder: r"C:\x".into(),
            version: version.into(),
        };
        assert_eq!(kind(None, "0.8.12"), Kind::New);
        assert_eq!(kind(Some(&there("0.8.9")), "0.8.12"), Kind::Newer);
        assert_eq!(kind(Some(&there("0.8.12")), "0.8.12"), Kind::Again);
        assert_eq!(kind(Some(&there("1.0.0")), "0.8.12"), Kind::Older);
        assert_eq!(kind(Some(&there("")), "0.8.12"), Kind::Newer);
    }

    #[test]
    fn the_entry_goes_as_it_came() {
        let before = Fake::used();
        let mut r = before.clone();
        assert_eq!(installed(&r), None);
        assert!(enter(&mut r, "Comet", HERE, "0.8.12", 3_000_000));
        let there = installed(&r).unwrap();
        assert_eq!(there.folder, HERE.strip_suffix(r"\comet.exe").unwrap());
        assert_eq!(there.version, "0.8.12");
        let how = r.value(ENTRY, "UninstallString").unwrap().as_text();
        assert_eq!(how.unwrap(), format!("\"{HERE}\" --remove"));
        assert!(leave(&mut r));
        assert_eq!(installed(&r), None);
        assert!(!r.exists(ENTRY));
        // What somebody else wrote there is not ours to remove.
        enter(&mut r, "Comet", HERE, "0.8.12", 1);
        r.set(ENTRY, "Other", &Value::text("x"));
        assert!(leave(&mut r));
        assert_eq!(r.names(ENTRY), ["Other"]);
    }

    #[test]
    fn an_interrupted_entry_can_still_be_used_and_removed() {
        for left in 0..9 {
            let mut r = Fake::used();
            enter(&mut r, "Comet", HERE, "0.8.12", 1);
            r.left = Some(left);
            assert!(!leave(&mut r), "{left}");
            assert!(r.value(ENTRY, "UninstallString").is_some(), "{left}");
            r.left = None;
            assert!(leave(&mut r));
            assert!(!r.exists(ENTRY));
        }
    }

    #[test]
    fn what_stood_in_for_explorer_moves_along_and_is_given_back() {
        let before = Fake::used();
        let all = Switches::default().turn(Switch::Main, true);
        let (zip, here) = (program(r"C:\comet-0.8.11\comet.exe"), program(HERE));
        let mut r = before.clone();
        assert!(use_here(&mut r, &here));
        assert_eq!(r, before, "nothing is switched on by installing");
        in_place::apply(&mut r, &zip, all);
        // Removing the installed one while another copy is used leaves that alone.
        let used = r.clone();
        assert!(give_back(&mut r, &here));
        assert_eq!(r, used);
        assert!(use_here(&mut r, &here));
        let now = in_place::state(&r);
        assert_eq!((now.on, now.path.as_deref()), (all, Some(HERE)));
        assert!(give_back(&mut r, &here));
        assert_eq!(r, before);
        // Only waiting beside the clock names no program.
        in_place::apply(&mut r, &here, Switches::default().turn(Switch::Keep, true));
        assert!(give_back(&mut r, &here));
        assert_eq!(r, before);
        assert!(give_back(&mut r, &here));
        assert_eq!(r, before, "there was nothing to give back");
    }
}
