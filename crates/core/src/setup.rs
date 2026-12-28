//! An avatar's toggles and presets with the user's changes applied, and saving them.

use crate::{
    Result,
    model::{
        Avatar, AvatarSetup, Control, Editor, Kind, Moved, Parameter, Preset, Profile, SaveActions,
        Step, plain, truthy,
    },
    names::{defaults, filler},
    text::normalize,
};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
    sync::LazyLock,
};

/// The parameter without the tag VRCFury gives it on each upload.
pub fn key_of(param: &str) -> String {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i-u:VF[0-9]*_|VF_[a-z0-9]{8}_)+").unwrap());
    TAG.replace(param, "").into_owned()
}
/// Whether voice can use it.
pub fn active(control: &Control) -> bool {
    !control.removed && control.voice != Some(false)
}
/// VRChat's value as the control shows it, or the other way round.
pub fn shown(control: &Control, value: Option<&Value>) -> Option<Value> {
    let value = value.filter(|v| !v.is_null())?;
    Some(if control.inverted {
        Value::Bool(!truthy(value))
    } else {
        value.clone()
    })
}
/// Without the spaces around it, as JavaScript sees spaces.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}
fn words(list: &[String]) -> Vec<String> {
    let list = list.iter().map(|word| trim(word));
    list.filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}
fn filled(text: &Option<String>) -> Option<&String> {
    text.as_ref().filter(|text| !text.is_empty())
}

/// Finds an avatar's parameters by name, or by the name without its tag when only one has that.
struct Resolver<'a> {
    by_name: HashMap<&'a str, &'a Parameter>,
    by_key: HashMap<&'a str, Option<&'a Parameter>>,
}
impl<'a> Resolver<'a> {
    fn new(params: &'a [Parameter]) -> Self {
        let mut by_key = HashMap::new();
        for p in params {
            by_key
                .entry(p.key.as_str())
                .and_modify(|found| *found = None)
                .or_insert(Some(p));
        }
        Resolver {
            by_name: params.iter().map(|p| (p.param.as_str(), p)).collect(),
            by_key,
        }
    }
    fn only(&self, key: &str) -> Option<&'a Parameter> {
        self.by_key.get(key).copied().flatten()
    }
    fn find(&self, name: &str) -> Option<&'a Parameter> {
        let found = self.by_name.get(name).copied();
        found.or_else(|| self.only(&key_of(name)))
    }
}

/// Whether a saved control can stand for a parameter of this type. Older profiles don't say.
fn fits(control: &Control, kind: Kind) -> bool {
    match control.kind {
        Some(saved) => saved == kind,
        None => !control.other.contains_key("type"),
    }
}
/// A saved control on this avatar: what the file says, then what the user changed, then where the
/// parameter is now.
fn placed(
    saved: &Control,
    base: Option<&Control>,
    p: &Parameter,
    db: &Profile,
    params: &Resolver,
) -> Control {
    let mut c = saved.clone();
    if let Some(base) = base {
        if c.unset.main {
            c.main = base.main;
            c.unset.main = base.unset.main;
        }
        if c.unset.inverted {
            c.inverted = base.inverted;
            c.unset.inverted = base.unset.inverted;
        }
        c.voice = c.voice.or(base.voice);
        for (key, value) in &base.other {
            c.other.entry(key).or_insert_with(|| value.clone());
        }
    }
    let menu = base
        .filter(|_| !saved.custom)
        .and_then(|base| filled(&base.menu_was))
        .or(filled(&saved.menu_was))
        .or(filled(&saved.menu))
        .map_or("Other", String::as_str);
    let automatic = saved.auto.unwrap_or_else(|| {
        !saved.custom && !saved.chosen && base.is_some_and(|base| base.name == saved.name)
    });
    if let Some(base) = base
        && automatic
    {
        let carried = params.only(&p.key).and_then(|_| db.renames.get(&p.key));
        c.name = carried
            .filter(|name| !name.is_empty())
            .unwrap_or(&base.name)
            .clone();
    }
    c.auto = Some(automatic);
    let renamed = db.menus.get(menu).filter(|name| !name.is_empty());
    c.menu = Some(renamed.map_or(menu, String::as_str).to_owned());
    c.menu_was = Some(menu.to_owned());
    c.more = c
        .extra
        .iter()
        .map(|saved| Moved {
            saved: saved.clone(),
            param: params
                .find(saved)
                .map_or(saved, |found| &found.param)
                .clone(),
        })
        .collect();
    c.param = p.param.clone();
    c.key = Some(p.key.clone());
    c.index = Some(p.index);
    c.kind = Some(p.kind);
    c.address = Some(p.address.clone());
    c.label = Some(p.label.clone());
    c.other.extend(p.other.clone());
    c
}

