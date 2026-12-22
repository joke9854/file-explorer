//! Name ordering: ignores case and accents, and compares numbers by value.

use std::cmp::Ordering;

const PLAIN: &[u8; 64] = b"aaaaaaaceeeeiiiidnooooo*ouuuuypsaaaaaaaceeeeiiiidnooooo/ouuuuypy";

/// Maps every unit to one unit, so positions in the result match the input.
pub fn fold_into(names: &[u16], out: &mut Vec<u16>) {
    out.extend(names.iter().map(|&c| fold(c)));
}

pub fn fold(c: u16) -> u16 {
    match c {
        0x41..=0x5A => c + 32,
        0..=0x7F => c,
        0xD7 | 0xF7 => c,
        0xC0..=0xFF => PLAIN[(c - 0xC0) as usize] as u16,
        _ => match char::from_u32(c as u32) {
            Some(ch) => {
                let mut lower = ch.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(l), None) if (l as u32) <= 0xFFFF => l as u16,
                    _ => c,
                }
            }
            None => c,
        },
    }
}

fn is_digit(c: u16) -> bool {
    (0x30..=0x39).contains(&c)
}

/// Punctuation, then digits, then letters.
fn rank(c: u16) -> (u8, u16) {
    let class = match c {
        0x30..=0x39 => 1,
        0x61..=0x7A => 2,
        0..=0x7F => 0,
        _ => 2,
    };
    (class, c)
}

/// Compares two folded names.
pub fn natural(a: &[u16], b: &[u16]) -> Ordering {
    // Names in one folder often start alike. That part decides nothing, except that a number
    // has to be compared from its first digit.
    let mut same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while same > 0 && is_digit(a[same - 1]) {
        same -= 1;
    }
    let (mut i, mut j) = (same, same);
    let mut zeros = Ordering::Equal;
    while i < a.len() && j < b.len() {
        if is_digit(a[i]) && is_digit(b[j]) {
            let (x, x_zeros) = number(&a[i..]);
            let (y, y_zeros) = number(&b[j..]);
            let by_value = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if by_value.is_ne() {
                return by_value;
            }
            zeros = zeros.then(x_zeros.cmp(&y_zeros));
            i += x_zeros + x.len();
            j += y_zeros + y.len();
        } else {
            let order = rank(a[i]).cmp(&rank(b[j]));
            if order.is_ne() {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then(zeros)
}

/// The digits at the start without leading zeros, and how many zeros were dropped.
fn number(s: &[u16]) -> (&[u16], usize) {
    let end = s.iter().position(|&c| !is_digit(c)).unwrap_or(s.len());
    let zeros = s[..end].iter().position(|&c| c != 0x30).unwrap_or(end);
    (&s[zeros..end], zeros)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmp(a: &str, b: &str) -> Ordering {
        let f = |s: &str| s.encode_utf16().map(fold).collect::<Vec<_>>();
        natural(&f(a), &f(b))
    }

    #[test]
    fn orders_like_a_person() {
        let ordered = [
            "_draft",
            "2 apples",
            "10 apples",
            "città",
            "Citta 2",
            "city",
            "file1",
            "file01",
            "file1b",
            "file2",
            "file10",
            "file100 9",
            "file100 10",
            "file105",
            "file1000",
            "zebra",
            "日本",
        ];
        for (i, a) in ordered.iter().enumerate() {
            for (j, b) in ordered.iter().enumerate() {
                assert_eq!(cmp(a, b), i.cmp(&j), "{a} against {b}");
            }
        }
    }

    #[test]
    fn huge_numbers_do_not_overflow() {
        assert_eq!(cmp(&"9".repeat(200), &"1".repeat(201)), Ordering::Less);
        assert_eq!(cmp("000", "0"), Ordering::Greater);
    }

    #[test]
    fn accents_and_case_fold() {
        for (a, b) in [
            ('É', 'e'),
            ('ñ', 'n'),
            ('Ü', 'u'),
            ('ø', 'o'),
            ('Ж', 'ж'),
            ('÷', '÷'),
        ] {
            assert_eq!(fold(a as u16), b as u16, "{a}");
        }
        assert_eq!(fold(0xD800), 0xD800);
    }
}
