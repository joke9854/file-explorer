//! The right-click menu, as far as it does not need Windows: which of its entries are ours, and which
//! entries the apps from the Store have for some items.
//!
//! What a manifest says about entries was learnt from Glint (`shellmenu/packaged/manifest.rs`), Copyright (c)
//! 2025-2026 Shadi Sadi, MIT licence: see `licences/glint.txt`.

/// The entries that the window does itself, with its own checks, questions and undo. Windows never runs these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Open,
    OpenTab,
    Rename,
    Delete,
    Cut,
    Copy,
    Paste,
    NewFolder,
    Undo,
    Redo,
    /// Out of the Recycle Bin, to where it was.
    Restore,
}

/// What Windows calls them. These words are the same in every language.
const VERBS: [(&str, Own); 10] = [
    ("open", Own::Open),
    ("opennewtab", Own::OpenTab),
    ("rename", Own::Rename),
    ("delete", Own::Delete),
    ("cut", Own::Cut),
    ("copy", Own::Copy),
    ("paste", Own::Paste),
    ("newfolder", Own::NewFolder),
    ("undo", Own::Undo),
    ("redo", Own::Redo),
];

impl Own {
    /// Whether an entry is ours. `folder` tells that the menu is about one folder, which opens in our window;
    /// other files are opened by Windows.
    pub fn of(verb: &str, folder: bool) -> Option<Own> {
        let verb = verb.trim();
        let found = VERBS.iter().find(|v| v.0.eq_ignore_ascii_case(verb))?.1;
        let opens = matches!(found, Own::Open | Own::OpenTab);
        (folder || !opens).then_some(found)
    }

    pub fn number(self) -> u8 {
        VERBS.iter().position(|v| v.1 == self).unwrap_or(0) as u8
    }

    pub fn numbered(number: u8) -> Option<Own> {
        VERBS.get(number as usize).map(|v| v.1)
    }
}

/// What a menu is about, as the apps from the Store tell them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// With its extension in small letters and without the dot.
    File(String),
    Folder,
    Drive,
    /// The empty place in a folder.
    Inside,
}

/// An app that has entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Its name, which may be only where to find it (`ms-resource:`).
    pub name: String,
    /// In the order of their ids, as File Explorer has them.
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Which class of the app to ask, as 32 digits with lines between them.
    pub class: String,
    id: String,
    kinds: Vec<String>,
}

impl Entry {
    /// Whether it is for all of these.
    pub fn is_for(&self, items: &[About]) -> bool {
        let has = |item: &About| {
            self.kinds.iter().any(|kind| match item {
                About::File(end) => kind == "*" || kind.strip_prefix('.') == Some(end),
                About::Folder => kind == "directory",
                About::Drive => kind == "drive",
                About::Inside => kind == "directory\\background",
            })
        };
        !items.is_empty() && items.iter().all(has)
    }
}

/// The apps with entries in the manifest of a package. What cannot be understood is left out.
pub fn apps(manifest: &str) -> Vec<App> {
    // Most have none, and some are long.
    if !manifest.contains("fileExplorerContextMenus") {
        return Vec::new();
    }
    let mut apps = Vec::new();
    let mut name = String::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut kind = String::new();
    let mut rest = manifest;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        let Some(end) = end_of(rest) else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let closes = tag.starts_with('/');
        let tag = tag.trim_start_matches('/');
        let first = tag.split([' ', '\t', '\r', '\n', '/']).next();
        let first = first.unwrap_or_default();
        match first.rsplit(':').next().unwrap_or_default() {
            "Application" if closes => {
                entries.sort_by(|a, b| a.id.cmp(&b.id));
                if !entries.is_empty() {
                    apps.push(App {
                        name: std::mem::take(&mut name),
                        entries: std::mem::take(&mut entries),
                    });
                }
            }
            "Application" => (name, entries) = Default::default(),
            _ if closes => {}
            "VisualElements" => name = value(tag, "DisplayName").unwrap_or_default(),
            "ItemType" => kind = value(tag, "Type").unwrap_or_default().to_lowercase(),
            "Verb" => {
                let class = value(tag, "Clsid").unwrap_or_default();
                let class = class.trim_matches(['{', '}']).to_uppercase();
                let known = entries.iter_mut().find(|e| e.class == class);
                match known {
                    _ if !is_class(&class) => {}
                    Some(entry) => entry.kinds.push(kind.clone()),
                    None => entries.push(Entry {
                        class,
                        id: value(tag, "Id").unwrap_or_default(),
                        kinds: vec![kind.clone()],
                    }),
                }
            }
            _ => {}
        }
    }
    apps
}

