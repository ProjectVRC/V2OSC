//! Which command a second, less certain transcript meant.

use crate::text::{TENS, UNITS, normalize};
use indexmap::{IndexMap, IndexSet};

/// Words where a near miss is another command, so they have to be right.
fn fixed(word: &str) -> bool {
    matches!(
        word,
        "hundred" | "half" | "full" | "point" | "oh" | "on" | "off" | "max"
    ) || UNITS.contains(&word)
        || TENS.contains(&word)
}

/// Twice the letters in common over all letters, from 0 to 1, or 0 when it is under `least`.
fn likeness(a: &str, b: &str, least: f64) -> f64 {
    if a == b {
        return 1.;
    }
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.is_empty() || b.is_empty() || a.len() > 256 || b.len() > 256 {
        return 0.;
    }
    let ratio = |same: usize| (2 * same) as f64 / (a.len() + b.len()) as f64;
    // Words this different in length don't need comparing.
    if ratio(a.len().min(b.len())) < least {
        return 0.;
    }
    let score = ratio(matches(a, b));
    if score < least { 0. } else { score }
}
/// Match contiguous blocks recursively, with the earliest match winning ties as in Python's
/// SequenceMatcher for short strings without junk characters.
fn matches(a: &[u8], b: &[u8]) -> usize {
    let (mut count, mut at, mut from) = (0, 0, 0);
    for i in 0..a.len() {
        if a.len() - i <= count {
            break;
        }
        for j in 0..b.len() {
            if b.len() - j <= count {
                break;
            }
            let n = a[i..].iter().zip(&b[j..]).take_while(|(x, y)| x == y);
            let n = n.count();
            if n > count {
                (count, at, from) = (n, i, j);
            }
        }
    }
    if count == 0 {
        return 0;
    }
    count + matches(&a[..at], &b[..from]) + matches(&a[at + count..], &b[from + count..])
}

