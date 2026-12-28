//! What a name answers to when spoken, to find names in a shared file that would get in the way.
//! It has to agree with `matching`, which is what hears them.

use crate::{
    model::{Avatar, Control, Kind, Preset, Profile},
    setup::{active, editor, enabled_presets, key_of, renamed},
    text::{normalize, words},
};
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Which commands start with a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Takes {
    /// Only the name itself, as for a preset.
    Phrase,
    Kind(Kind),
    /// A control whose type is not known.
    Any,
}
impl Takes {
    fn int(self) -> bool {
        matches!(self, Takes::Any | Takes::Kind(Kind::Int))
    }
    fn float(self) -> bool {
        matches!(self, Takes::Any | Takes::Kind(Kind::Float))
    }
    /// Whether the name alone, or with "on", is a command.
    fn toggles(self) -> bool {
        matches!(self, Takes::Any | Takes::Kind(Kind::Bool | Kind::Int))
    }
    /// The more commands, the higher.
    fn size(self) -> u8 {
        match self {
            Takes::Phrase => 0,
            Takes::Kind(Kind::Bool) => 1,
            Takes::Kind(Kind::Float) => 2,
            Takes::Kind(Kind::Int) => 3,
            Takes::Any => 4,
        }
    }
}

/// The spoken amounts: for a number, and for a slider, which may also be followed by "percent".
struct Amounts {
    int: Vec<String>,
    float: Vec<String>,
    ints: HashSet<String>,
    floats: HashSet<String>,
    /// Every word that can come after a name.
    tail: HashSet<String>,
}
fn amounts() -> &'static Amounts {
    static AMOUNTS: OnceLock<Amounts> = OnceLock::new();
    AMOUNTS.get_or_init(|| {
        // "to" is also heard for "two", and the last four for fifty and one hundred.
        let spoken = |top: u32| {
            let mut out = Vec::new();
            for n in 0..=top {
                let said = words(n);
                if said == "two" || said.ends_with(" two") {
                    out.push(format!("{}to", &said[..said.len() - 3]));
                }
                out.push(said);
            }
            out.extend(["half", "full", "hundred", "a hundred"].map(String::from));
            out
        };
        let int = spoken(255);
        let float: Vec<String> = spoken(100)
            .into_iter()
            .flat_map(|w| [format!("{w} percent"), w])
            .collect();
        let tail = ["on", "off", "max", "to", "percent"]
            .into_iter()
            .chain(int.iter().flat_map(|w| w.split(' ')))
            .map(String::from)
            .collect();
        Amounts {
            ints: int.iter().cloned().collect(),
            floats: float.iter().cloned().collect(),
            int,
            float,
            tail,
        }
    })
}
/// Whether `test` holds for any command that a control or preset with this normalized name takes.
pub(crate) fn any_said(name: &str, takes: Takes, mut test: impl FnMut(&str) -> bool) -> bool {
    if (takes == Takes::Phrase || takes.toggles()) && test(name) {
        return true;
    }
    if takes == Takes::Phrase {
        return false;
    }
    let mut phrase = format!("{name} off");
    if test(&phrase) {
        return true;
    }
    for (wanted, end) in [(takes.toggles(), "on"), (takes.float(), "max")] {
        phrase.truncate(name.len() + 1);
        phrase.push_str(end);
        if wanted && test(&phrase) {
            return true;
        }
    }
    for (before, after) in [("", " "), ("", " to "), ("set ", " "), ("set ", " to ")] {
        phrase.clear();
        phrase.push_str(before);
        phrase.push_str(name);
        phrase.push_str(after);
        let start = phrase.len();
        for (wanted, list) in [
            (takes.int(), &amounts().int),
            (takes.float(), &amounts().float),
        ] {
            for amount in list.iter().filter(|_| wanted) {
                phrase.truncate(start);
                phrase.push_str(amount);
                if test(&phrase) {
                    return true;
                }
            }
        }
    }
    false
}
/// The same question for one command, without going through all of them.
pub(crate) fn is_said(name: &str, takes: Takes, phrase: &str) -> bool {
    if phrase == name {
        return takes == Takes::Phrase || takes.toggles();
    }
    if takes == Takes::Phrase {
        return false;
    }
    let after = |text: &str| -> Option<usize> {
        let rest = text.strip_prefix(name)?.strip_prefix(' ')?;
        Some(phrase.len() - rest.len())
    };
    let amount = |rest: &str| {
        let is = |w: &str| {
            takes.int() && amounts().ints.contains(w)
                || takes.float() && amounts().floats.contains(w)
        };
        is(rest) || rest.strip_prefix("to ").is_some_and(is)
    };
    if let Some(rest) = after(phrase).map(|at| &phrase[at..])
        && (rest == "off"
            || rest == "on" && takes.toggles()
            || rest == "max" && takes.float()
            || amount(rest))
    {
        return true;
    }
    phrase
        .strip_prefix("set ")
        .and_then(after)
        .is_some_and(|at| amount(&phrase[at..]))
}
/// Two names can only share a command when this is equal, which spares comparing all of them.
fn stem(name: &str) -> String {
    let mut parts: Vec<&str> = name.split(' ').collect();
    let unset = |parts: &mut Vec<&str>| {
        let sets = parts.iter().take_while(|p| **p == "set").count();
        parts.drain(..sets);
    };
    unset(&mut parts);
    while parts.last().is_some_and(|p| amounts().tail.contains(*p)) {
        parts.pop();
    }
    unset(&mut parts);
    parts.join(" ")
}
fn overlap(a: &Entry, b: &Entry) -> bool {
    if a.name == b.name {
        return true;
    }
    let (few, many) = if a.takes.size() <= b.takes.size() {
        (a, b)
    } else {
        (b, a)
    };
    any_said(&few.name, few.takes, |phrase| {
        is_said(&many.name, many.takes, phrase)
    })
}

