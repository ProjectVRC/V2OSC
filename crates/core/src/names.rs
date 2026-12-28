//! The automatic names of an avatar's toggles.

use crate::{
    model::{Avatar, Control},
    setup::trim,
    text::normalize,
};
use indexmap::IndexMap;
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

/// Menus that say nothing about what is in them.
fn loose(control: &Control) -> bool {
    matches!(control.menu.as_deref(), Some("Other" | "Main"))
}
/// Names that only say it is a toggle, so the menu's name has to do.
pub(crate) fn filler(name: &str) -> bool {
    const FILLER: [&str; 11] = [
        "toggle",
        "enable",
        "enabled",
        "active",
        "activated",
        "on",
        "switch",
        "button",
        "bool",
        "radial",
        "slider",
    ];
    FILLER.iter().any(|word| word.eq_ignore_ascii_case(name))
}
/// Without "Enabled" and the like at the end.
fn short(name: &str) -> &str {
    const STATUS: [&str; 6] = [
        " Active",
        " Activated",
        " Enable",
        " Enabled",
        " Disable",
        " Disabled",
    ];
    let base = STATUS.iter().find_map(|end| name.strip_suffix(end));
    base.filter(|base| *base != "Is").unwrap_or(name)
}
fn menu(control: &Control) -> &str {
    control.menu.as_deref().unwrap_or_default()
}
/// The positions of the controls with the same key, in the order the keys first appear.
fn group_by<K: Hash + Eq>(controls: &[Control], key: impl Fn(&Control) -> K) -> Vec<Vec<usize>> {
    let mut groups: IndexMap<K, Vec<usize>> = IndexMap::new();
    for (i, control) in controls.iter().enumerate() {
        groups.entry(key(control)).or_default().push(i);
    }
    groups.into_values().collect()
}

/// `menus` holds the user's names for menus, by the menu's own name.
pub fn defaults(avatar: &Avatar, menus: &IndexMap<String, String>) -> Vec<Control> {
    let mut controls = avatar.controls.clone();
    let same = |c: &Control| (menu(c).to_owned(), short(&c.name).to_lowercase());
    for group in group_by(&controls, same) {
        let c = &mut controls[group[0]];
        let base = short(&c.name);
        if group.len() == 1 && !c.main && base != c.name {
            let base = base.to_owned();
            c.inverted = c.name.ends_with(" Disable") || c.name.ends_with(" Disabled");
            c.unset.inverted = false;
            c.name = base;
        }
    }
    for c in &mut controls {
        c.menu_was = c.menu.clone();
        if let Some(name) = menus.get(menu(c)).filter(|name| !name.is_empty()) {
            c.menu = Some(name.clone());
        }
        if !loose(c) && filler(&c.name) {
            let last = menu(c).rsplit('›').next().unwrap_or_default();
            c.name = trim(last).to_owned();
        }
    }
    // Things of the same name in several menus get as much of the menu's path as tells them apart.
    let plain: Vec<String> = controls.iter().map(|c| c.name.clone()).collect();
    for depth in 1..=3 {
        for group in group_by(&controls, |c| normalize(&c.name)) {
            let menus: HashSet<_> = group.iter().map(|&i| &controls[i].menu).collect();
            if menus.len() < 2 {
                continue;
            }
            let items: Vec<usize> = group
                .into_iter()
                .filter(|&i| !loose(&controls[i]))
                .collect();
            let names: Vec<String> = items
                .iter()
                .map(|&i| {
                    let mut parts: Vec<&str> = menu(&controls[i]).split('›').map(trim).collect();
                    parts.drain(..parts.len().saturating_sub(depth));
                    let last = normalize(parts.last().copied().unwrap_or_default()) + " ";
                    if (normalize(&plain[i]) + " ").starts_with(&last) {
                        parts.pop();
                    }
                    parts.push(&plain[i]);
                    parts.join(" ")
                })
                .collect();
            let apart = || {
                let names: HashSet<_> = names.iter().map(|name| normalize(name)).collect();
                let menus: HashSet<_> = items.iter().map(|&i| &controls[i].menu).collect();
                names.len() == menus.len()
            };
            if depth == 1 || apart() {
                for (i, name) in items.into_iter().zip(names) {
                    controls[i].name = name;
                }
            }
        }
    }
    let taken: HashSet<String> = controls
        .iter()
        .filter(|c| !loose(c))
        .map(|c| normalize(&c.name))
        .collect();
    for c in &mut controls {
        if loose(c) && taken.contains(&normalize(&c.name)) {
            c.name += " 2";
        }
    }
    for group in group_by(&controls, |c| (c.menu.clone(), c.name.to_lowercase())) {
        for (nth, i) in group.into_iter().enumerate() {
            if nth > 0 {
                controls[i].name += &format!(" {}", nth + 1);
            }
            controls[i].auto = Some(true);
        }
    }
    controls
}

