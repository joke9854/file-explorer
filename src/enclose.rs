//! What a new folder is called that selected items are put in: after what their names have in common.

use crate::guard;

/// Names with a single letter in common have nothing in common.
const LEAST: usize = 2;
/// Longer ones are cut, so that what is inside keeps usable paths.
const MOST: usize = 80;

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Digit,
    Letter,
    Between,
}

fn class(c: char) -> Class {
    match c {
        c if c.is_numeric() => Class::Digit,
        // Parts of an emoji belong together too.
        c if c.is_alphabetic() || (!c.is_ascii() && !c.is_whitespace()) => Class::Letter,
        _ => Class::Between,
    }
}

/// The beginning that all of these names have, without extensions, cut so that no word and no number is left in halves. Each with
/// whether it is a folder. Nothing if that is not worth a name.
pub fn name_for<'a>(names: impl IntoIterator<Item = (&'a [u16], bool)>) -> Option<String> {
    let mut stems = names.into_iter().map(|(name, folder)| {
        let stem = &name[..guard::stem(name, folder)];
        String::from_utf16_lossy(stem)
            .chars()
            .collect::<Vec<char>>()
    });
    let first = stems.next()?;
    let mut len = first.len();
    // The character after the common part, for each name that goes on.
    let mut next = Vec::new();
    for stem in stems {
        let same = |(a, b): &(&char, &char)| a == b;
        let common = first[..len].iter().zip(&stem).take_while(same).count();
        if common < len {
            next.clear();
            next.push(first[common]);
            len = common;
        }
        if let Some(&c) = stem.get(len) {
            next.push(c);
        }
    }
    let mut name = &first[..len];
    // A whole name may be the beginning of the others, such as "Invoice" and "Invoices".
    let whole = len == first.len();
    if let Some(&last) = name.last().filter(|_| !whole) {
        let of = class(last);
        if of != Class::Between && next.iter().any(|&c| class(c) == of) {
            let cut = name.iter().rposition(|&c| class(c) != of);
            name = &name[..cut.map_or(0, |i| i + 1)];
        }
    }
    let name: String = name.iter().take(MOST).collect();
    let name = name
        .trim_start()
        .trim_end_matches(|c: char| c.is_whitespace() || "-_.,;+&#([{–—".contains(c));
    let wide: Vec<u16> = name.encode_utf16().collect();
    let usable = name.chars().count() >= LEAST && guard::exact(&wide) && !name.contains('\u{fffd}');
    usable.then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(names: &[&str]) -> Option<String> {
        let all: Vec<(Vec<u16>, bool)> = names
            .iter()
            .map(|n| {
                (
                    n.trim_end_matches('/').encode_utf16().collect(),
                    n.ends_with('/'),
                )
            })
            .collect();
        name_for(all.iter().map(|(n, folder)| (&n[..], *folder)))
    }

    #[test]
    fn what_names_have_in_common() {
        for (names, common) in [
            (&["holiday 1.jpg", "holiday 2.jpg"][..], "holiday"),
            (&["IMG_2024.jpg", "IMG_2031.jpg"], "IMG"),
            (&["photo12.png", "photo13.png", "photo2.png"], "photo"),
            (&["Report (old).docx", "Report (new).docx"], "Report"),
            (&["Invoice.pdf", "Invoices.pdf"], "Invoice"),
            (&["2026-05 taxes.pdf", "2026-05 rent.pdf"], "2026-05"),
            (&["one file.tar"], "one file"),
            (&["v1.2/", "v1.2 new/"], "v1.2"),
            (&["Öl und Essig.txt", "Öl und Salz.txt"], "Öl und"),
            (&["a b c", "a b d", "a b"], "a b"),
        ] {
            assert_eq!(of(names).as_deref(), Some(common), "{names:?}");
        }
    }

    #[test]
    fn nothing_in_common_is_no_name() {
        for names in [
            &["apple.txt", "banana.txt"][..],
            &["apple", "apricot"],
            &["a1", "a2"],
            &["con.txt"],
            &[".a", ".b"],
            &["👨‍👩‍👧.png", "👨‍👩‍👦.png"],
            &[],
        ] {
            assert_eq!(of(names), None, "{names:?}");
        }
    }
}