/// Which control, preset or voice name a phrase belongs to. Presets are counted per kind, in the
/// order they are saved.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    Control(String),
    Own(usize),
    Shared(usize),
    Wear(String),
}
/// Where a phrase is in its `View`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum What {
    Control(usize),
    Preset(usize),
    /// A voice name, normalized.
    Word(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub owner: Owner,
    /// Normalized, and never empty.
    pub name: String,
    pub takes: Takes,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// It is one of V2OSC's own commands.
    Reserved,
    /// Something of the user's answers to it.
    Clashing,
}
/// Whether a name takes a command of V2OSC itself. Remembers the answers, since the same names come
/// back for each avatar and there are thousands of commands to try for each.
pub(crate) struct Reserved<'a> {
    check: &'a dyn Fn(&str) -> bool,
    known: HashMap<(String, Takes), bool>,
}
impl<'a> Reserved<'a> {
    pub fn new(check: &'a dyn Fn(&str) -> bool) -> Self {
        Reserved {
            check,
            known: HashMap::new(),
        }
    }
    fn takes(&mut self, entry: &Entry) -> bool {
        *self
            .known
            .entry((entry.name.clone(), entry.takes))
            .or_insert_with(|| any_said(&entry.name, entry.takes, self.check))
    }
}
/// Those of the new entries that take a command away from an old one, or from the app itself, as
/// places in `list`. `fresh` says for each entry whether it is new.
pub(crate) fn collisions(
    list: &[Entry],
    fresh: &[bool],
    reserved: &mut Reserved,
) -> Vec<(usize, Why)> {
    if !fresh.contains(&true) {
        return Vec::new();
    }
    let mut near: HashMap<String, Vec<&Entry>> = HashMap::new();
    for (entry, _) in list.iter().zip(fresh).filter(|(_, fresh)| !**fresh) {
        near.entry(stem(&entry.name)).or_default().push(entry);
    }
    let mut out = Vec::new();
    for (i, entry) in list.iter().enumerate().filter(|(i, _)| fresh[*i]) {
        if reserved.takes(entry) {
            out.push((i, Why::Reserved));
        } else if near.get(&stem(&entry.name)).is_some_and(|rivals| {
            rivals
                .iter()
                .any(|o| o.owner != entry.owner && overlap(entry, o))
        }) {
            out.push((i, Why::Clashing));
        }
    }
    out
}

