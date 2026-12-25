//! What someone looks for, and which names match it.
//!
//! Names are compared after folding: small letters, without accents. Windows can compare like
//! that too, but it takes far longer for each name, and Microsoft warns that it is not
//! predictable for letters whose accent is a character of its own, as files from a Mac have.

use std::ops::Range;
use std::sync::LazyLock;

use crate::sort;

/// Letters with an accent, after the plain letter that stands for them. The usual accents of
/// western Europe are in `sort` already.
const ACCENTS: &str = "\
aāăąǎǟǡǻȁȃȧǣǽḁạảấầẩẫậắằẳẵặẚ bḃḅḇ cćĉċčḉ dďđǆǳḋḍḏḑḓ eēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ fḟ gĝğġģǧǵḡ hĥħȟḣḥḧḩḫẖ \
iĩīĭįıİĳǐȉȋḭḯỉị jĵǰ kķĸǩḱḳḵ lĺļľŀłǉḷḹḻḽ mḿṁṃ nńņňŉŋǌǹṅṇṉṋ oōŏőơœǒǫǭǿȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ pṕṗ \
rŕŗřȑȓṙṛṝṟ sśŝşšſșṡṣṥṧṩẛ tţťŧțṫṭṯṱẗ uũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự vṽṿ wŵẁẃẅẇẉẘ xẋẍ yŷȳẏẙỳỵỷỹ \
zźżžẑẓẕ ʒǯ αάἀἁἂἃἄἅἆἇὰάᾀᾁᾂᾃᾄᾅᾆᾇᾰᾱᾲᾳᾴᾶᾷ εέἐἑἒἓἔἕὲέ ηήἠἡἢἣἤἥἦἧὴήᾐᾑᾒᾓᾔᾕᾖᾗῂῃῄῆῇ \
ιΐίϊἰἱἲἳἴἵἶἷὶίῐῑῒΐῖῗ οόὀὁὂὃὄὅὸό ρῤῥ σς υΰϋύὐὑὒὓὔὕὖὗὺύῠῡῢΰῦῧ ωώὠὡὢὣὤὥὦὧὼώᾠᾡᾢᾣᾤᾥᾦᾧῲῳῴῶῷ \
'‘’ʼ -‐‑‒–—";

/// The table reaches just past the dashes and curly apostrophes.
const TABLE: usize = 0x2040;
/// Stands for accents that are characters of their own, which are left out.
const NOTHING: u16 = 0;
const STAR: u16 = b'*' as u16;
const ANY: u16 = b'?' as u16;
const SPACE: u16 = b' ' as u16;
const QUOTE: u16 = b'"' as u16;

/// Looking a letter up is much faster than working it out. 16 KB, made at the first search.
static FOLDED: LazyLock<Vec<u16>> = LazyLock::new(|| {
    let mut table: Vec<u16> = (0..TABLE as u16).map(sort::fold).collect();
    table[0x300..0x370].fill(NOTHING);
    // Spaces that do not break a line look like any other.
    (table[0xA0], table[0x202F]) = (SPACE, SPACE);
    for group in ACCENTS.split(' ') {
        let mut units = group.encode_utf16();
        let plain = units.next().unwrap_or(NOTHING);
        units.for_each(|c| table[c as usize] = plain);
    }
    // Large letters go the way of their small ones.
    for c in 0..TABLE {
        let small = sort::fold(c as u16) as usize;
        if small < TABLE && small != c {
            table[c] = table[small];
        }
    }
    table
});

fn fold_into(text: &[u16], out: &mut Vec<u16>) {
    let table = &**FOLDED;
    out.clear();
    out.resize(text.len(), 0);
    let mut kept = 0;
    for &c in text {
        let folded = match table.get(c as usize) {
            Some(&folded) => folded,
            None => sort::fold(c),
        };
        // Written over by the next one if it is nothing.
        out[kept] = folded;
        kept += (folded != NOTHING) as usize;
    }
    out.truncate(kept);
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Word {
    /// Anywhere in the name.
    Part(Vec<u16>),
    /// The whole name, with `*` for anything and `?` for one character, as elsewhere in Windows.
    Pattern(Vec<u16>),
}

/// Words that must all be in a name, in any order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    words: Vec<Word>,
}

/// Room for one folded name, used again for the next.
#[derive(Default)]
pub struct Scratch(Vec<u16>);

