//! Spoken text: numbers as words, and the one form phrases are compared in.

use std::borrow::Cow;

pub(crate) const UNITS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
/// Twenty and up, so the first one is 20.
pub(crate) const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// 0 to 100 as words, e.g. "forty two". Anything above stays in digits, as in `normalize`.
pub fn words(n: u32) -> String {
    let mut out = String::new();
    push_words(&mut out, n);
    out
}
fn push_words(out: &mut String, n: u32) {
    match n {
        0..20 => out.push_str(UNITS[n as usize]),
        20..100 => {
            out.push_str(TENS[n as usize / 10 - 2]);
            if !n.is_multiple_of(10) {
                out.push(' ');
                out.push_str(UNITS[n as usize % 10]);
            }
        }
        100 => out.push_str("one hundred"),
        _ => out.push_str(&n.to_string()),
    }
}

/// Lower case words without punctuation, with numbers up to 100 spelled out.
///
/// Heights are read the way people say them: "size 178" and "size 1.78" are both "size one seventy
/// eight", and "size .25" is "size zero point two five".
pub fn normalize(text: &str) -> String {
    let lower = text.to_lowercase();
    let clean = if lower.contains(['\'', '’', '&', '%']) {
        let mut clean = String::with_capacity(lower.len() + 16);
        for c in lower.chars() {
            match c {
                '\'' | '’' => {}
                '&' => clean.push_str(" and "),
                '%' => clean.push_str(" percent "),
                _ => clean.push(c),
            }
        }
        Cow::Owned(clean)
    } else {
        Cow::Borrowed(lower.as_str())
    };
    let bytes = clean.as_bytes();
    let mut out = String::with_capacity(clean.len() + 16);
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_alphanumeric() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_alphanumeric() {
            at += 1;
        }
        // Both ends are next to ASCII, so this never cuts a character in two.
        let word = &clean[start..at];
        push(&mut out, word);
        if word == "size"
            && (start == 0 || bytes[start - 1] != b'_')
            && let Some((whole, part, len)) = height(&clean[at..])
        {
            push(&mut out, whole);
            if whole == "0" || part.len() == 1 {
                push(&mut out, "point");
                for i in 0..part.len() {
                    push(&mut out, &part[i..=i]);
                }
            } else if let Some(digit) = part.strip_prefix('0') {
                push(&mut out, "oh");
                push(&mut out, digit);
            } else {
                push(&mut out, part);
            }
            at += len;
        }
    }
    out
}
/// Adds one word of letters and digits.
fn push(out: &mut String, word: &str) {
    if !out.is_empty() {
        out.push(' ');
    }
    if word.bytes().all(|b| b.is_ascii_digit()) {
        let digits = word.trim_start_matches('0');
        // Four digits are over 100 already, and more might not fit a number.
        if digits.len() < 4 {
            let n = digits.bytes().fold(0, |n, b| n * 10 + u32::from(b - b'0'));
            if n <= 100 {
                return push_words(out, n);
            }
        }
    }
    out.push_str(word);
}
/// The meters and centimeters after "size", and how many bytes they took. "178" is 1.78, but 100
/// and 200 are not heights in centimeters.
fn height(text: &str) -> Option<(&str, &str, usize)> {
    // JavaScript's \s, which differs from Rust's in these two.
    let rest =
        text.trim_start_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'));
    let skipped = text.len() - rest.len();
    if skipped == 0 {
        return None;
    }
    let bytes = rest.as_bytes();
    let digits = |from: usize| {
        bytes[from.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let whole = digits(0);
    let (whole, from, len) = match (whole, bytes.get(whole)) {
        (3, _) if bytes[0] == b'1' && &bytes[1..3] != b"00" => ("1", 1, 2),
        (0, Some(b'.')) => ("0", 1, digits(1)),
        (1, Some(b'.')) => (&rest[..1], 2, digits(2)),
        _ => return None,
    };
    let end = from + len;
    let joined = bytes
        .get(end)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    if !(1..=2).contains(&len) || joined {
        return None;
    }
    Some((whole, &rest[from..end], skipped + end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_said_in_words() {
        assert_eq!(words(0), "zero");
        assert_eq!(words(13), "thirteen");
        assert_eq!(words(20), "twenty");
        assert_eq!(words(42), "forty two");
        assert_eq!(words(100), "one hundred");
        assert_eq!(words(101), "101");
    }
    #[test]
    fn heights_are_read_as_they_are_said() {
        for (text, wanted) in [
            ("Size 1.78", "size one seventy eight"),
            ("size 178.", "size one seventy eight"),
            ("size 1.05", "size one oh five"),
            ("size 1.5 meters", "size one point five meters"),
            ("size .25", "size zero point two five"),
            ("size 100", "size one hundred"),
            ("size 200", "size 200"),
            ("size-178", "size 178"),
            ("resize 178", "resize 178"),
            ("size 1.785", "size one 785"),
            ("size 1.5m", "size one 5m"),
        ] {
            assert_eq!(normalize(text), wanted, "{text}");
        }
    }
    #[test]
    fn odd_text_is_safe() {
        assert_eq!(normalize(""), "");
        assert_eq!(normalize("帽子 ❤"), "");
        assert_eq!(normalize("size 帽 1"), "size one");
        assert_eq!(normalize("size "), "size");
        assert_eq!(
            normalize("000 007 99999999999999999999"),
            "zero seven 99999999999999999999"
        );
    }
    #[test]
    fn same_as_the_old_code() {
        let cases: Vec<(String, String)> =
            serde_json::from_str(include_str!("../tests/fixtures/text.json")).unwrap();
        assert!(cases.len() > 300);
        for (text, wanted) in cases {
            assert_eq!(normalize(&text), wanted, "{text:?}");
        }
    }
}
