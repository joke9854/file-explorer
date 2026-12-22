//! Files and folders someone pinned to the Home page.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favourite {
    /// The whole path. It may lead nowhere, for example while a drive is not connected.
    pub path: Vec<u16>,
    pub folder: bool,
}

pub fn contains(all: &[Favourite], path: &[u16]) -> bool {
    all.iter().any(|f| f.path == path)
}

/// Adds a favourite at the end, or takes it off.
pub fn toggle(all: &mut Vec<Favourite>, path: Vec<u16>, folder: bool) {
    if contains(all, &path) {
        all.retain(|f| f.path != path);
    } else {
        all.push(Favourite { path, folder });
    }
}

/// What to write down when another window may have changed the file meanwhile: what is there, with
/// only the changes made here since `before`.
pub fn merge(before: &[Favourite], now: &[Favourite], there: &[Favourite]) -> Vec<Favourite> {
    let taken_off = |f: &&Favourite| contains(before, &f.path) && !contains(now, &f.path);
    let mut out: Vec<_> = there.iter().filter(|f| !taken_off(f)).cloned().collect();
    for f in now {
        if !contains(before, &f.path) && !contains(&out, &f.path) {
            out.push(f.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &str) -> Vec<Favourite> {
        let one = |c: char| Favourite {
            path: vec![c as u16],
            folder: false,
        };
        names.chars().map(one).collect()
    }

    #[test]
    fn on_and_off() {
        let mut all = list("ab");
        toggle(&mut all, vec![b'c' as u16], false);
        assert_eq!(all, list("abc"));
        toggle(&mut all, vec![b'a' as u16], true);
        assert_eq!(all, list("bc"));
    }

    #[test]
    fn two_windows_do_not_undo_each_other() {
        for (before, now, there, written) in [
            ("ab", "abc", "ab", "abc"),
            ("ab", "ab", "abx", "abx"),
            ("ab", "bc", "abx", "bxc"),
            ("ab", "abc", "abc", "abc"),
            ("ab", "ab", "a", "a"),
            ("", "", "xy", "xy"),
        ] {
            assert_eq!(
                merge(&list(before), &list(now), &list(there)),
                list(written)
            );
        }
    }
}
