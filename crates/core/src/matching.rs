//! What a phrase about one control sets it to.

use crate::{
    Result,
    model::Kind,
    text::{TENS, UNITS, normalize},
};
use serde_json::Value;
use std::borrow::Cow;

/// `cmd` and `name` are normalized and without the wake word. `current` is the value as the control
/// shows it, which plain "hat" flips. Errors when it says nothing about this control, or two things.
///
/// A Float is always a fraction, and "on", "off" and a flip are true or false on an Int too.
pub fn match_control(cmd: &str, name: &str, kind: Kind, current: Option<&Value>) -> Result<Value> {
    // Most names aren't in the phrase at all, so this is where nearly every call ends.
    if name.is_empty() || !cmd.contains(name) {
        return Err("No matching command".into());
    }
    let (cmd, name) = (&*again(cmd), &*again(name));
    let float = kind == Kind::Float;
    let mut found = None;
    let mut count = 0;
    let mut add = |value: Value| {
        found = Some(value);
        count += 1;
    };
    if let Some(rest) = cmd.strip_prefix(name) {
        match rest {
            "" if !float => {
                if let Some(value) = current.filter(|v| !v.is_null()) {
                    add(Value::Bool(!truthy(value)));
                }
            }
            " on" if !float => add(Value::Bool(true)),
            " off" if !float => add(Value::Bool(false)),
            " max" if float => add(Value::from(1.)),
            " off" if float => add(Value::from(0.)),
            _ => {}
        }
    }
    if kind != Kind::Bool {
        // "tint 5", "tint to 5", "set tint 5" and "set tint to 5".
        for said in [Some(cmd), cmd.strip_prefix("set ")] {
            let Some(rest) = said
                .and_then(|s| s.strip_prefix(name))
                .and_then(|s| s.strip_prefix(' '))
            else {
                continue;
            };
            for part in [Some(rest), rest.strip_prefix("to ")].into_iter().flatten() {
                if float {
                    let part = part.strip_suffix(" percent").unwrap_or(part);
                    if let Some(n) = number(part).filter(|n| *n <= 100) {
                        add(Value::from(f64::from(n) / 100.));
                    }
                } else if let Some(n) = number(part).filter(|n| *n <= 255) {
                    add(Value::from(n));
                }
            }
        }
    }
    match found {
        Some(value) if count == 1 => Ok(value),
        Some(_) => Err("Ambiguous command".into()),
        None => Err("No matching command".into()),
    }
}
/// "size-178" is "size 178" once normalized, but a height when that is normalized again. Phrases
/// have always been normalized twice here, and nothing else changes the second time.
fn again(text: &str) -> Cow<'_, str> {
    if text.contains("size 1") {
        Cow::Owned(normalize(text))
    } else {
        Cow::Borrowed(text)
    }
}
/// What JavaScript takes for true.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}
/// The number a normalized phrase says: words up to a hundred, digits above.
fn number(part: &str) -> Option<u32> {
    match part {
        "half" => return Some(50),
        "full" | "hundred" | "a hundred" | "one hundred" => return Some(100),
        _ => {}
    }
    if part.starts_with(|c: char| c.is_ascii_digit()) {
        // Only what String(n) gives, so no leading zero or sign.
        return part
            .parse()
            .ok()
            .filter(|n| *n > 100 && !part.starts_with('0'));
    }
    let unit = |word: &str| {
        // "Two" at the end is easily heard as "to".
        let word = if word == "to" { "two" } else { word };
        UNITS.iter().position(|u| *u == word)
    };
    let ten = |word: &str| TENS.iter().position(|t| *t == word).map(|i| (i + 2) * 10);
    let n = match part.split_once(' ') {
        Some((tens, rest)) => ten(tens)? + unit(rest).filter(|n| (1..10).contains(n))?,
        None => unit(part).or_else(|| ten(part))?,
    };
    u32::try_from(n).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hat(cmd: &str) -> Result<Value> {
        match_control(cmd, "hat", Kind::Bool, Some(&json!(true)))
    }
    fn said(cmd: &str, name: &str, kind: Kind) -> Result<Value> {
        match_control(&normalize(cmd), name, kind, None)
    }

    #[test]
    fn punctuation_and_boolean_state() {
        assert_eq!(hat(&normalize("Hat on!")), Ok(json!(true)));
        assert_eq!(hat("hat"), Ok(json!(false)));
        assert!(hat("hat off please").is_err());
        assert!(match_control("hat", "hat", Kind::Bool, None).is_err());
        assert!(match_control("hat", "hat", Kind::Bool, Some(&Value::Null)).is_err());
    }
    #[test]
    fn numbers_respect_parameter_types() {
        assert_eq!(
            said("set tint to forty two percent", "tint", Kind::Float),
            Ok(json!(0.42))
        );
        assert_eq!(said("tint 45%", "tint", Kind::Float), Ok(json!(0.45)));
        assert_eq!(said("style 45", "style", Kind::Int), Ok(json!(45)));
        assert_eq!(said("style 255", "style", Kind::Int), Ok(json!(255)));
        assert_eq!(said("style on", "style", Kind::Int), Ok(json!(true)));
        assert!(said("tint 101", "tint", Kind::Float).is_err());
        assert!(said("style 256", "style", Kind::Int).is_err());
        assert!(said("hat 5", "hat", Kind::Bool).is_err());
    }
    #[test]
    fn a_missing_name_never_matches() {
        assert_eq!(hat(""), Err("No matching command".into()));
        assert_eq!(
            match_control(" on", "", Kind::Bool, None),
            Err("No matching command".into())
        );
    }
    #[test]
    fn same_as_the_old_code() {
        type Case = (String, String, Kind, Value, Value, Option<String>);
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/fixtures/matching.json")).unwrap();
        assert!(cases.len() > 1000);
        for (cmd, name, kind, current, value, error) in cases {
            let ours = match_control(&cmd, &name, kind, Some(&current));
            let same = match (&ours, &error) {
                (Err(ours), Some(error)) => ours == error,
                // 1.0 is saved as 1 by JavaScript.
                (Ok(ours), None) if ours.is_f64() => ours.as_f64() == value.as_f64(),
                (Ok(ours), None) => *ours == value,
                _ => false,
            };
            assert!(
                same,
                "{cmd:?} for {name:?} {kind:?} at {current}: {ours:?}, not {value} {error:?}"
            );
        }
    }
}
