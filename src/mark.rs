//! The mark that Windows gives to files from the internet. It lies beside the contents, as a second part of the same file.

/// What follows the path of a file to name that part of it.
pub const PART: &str = ":Zone.Identifier";

/// A longer one is none of Windows, and is left alone.
pub const MOST: usize = 64 * 1024;

/// The zone that a mark names if Windows is careful with such files: 3 for the internet and 4 for places that are not trusted.
pub fn zone(mark: &[u8]) -> Option<u8> {
    let text = String::from_utf8_lossy(mark);
    let mut lines = text.lines().map(str::trim);
    let zone = lines.find_map(|l| l.strip_prefix("ZoneId="))?;
    zone.trim().parse().ok().filter(|z| (3..=4).contains(z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_internet_and_what_is_not_trusted() {
        let of =
            |zone: &str| super::zone(format!("[ZoneTransfer]\r\nZoneId={zone}\r\n").as_bytes());
        assert_eq!(["0", "1", "2", "3", "4", "5"].map(of), {
            [None, None, None, Some(3), Some(4), None]
        });
        assert_eq!(of(" 3 \r\nHostUrl=https://example.com/a.zip"), Some(3));
        assert_eq!(of("three"), None);
        assert_eq!(zone(b""), None);
        assert_eq!(zone(&[0xFF, 0xFE, b'Z']), None);
    }
}