impl Query {
    /// `None` when there is nothing to look for. Quotes keep words with spaces together.
    pub fn new(text: &[u16]) -> Option<Query> {
        let mut folded = Vec::new();
        fold_into(text, &mut folded);
        let mut words = Vec::new();
        let mut quoted = false;
        for piece in folded.split(|&c| {
            quoted ^= c == QUOTE;
            c == QUOTE || (c == SPACE && !quoted)
        }) {
            if !piece.contains(&STAR) && !piece.contains(&ANY) {
                if !piece.is_empty() {
                    words.push(Word::Part(piece.to_vec()));
                }
                continue;
            }
            // In Windows this has always meant everything, also what has no dot.
            let all = piece == [STAR, b'.' as u16, STAR];
            words.push(Word::Pattern(if all { vec![STAR] } else { piece.to_vec() }));
        }
        (!words.is_empty()).then_some(Query { words })
    }

    pub fn matches(&self, name: &[u16], scratch: &mut Scratch) -> bool {
        fold_into(name, &mut scratch.0);
        self.words.iter().all(|w| match w {
            Word::Part(part) => contains(&scratch.0, part),
            Word::Pattern(pattern) => fits(&scratch.0, pattern),
        })
    }

    /// Where the words are in a name that may be divided over lines and shortened. Patterns have no such place.
    pub fn places(&self, name: &[u16]) -> Vec<Range<usize>> {
        let (mut folded, mut from) = (Vec::new(), Vec::new());
        let mut one = Vec::new();
        for (i, c) in name.iter().enumerate().filter(|(_, c)| **c != 10) {
            fold_into(std::slice::from_ref(c), &mut one);
            folded.extend_from_slice(&one);
            from.extend(one.iter().map(|_| i));
        }
        let mut out: Vec<Range<usize>> = Vec::new();
        for word in &self.words {
            if let Word::Part(part) = word
                && let Some(start) = folded.windows(part.len()).position(|w| w == part)
            {
                out.push(from[start]..from[start + part.len() - 1] + 1);
            }
        }
        out.sort_by_key(|r| r.start);
        out
    }

    /// Whether every name that matches this one also matches `other`, so that it is enough to look
    /// through what was found before.
    pub fn narrows(&self, other: &Query) -> bool {
        other.words.iter().all(|old| {
            self.words.iter().any(|new| match (new, old) {
                (Word::Part(new), Word::Part(old)) => contains(new, old),
                _ => new == old,
            })
        })
    }
}

fn contains(text: &[u16], part: &[u16]) -> bool {
    let Some((first, rest)) = part.split_first() else {
        return true;
    };
    let Some(last) = text.len().checked_sub(part.len()) else {
        return false;
    };
    let starts = text[..=last].iter().enumerate();
    starts
        .filter(|(_, c)| *c == first)
        .any(|(i, _)| text[i + 1..].starts_with(rest))
}

/// How many units the character at the start takes.
fn character(text: &[u16]) -> usize {
    let pair = text.len() > 1
        && (0xD800..0xDC00).contains(&text[0])
        && (0xDC00..0xE000).contains(&text[1]);
    1 + pair as usize
}

