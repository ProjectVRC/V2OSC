//! An avatar's toggles and presets with the user's changes applied, and saving them.

use crate::{
    Result,
    model::{
        Avatar, AvatarSetup, Control, Editor, Kind, Moved, Parameter, Preset, Profile, SaveActions,
        Step, plain, truthy,
    },
    names::{Earlier, named},
    places::{Params, Place, land},
    text::normalize,
};
use indexmap::IndexMap;
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
};

pub use crate::places::key_of;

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

/// What the avatar itself says about its controls.
struct Found {
    controls: HashMap<String, (Control, Earlier)>,
    /// In the order they are listed.
    order: Vec<String>,
    /// How many of them have the same name but for the tag.
    twins: HashMap<String, usize>,
}
impl Found {
    fn on(avatar: &Avatar, db: &Profile) -> Self {
        let (controls, earlier) = named(avatar, &db.menus);
        let mut twins = HashMap::new();
        for c in &controls {
            *twins.entry(key_of(&c.param)).or_default() += 1;
        }
        let order = controls.iter().map(|c| c.param.clone()).collect();
        let rows = controls.into_iter().zip(earlier);
        Found {
            controls: rows.map(|row| (row.0.param.clone(), row)).collect(),
            order,
            twins,
        }
    }
    /// The key a rename of this control is kept under, for other avatars. Only for a control that is
    /// alone in having it.
    fn rename_key(&self, param: &str) -> Option<String> {
        let key = key_of(param);
        (self.controls.contains_key(param) && self.twins.get(&key) == Some(&1)).then_some(key)
    }
    /// The user's name for it from another avatar, or its own.
    fn name<'a>(&'a self, base: &'a Control, db: &'a Profile) -> &'a String {
        self.rename_key(&base.param)
            .and_then(|key| renamed(db, &key, &base.param))
            .unwrap_or(&base.name)
    }
}
/// The key that earlier versions gave a name with a long tag, which kept the code in it.
fn older_key(param: &str) -> Option<&str> {
    param.strip_prefix("VF_").filter(|_| key_of(param) != param)
}
pub(crate) fn renamed<'a>(db: &'a Profile, key: &str, param: &str) -> Option<&'a String> {
    let name = |key: &str| db.renames.get(key).filter(|name| !name.is_empty());
    name(key).or_else(|| name(older_key(param)?))
}