/// Leaves out the words that can be said or not: "set hat to five percent" is "hat five".
fn plain<'a>(tokens: impl Iterator<Item = &'a str>, parts: &mut Vec<&'a str>) {
    parts.clear();
    // An empty phrase splits into one empty word.
    parts.extend(tokens.filter(|word| !word.is_empty()));
    if parts.first() == Some(&"set") {
        parts.remove(0);
    }
    if parts.last() == Some(&"percent") {
        parts.pop();
    }
    // The last "to" may be a "two".
    let mut left = parts.len();
    parts.retain(|word| {
        left -= 1;
        *word != "to" || left == 0
    });
}
/// Whether the words are `joined` when written together.
fn joins_to(words: &[&str], mut joined: &str) -> bool {
    for word in words {
        match joined.strip_prefix(word) {
            Some(rest) => joined = rest,
            None => return false,
        }
    }
    joined.is_empty()
}
/// The commands that are the same without the words `plain` drops, by what is left. Each is known
/// by the first one in the alphabet.
type Variants<'a, T> = IndexMap<Vec<&'a str>, (T, &'a str)>;
fn add<'a, T>(variants: &mut Variants<'a, T>, words: &[&'a str], info: T, phrase: &'a str) {
    if let Some((_, first)) = variants.get_mut(words) {
        *first = phrase.min(*first);
    } else {
        variants.insert(words.to_vec(), (info, phrase));
    }
}

/// How many words the wake word took, if it was heard at all. It may be split in two or joined.
fn wake_words(tokens: &[&str], wake: &str) -> Option<usize> {
    let wanted = wake.replace(' ', "");
    let len = wake.split(' ').count();
    let (mut best, mut cut) = (0., None);
    for count in [len, len + 1, len - 1] {
        if count < 1 || count >= tokens.len() {
            continue;
        }
        let heard = tokens[..count].concat();
        let least = if count == len { 0.7 } else { 0.8 };
        let score = likeness(&heard, &wanted, least);
        // Both are plain ASCII after normalize.
        let starts = count == len || heard.bytes().take(2).eq(wanted.bytes().take(2));
        if score > best && starts {
            best = score;
            cut = Some(count);
        }
    }
    cut
}

/// The command without the wake word, or None when it isn't clear enough to act on.
/// `exact` says whether a phrase is already a command as it is.
///
/// Only used after Vosk has independently recognized the configured wake word. `candidates` are
/// normalized.
pub fn retried_command(
    text: &str,
    wake: &str,
    candidates: &IndexSet<String>,
    exact: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let text = normalize(text);
    let tokens: Vec<&str> = text.split(' ').collect();
    let cut = wake_words(&tokens, &normalize(wake))?;
    let cmd = tokens[cut..].join(" ");
    if candidates.contains(&cmd) || exact(&cmd) {
        return Some(cmd);
    }
    let mut rest = Vec::new();
    plain(tokens[cut..].iter().copied(), &mut rest);
    let joined = rest.concat();

    // The same letters, though perhaps with other spaces: "rain bow" is "rainbow".
    let mut same = Variants::new();
    let mut target = Vec::new();
    for phrase in candidates {
        plain(phrase.split(' '), &mut target);
        if joins_to(&target, &joined) {
            add(&mut same, &target, (), phrase);
        }
    }
    if !same.is_empty() {
        let found = same.get(&rest).or(match same.len() {
            1 => same.values().next(),
            _ => None,
        });
        return found
            .map(|(_, phrase)| phrase.to_string())
            .filter(|p| !p.is_empty());
    }

    let mut similar = Variants::new();
    for phrase in candidates {
        plain(phrase.split(' '), &mut target);
        if target.len() != rest.len() || !target.iter().zip(&rest).all(|(w, a)| alike(w, a)) {
            continue;
        }
        let score = likeness(&joined, &target.concat(), 0.86);
        if score > 0. {
            add(&mut similar, &target, score, phrase);
        }
    }
    let mut similar: Vec<_> = similar.into_iter().collect();
    similar.sort_by(|(_, (a, _)), (_, (b, _))| b.total_cmp(a));
    let (words, (score, phrase)) = similar.first()?;
    if let Some((_, (next, _))) = similar.get(1)
        && score - next < 0.04
    {
        return None;
    }
    // Another command with the same letters and other spaces could have been meant just as well.
    let joined = words.concat();
    for other in candidates {
        plain(other.split(' '), &mut target);
        if target != *words && joins_to(&target, &joined) {
            return None;
        }
    }
    Some(phrase.to_string())
}
/// Whether `actual` can be a misheard `word`. Opposites and numbers can't.
fn alike(word: &str, actual: &str) -> bool {
    word == actual
        || !fixed(word)
            && !fixed(actual)
            && word.starts_with("un") == actual.starts_with("un")
            && likeness(actual, word, 0.7) > 0.
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    fn found(text: &str, wake: &str, candidates: &IndexSet<String>) -> String {
        retried_command(text, wake, candidates, &|_| false).unwrap_or_default()
    }

    /// What the Python app's matcher decided for its own test sentences, saved when that app was
    /// removed.
    #[test]
    fn second_tries_decide_as_the_python_app_did() {
        #[derive(Deserialize)]
        struct Saved {
            phrases: Vec<IndexSet<String>>,
            cases: Vec<(String, String, usize, String)>,
        }
        let saved: Saved =
            serde_json::from_str(include_str!("../tests/fixtures/retry-cases.json")).unwrap();
        assert_eq!(saved.cases.len(), 48);
        for (text, wake, set, wanted) in saved.cases {
            assert_eq!(found(&text, &wake, &saved.phrases[set]), wanted, "{text}");
        }
    }
    #[test]
    fn same_as_the_old_code() {
        type Case = (String, String, IndexSet<String>, Vec<String>, String);
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/fixtures/retry.json")).unwrap();
        assert!(cases.len() >= 400);
        for (text, wake, candidates, exact, wanted) in cases {
            let ours = retried_command(&text, &wake, &candidates, &|cmd| {
                exact.iter().any(|e| e == cmd)
            });
            assert_eq!(
                ours.unwrap_or_default(),
                wanted,
                "{text:?} after {wake:?} from {candidates:?}"
            );
        }
    }
    #[test]
    fn odd_text_is_safe() {
        let candidates = IndexSet::from(["", "set", "帽子", "hat on"].map(String::from));
        for text in ["", " ", "帽", "computer", "computer 帽", "computer set"] {
            found(text, "computer", &candidates);
            assert_eq!(found(text, "", &candidates), "");
        }
        let long = "computer ".to_string() + &"a".repeat(5000);
        assert_eq!(found(&long, "computer", &candidates), "");
    }
}
