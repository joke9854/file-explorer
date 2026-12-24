//! The note about a crash. The person may pass it on, so names of files and other contents that a
//! message can quote are left out of it.

/// Longer messages are cut. The place in the code says more anyway.
const LONGEST: usize = 300;
/// Notes older than what fits in here are dropped.
pub const MOST: usize = 32 << 10;

/// One line for the file: version, time, thread, place in the code and message.
pub fn note(version: &str, seconds: u64, thread: &str, place: &str, message: &str) -> String {
    let line = |text: &str| text.replace(char::is_control, " ");
    format!(
        "{version} | {} | {} | {} | {}\n",
        time(seconds),
        line(thread),
        line(&code_only(place)),
        clean(message)
    )
}

/// Adds a note at the end and drops the oldest ones if it gets too much.
pub fn add(old: &str, note: &str) -> String {
    let all = format!("{old}{note}");
    let mut from = all.len().saturating_sub(MOST);
    if from > 0 {
        from += all.as_bytes()[from..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
    }
    all.get(from..).unwrap_or(note).to_owned()
}

/// The code of libraries lies in folders of whoever built the program.
fn code_only(place: &str) -> String {
    let place = place.replace('\\', "/");
    let parts: Vec<&str> = place.split('/').collect();
    parts[parts.len().saturating_sub(4)..].join("/")
}

/// Leaves out whatever a message quotes, and everything from where a path begins.
pub fn clean(message: &str) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find(['"', '“']) {
        let quote = rest[at..].chars().next().unwrap();
        let after = &rest[at + quote.len_utf8()..];
        out += &rest[..at];
        out += "(left out)";
        // Quoted quotes have a backslash before them. Without an end, all of it is left out.
        let mut skip = false;
        let end = after.char_indices().find(|&(_, c)| {
            let ends = !skip && c == if quote == '"' { '"' } else { '”' };
            skip = c == '\\' && !skip;
            ends
        });
        rest = end.map_or("", |(i, c)| &after[i + c.len_utf8()..]);
    }
    out += rest;
    // Rust quotes a text that was cut at a wrong place like this.
    let quoted = [" of `", " in `"].iter().filter_map(|q| out.find(q));
    let bytes = out.as_bytes();
    let path = (0..bytes.len()).find(|&i| {
        let drive = bytes[i].is_ascii_alphabetic()
            && bytes.get(i + 1) == Some(&b':')
            && matches!(bytes.get(i + 2), Some(b'\\' | b'/'))
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
        drive || bytes[i..].starts_with(br"\\")
    });
    if let Some(at) = quoted.chain(path).min() {
        out.truncate(at);
        out += " (left out)";
    }
    let out = out.replace(char::is_control, " ");
    match out.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &out[..end]),
        None => out,
    }
}

/// Seconds since 1970 as date and time in UTC.
fn time(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Years begin in March here, so that the extra day is the last one of a year.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = era * 400 + year + next;
    let (h, m, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year}-{month:02}-{date:02} {h:02}:{m:02}:{s:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(time(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(time(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(time(1_798_124_339), "2026-12-24 14:58:59 UTC");
        assert_eq!(time(1_798_761_599), "2026-12-31 23:59:59 UTC");
        assert_eq!(time(1_798_761_600), "2027-01-01 00:00:00 UTC");
    }

    #[test]
    fn a_note_is_one_line() {
        let place = r"C:\Users\someone\.cargo\registry\src\index-1\windows-0.101.0\src\lib.rs:7:3";
        let note = note("0.7.2", 0, "main", place, "one\ntwo");
        assert_eq!(
            note,
            "0.7.2 | 1970-01-01 00:00:00 UTC | main | index-1/windows-0.101.0/src/lib.rs:7:3 | one two\n"
        );
    }

    #[test]
    fn nothing_of_the_person_is_in_it() {
        for (message, wanted) in [
            (
                "index out of bounds: the len is 3 but the index is 7",
                "index out of bounds: the len is 3 but the index is 7",
            ),
            (
                "called `Result::unwrap()` on an `Err` value: Os { code: 5, message: \"No \\\"x\\\"\" }",
                "called `Result::unwrap()` on an `Err` value: Os { code: 5, message: (left out) }",
            ),
            (
                "byte index 2 is not a char boundary; it is inside 'é' (bytes 1..3) of `début.txt`",
                "byte index 2 is not a char boundary; it is inside 'é' (bytes 1..3) (left out)",
            ),
            (r"lost C:\Users\me\secret plan.txt", "lost  (left out)"),
            (r"lost \\nas\x", "lost  (left out)"),
            ("no “a” there", "no (left out) there"),
            ("no \"end", "no (left out)"),
        ] {
            assert_eq!(clean(message), wanted);
        }
        assert_eq!(clean(&"é".repeat(1000)).chars().count(), LONGEST + 1);
    }

    #[test]
    fn the_oldest_go_first() {
        let mut all = String::new();
        for i in 0..5000 {
            all = add(&all, &format!("note {i} é\n"));
            assert!(all.len() <= MOST && all.starts_with("note "));
        }
        assert!(all.ends_with("note 4999 é\n") && !all.contains("note 1 "));
    }
}