/// A control as it can be spoken to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heard {
    pub control: Control,
    pub key: String,
    /// The editor makes up its name, so the saved one is never heard.
    pub quiet: bool,
}
/// What can be said on one avatar.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub controls: Vec<Heard>,
    pub presets: Vec<(Owner, Preset)>,
}
fn enabled(presets: Vec<(Owner, Preset)>) -> Vec<(Owner, Preset)> {
    let mut owners = Vec::with_capacity(presets.len());
    let mut tagged = Vec::with_capacity(presets.len());
    for (owner, mut preset) in presets {
        // Survives the filter, so the ones that are left can be told apart. Nobody saves these.
        preset.other.clear();
        preset.other.insert("owner".into(), owners.len().into());
        owners.push(owner);
        tagged.push(preset);
    }
    enabled_presets(tagged)
        .into_iter()
        .filter_map(|mut preset| {
            let at = preset.other.remove("owner")?.as_u64()?;
            Some((owners.get(at as usize)?.clone(), preset))
        })
        .collect()
}
/// What can be said while wearing an avatar from the scan.
pub(crate) fn worn_view(avatar: &Avatar, db: &Profile) -> View {
    let v = editor(avatar, db);
    let (mut own, mut shared) = (0, 0);
    let presets = v
        .presets
        .into_iter()
        .map(|p| {
            let count = if p.global { &mut shared } else { &mut own };
            let at = *count;
            *count += 1;
            let owner = if p.global { Owner::Shared } else { Owner::Own };
            (owner(at), p)
        })
        .collect();
    let controls = v
        .controls
        .into_iter()
        .map(|control| Heard {
            key: control
                .key
                .clone()
                .unwrap_or_else(|| key_of(&control.param)),
            control,
            quiet: false,
        })
        .collect();
    View {
        controls,
        presets: enabled(presets),
    }
}
/// The same from the saved rows alone, for avatars the scan has not seen or that changed since. With
/// `scanned` set, the editor names the automatic ones. Without an ID, what every avatar shares.
pub(crate) fn saved_view(db: &Profile, id: &str, scanned: bool) -> View {
    let setup = db.setups.get(id).filter(|_| !id.is_empty());
    // The same parameter before the same one under another tag, as the editor does.
    let mut shared: HashMap<String, &Control> = HashMap::new();
    for c in &db.shared {
        shared.entry(key_of(&c.param)).or_insert(c);
    }
    let shared_for = |row: &Control, key: &str| {
        let exact = db.shared.iter().find(|c| c.param == row.param);
        exact.or_else(|| shared.get(key).copied())
    };
    let rows: Vec<&Control> = match setup {
        Some(setup) => setup.controls.iter().collect(),
        None if id.is_empty() => db.shared.iter().collect(),
        None => Vec::new(),
    };
    let filled = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
    let controls = rows
        .into_iter()
        .map(|row| {
            let key = key_of(&row.param);
            let mut c = shared_for(row, &key).unwrap_or(row).clone();
            c.param = row.param.clone();
            // An automatic name stays each avatar's own.
            if c.auto == Some(true) {
                c.name.clone_from(&row.name);
            }
            let auto = c.auto == Some(true);
            if auto
                && row.auto == Some(true)
                && let Some(name) = renamed(db, &key, &row.param)
            {
                c.name = name.clone();
            }
            let menu = filled(&c.menu_was)
                .or_else(|| filled(&c.menu))
                .unwrap_or_default();
            let renamed = db.menus.get(&menu).filter(|m| !m.is_empty());
            c.menu = Some(renamed.unwrap_or(&menu).clone());
            c.menu_was = Some(menu);
            Heard {
                control: c,
                key,
                quiet: scanned && auto,
            }
        })
        .collect();
    let own = setup.map_or(&[][..], |s| &s.presets).iter().enumerate();
    let all = db.presets.iter().enumerate();
    let presets = own
        .map(|(i, p)| (Owner::Own(i), p.clone()))
        .chain(all.map(|(i, p)| (Owner::Shared(i), p.clone())))
        .collect();
    View {
        controls,
        presets: enabled(presets),
    }
}
/// Every name that can be said, with `wear` the voice names by avatar.
pub(crate) fn phrases_of(view: &View, wear: &IndexMap<String, String>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut add = |owner: Owner, names: &mut dyn Iterator<Item = String>, takes, what: What| {
        let start = out.len();
        for name in names {
            if !name.is_empty() && !out[start..].iter().any(|e| e.name == name) {
                out.push(Entry {
                    owner: owner.clone(),
                    name,
                    takes,
                    what: what.clone(),
                });
            }
        }
    };
    for (i, heard) in view.controls.iter().enumerate() {
        let c = &heard.control;
        if !active(c) {
            continue;
        }
        let named = (!heard.quiet).then(|| {
            let menu = c.menu.as_deref().unwrap_or_default();
            let last = menu.rsplit('›').next().unwrap_or_default();
            [normalize(&c.name), normalize(&format!("{last} {}", c.name))]
        });
        add(
            Owner::Control(c.param.clone()),
            &mut named
                .into_iter()
                .flatten()
                .chain(c.also.iter().map(|w| normalize(w))),
            c.kind.map_or(Takes::Any, Takes::Kind),
            What::Control(i),
        );
    }
    for (i, (owner, p)) in view.presets.iter().enumerate() {
        add(owner.clone(), &mut names(p), Takes::Phrase, What::Preset(i));
    }
    for (id, text) in wear {
        for word in text.split(',').map(normalize).filter(|w| !w.is_empty()) {
            add(
                Owner::Wear(id.clone()),
                &mut ["wear ", "switch to "].iter().map(|s| format!("{s}{word}")),
                Takes::Phrase,
                What::Word(word.clone()),
            );
        }
    }
    out
}
/// A preset's name and other phrases, normalized.
pub(crate) fn names(p: &Preset) -> impl Iterator<Item = String> + '_ {
    std::iter::once(&p.name)
        .chain(&p.also)
        .map(|n| normalize(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{actions::lookup, matching::match_control};
    use serde_json::{Value, json};

    fn takes(kind: &Value) -> Takes {
        match kind.as_str() {
            None => Takes::Phrase,
            Some("Bool") => Takes::Kind(Kind::Bool),
            Some("Int") => Takes::Kind(Kind::Int),
            Some("Float") => Takes::Kind(Kind::Float),
            Some(_) => Takes::Any,
        }
    }
    fn all(name: &str, takes: Takes) -> HashSet<String> {
        let mut out = HashSet::new();
        any_said(name, takes, |phrase| {
            out.insert(phrase.to_string());
            false
        });
        out
    }

    #[test]
    fn the_phrases_worked_out_for_a_name_are_those_match_takes() {
        let probes = [
            "on",
            "off",
            "max",
            "",
            "half",
            "to half",
            "full percent",
            "a hundred",
            "to",
            "twenty to",
            "fifty percent",
            "101",
            "255",
            "256",
            "to 135",
            "set",
            "up",
        ];
        for name in ["hat", "hat two", "set", "size"] {
            for kind in [Kind::Bool, Kind::Int, Kind::Float] {
                let all = all(name, Takes::Kind(kind));
                let zero = Value::from(0);
                let heard = |cmd: &str| match_control(cmd, name, kind, Some(&zero)).is_ok();
                for start in ["", "set "] {
                    for probe in probes {
                        let cmd = format!("{start}{name} {probe}");
                        let cmd = cmd.trim();
                        if normalize(cmd) == cmd {
                            assert_eq!(all.contains(cmd), heard(cmd), "{kind:?}: {cmd}");
                        }
                    }
                }
                for cmd in all.iter().filter(|cmd| normalize(cmd) == **cmd) {
                    assert!(heard(cmd), "{kind:?}: {cmd}");
                }
            }
        }
    }
    #[test]
    fn asking_for_one_command_agrees_with_going_through_all() {
        let names = [
            "hat",
            "hat two",
            "set",
            "set hat",
            "set hat to",
            "hat to",
            "to",
        ];
        let kinds = [
            Takes::Phrase,
            Takes::Kind(Kind::Bool),
            Takes::Kind(Kind::Int),
            Takes::Kind(Kind::Float),
            Takes::Any,
        ];
        let sets: Vec<_> = names
            .iter()
            .flat_map(|name| kinds.map(|takes| (*name, takes, all(name, takes))))
            .collect();
        for (name, takes, set) in &sets {
            for phrase in sets.iter().flat_map(|(_, _, other)| other) {
                let wanted = set.contains(phrase);
                assert_eq!(is_said(name, *takes, phrase), wanted, "{name}: {phrase}");
            }
        }
    }
    #[test]
    fn same_as_the_old_code() {
        let cases = match std::env::var("V2OSC_CASES") {
            Ok(path) => std::fs::read_to_string(path).unwrap(),
            Err(_) => include_str!("../tests/fixtures/phrases.json").into(),
        };
        let cases: Vec<Value> = serde_json::from_str(&cases).unwrap();
        let reserved = |cmd: &str| lookup(cmd).is_some() || cmd == "undo" || cmd.starts_with("say");
        let entry = |v: &Value| Entry {
            owner: Owner::Wear(v["owner"].as_str().unwrap().into()),
            name: v["name"].as_str().unwrap().into(),
            takes: takes(&v["type"]),
            what: What::Preset(0),
        };
        let mut seen = 0;
        for case in &cases {
            if case["kind"] == "said" {
                let all = all(case["name"].as_str().unwrap(), takes(&case["type"]));
                let mut all: Vec<_> = all.into_iter().collect();
                all.sort();
                assert_eq!(json!(all), case["all"]);
            } else if case["kind"] == "clash" {
                let rows = |key: &str| case[key].as_array().unwrap().iter().map(entry);
                let list: Vec<Entry> = rows("fresh").chain(rows("old")).collect();
                let new = rows("fresh").len();
                let fresh: Vec<bool> = (0..list.len()).map(|i| i < new).collect();
                let found = collisions(&list, &fresh, &mut Reserved::new(&reserved));
                let found: Vec<_> = found
                    .into_iter()
                    .map(|(i, why)| (i, format!("{why:?}").to_lowercase()))
                    .collect();
                assert_eq!(json!(found), case["found"], "{case}");
            } else {
                continue;
            }
            seen += 1;
        }
        assert!(seen > 100);
    }
}
