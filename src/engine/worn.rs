//! The avatar being worn, prepared for commands. Made once, and again when something it is made of
//! changes, because the recognizer asks for its words four times a second.

use std::collections::HashSet;
use v2osc_core::{
    actions::game_data,
    library::aliases,
    model::{Avatar, Editor, Profile},
    setup,
    text::{normalize, words},
};

#[derive(Default)]
pub struct Worn {
    /// Without the presets that can't be said.
    pub view: Editor,
    /// Indexes of the controls voice may use, with the names each answers to.
    pub controls: Vec<(usize, Vec<String>)>,
    /// The names of each preset.
    pub presets: Vec<Vec<String>>,
    /// Avatars with their voice names.
    pub wear: Vec<(String, Vec<String>)>,
    /// Every name of a control or preset.
    pub taken: HashSet<String>,
    pub clashes: Vec<String>,
    /// What the recognizer should know, the wake word first.
    pub vocabulary: Vec<String>,
    /// Where the controls are.
    pub addresses: HashSet<String>,
}
/// Said around the names and numbers.
const WORDS: [&str; 22] = [
    "undo",
    "stop listening",
    "stay awake",
    "stay awake off",
    "switch back",
    "wear",
    "switch to",
    "set",
    "on",
    "off",
    "max",
    "to",
    "percent",
    "size",
    "zoom",
    "meters",
    "point",
    "and a half",
    "half",
    "full",
    "hundred",
    "clear chatbox",
];

/// Normalized, without empty ones and doubles.
fn names<'a>(all: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let all: indexmap::IndexSet<_> = all.into_iter().map(normalize).collect();
    all.into_iter().filter(|n| !n.is_empty()).collect()
}
fn with<'a>(name: &'a str, also: &'a [String]) -> impl Iterator<Item = &'a str> {
    std::iter::once(name).chain(also.iter().map(String::as_str))
}
impl Worn {
    pub fn new(avatar: Option<&Avatar>, avatars: &[Avatar], db: &Profile) -> Self {
        let mut view = avatar.map(|a| setup::editor(a, db)).unwrap_or_default();
        view.presets = setup::enabled_presets(view.presets);
        let mut worn = Worn {
            clashes: setup::clashes(&view),
            ..Default::default()
        };
        for a in avatars {
            let names = aliases(db, &a.id);
            if !names.is_empty() {
                worn.wear.push((a.id.clone(), names));
            }
        }
        for (i, c) in view.controls.iter().enumerate() {
            worn.addresses.extend(c.address.clone());
            if setup::active(c) {
                let menu = c.menu.as_deref().unwrap_or_default();
                let last = menu.rsplit('›').next().unwrap_or_default();
                let full = format!("{last} {}", c.name);
                worn.taken.extend(names(with(&c.name, &c.also)));
                let names = names(with(&c.name, &c.also).chain([full.as_str()]));
                worn.controls.push((i, names));
            }
        }
        for p in &view.presets {
            let names = names(with(&p.name, &p.also));
            worn.taken.extend(names.iter().cloned());
            worn.presets.push(names);
        }

        let mut spoken: Vec<&str> = vec![&db.settings.wake];
        spoken.extend(WORDS);
        let numbers: Vec<_> = (0..=100).map(words).collect();
        spoken.extend(numbers.iter().map(String::as_str));
        let on = |group: &str| db.game.groups.get(group).copied().unwrap_or(false);
        for (_, _, group, phrases) in &game_data().commands {
            if on(group) {
                spoken.extend(phrases.iter().map(String::as_str));
            }
        }
        spoken.push("say");
        if on("chat") {
            spoken.extend(db.game.chat.iter().map(super::say));
        }
        let wear = worn.wear.iter().flat_map(|(_, names)| names);
        spoken.extend(wear.map(String::as_str));
        for (i, _) in &worn.controls {
            let c = &view.controls[*i];
            spoken.extend(with(&c.name, &c.also));
            spoken.extend(c.menu.as_deref());
        }
        for p in &view.presets {
            spoken.extend(with(&p.name, &p.also));
        }
        worn.vocabulary = names(spoken);
        worn.view = view;
        worn
    }
}