fn kind_of(step: &Step) -> Kind {
    match step.value {
        _ if step.int => Kind::Int,
        Value::Bool(_) => Kind::Bool,
        _ => Kind::Float,
    }
}
/// "left" or "right", when the parameter is for one side.
fn side(param: &str) -> Option<String> {
    static HUMP: LazyLock<Regex> = LazyLock::new(|| Regex::new("([a-z])([A-Z])").unwrap());
    static SIDE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("(?:^|[^a-z])(left|right)(?:$|[^a-z])").unwrap());
    let text = HUMP.replace_all(param, "$1 $2").to_lowercase();
    SIDE.captures(&text).map(|found| found[1].to_owned())
}
/// The one control of that name, for a step of a shared preset whose parameter isn't here.
fn namesake<'a>(step: &Step, kind: Kind, controls: &'a [Control]) -> Option<&'a Control> {
    let vague = |name: &str| filler(name) && !name.eq_ignore_ascii_case("activated");
    let name = filled(&step.name).filter(|name| !vague(name))?;
    let (name, wanted) = (normalize(name), side(&step.param));
    let mut same = controls.iter().filter(|c| {
        !c.removed
            && c.kind == Some(kind)
            && normalize(&c.name) == name
            && match (&wanted, side(&c.param)) {
                (Some(wanted), Some(side)) => *wanted == side,
                _ => true,
            }
    });
    same.next().filter(|_| same.next().is_none())
}
/// The preset with the steps this avatar can take apart from the others.
fn sorted_steps(preset: &Preset, controls: &[Control], params: &Resolver) -> Preset {
    let (mut steps, mut elsewhere) = (Vec::new(), Vec::new());
    for step in &preset.steps {
        let kind = kind_of(step);
        let mut target = params
            .find(&step.param)
            .filter(|p| p.kind == kind)
            .and_then(|p| controls.iter().find(|c| c.param == p.param));
        if target.is_none()
            && preset.global
            && params.find(&step.param).is_none()
            && !params.by_key.contains_key(key_of(&step.param).as_str())
        {
            target = namesake(step, kind, controls);
        }
        match target.filter(|c| !c.removed) {
            Some(c) => steps.push(Step {
                param: c.param.clone(),
                source: Some(step.param.clone()),
                ..step.clone()
            }),
            None => elsewhere.push(step.clone()),
        }
    }
    Preset {
        name: preset.name.clone(),
        also: preset.also.clone(),
        steps,
        global: preset.global,
        elsewhere,
        other: preset.other.clone(),
    }
}

