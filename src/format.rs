//! Numbers as people read them.

use crate::words::{self, Language};

/// Splits long numbers in groups of three.
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

/// A size with about three digits, counting 1,024 bytes to a KB as Windows does.
pub fn bytes(n: u64) -> String {
    bytes_in(n, words::language())
}

fn bytes_in(n: u64, language: Language) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if n < 1000 {
        return format!("{n} B");
    }
    let mut value = n as f64 / 1024.0;
    let mut unit = 0;
    // From 999.5 on, it would be shown with four digits.
    while value >= 999.5 {
        value /= 1024.0;
        unit += 1;
    }
    let digits = match value {
        v if v < 9.995 => 2,
        v if v < 99.95 => 1,
        _ => 0,
    };
    let text = format!("{value:.digits$} {}", UNITS[unit]);
    match language {
        Language::English => text,
        Language::Italian => text.replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        for (n, s) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "0.98 KB"),
            (1536, "1.50 KB"),
            (10 * 1024, "10.0 KB"),
            (1023 * 1024, "1.00 MB"),
            (256 << 20, "256 MB"),
            (500_107_862_016, "466 GB"),
            (u64::MAX, "16.0 EB"),
        ] {
            assert_eq!(bytes(n), s);
        }
        assert_eq!(grouped(1234567), "1\u{202F}234\u{202F}567");
        assert_eq!(grouped(123), "123");
        assert_eq!(bytes_in(1536, Language::Italian), "1,50 KB");
    }
}