/// The rows of the editor with their automatic names again, in the user's order. Controls the user
/// added and rows set to all avatars stay as they are.
pub fn reset(controls: Vec<Control>, fresh: Vec<Control>) -> Vec<Control> {
    let places: HashMap<String, usize> = controls
        .iter()
        .enumerate()
        .map(|(i, c)| (c.param.clone(), i))
        .collect();
    let mine: Vec<Control> = controls
        .into_iter()
        .filter(|c| c.custom || c.shared || c.source.as_ref().is_some_and(|s| !s.is_empty()))
        .collect();
    let taken: HashSet<String> = mine.iter().map(|c| c.param.clone()).collect();
    let mut rows: Vec<Control> = fresh
        .into_iter()
        .filter(|c| !taken.contains(&c.param))
        .chain(mine)
        .collect();
    rows.sort_by_key(|c| places.get(&c.param).copied().unwrap_or(usize::MAX));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::tests::{fixture, read, same};
    use serde_json::{Value, json};

    #[test]
    fn answers_as_the_old_code_did() {
        for (i, case) in fixture("names").iter().enumerate() {
            let controls = defaults(&read(&case["avatar"]), &read(&case["menus"]));
            same(controls, &case["result"], &format!("case {i}"));
        }
    }

    #[test]
    fn resetting_keeps_your_order_added_controls_and_shared_rows() {
        let rows = |rows: Value| -> Vec<Control> { read(&rows) };
        let fresh = ["Hat", "Top", "New", "Tail"].map(|n| json!({"param": n, "name": n}));
        let edited = rows(json!([
            {"param": "Tail", "name": "Wag", "removed": true},
            {"param": "Extra", "name": "Extra", "custom": true},
            {"param": "Top", "name": "Shirt", "shared": true},
            {"param": "Hat", "name": "x"},
        ]));
        let reset = reset(edited, rows(fresh.to_vec().into()));
        let found = reset.iter().map(|c| (c.name.as_str(), c.removed));
        let names = ["Tail", "Extra", "Shirt", "Hat", "New"];
        assert!(found.eq(names.map(|n| (n, false))));
    }

    #[test]
    fn automatic_labels_disambiguate_menu_paths_numbers_and_opposite_toggles() {
        let rows = [
            ("Left › Arm", "Toggle", "Left Arm"),
            ("Right › Arm", "Toggle", "Right Arm"),
            ("Other", "Pocket", "Pocket"),
            ("Other", "Pocket", "Pocket 2"),
            ("Other", "Sword", "Sword"),
            ("Other", "Sword Enabled", "Sword Enabled"),
            ("Other", "Face Disabled", "Face"),
            ("Main", "Is Enable", "Is Enable"),
            ("Hats", "Off", "Off"),
            ("Hats", "Enable", "Hats"),
        ];
        let avatar = Avatar {
            controls: read(
                &rows
                    .map(|(menu, name, _)| json!({"menu": menu, "name": name}))
                    .into(),
            ),
            ..Avatar::default()
        };
        let controls = defaults(&avatar, &IndexMap::new());
        let names = controls.iter().map(|c| c.name.as_str());
        assert!(names.eq(rows.map(|(_, _, name)| name)));
        assert!(controls[6].inverted);
    }
}