fn fits(text: &[u16], pattern: &[u16]) -> bool {
    let (mut t, mut p) = (0, 0);
    // After the last star, and how much of the text that star has taken.
    let mut again = None;
    while t < text.len() {
        match pattern.get(p) {
            Some(&STAR) => {
                p += 1;
                again = Some((p, t));
            }
            Some(&ANY) => {
                t += character(&text[t..]);
                p += 1;
            }
            Some(&c) if c == text[t] => {
                t += 1;
                p += 1;
            }
            _ => {
                let Some((after, taken)) = &mut again else {
                    return false;
                };
                *taken += 1;
                (p, t) = (*after, *taken);
            }
        }
    }
    pattern[p..].iter().all(|&c| c == STAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn found(typed: &str, name: &str) -> bool {
        Query::new(&w(typed))
            .unwrap()
            .matches(&w(name), &mut Scratch::default())
    }

    #[test]
    fn parts_of_names_in_any_order() {
        for (typed, name) in [
            ("vaca", "Le Vacanze 2025.jpg"),
            ("2025 vac", "Le Vacanze 2025.jpg"),
            ("  2025   jpg ", "Le Vacanze 2025.jpg"),
            ("E", "e"),
            ("\"le vac\"", "Le Vacanze 2025.jpg"),
            ("\"le vac", "Le Vacanze 2025.jpg"),
            ("aab", "aaab"),
        ] {
            assert!(found(typed, name), "{typed} in {name}");
        }
        for (typed, name) in [
            ("vacanze 2024", "Le Vacanze 2025.jpg"),
            ("\"vacanze le\"", "Le Vacanze 2025.jpg"),
            ("longer than it", "longer"),
            ("aab", "aaa"),
        ] {
            assert!(!found(typed, name), "{typed} in {name}");
        }
        for nothing in ["", "  ", "\"\"", "\u{301}"] {
            assert_eq!(Query::new(&w(nothing)), None);
        }
    }

    #[test]
    fn accents_and_case_make_no_difference() {
        for (typed, name) in [
            ("perche", "Perché no.txt"),
            ("PERCHÉ", "perche no.txt"),
            // The accent as a character of its own, as on a Mac.
            ("perche", "Perche\u{301} no.txt"),
            ("perche\u{300}", "PERCHÈ"),
            ("citta piu", "Città più bella"),
            ("cesky zlutoucky", "Český žluťoučký kůň"),
            ("lodz", "ŁÓDŹ"),
            ("istanbul", "İstanbul"),
            ("tieng viet", "TIẾNG VIỆT"),
            ("αθηνα", "Αθήνα"),
            ("москва", "МОСКВА"),
            ("l'estate", "L’estate"),
            ("2024-2025", "2024–2025"),
            ("a b", "a\u{A0}b"),
            ("日本", "日本語.txt"),
            ("🎉", "party 🎉.png"),
        ] {
            assert!(found(typed, name), "{typed} in {name}");
        }
        assert!(!found("perche", "perc e"));
    }

    #[test]
    fn stars_and_question_marks() {
        for (typed, name) in [
            ("*.jpg", "a.JPG"),
            ("img_*", "IMG_2.jpg"),
            ("img_* 2", "IMG_2.jpg"),
            ("i*2*g", "IMG_2.jpg"),
            ("a?c", "abc"),
            ("a?c", "a🎉c"),
            ("*", "anything"),
            ("*.*", "no dot"),
            ("*ab", "aaab"),
            ("\"my *.txt\"", "My old file.txt"),
            ("**a**", "bab"),
        ] {
            assert!(found(typed, name), "{typed} for {name}");
        }
        for (typed, name) in [
            ("*.jpg", "a.jpg.txt"),
            ("img_*", "my img_2.jpg"),
            ("a?c", "ac"),
            ("a?", "a"),
            ("*b", "ba"),
        ] {
            assert!(!found(typed, name), "{typed} for {name}");
        }
        // Many stars must not take for ever.
        assert!(!found(
            &"*a".repeat(50),
            &("a".repeat(40) + &"b".repeat(200))
        ));
    }

    #[test]
    fn names_that_are_no_proper_text() {
        let q = Query::new(&w("a ?*")).unwrap();
        assert!(q.matches(&[0xD800, b'A' as u16, 0xDC00], &mut Scratch::default()));
        assert!(
            Query::new(&[0xDC00])
                .unwrap()
                .matches(&[1, 0xDC00], &mut Scratch::default())
        );
    }

    #[test]
    fn knows_when_earlier_results_are_enough() {
        let narrows = |new: &str, old: &str| {
            Query::new(&w(new))
                .unwrap()
                .narrows(&Query::new(&w(old)).unwrap())
        };
        assert!(narrows("foto", "fo") && narrows("foto 2", "oto") && narrows("È", "e"));
        assert!(narrows("*.jpg a", "*.jpg"));
        assert!(!narrows("fo", "foto") && !narrows("foto", "foto 2"));
        assert!(!narrows("*.jpg", ".jpg") && !narrows("*.jp", "*.jpg"));
    }

    #[test]
    fn places_of_the_words() {
        let places = |q: &str, name: &str| {
            let all = Query::new(&w(q)).unwrap().places(&w(name)).into_iter();
            all.map(|r| (r.start, r.end)).collect::<Vec<_>>()
        };
        assert_eq!(places("napoli", "Traghetto Nápoli.pdf"), [(10, 16)]);
        assert_eq!(places("b a", "a b"), [(0, 1), (2, 3)]);
        // Over two lines, and where the rest was left out.
        assert_eq!(places("longname", "long\nname"), [(0, 9)]);
        assert!(places("name", "long n…e").is_empty());
        assert!(places("*.jpg", "a.jpg").is_empty());
        // An accent of its own belongs to the letter before it.
        assert_eq!(places("eb", "e\u{301}b"), [(0, 3)]);
    }
}