/// Whether a saved control's type is one we know, or not said. Older profiles don't say.
fn known_kind(control: &Control) -> bool {
    control.kind.is_some() || !control.other.contains_key("type")
}
/// Whether the name follows the naming rules. Older profiles don't say, but then it is one that an
/// earlier version made.
fn automatic(saved: &Control, found: Option<&(Control, Earlier)>) -> bool {
    saved.auto.unwrap_or_else(|| {
        found.is_some_and(|(base, earlier)| {
            let made = saved.name == base.name || Some(&saved.name) == earlier.long.as_ref();
            !saved.custom && (saved.name == earlier.plain || !saved.chosen && made)
        })
    })
}
/// A saved control on this avatar: what the file says, then what the user changed, then where the
/// parameter is now.
fn placed(saved: &Control, found: &Found, p: &Parameter, db: &Profile, params: &Params) -> Control {
    let mut c = saved.clone();
    let row = found.controls.get(&p.param);
    let base = row.map(|(base, _)| base);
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
    let automatic = automatic(saved, row);
    if let Some(base) = base
        && automatic
    {
        c.name = found.name(base, db).clone();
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
    // Only an avatar's own rows and the page need to tell where a row comes from.
    c.source = None;
    c.home = false;
    c
}
/// The avatar's own controls, without what is set for all avatars, and which saved row each is.
fn own_controls(
    avatar: &Avatar,
    db: &Profile,
    found: &Found,
    params: &Params,
) -> Vec<(Control, Option<usize>)> {
    let rows = db.setups.get(&avatar.id).map_or(&[][..], |s| &s.controls);
    let moved = params.moved(rows.iter().map(|c| c.param.as_str()));
    let mut used = HashSet::new();
    let mut controls = Vec::new();
    for (i, saved) in rows.iter().enumerate() {
        if let Some(p) = moved.get(saved.param.as_str())
            && known_kind(saved)
            && used.insert(p.param.as_str())
        {
            controls.push((placed(saved, found, p, db, params), Some(i)));
        }
    }
    for param in &found.order {
        if let Some(p) = params.get(param)
            && used.insert(&p.param)
        {
            let (base, _) = &found.controls[param];
            controls.push((placed(base, found, p, db, params), None));
        }
    }
    controls
}
fn float(kind: Option<Kind>) -> bool {
    kind == Some(Kind::Float)
}
/// Lays what is set for all avatars over the avatar's own controls. What the user added elsewhere
/// appears wherever its parameter exists.
fn lay_shared(
    controls: &mut Vec<Control>,
    avatar: &Avatar,
    db: &Profile,
    found: &Found,
    params: &Params,
) {
    if db.shared.is_empty() {
        return;
    }
    let mut places: Vec<Place> = Vec::with_capacity(avatar.params.len());
    for c in &*controls {
        places.push(Place {
            param: &c.param,
            kind: c.kind.unwrap_or(Kind::Bool),
            name: &c.name,
            menu: c.menu.as_deref().unwrap_or_default(),
            listed: true,
            named: true,
        });
    }
    let listed: HashSet<&str> = controls.iter().map(|c| c.param.as_str()).collect();
    let bare = avatar.params.iter();
    places.extend(
        bare.filter(|p| !listed.contains(p.param.as_str()))
            .map(|p| Place {
                param: &p.param,
                kind: p.kind,
                name: "",
                menu: "",
                listed: false,
                named: true,
            }),
    );
    let saved: Vec<(&str, &str)> = db
        .shared
        .iter()
        .map(|c| (c.param.as_str(), c.name.as_str()))
        .collect();
    let fits = |i: usize, place: &Place| {
        let entry = &db.shared[i];
        known_kind(entry)
            && (entry.kind.is_none() || float(entry.kind) == (place.kind == Kind::Float))
            && (entry.custom || place.listed)
    };
    let mut laid = Vec::new();
    let there = land(&saved, &places, fits, &db.menus);
    for (entry, at) in db.shared.iter().zip(there) {
        let Some(at) = at else { continue };
        let Some(p) = params.get(places[at].param) else {
            continue;
        };
        let mut c = placed(entry, found, p, db, params);
        let local = controls.get(at);
        if let Some(local) = local {
            // An automatic name stays each avatar's own.
            if c.auto == Some(true) || c.name.is_empty() {
                c.name = local.name.clone();
            }
            c.custom = local.custom;
            c.menu = local.menu.clone();
            c.menu_was = local.menu_was.clone();
            if key_of(&entry.param) != key_of(&p.param) {
                (c.main, c.inverted, c.unset) = (local.main, local.inverted, local.unset);
            }
        } else {
            c.custom = true;
        }
        c.shared = true;
        c.source = Some(entry.param.clone());
        laid.push((local.is_some().then_some(at), c));
    }
    for (at, c) in laid {
        match at {
            Some(at) => controls[at] = c,
            None => controls.push(c),
        }
    }
}

fn kind_of(step: &Step) -> Kind {
    match step.value {
        _ if step.int => Kind::Int,
        Value::Bool(_) => Kind::Bool,
        _ => Kind::Float,
    }
}
/// The preset with the steps this avatar can take apart from the others.
fn sorted_steps(
    preset: &Preset,
    controls: &[Control],
    places: &[Place],
    params: &Params,
    db: &Profile,
) -> Preset {
    let names = preset.steps.iter().map(|s| s.param.as_str());
    let targets: Vec<Option<&Control>> = if preset.global {
        let saved: Vec<(&str, &str)> = names
            .zip(preset.steps.iter().map(|s| s.name.as_deref()))
            .map(|(param, name)| (param, name.unwrap_or_default()))
            .collect();
        let fits = |i: usize, place: &Place| place.kind == kind_of(&preset.steps[i]);
        let found = land(&saved, places, fits, &db.menus).into_iter();
        found.map(|at| Some(&controls[at?])).collect()
    } else {
        let moved = params.moved(names.clone());
        let find = |param: &str| {
            let p = moved.get(param)?;
            controls.iter().find(|c| c.param == p.param)
        };
        names.map(find).collect()
    };
    let (mut steps, mut elsewhere) = (Vec::new(), Vec::new());
    for (step, target) in preset.steps.iter().zip(targets) {
        match target.filter(|c| !c.removed && c.kind == Some(kind_of(step))) {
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
    let params = Params::new(&avatar.params);
    let found = Found::on(avatar, db);
    let own = own_controls(avatar, db, &found, &params);
    let mut controls: Vec<Control> = own.into_iter().map(|(c, _)| c).collect();
    lay_shared(&mut controls, avatar, db, &found, &params);
    // Last, so it can't change what a saved row is for. New things go after.
    if let Some(order) = &local.order {
        let moved = params.moved(order.iter().map(String::as_str));
        let mut places: HashMap<&str, usize> = HashMap::new();
        for (i, name) in order.iter().enumerate() {
            if let Some(p) = moved.get(name.as_str()) {
                places.entry(&p.param).or_insert(i);
            }
        }
        controls.sort_by_key(|c| places.get(c.param.as_str()).copied().unwrap_or(usize::MAX));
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
    let places: Vec<Place> = controls
        .iter()
        .map(|c| Place {
            param: &c.param,
            kind: c.kind.unwrap_or(Kind::Bool),
            name: &c.name,
            menu: c.menu.as_deref().unwrap_or_default(),
            listed: true,
            named: !c.removed,
        })
        .collect();
    let presets = presets
        .into_iter()
        .map(|p| sorted_steps(p, &controls, &places, &params, db))
        .collect();
    drop(places);
    Editor {
        id: avatar.id.clone(),
        name: avatar.name.clone(),
        params: avatar.params.clone(),
        presets,
        controls,
    }
}

/// A row as an avatar keeps it: only its own.
fn mine(mut c: Control) -> Control {
    c.shared = false;
    c.home = false;
    c.source = None;
    c
}
/// Which entry for all avatars a row is about. A slider and a toggle can have the same name.
type Entry = (String, bool);
fn entry_of(c: &Control) -> Entry {
    (c.param.clone(), float(c.kind))
}

/// Saves what a page holds. The page can be older than the profile: the avatar can have been
/// uploaded again since it was opened, or something set for all avatars. `actions.shown` is what it
/// opened with, so only what the user did on it counts as a change.
pub fn save_setup(
    db: &mut Profile,
    avatar: &Avatar,
    controls: Vec<Control>,
    mut presets: Vec<Preset>,
    actions: &SaveActions,
) {
    let previous = editor(avatar, db);
    let params = Params::new(&avatar.params);
    let found = Found::on(avatar, db);
    let local = own_controls(avatar, db, &found, &params);
    let local: HashMap<&str, (&Control, Option<usize>)> = local
        .iter()
        .map(|(c, row)| (c.param.as_str(), (c, *row)))
        .collect();
    let before: HashMap<&str, &Control> = previous
        .controls
        .iter()
        .map(|c| (c.param.as_str(), c))
        .collect();
    let rows = db
        .setups
        .get_mut(&avatar.id)
        .map(|s| std::mem::take(&mut s.controls))
        .unwrap_or_default();

    // An entry from an older profile gets the type it turned out to be for.
    for c in previous.controls.iter().filter(|c| c.shared) {
        let same = |entry: &&mut Control| c.source.as_ref() == Some(&entry.param);
        if let Some(entry) = db.shared.iter_mut().find(same)
            && known_kind(entry)
        {
            entry.kind = entry.kind.or(c.kind);
        }
    }

    // The page may still have the names from before the avatar was uploaded again.
    let steps = presets.iter().flat_map(|p| &p.steps).map(|s| &s.param);
    let sent = controls.iter().map(|c| &c.param).chain(steps);
    let sent: Vec<String> = sent.cloned().collect();
    let moved = params.moved(sent.iter().map(String::as_str));
    let shown = actions.shown.as_ref().map(|shown| {
        let moved = params.moved(shown.iter().map(|row| row.param.as_str()));
        let rows = shown.iter();
        rows.filter_map(|row| Some((moved.get(row.param.as_str())?.param.as_str(), row)))
            .collect::<HashMap<_, _>>()
    });
    // Without that list, it had everything there is.
    let was_shown = |param: &str| shown.as_ref().is_none_or(|rows| rows.contains_key(param));

    let mut saved: Vec<Control> = Vec::new();
    let mut everywhere: IndexMap<Entry, Control> = IndexMap::new();
    // The entries for all avatars that the page knew, and so may change.
    let mut known: HashSet<Entry> = HashSet::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut lost: HashSet<String> = HashSet::new();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut kept: Vec<Control> = Vec::new();
    for mut c in controls {
        if c.param.is_empty() {
            continue;
        }
        c.also = words(&c.also);
        let Some(p) = moved.get(c.param.as_str()) else {
            // Not on this version of the avatar, but it may be back in the next one.
            lost.insert(key_of(&c.param));
            if !c.shared && c.source.is_none() {
                kept.push(mine(c));
            }
            continue;
        };
        let param = p.param.as_str();
        if !seen.insert(param) {
            continue;
        }
        c.param = param.to_owned();
        c.kind = Some(p.kind);
        order.push(c.param.clone());
        let first = shown.as_ref().and_then(|rows| rows.get(param));
        let source = filled(&c.source).or(first.and_then(|row| filled(&row.source)));
        let source = source.cloned();
        if let Some(source) = &source {
            known.insert((source.clone(), p.kind == Kind::Float));
        }
        let now = before.get(param).copied();
        let was_shared = now.is_some_and(|now| now.shared);
        // Something set for all avatars since the page was opened is not what the page is about.
        let old = if was_shared && !c.shared && source.is_none() {
            local.get(param).map(|(c, _)| *c)
        } else {
            now
        };
        let mut untouched = false;
        if let Some(old) = old {
            // A name the user didn't touch is whatever it is called now.
            untouched = c.name == *first.map_or(&old.name, |row| &row.name) || c.name == old.name;
            if untouched {
                c.name.clone_from(&old.name);
                c.auto = old.auto;
            } else if !c.custom {
                let base = found.controls.get(param);
                c.auto = Some(base.is_some_and(|(base, _)| base.name == c.name));
            }
        }
        names.insert(c.param.clone(), c.name.clone());
        if c.shared {
            let source = source.unwrap_or_else(|| c.param.clone());
            let id = (source.clone(), p.kind == Kind::Float);
            let entry = db.shared.iter().find(|entry| entry_of(entry) == id);
            let entry = entry.filter(|_| was_shared);
            let mut shared = match entry {
                // It stays added or not, and in its menu, wherever it is changed. This avatar has
                // its own of the rest.
                Some(entry) => Control {
                    name: c.name.clone(),
                    auto: c.auto,
                    also: c.also.clone(),
                    voice: c.voice,
                    removed: c.removed,
                    extra: c.extra.clone(),
                    ..entry.clone()
                },
                None => mine(c.clone()),
            };
            if let Some(entry) = entry.filter(|_| untouched) {
                shared.name.clone_from(&entry.name);
                shared.auto = entry.auto;
            }
            shared.shared = true;
            shared.param.clone_from(&source);
            everywhere.insert(id, shared);
            // The avatar keeps its own settings below it, for when it is no longer shared.
            if was_shared {
                match local.get(param) {
                    Some((_, Some(row))) => {
                        let mut row = rows[*row].clone();
                        if row.home && filled(&row.source).is_none() {
                            row.source = Some(row.param.clone());
                        }
                        row.param = c.param;
                        saved.push(row);
                    }
                    Some((own, None)) => saved.push(mine((*own).clone())),
                    None => {}
                }
            } else {
                // Of a control of the user's, this is the original: deleting it from all avatars
                // deletes this one.
                let (home, custom) = (c.custom, c.custom);
                let mut c = mine(c);
                c.home = home;
                c.source = custom.then_some(source);
                saved.push(c);
            }
            continue;
        }
        if c.custom && c.removed {
            continue; // the user's own controls are simply deleted
        }
        // A rename carries over to the same control on other avatars.
        if !untouched
            && !c.custom
            && !c.name.is_empty()
            && old.is_some()
            && let Some(key) = found.rename_key(param)
        {
            if let Some(older) = older_key(param) {
                db.renames.shift_remove(older);
            }
            if c.auto == Some(true) {
                db.renames.shift_remove(&key);
            } else {
                db.renames.insert(key, c.name.clone());
            }
        }
        saved.push(mine(c));
    }

    // Rows that aren't on this version of the avatar, or that the page didn't have.
    let places = params.moved(rows.iter().map(|c| c.param.as_str()));
    for mut row in rows.iter().cloned() {
        match places.get(row.param.as_str()).filter(|_| known_kind(&row)) {
            Some(p) if seen.contains(p.param.as_str()) => {}
            Some(p) if row.custom && was_shown(&p.param) => {}
            Some(p) => {
                seen.insert(&p.param);
                row.param = p.param.clone();
                saved.push(row);
            }
            None => match kept.iter().position(|c| c.param == row.param) {
                Some(at) => saved.push(kept.remove(at)),
                None => saved.push(row),
            },
        }
    }
    saved.extend(kept);

    // Deleted for all avatars: with the button, or by being pointed at something else.
    let mut deleted: HashSet<Entry> = HashSet::new();
    for c in previous.controls.iter().filter(|c| c.shared && c.custom) {
        let source = filled(&c.source);
        let known = shown.as_ref().is_none_or(|rows| {
            let row = rows.get(c.param.as_str());
            row.is_some_and(|row| filled(&row.source) == source)
        });
        let gone = !order.contains(&c.param) && !lost.contains(&key_of(&c.param));
        if gone && known {
            deleted.extend(source.map(|source| (source.clone(), float(c.kind))));
        }
    }
    let mut for_good: Vec<(String, String, Option<Kind>)> = Vec::new();
    for entry in &db.shared {
        if entry.custom && actions.deleted.contains(&entry.param) {
            deleted.insert(entry_of(entry));
            let here = previous.controls.iter().find(|c| {
                c.source.as_ref() == Some(&entry.param) && float(c.kind) == float(entry.kind)
            });
            let c = here.unwrap_or(entry);
            for_good.push((entry.param.clone(), normalize(&c.name), c.kind));
        }
    }
    // In place, because the order settles which of two gets a control.
    let mut shared = Vec::new();
    for entry in std::mem::take(&mut db.shared) {
        let id = entry_of(&entry);
        match everywhere.shift_remove(&id) {
            Some(fresh) => shared.push(fresh),
            None if known.contains(&id) || deleted.contains(&id) => {}
            None => shared.push(entry),
        }
    }
    shared.extend(everywhere.into_values());
    db.shared = shared;
    // The control goes where it was made. One the user added on another avatar as well goes only
    // when it was deleted with the button, and is the same in every way.
    for (id, setup) in &mut db.setups {
        if deleted.is_empty() || *id == avatar.id {
            continue;
        }
        setup.controls.retain(|c| {
            if c.home {
                let source = filled(&c.source).unwrap_or(&c.param);
                return !deleted.iter().any(|(name, kind)| {
                    name == source && c.kind.is_none_or(|k| float(Some(k)) == *kind)
                });
            }
            !(c.custom
                && c.kind.is_some()
                && for_good.iter().any(|(param, name, kind)| {
                    *param == c.param && *name == normalize(&c.name) && *kind == c.kind
                }))
        });
    }

    for step in presets.iter_mut().flat_map(|p| &mut p.steps) {
        if let Some(p) = moved.get(step.param.as_str()) {
            step.param.clone_from(&p.param);
        }
    }
    let slots: Vec<bool> = presets.iter().map(|p| p.global).collect();
    let (global, own): (Vec<Preset>, Vec<Preset>) = presets
        .into_iter()
        .map(|mut p| {
            p.name = trim(&p.name).to_owned();
            p.also = words(&p.also);
            let chosen: HashSet<String> = p.steps.iter().map(|s| s.param.clone()).collect();
            for step in &mut p.steps {
                if filled(&step.name).is_none() {
                    step.name = names.get(&step.param).cloned();
                }
                // The parameter it was made with is what other avatars know it by. When that one
                // has a step of its own here, this one stays separate.
                if let Some(source) = filled(&step.source)
                    && p.global
                    && (*source == step.param || !chosen.contains(source))
                {
                    step.param.clone_from(source);
                }
            }
            p.steps.append(&mut p.elsewhere);
            if p.global {
                let mut there = HashSet::new();
                p.steps
                    .retain(|s| there.insert((s.param.clone(), kind_of(s))));
            }
            p
        })
        .partition(|p| p.global);
    db.presets = global;

    let setup = db.setups.entry(avatar.id.clone()).or_default();
    // An order is only kept once the user made one, so new things otherwise go where they belong.
    let old = setup.order.take().filter(|order| !order.is_empty());
    if actions.dragged || old.is_some() {
        setup.order = Some(keep_places(order, &old.unwrap_or_default(), &params));
    }
    let old = setup.slots.take().filter(|slots| !slots.is_empty());
    if (actions.presets_dragged || old.is_some()) && !slots.is_sorted() {
        setup.slots = Some(slots);
    }
    setup.controls = saved;
    setup.presets = own;
}
/// Leaves room for what this version of the avatar doesn't have, after what it followed.
fn keep_places(mut order: Vec<String>, old: &[String], params: &Params) -> Vec<String> {
    let moved = params.moved(old.iter().map(String::as_str));
    let mut previous: Option<&String> = None;
    for name in old {
        let now = moved.get(name.as_str()).map_or(name, |p| &p.param);
        if !order.contains(now) {
            if moved.contains_key(name.as_str()) {
                continue; // it is here, and not in the list any more
            }
            let at = previous.and_then(|previous| order.iter().position(|name| name == previous));
            order.insert(at.map_or(0, |at| at + 1), name.clone());
        }
        previous = Some(now);
    }
    order
}

/// Where saved extras are on this avatar, also under another tag.
pub fn linked<'a>(avatar: &'a Avatar, extra: &[String]) -> Vec<&'a Parameter> {
    let params = Params::new(&avatar.params);
    extra.iter().filter_map(|name| params.find(name)).collect()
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
                    "custom" | "shared" | "removed" | "chosen" | "global" | "int" => value != false,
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

    /// These cases began as answers of the JavaScript, but that lost settings when VRCFury's tags
    /// changed or a control was shared. What they pin now is what the Python app does, see
    /// tests/avatars.rs.
    #[test]
    fn known_answers_stay_the_same() {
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
