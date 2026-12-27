//! Counting the folders inside a folder, at every level, for a question about all of them.

use crate::walk::{Below, Reader};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub folders: usize,
    /// Of these, the ones that the question is about.
    pub concerned: usize,
}

/// Counts them. Links to other folders do not count, and what is only online is not looked into. `concerns` gets the
/// path from the first folder on. `None` if it was stopped, or if the first folder cannot be read.
pub fn count(
    reader: &dyn Reader,
    stopped: &dyn Fn() -> bool,
    concerns: &mut dyn FnMut(&[u16]) -> bool,
) -> Option<Inside> {
    let mut out = Inside::default();
    let mut waiting = vec![Vec::new()];
    while let Some(folder) = waiting.pop() {
        let first = folder.is_empty();
        let read = reader.read(&folder, &mut |name, _, below| {
            if below != Below::No {
                let path = match first {
                    true => name.to_vec(),
                    false => [&folder[..], name].join(&(b'\\' as u16)),
                };
                out.folders += 1;
                out.concerned += concerns(&path) as usize;
                if below == Below::Yes {
                    waiting.push(path);
                }
            }
            !stopped()
        });
        if stopped() || first && read.is_err() {
            return None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{Facts, Kind};
    use std::cell::Cell;
    use std::io;

    struct Tree;

    impl Reader for Tree {
        fn read(
            &self,
            folder: &[u16],
            each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
        ) -> io::Result<()> {
            let text = String::from_utf16_lossy(folder);
            let inside: &[(&str, Below)] = match text.as_str() {
                "" => &[
                    ("a", Below::Yes),
                    ("link", Below::No),
                    ("cloud", Below::Online),
                    ("secret", Below::Yes),
                ],
                "a" => &[("b", Below::Yes)],
                r"a\b" => &[("c", Below::Yes), ("file", Below::No)],
                r"a\b\c" => &[],
                "secret" => return Err(io::ErrorKind::PermissionDenied.into()),
                _ => panic!("{text} was read"),
            };
            for (name, below) in inside {
                let name: Vec<u16> = name.encode_utf16().collect();
                if !each(&name, Facts::new(Kind::Folder), *below) {
                    break;
                }
            }
            Ok(())
        }
    }

    #[test]
    fn counts_every_level_and_no_links() {
        let mut seen = Vec::new();
        let inside = count(&Tree, &|| false, &mut |path| {
            seen.push(String::from_utf16_lossy(path));
            path.len() > 1 && path[0] == b'a' as u16
        });
        let (folders, concerned) = (5, 2);
        assert_eq!(inside, Some(Inside { folders, concerned }));
        seen.sort();
        assert_eq!(seen, ["a", r"a\b", r"a\b\c", "cloud", "secret"]);
    }

    #[test]
    fn stops_when_told() {
        let left = Cell::new(2);
        let stopped = || {
            left.set(left.get() - 1);
            left.get() <= 0
        };
        assert_eq!(count(&Tree, &stopped, &mut |_| true), None);
    }
}