/// Where a tag ends. A `>` between quotes does not count.
fn end_of(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in tag.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(at),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

fn value(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let at = rest.find(['=', '"', '\''])?;
        if !rest[at..].starts_with('=') {
            return None;
        }
        let this = rest[..at].trim_end();
        let this = this.rsplit([' ', '\t', '\r', '\n']).next()?;
        let after = rest[at + 1..].trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, next) = after[1..].split_once(quote)?;
        if this == name {
            let value = value.replace("&lt;", "<").replace("&gt;", ">");
            let value = value.replace("&quot;", "\"").replace("&apos;", "'");
            return Some(value.replace("&amp;", "&"));
        }
        rest = next;
    }
}

fn is_class(class: &str) -> bool {
    let sizes = class.split('-').map(str::len);
    sizes.eq([8, 4, 4, 4, 12]) && class.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

/// Whether two entries say the same, whatever letter chooses them.
pub fn same_title(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.replace('&', "").trim().to_lowercase();
    bare(a) == bare(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_changes_files_is_ours() {
        for verb in [
            "delete",
            "DELETE",
            "rename",
            "cut",
            "copy",
            "paste",
            "NewFolder",
        ] {
            assert!(Own::of(verb, false).is_some() && Own::of(verb, true).is_some());
        }
        assert_eq!(Own::of("Delete", false), Some(Own::Delete));
        assert_eq!(Own::of("open", true), Some(Own::Open));
        for others in ["open", "opennewtab", "properties", "copyaspath", "", "del"] {
            assert_eq!(Own::of(others, false), None);
        }
        for (_, own) in VERBS {
            assert_eq!(Own::numbered(own.number()), Some(own));
        }
        assert_eq!(Own::numbered(200), None);
    }

    const MANIFEST: &str = r#"<?xml version="1.0"?>
<Package xmlns:desktop4="x"><Applications>
 <Application Id="Other"><uap:VisualElements DisplayName="Other"/></Application>
 <Application Id="App">
  <uap:VisualElements Square="a>b" DisplayName = 'Pen &amp; Paper'>
   <uap:Tile/>
  </uap:VisualElements>
  <!-- <desktop4:ItemType Type="Drive"><desktop4:Verb Id="No" Clsid="00000000-0000-0000-0000-000000000000"/> -->
  <desktop4:Extension Category="windows.fileExplorerContextMenus">
   <desktop4:FileExplorerContextMenus>
    <desktop4:ItemType Type="*">
     <desktop4:Verb Id="B" Clsid="ca6cc9f1-867a-481e-951e-a28c5e4f01ea" />
    </desktop4:ItemType>
    <desktop5:ItemType Type="Directory">
     <desktop5:Verb Id="A" Clsid="{11111111-867A-481E-951E-A28C5E4F01EA}" />
     <desktop5:Verb Id="B" Clsid="CA6CC9F1-867A-481E-951E-A28C5E4F01EA" />
     <desktop5:Verb Id="C" Clsid="nonsense" />
    </desktop5:ItemType>
    <desktop5:ItemType Type="Directory\Background"><desktop5:Verb Id="A" Clsid="{11111111-867A-481E-951E-A28C5E4F01EA}"/></desktop5:ItemType>
    <desktop5:ItemType Type=".TXT"><desktop5:Verb Id="A" Clsid="{11111111-867A-481E-951E-A28C5E4F01EA}"/></desktop5:ItemType>
   </desktop4:FileExplorerContextMenus>
  </desktop4:Extension>
 </Application></Applications></Package>"#;

    #[test]
    fn what_apps_from_the_store_offer() {
        let apps = apps(MANIFEST);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Pen & Paper");
        let [a, b] = &apps[0].entries[..] else {
            panic!("{apps:?}")
        };
        assert!(a.class.starts_with("1111") && b.class.starts_with("CA6C"));
        let file = |end: &str| About::File(end.into());
        assert!(a.is_for(&[file("txt"), About::Folder]) && !a.is_for(&[file("png")]));
        assert!(a.is_for(&[About::Inside]) && !b.is_for(&[About::Inside]));
        assert!(b.is_for(&[file("png"), file(""), About::Folder]));
        assert!(!b.is_for(&[About::Folder, About::Drive]) && !b.is_for(&[]));
    }

    #[test]
    fn a_broken_manifest_is_no_harm() {
        for end in (0..MANIFEST.len()).filter(|&n| MANIFEST.is_char_boundary(n)) {
            let _ = apps(&MANIFEST[..end]);
            let _ = apps(&format!("fileExplorerContextMenus{}", &MANIFEST[end..]));
        }
    }

    #[test]
    fn titles() {
        assert!(same_title("&Edit with Pen", "Edit with &pen"));
        assert!(!same_title("Edit", "Edit with Pen"));
    }
}
