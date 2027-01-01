//! New files: which kinds the menu "New" has, as far as that does not need Windows.
//!
//! How programs register them was learnt from Glint (`newmenu.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::programs::plain;
use crate::words::files;

/// More than these are never shown.
const MOST: usize = 40;

/// What is in a new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fill {
    Nothing,
    Bytes(Vec<u8>),
    /// The same as in this file.
    Like(PathBuf),
}

/// A kind of file that can be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// With the dot.
    pub end: String,
    /// What the menu calls it.
    pub title: String,
    /// The name of a new one, without the extension.
    pub name: String,
    pub fill: Fill,
}

/// What a program has registered for one extension, as it is written there.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub end: String,
    /// It is made by a program and not by copying something.
    pub runs: bool,
    /// What Windows calls files of this kind.
    pub kind: Option<String>,
    pub title: Option<String>,
    pub name: Option<String>,
    pub empty: bool,
    pub bytes: Option<Vec<u8>>,
    /// A template that is there.
    pub like: Option<PathBuf>,
    /// There is the name of a template, whether that is there or not.
    pub names_one: bool,
}

/// A text, which needs no program.
pub fn text() -> Kind {
    Kind {
        end: ".txt".into(),
        title: files::TEXT.now().into(),
        name: files::NEW_TEXT.now().into(),
        fill: Fill::Nothing,
    }
}

impl Entry {
    /// What can be made of it without starting a program.
    fn kind(self) -> Option<Kind> {
        let some = |text: Option<String>| text.map(|t| plain(&t)).filter(|t| !t.is_empty());
        let fill = match (self.bytes, self.like) {
            _ if self.runs => return None,
            (Some(bytes), _) => Fill::Bytes(bytes),
            (None, Some(like)) => Fill::Like(like),
            (None, None) if self.empty && !self.names_one => Fill::Nothing,
            _ => return None,
        };
        let usual = some(self.kind);
        let title = some(self.title).or_else(|| usual.clone())?;
        let name =
            some(self.name).unwrap_or_else(|| files::NEW_OF.with(usual.as_ref().unwrap_or(&title)));
        let name = allowed(&name);
        (!name.is_empty() && allowed(&self.end) == self.end && self.end.len() > 1).then_some(Kind {
            end: self.end,
            title,
            name,
            fill,
        })
    }
}

/// Without what no name of a file may have.
fn allowed(name: &str) -> String {
    let bad = |c: char| c.is_control() || "\\/:*?\"<>|".contains(c);
    let name: String = name.chars().filter(|c| !bad(*c)).collect();
    name.trim().trim_end_matches('.').trim_end().to_owned()
}

/// What the menu shows below "New folder": a text first, then the others by their names.
pub fn shown(all: Vec<Entry>) -> Vec<Kind> {
    let others = all
        .into_iter()
        .filter(|e| !e.end.eq_ignore_ascii_case(".txt"));
    let mut others: Vec<Kind> = others.filter_map(Entry::kind).collect();
    others.sort_by_cached_key(|k| (k.title.to_lowercase(), k.end.to_lowercase()));
    // Two kinds of one program can have the same name.
    let mut seen = HashSet::new();
    others.retain(|k| seen.insert(k.title.to_lowercase()));
    others.truncate(MOST);
    others.insert(0, text());
    others
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(end: &str, kind: &str) -> Entry {
        Entry {
            end: end.into(),
            kind: Some(kind.into()),
            ..Entry::default()
        }
    }

    #[test]
    fn only_what_needs_no_program_is_offered() {
        let empty = Entry {
            empty: true,
            ..entry(".bmp", "Bitmap image")
        };
        let fixed = Entry {
            bytes: Some(b"PK".to_vec()),
            ..entry(".zip", "Archive")
        };
        let like = Entry {
            like: Some("t.docx".into()),
            ..entry(".docx", "Word Document")
        };
        let runs = Entry {
            runs: true,
            empty: true,
            ..entry(".lnk", "Shortcut")
        };
        let gone = Entry {
            names_one: true,
            empty: true,
            ..entry(".xlsx", "Sheet")
        };
        let nothing = entry(".foo", "Foo");
        let text = Entry {
            empty: true,
            ..entry(".TXT", "Text Document")
        };
        let all = shown(vec![like, runs, gone, nothing, text, empty, fixed]);
        let titles: Vec<_> = all.iter().map(|k| k.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Text document", "Archive", "Bitmap image", "Word Document"]
        );
        assert_eq!(all[1].fill, Fill::Bytes(b"PK".to_vec()));
        assert_eq!(all[3].fill, Fill::Like("t.docx".into()));
        assert_eq!(
            (all[3].name.as_str(), all[3].end.as_str()),
            ("New Word Document", ".docx")
        );
    }

    #[test]
    fn names_are_made_usable() {
        let odd = Entry {
            title: Some("&Sheet: old/new".into()),
            name: Some(" A \"new\" sheet... ".into()),
            empty: true,
            ..entry(".ods", "x")
        };
        let twice = Entry {
            empty: true,
            title: Some("Sheet: old/new".into()),
            ..entry(".zzz", "y")
        };
        let bad = Entry {
            empty: true,
            ..entry(".a\\b", "Bad")
        };
        let all = shown(vec![twice, odd, bad]);
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].title, "Sheet: old/new");
        assert_eq!(
            (all[1].name.as_str(), all[1].end.as_str()),
            ("A new sheet", ".ods")
        );
    }
}