pub fn editor(avatar: &Avatar, db: &Profile) -> Editor {
    let nothing = AvatarSetup::default();
    let local = db.setups.get(&avatar.id).unwrap_or(&nothing);
    let params = Resolver::new(&avatar.params);
    let generated = defaults(avatar, &db.menus);
    let bases: HashMap<&str, &Control> = generated.iter().map(|c| (c.param.as_str(), c)).collect();
    let mut shared: HashMap<&str, &Control> = HashMap::new();
    for row in &db.shared {
        if let Some(target) = params.find(&row.param)
            && row.kind == Some(target.kind)
        {
            shared.insert(&target.param, row);
        }
    }

    let mut controls = Vec::new();
    let mut used = HashSet::new();
    for entry in local.controls.iter().chain(&db.shared).chain(&generated) {
        let Some(p) = params.find(&entry.param) else {
            continue;
        };
        let saved = shared.get(p.param.as_str()).copied().unwrap_or(entry);
        if used.contains(p.param.as_str()) || !fits(saved, p.kind) {
            continue;
        }
        used.insert(p.param.as_str());
        let base = bases.get(p.param.as_str()).copied();
        controls.push(placed(saved, base, p, db, &params));
    }
    if let Some(order) = &local.order {
        let places: HashMap<String, usize> = order
            .iter()
            .enumerate()
            .map(|(i, name)| (key_of(name), i))
            .collect();
        let place = |c: &Control| c.key.as_ref().and_then(|key| places.get(key)).copied();
        controls.sort_by_key(|c| place(c).unwrap_or(usize::MAX));
    }

    // Slots say how the avatar's own presets and the shared ones are mixed.
    let mut own: VecDeque<&Preset> = local.presets.iter().collect();
    let mut global: VecDeque<&Preset> = db.presets.iter().collect();
    let slots = local.slots.iter().flatten();
    let mut presets: Vec<&Preset> = slots
        .filter_map(|&shared| if shared { &mut global } else { &mut own }.pop_front())
        .collect();
    presets.extend(own);
    presets.extend(global);
    Editor {
        id: avatar.id.clone(),
        name: avatar.name.clone(),
        params: avatar.params.clone(),
        presets: presets
            .into_iter()
            .map(|p| sorted_steps(p, &controls, &params))
            .collect(),
        controls,
    }
}

pub fn save_setup(
    db: &mut Profile,
    avatar: &Avatar,
    mut controls: Vec<Control>,
    presets: Vec<Preset>,
    actions: &SaveActions,
) {
    let previous = editor(avatar, db);
    let original: HashMap<String, String> = defaults(avatar, &db.menus)
        .into_iter()
        .map(|c| (c.param, c.name))
        .collect();
    let mut before: HashMap<&str, &Control> = HashMap::new();
    for c in &previous.controls {
        before.entry(&c.param).or_insert(c);
    }
    for c in &mut controls {
        let Some(old) = before.get(c.param.as_str()) else {
            continue;
        };
        if c.custom || old.name == c.name {
            continue;
        }
        let automatic = original.get(&c.param) == Some(&c.name);
        c.auto = Some(automatic);
        let base = key_of(&c.param);
        // A name can only follow a parameter that is alone in having it.
        if avatar.params.iter().filter(|p| p.key == base).count() != 1 {
            continue;
        }
        if automatic {
            db.renames.shift_remove(&base);
        } else {
            db.renames.insert(base, c.name.clone());
        }
    }

    let replaced: HashSet<String> = previous
        .controls
        .iter()
        .chain(&controls)
        .filter(|c| c.shared)
        .map(|c| &c.param)
        .chain(&actions.deleted)
        .map(|param| key_of(param))
        .collect();
    controls.retain(|c| !c.param.is_empty());
    for c in &mut controls {
        c.also = words(&c.also);
    }
    db.shared.retain(|c| !replaced.contains(&key_of(&c.param)));
    db.shared
        .extend(controls.iter().filter(|c| c.shared).cloned());

    let mut names: HashMap<&str, &str> = HashMap::new();
    for c in &controls {
        names.entry(&c.param).or_insert(&c.name);
    }
    let slots = presets.iter().map(|p| p.global).collect();
    let (global, own): (Vec<Preset>, Vec<Preset>) = presets
        .into_iter()
        .map(|mut p| {
            p.name = trim(&p.name).to_owned();
            p.also = words(&p.also);
            for step in &mut p.steps {
                if filled(&step.name).is_none() {
                    step.name = names
                        .get(step.param.as_str())
                        .map(|name| (*name).to_owned());
                }
                // The parameter it was made with is what other avatars know it by.
                if let Some(source) = filled(&step.source)
                    && p.global
                {
                    step.param = source.clone();
                }
            }
            p.steps.append(&mut p.elsewhere);
            p
        })
        .partition(|p| p.global);
    db.presets = global;

    let here: HashSet<String> = previous.controls.iter().map(|c| key_of(&c.param)).collect();
    let setup = db.setups.entry(avatar.id.clone()).or_default();
    // What this version of the avatar doesn't have may be back in the next one.
    let missing: Vec<Control> = std::mem::take(&mut setup.controls)
        .into_iter()
        .filter(|c| !here.contains(&key_of(&c.param)))
        .collect();
    setup.order = Some(controls.iter().map(|c| c.param.clone()).collect());
    setup.controls = controls.into_iter().filter(|c| !c.shared).collect();
    setup.controls.extend(missing);
    setup.presets = own;
    setup.slots = Some(slots);
}

/// One value to send, checked against its type and range.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub index: usize,
    pub param: String,
    pub address: String,
    pub kind: Kind,
    pub value: Value,
}
/// What JavaScript's Number makes of it, or None when that isn't a number.
fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        None | Some(Value::Null) => Some(0.),
        Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) if trim(s).is_empty() => Some(0.),
        Some(Value::String(s)) => trim(s).parse().ok(),
        Some(Value::Array(_) | Value::Object(_)) => None,
    }
}
fn checked(kind: Kind, value: Option<&Value>) -> Result<Value> {
    if kind == Kind::Bool {
        return Ok(Value::Bool(value.is_some_and(truthy)));
    }
    let most = if kind == Kind::Int { 255. } else { 1. };
    number(value)
        .filter(|n| (0. ..=most).contains(n) && (kind == Kind::Float || n.fract() == 0.))
        .map(plain)
        .ok_or_else(|| "Value out of range".into())
}
/// What the steps send, extras included, with the things that turn off first. `extras` replaces the
/// saved extras of the controls it names.
pub fn changes(
    view: &Editor,
    steps: &[Step],
    extras: &HashMap<String, Vec<String>>,
) -> Result<Vec<Update>> {
    let params: HashMap<&str, &Parameter> =
        view.params.iter().map(|p| (p.param.as_str(), p)).collect();
    let explicit: HashSet<&str> = steps.iter().map(|s| s.param.as_str()).collect();
    let mut updates: IndexMap<&str, Update> = IndexMap::new();
    for step in steps {
        let c = view
            .controls
            .iter()
            .find(|c| c.param == step.param && !c.removed)
            .ok_or("Save the control first.")?;
        let raw = shown(c, Some(&step.value));
        let linked = extras.get(&c.param).unwrap_or(&c.extra);
        for name in std::iter::once(&c.param).chain(linked) {
            let moved = || {
                let there = c.more.iter().find(|m| m.saved == *name)?;
                params.get(there.param.as_str())
            };
            let Some(p) = params.get(name.as_str()).or_else(moved) else {
                continue;
            };
            // A step of its own decides over being an extra.
            if Some(p.kind) != c.kind || (p.param != c.param && explicit.contains(p.param.as_str()))
            {
                continue;
            }
            // An extra that is a control itself may be the other way round.
            let target = match view.controls.iter().find(|row| row.param == p.param) {
                Some(other) => Cow::Owned(shown(other, Some(&step.value))),
                None => Cow::Borrowed(&raw),
            };
            let value = checked(p.kind, Option::as_ref(&target))?;
            if updates
                .get(p.address.as_str())
                .is_some_and(|there| there.value != value)
            {
                return Err(format!("Conflicting changes to {}", p.label));
            }
            let update = Update {
                index: p.index,
                param: p.param.clone(),
                address: p.address.clone(),
                kind: p.kind,
                value,
            };
            updates.insert(&p.address, update);
        }
    }
    let mut updates: Vec<Update> = updates.into_values().collect();
    updates.sort_by_key(|update| truthy(&update.value));
    Ok(updates)
}
fn phrases<'a>(name: &'a String, also: &'a [String]) -> impl Iterator<Item = String> + 'a {
    std::iter::once(name)
        .chain(also)
        .map(|word| normalize(word))
}
/// Names that more than one thing answers to.
pub fn clashes(view: &Editor) -> Vec<String> {
    let controls = view.controls.iter().filter(|c| active(c));
    let mut times: IndexMap<String, usize> = IndexMap::new();
    let mut twice = indexmap::IndexSet::new();
    for names in controls
        .map(|c| (&c.name, &c.also))
        .chain(view.presets.iter().map(|p| (&p.name, &p.also)))
        .map(|(name, also)| phrases(name, also).collect::<indexmap::IndexSet<_>>())
    {
        for name in names.into_iter().filter(|name| !name.is_empty()) {
            let count = times.entry(name.clone()).or_default();
            *count += 1;
            if *count > 1 {
                twice.insert(name);
            }
        }
    }
    twice.into_iter().collect()
}
/// The presets that can be said: with steps, and an avatar's own before a global one of that name.
pub fn enabled_presets(mut presets: Vec<Preset>) -> Vec<Preset> {
    let own: HashSet<String> = presets
        .iter()
        .filter(|p| !p.global)
        .flat_map(|p| phrases(&p.name, &p.also))
        .collect();
    presets.retain(|p| {
        !p.steps.is_empty() && (!p.global || !phrases(&p.name, &p.also).any(|n| own.contains(&n)))
    });
    presets
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde::{Serialize, de::DeserializeOwned};
    use serde_json::json;

    /// Cases with the answers of the JavaScript this was ported from. V2OSC_FIXTURES can name a
    /// folder with more of them.
    pub(crate) fn fixture(name: &str) -> Vec<Value> {
        let folder = std::env::var("V2OSC_FIXTURES")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures").into());
        let raw = std::fs::read_to_string(format!("{folder}/{name}.json")).unwrap();
        serde_json::from_str(&raw).unwrap()
    }
    pub(crate) fn read<T: DeserializeOwned>(value: &Value) -> T {
        T::deserialize(value).unwrap()
    }
    /// JavaScript leaves out what we write as an empty list or a flag that is off. Whether a control
    /// says `inverted` or `main` at all does make a difference, so those stay.
    pub(crate) fn tidy(value: impl Serialize) -> Value {
        fn walk(value: &mut Value) {
            if let Some(map) = value.as_object_mut() {
                map.retain(|key, value| match key.as_str() {
                    "custom" | "shared" | "removed" | "chosen" | "global" | "int" => value == true,
                    "also" | "extra" | "more" | "elsewhere" => value != &json!([]),
                    "type" => value != "",
                    _ => true,
                } && !value.is_null());
                map.values_mut().for_each(walk);
            }
            if let Some(list) = value.as_array_mut() {
                list.iter_mut().for_each(walk);
            }
        }
        let mut value = serde_json::to_value(value).unwrap();
        walk(&mut value);
        value
    }
    #[track_caller]
    pub(crate) fn same(ours: impl Serialize, theirs: &Value, what: &str) {
        let (ours, theirs) = (tidy(ours), tidy(theirs));
        if ours != theirs {
            panic!("{what}\nours   {ours}\ntheirs {theirs}");
        }
    }

    #[test]
    fn answers_as_the_old_code_did() {
        for (i, case) in fixture("setup").iter().enumerate() {
            let avatar: Avatar = read(&case["avatar"]);
            let db: Profile = read(&case["db"]);
            let view = editor(&avatar, &db);
            same(&view, &case["editor"], &format!("editor {i}"));
            for (j, t) in case["tries"].as_array().unwrap().iter().enumerate() {
                let result = changes(&view, &read::<Vec<_>>(&t["steps"]), &read(&t["extras"]));
                let result = match result {
                    Ok(list) => json!({"ok": list.iter().map(|u| json!({
                        "index": u.index, "param": u.param, "address": u.address,
                        "type": u.kind, "value": u.value,
                    })).collect::<Vec<_>>()}),
                    Err(error) => json!({"error": error}),
                };
                assert_eq!(result, t["result"], "changes {i}.{j}");
            }
            assert_eq!(json!(clashes(&view)), case["clashes"], "clashes {i}");
            let enabled = enabled_presets(view.presets.clone());
            same(enabled, &case["enabled"], &format!("enabled {i}"));

            // A step through the file must not make a difference either.
            let mut db: Profile = read(&serde_json::to_value(&db).unwrap());
            save_setup(
                &mut db,
                &avatar,
                read(&case["controls"]),
                read(&case["presets"]),
                &read(&case["actions"]),
            );
            let saved = json!({
                "menus": db.menus, "shared": db.shared, "presets": db.presets,
                "setups": db.setups, "renames": db.renames,
            });
            same(saved, &case["saved"], &format!("saved {i}"));
            same(editor(&avatar, &db), &case["after"], &format!("after {i}"));
            let other: Avatar = read(&case["other"]);
            same(
                editor(&other, &db),
                &case["elsewhere"],
                &format!("elsewhere {i}"),
            );
        }
    }

    fn create(id: &str, tag: &str) -> Avatar {
        let params: Vec<Value> = ["Hat", "Coat"]
            .iter()
            .enumerate()
            .map(|(index, name)| {
                json!({
                    "param": format!("{tag}{name}"), "key": name, "index": index, "type": "Bool",
                    "address": format!("/avatar/parameters/{name}"),
                })
            })
            .collect();
        let controls: Vec<Value> = params
            .iter()
            .map(|p| {
                let mut c = p.clone();
                c["name"] = p["key"].clone();
                c["menu"] = json!("Clothes");
                c
            })
            .collect();
        read(&json!({"id": id, "name": id, "params": params, "controls": controls}))
    }
    fn step(param: &str, value: impl Into<Value>) -> Step {
        Step {
            param: param.into(),
            value: value.into(),
            ..Step::default()
        }
    }
    fn preset(name: &str, global: bool, steps: Vec<Step>) -> Preset {
        Preset {
            name: name.into(),
            global,
            steps,
            ..Preset::default()
        }
    }
    fn sent(updates: &[Update]) -> Vec<(&str, Value)> {
        updates
            .iter()
            .map(|u| (u.param.as_str(), u.value.clone()))
            .collect()
    }
    fn save(db: &mut Profile, avatar: &Avatar, controls: Vec<Control>, presets: Vec<Preset>) {
        save_setup(db, avatar, controls, presets, &SaveActions::default());
    }

    #[test]
    fn global_presets_and_shared_controls_follow_vrcfury_tags() {
        let (a, b) = (create("a", "VF12_"), create("b", "VF3_"));
        let mut db = Profile::default();
        let mut v = editor(&a, &db);
        v.controls[0].shared = true;
        v.controls[0].name = "Cap".into();
        v.controls[0].extra = vec!["VF12_Coat".into()];
        save(
            &mut db,
            &a,
            v.controls,
            vec![preset("Winter", true, vec![step("VF12_Hat", true)])],
        );
        let other = editor(&b, &db);
        assert_eq!(other.controls[0].name, "Cap");
        let mut steps = other.presets[0].steps.clone();
        let none = HashMap::new();
        assert_eq!(
            sent(&changes(&other, &steps, &none).unwrap()),
            [("VF3_Hat", json!(true)), ("VF3_Coat", json!(true))]
        );
        steps.push(step("VF3_Coat", false));
        assert_eq!(
            sent(&changes(&other, &steps, &none).unwrap()),
            [("VF3_Coat", json!(false)), ("VF3_Hat", json!(true))]
        );
        let both = [step("VF3_Hat", false), step("VF3_Hat", true)];
        assert!(
            changes(&other, &both, &none)
                .unwrap_err()
                .starts_with("Conflicting")
        );
    }
    #[test]
    fn a_saved_setup_retains_data_absent_from_a_different_avatar() {
        let mut db = Profile::default();
        let (a, mut b) = (create("a", ""), create("b", ""));
        b.params.pop();
        b.controls.pop();
        save(
            &mut db,
            &a,
            a.controls.clone(),
            vec![preset("Snow", true, vec![step("Coat", true)])],
        );
        let v = editor(&b, &db);
        assert_eq!(v.presets[0].elsewhere.len(), 1);
        save(&mut db, &b, v.controls, v.presets);
        assert_eq!(editor(&a, &db).presets[0].steps[0].param, "Coat");
    }
    #[test]
    fn python_auto_labels_shared_aliases_and_manual_renames_survive_a_save() {
        let mut a = create("a", "VF9_");
        a.controls[0].name = "Hat Disabled".into();
        let mut db: Profile = read(&json!({
            "menus": {"Clothes": "Outfit"}, "renames": {"Hat": "Top"},
            "setups": {"a": {"controls": [
                {"name": "Hat Disabled", "auto": true, "param": "VF1_Hat", "also": ["cap"]}
            ], "presets": []}},
        }));
        let mut v = editor(&a, &db);
        assert_eq!(v.controls[0].name, "Top");
        assert_eq!(v.controls[0].menu.as_deref(), Some("Outfit"));
        assert_eq!(v.controls[0].also, ["cap"]);
        let updates = changes(&v, &[step("VF9_Hat", true)], &HashMap::new()).unwrap();
        assert_eq!(updates[0].value, false);
        v.controls[0].name = "Beanie".into();
        save(&mut db, &a, v.controls, vec![]);
        assert_eq!(editor(&create("b", "VF2_"), &db).controls[0].name, "Beanie");
    }
    /// A profile from the Python app says nothing about `inverted`, so the avatar's file decides,
    /// also after the profile was written again.
    #[test]
    fn a_missing_flag_stays_missing() {
        let mut a = create("a", "");
        a.controls[0].name = "Hat Disabled".into();
        let row = json!({"name": "Hat", "auto": false, "param": "Hat"});
        let raw = json!({"setups": {"a": {"controls": [row]}}});
        let db: Profile = read(&serde_json::to_value(read::<Profile>(&raw)).unwrap());
        assert!(editor(&a, &db).controls[0].inverted);
        let mut said = raw.clone();
        said["setups"]["a"]["controls"][0]["inverted"] = json!(false);
        assert!(!editor(&a, &read(&said)).controls[0].inverted);
    }
    #[test]
    fn keys_have_no_tags() {
        for (param, key) in [
            ("VF12_Hat", "Hat"),
            ("VF34_vf12_Feet/Hat", "Feet/Hat"),
            ("VF_Hat", "Hat"),
            // The first pattern already takes "VF_", so the rest of a long tag stays.
            ("VF_a1b2c3d4_Hat", "a1b2c3d4_Hat"),
            ("VF１_Hat", "VF１_Hat"),
            ("MyVF1_Hat", "MyVF1_Hat"),
        ] {
            assert_eq!(key_of(param), key);
        }
    }
    #[test]
    fn values_are_checked_and_written_as_javascript_does() {
        let mut a = create("a", "");
        a.params[0].kind = Kind::Float;
        a.controls[0].kind = Some(Kind::Float);
        a.params[1].kind = Kind::Int;
        a.controls[1].kind = Some(Kind::Int);
        let view = editor(&a, &Profile::default());
        let send = |param: &str, value: Value| {
            changes(&view, &[step(param, value)], &HashMap::new()).map(|list| list[0].value.clone())
        };
        // 1.0 has to be a whole number again for an Int, and equal to 1.
        assert_eq!(send("Coat", json!(1.0)), Ok(json!(1)));
        assert_eq!(send("Coat", json!(255)), Ok(json!(255)));
        assert_eq!(send("Hat", json!(1.0)), Ok(json!(1)));
        assert_eq!(send("Hat", json!(0.25)), Ok(json!(0.25)));
        assert_eq!(send("Hat", json!(true)), Ok(json!(1)));
        for (param, value) in [
            ("Coat", json!(256)),
            ("Coat", json!(1.5)),
            ("Coat", json!(-1)),
            ("Hat", json!(1.01)),
            ("Hat", json!("x")),
            ("Hat", json!("inf")),
            ("Hat", json!("nan")),
            ("Hat", json!({})),
        ] {
            assert_eq!(send(param, value), Err("Value out of range".into()));
        }
        assert_eq!(
            send("Shoe", json!(1)),
            Err("Save the control first.".into())
        );
    }
}
