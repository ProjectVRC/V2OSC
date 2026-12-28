//! Setup files to share or back up. docs/portable-format.md says what is in one.
//!
//! These files come from strangers. `read_setup` copies only the fields the format names, each one
//! checked, into types of its own, and `merge_setup` turns down every part that would take a phrase
//! away from the user or from V2OSC.

use crate::{
    Result,
    model::{Avatar, AvatarSetup, Control, Kind, Preset, Profile, Step, Unset},
    phrases::{
        self, Entry, Heard, Owner, Reserved, View, What, Why, collisions, phrases_of, saved_view,
        worn_view,
    },
    setup::{editor, key_of, trim},
    text::normalize,
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const FORMAT: &str = "v2osc-setup";
const VERSION: u32 = 1;
/// The largest file, in bytes. Checked before anything is parsed.
const MAX_FILE: usize = 32 << 20;
/// The most values in a file. Each takes far more memory than the two bytes it can have in the
/// file, and a real setup of the largest size has fewer.
const MAX_VALUES: usize = 4_000_000;
const MAX_NAME: usize = 200;
const MAX_PARAM: usize = 500;
const MAX_AVATARS: usize = 5000;
const MAX_MAP: usize = 20000;
const MAX_CONTROLS: usize = 10000;
const MAX_PRESETS: usize = 2000;
const MAX_ALIASES: usize = 200;
const MAX_LINKS: usize = 1000;
const MAX_STEPS: usize = 10000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Merge {
    /// Where they differ, the user's own stays.
    Keep,
    Replace,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Count {
    pub added: usize,
    pub conflicts: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub avatars: usize,
    pub added: usize,
    pub conflicts: usize,
    pub changed: usize,
    pub reserved: usize,
    pub clashing: usize,
    pub automatic: usize,
    /// aliases, controls, presets, menus, renames and layouts.
    pub counts: IndexMap<String, Count>,
}
/// A checked file. Only `read_setup` makes one, so `merge_setup` can trust it.
#[derive(Clone, Debug, PartialEq)]
pub struct SetupFile(Setup);

/// The file's own shapes. The fields are in the order they are written.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Setup {
    aliases: IndexMap<String, Vec<String>>,
    menus: IndexMap<String, String>,
    renames: IndexMap<String, String>,
    controls: Vec<FileControl>,
    presets: Vec<FilePreset>,
    avatars: IndexMap<String, FileAvatar>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileControl {
    param: String,
    name: String,
    aliases: Vec<String>,
    links: Vec<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    kind: Option<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    menu: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inverted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct FileStep {
    param: String,
    #[serde(rename = "type")]
    kind: Kind,
    value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct FilePreset {
    name: String,
    aliases: Vec<String>,
    steps: Vec<FileStep>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Slot {
    Own,
    Shared,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct FileAvatar {
    controls: Vec<FileControl>,
    presets: Vec<FilePreset>,
    order: Vec<String>,
    slots: Vec<Slot>,
}
impl FileAvatar {
    fn is_empty(&self) -> bool {
        self.controls.is_empty()
            && self.presets.is_empty()
            && self.order.is_empty()
            && self.slots.is_empty()
    }
}

/// Names in scripts `normalize` cannot read still have to be told apart.
fn name_key(s: &str) -> String {
    Some(normalize(s))
        .filter(|key| !key.is_empty())
        .unwrap_or_else(|| trim(s).to_lowercase())
}
/// The editor uses the first control for a parameter and never shows another.
fn firsts<T>(controls: Vec<T>, param: impl Fn(&T) -> &str) -> Vec<T> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(controls.len());
    for c in controls {
        if seen.insert(param(&c).to_string()) {
            out.push(c);
        }
    }
    out
}
fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(trim).filter(|w| !w.is_empty())
}

// Checking a file: every value from outside passes here. An error starts with what is wrong, and
// each level puts its own place in front, as in "controls[3].param must be text".
fn within<T>(result: Result<T>, place: impl FnOnce() -> String) -> Result<T> {
    result.map_err(|e| place() + &e)
}
fn text(v: Option<&Value>, max: usize) -> Result<String> {
    let s = v.and_then(Value::as_str).ok_or(" must be text")?;
    // JavaScript counts the length this way. The first test spares counting nearly always.
    if s.len() > max && s.encode_utf16().count() > max {
        return Err(format!(" is longer than {max} characters"));
    }
    Ok(s.into())
}
fn filled(v: Option<&Value>, max: usize) -> Result<String> {
    let s = text(v, max)?;
    if trim(&s).is_empty() {
        return Err(" is empty".into());
    }
    Ok(s)
}
fn param(v: Option<&Value>) -> Result<String> {
    filled(v, MAX_PARAM)
}
fn word(v: Option<&Value>) -> Result<String> {
    let s = filled(v, MAX_NAME)?;
    if s.contains(',') {
        return Err(" has a comma".into());
    }
    Ok(trim(&s).into())
}
fn menu_name(v: Option<&Value>) -> Result<String> {
    let s = filled(v, MAX_PARAM)?;
    // V2OSC never renames this one, so nobody could undo it.
    if trim(&s) == "Other" {
        return Err(" cannot use the menu Other".into());
    }
    Ok(s)
}
fn flag(v: &Value) -> Result<bool> {
    v.as_bool()
        .ok_or_else(|| " must be true or false".to_string())
}
fn kind(v: Option<&Value>) -> Result<Kind> {
    match v.and_then(Value::as_str) {
        Some("Bool") => Ok(Kind::Bool),
        Some("Int") => Ok(Kind::Int),
        Some("Float") => Ok(Kind::Float),
        _ => Err(" must be Bool, Int or Float".into()),
    }
}
fn list<T>(
    v: Option<&Value>,
    max: usize,
    read: impl Fn(Option<&Value>) -> Result<T>,
) -> Result<Vec<T>> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let all = v.as_array().ok_or(" must be a list")?;
    if all.len() > max {
        return Err(format!(" has more than {max} entries"));
    }
    all.iter()
        .enumerate()
        .map(|(i, item)| within(read(Some(item)), || format!("[{i}]")))
        .collect()
}
fn record(v: Option<&Value>) -> Result<&Map<String, Value>> {
    v.and_then(Value::as_object)
        .ok_or_else(|| " must be an object".into())
}
fn map_entry<T>(
    k: &str,
    v: &Value,
    key: impl Fn(&str) -> Result<()>,
    read: impl Fn(Option<&Value>) -> Result<T>,
) -> Result<T> {
    // Harmless here, but the pages keep these maps in JavaScript objects.
    if ["__proto__", "constructor", "prototype"].contains(&k) {
        return Err(" is not an allowed name".into());
    }
    key(k)?;
    read(Some(v))
}
fn map<T>(
    v: Option<&Value>,
    max: usize,
    key: impl Fn(&str) -> Result<()>,
    read: impl Fn(Option<&Value>) -> Result<T>,
) -> Result<IndexMap<String, T>> {
    if v.is_none() {
        return Ok(IndexMap::new());
    }
    let all = record(v)?;
    if all.len() > max {
        return Err(format!(" has more than {max} entries"));
    }
    all.iter()
        .map(|(k, item)| {
            let item = within(map_entry(k, item, &key, &read), || {
                format!(".{}", k.chars().take(60).collect::<String>())
            })?;
            Ok((k.clone(), item))
        })
        .collect()
}
fn key_with(read: impl Fn(Option<&Value>) -> Result<String>) -> impl Fn(&str) -> Result<()> {
    move |k| read(Some(&Value::from(k))).map(drop)
}
fn avatar_id(id: &str) -> Result<()> {
    let good = id.split_at_checked(5).is_some_and(|(start, rest)| {
        start.eq_ignore_ascii_case("avtr_")
            && (1..=64).contains(&rest.len())
            && rest.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
    });
    good.then_some(())
        .ok_or_else(|| " is not an avatar ID".into())
}
fn aliases(v: Option<&Value>) -> Result<Vec<String>> {
    list(v, MAX_ALIASES, |v| filled(v, MAX_NAME))
}
fn control(v: Option<&Value>) -> Result<FileControl> {
    let v = record(v)?;
    let at = |field: &'static str| move || format!(".{field}");
    let flag = |field: &'static str| {
        let read = v.get(field).map(flag).transpose();
        within(read, at(field))
    };
    Ok(FileControl {
        param: within(param(v.get("param")), at("param"))?,
        name: within(text(v.get("name"), MAX_NAME), at("name"))?,
        aliases: within(aliases(v.get("aliases")), at("aliases"))?,
        links: within(list(v.get("links"), MAX_LINKS, param), at("links"))?,
        kind: within(v.get("type").map(|v| kind(Some(v))).transpose(), at("type"))?,
        menu: within(
            v.get("menu").map(|v| text(Some(v), MAX_PARAM)).transpose(),
            at("menu"),
        )?,
        auto_name: flag("autoName")?,
        inverted: flag("inverted")?,
        voice: flag("voice")?,
        removed: flag("removed")?,
        custom: flag("custom")?,
    })
}
/// A whole number is written without a point, as every other writer of this format does.
fn number(n: f64) -> Value {
    if n.fract() == 0. && (0. ..=255.).contains(&n) {
        Value::from(n as u8)
    } else {
        Value::from(n)
    }
}
fn step_value(kind: Kind, v: Option<&Value>) -> Result<Value> {
    let n = v.and_then(Value::as_f64);
    let (value, wanted) = match kind {
        Kind::Bool => (v.and_then(Value::as_bool).map(Value::from), "true or false"),
        Kind::Int => (
            n.filter(|n| n.fract() == 0. && (0. ..=255.).contains(n))
                .map(number),
            "a whole number from 0 to 255",
        ),
        Kind::Float => (
            n.filter(|n| (0. ..=1.).contains(n)).map(number),
            "from 0 to 1",
        ),
    };
    value.ok_or_else(|| format!(" must be {wanted}"))
}
fn step(v: Option<&Value>) -> Result<FileStep> {
    let v = record(v)?;
    let param = within(param(v.get("param")), || ".param".into())?;
    let kind = within(kind(v.get("type")), || ".type".into())?;
    let value = within(step_value(kind, v.get("value")), || ".value".into())?;
    let name = v.get("name").map(|v| text(Some(v), MAX_NAME)).transpose();
    Ok(FileStep {
        param,
        kind,
        value,
        name: within(name, || ".name".into())?,
    })
}
fn preset(v: Option<&Value>) -> Result<FilePreset> {
    let v = record(v)?;
    let steps = within(list(v.get("steps"), MAX_STEPS, step), || ".steps".into())?;
    if steps.is_empty() {
        return Err(".steps is empty".into());
    }
    Ok(FilePreset {
        name: within(filled(v.get("name"), MAX_NAME), || ".name".into())?,
        aliases: within(aliases(v.get("aliases")), || ".aliases".into())?,
        steps,
    })
}
fn slot(v: Option<&Value>) -> Result<Slot> {
    match v.and_then(Value::as_str) {
        Some("own") => Ok(Slot::Own),
        Some("shared") => Ok(Slot::Shared),
        _ => Err(" must be own or shared".into()),
    }
}
fn controls(v: Option<&Value>) -> Result<Vec<FileControl>> {
    Ok(firsts(list(v, MAX_CONTROLS, control)?, |c| &c.param))
}
fn avatar(v: Option<&Value>) -> Result<FileAvatar> {
    let v = record(v)?;
    let controls = controls(v.get("controls"));
    let controls = within(controls, || ".controls".into())?;
    let presets = list(v.get("presets"), MAX_PRESETS, preset);
    let presets = within(presets, || ".presets".into())?;
    let order = list(v.get("order"), MAX_CONTROLS, param);
    let order = within(order, || ".order".into())?;
    let slots = list(v.get("slots"), MAX_PRESETS * 2, slot);
    let slots = within(slots, || ".slots".into())?;
    Ok(FileAvatar {
        controls,
        presets,
        order,
        slots,
    })
}
fn setup(file: &Value) -> Result<Setup> {
    let part = |name: &'static str| (file.get(name), move || name.to_string());
    let (v, at) = part("aliases");
    let aliases = map(v, MAX_AVATARS, avatar_id, |v| list(v, MAX_ALIASES, word));
    let aliases = within(aliases, at)?;
    let (v, at) = part("menus");
    let menus = within(map(v, MAX_MAP, key_with(menu_name), menu_name), at)?;
    let (v, at) = part("renames");
    let renames = map(v, MAX_MAP, key_with(param), |v| filled(v, MAX_NAME));
    let renames = within(renames, at)?;
    let (v, at) = part("controls");
    let controls = within(controls(v), at)?;
    let (v, at) = part("presets");
    let presets = within(list(v, MAX_PRESETS, preset), at)?;
    let (v, at) = part("avatars");
    let avatars = within(map(v, MAX_AVATARS, avatar_id, avatar), at)?;
    Ok(Setup {
        aliases,
        menus,
        renames,
        controls,
        presets,
        avatars,
    })
}
/// About how many values are in the text, counted without keeping any.
fn values(raw: &str) -> usize {
    let (mut count, mut quoted, mut escaped) = (0, false, false);
    for b in raw.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' => escaped = quoted,
            b'"' => quoted = !quoted,
            b',' | b'[' | b'{' if !quoted => count += 1,
            _ => {}
        }
    }
    count
}
/// Returns only the fields the format names, so nothing else in a file can reach the profile.
pub fn read_setup(raw: &str) -> Result<SetupFile> {
    if raw.len() > MAX_FILE || values(raw) > MAX_VALUES {
        return Err("This file is too large to be a V2OSC setup.".into());
    }
    // The parser itself refuses deep nesting, so a hostile file cannot run out of stack.
    let v: Value = serde_json::from_str(raw).map_err(|_| "This file is not valid JSON.")?;
    if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("This is not a V2OSC setup file.".into());
    }
    let version = v
        .get("version")
        .and_then(Value::as_f64)
        .filter(|n| n.fract() == 0. && *n >= 1.)
        .ok_or("This setup file has no valid version.")?;
    if version > f64::from(VERSION) {
        return Err("This setup file was made by a newer V2OSC. Update V2OSC first.".into());
    }
    setup(&v)
        .map(SetupFile)
        .map_err(|e| format!("This setup file has a problem: {e}. Nothing was changed."))
}

// Between the profile and the file.
fn some(s: &Option<String>) -> Option<&String> {
    s.as_ref().filter(|s| !s.is_empty())
}
fn from_control(c: &Control) -> FileControl {
    // Without this the reader decides, as the editor does for such a row.
    let auto = c.auto.or((c.custom || c.chosen).then_some(false));
    FileControl {
        param: c.param.clone(),
        name: c.name.clone(),
        aliases: c.also.clone(),
        links: c.extra.clone(),
        kind: c.kind,
        menu: some(&c.menu_was).or(some(&c.menu)).cloned(),
        auto_name: auto,
        inverted: (c.inverted || !c.unset.inverted).then_some(c.inverted),
        voice: (c.voice == Some(false)).then_some(false),
        removed: c.removed.then_some(true),
        custom: c.custom.then_some(true),
    }
}
fn to_control(c: &FileControl, shared: bool, param: &str) -> Control {
    let menu = some(&c.menu).cloned();
    Control {
        param: param.into(),
        name: c.name.clone(),
        also: c.aliases.clone(),
        extra: c.links.clone(),
        voice: Some(c.voice != Some(false)),
        removed: c.removed == Some(true),
        custom: c.custom == Some(true),
        shared,
        kind: c.kind,
        menu: menu.clone(),
        menu_was: menu,
        auto: c.auto_name,
        inverted: c.inverted == Some(true),
        // The editor asks the avatar's file about what this one doesn't say.
        unset: Unset {
            main: true,
            inverted: c.inverted.is_none(),
        },
        ..Control::default()
    }
}
fn from_preset(p: &Preset) -> FilePreset {
    let step = |s: &Step| FileStep {
        param: s.param.clone(),
        kind: match s.value {
            _ if s.int => Kind::Int,
            Value::Bool(_) => Kind::Bool,
            _ => Kind::Float,
        },
        value: s.value.clone(),
        name: some(&s.name).cloned(),
    };
    FilePreset {
        name: p.name.clone(),
        aliases: p.also.clone(),
        steps: p.steps.iter().map(step).collect(),
    }
}
fn to_preset(p: &FilePreset, global: bool) -> Preset {
    let step = |s: &FileStep| Step {
        param: s.param.clone(),
        value: s.value.clone(),
        int: s.kind == Kind::Int,
        name: some(&s.name).cloned(),
        source: None,
        other: Map::new(),
    };
    Preset {
        name: p.name.clone(),
        also: p.aliases.clone(),
        steps: p.steps.iter().map(step).collect(),
        global,
        ..Preset::default()
    }
}

/// Takes what a reader would accept, and counts the rest.
#[derive(Default)]
struct Sieve {
    left: usize,
}
impl Sieve {
    fn one<T>(&mut self, read: Result<T>) -> Option<T> {
        self.left += usize::from(read.is_err());
        read.ok()
    }
    /// Passes a row through the reader's own checks.
    fn row<T>(
        &mut self,
        row: impl Serialize,
        read: impl Fn(Option<&Value>) -> Result<T>,
    ) -> Option<T> {
        let row = serde_json::to_value(row).map_err(|e| e.to_string());
        self.one(row.and_then(|v| read(Some(&v))))
    }
    /// A reader refuses a whole file for one entry too many.
    fn cut<T>(&mut self, mut list: Vec<T>, max: usize) -> Vec<T> {
        self.left += list.len().saturating_sub(max);
        list.truncate(max);
        list
    }
    fn room(&mut self, used: usize, max: usize) -> bool {
        self.left += usize::from(used >= max);
        used < max
    }
    fn table(
        &mut self,
        source: &IndexMap<String, String>,
        key: impl Fn(&str) -> Result<()>,
        read: impl Fn(Option<&Value>) -> Result<String>,
        wanted: impl Fn(&str) -> bool,
    ) -> IndexMap<String, String> {
        let mut all: Vec<(String, String)> = source
            .iter()
            .filter(|(k, v)| !v.is_empty() && wanted(k))
            .filter_map(|(k, v)| {
                let read = map_entry(k, &Value::from(v.as_str()), &key, &read);
                Some((k.clone(), self.one(read)?))
            })
            .collect();
        // JavaScript writes the keys that are numbers first, and the same setup should give the
        // same file.
        all.sort_by_key(|(k, _)| {
            let n = k.parse::<u32>().ok();
            let n = n.filter(|n| *n != u32::MAX && n.to_string() == *k);
            (n.is_none(), n)
        });
        self.cut(all, MAX_MAP).into_iter().collect()
    }
    fn controls(
        &mut self,
        rows: &[Control],
        wanted: impl Fn(&Control) -> bool,
    ) -> Vec<FileControl> {
        let good = firsts(rows.iter().collect(), |c| &c.param)
            .into_iter()
            .filter(|c| wanted(c))
            .filter_map(|c| {
                // Where the model keeps a type it doesn't know.
                if c.other.contains_key("type") {
                    return self.one(kind(c.other.get("type")).map(|_| from_control(c)));
                }
                self.row(from_control(c), control)
            })
            .collect();
        self.cut(good, MAX_CONTROLS)
    }
    /// Keeps a place for the ones that are left out, for the slots.
    fn presets(
        &mut self,
        rows: &[Preset],
        wanted: impl Fn(usize) -> bool,
    ) -> Vec<Option<FilePreset>> {
        let mut taken = 0;
        let mut out = Vec::with_capacity(rows.len());
        for (i, p) in rows.iter().enumerate() {
            let read = wanted(i)
                .then(|| self.row(from_preset(p), preset))
                .flatten();
            let read = read.filter(|_| self.room(taken, MAX_PRESETS));
            taken += usize::from(read.is_some());
            out.push(read);
        }
        out
    }
}
/// What one avatar uses of the parts that are for all of them.
struct Used {
    menus: HashSet<String>,
    kinds: HashMap<String, Kind>,
    /// For each shared preset, whether it does something here.
    presets: Vec<bool>,
}
impl Used {
    fn by(avatar: &Avatar, db: &Profile) -> Self {
        let view = editor(avatar, db);
        let menus = avatar.controls.iter().map(|c| &c.menu);
        let params = avatar.params.iter();
        // The editor keeps the shared presets in their own order.
        let shared = view.presets.iter().filter(|p| p.global);
        Used {
            menus: menus
                .chain(view.controls.iter().map(|c| &c.menu_was))
                .flatten()
                .cloned()
                .collect(),
            kinds: params.map(|p| (p.key.clone(), p.kind)).collect(),
            presets: shared.map(|p| !p.steps.is_empty()).collect(),
        }
    }
    fn control(&self, c: &Control) -> bool {
        let there = self.kinds.get(&key_of(&c.param));
        there.is_some_and(|kind| c.kind.is_none_or(|k| k == *kind))
    }
}
/// The file and how many entries were left out. With an avatar, only what that avatar uses. Entries
/// a reader would refuse are the ones left out, so every exported file can be imported again.
pub fn export_setup(db: &Profile, avatar: Option<&Avatar>) -> (Value, usize) {
    let mut sieve = Sieve::default();
    let mine = |id: &str| avatar.is_none_or(|a| a.id == id);
    let used = avatar.map(|a| Used::by(a, db));
    let used = used.as_ref();
    let shared = sieve.presets(&db.presets, |i| {
        used.is_none_or(|u| u.presets.get(i) == Some(&true))
    });
    let menus = sieve.table(&db.menus, key_with(menu_name), menu_name, |k| {
        used.is_none_or(|u| u.menus.contains(k))
    });
    let renames = sieve.table(
        &db.renames,
        key_with(param),
        |v| filled(v, MAX_NAME),
        |k| used.is_none_or(|u| u.kinds.contains_key(k)),
    );
    let controls = sieve.controls(&db.shared, |c| used.is_none_or(|u| u.control(c)));
    let mut aliases = IndexMap::new();
    for (id, value) in db.aliases.iter().filter(|(id, _)| mine(id)) {
        let said = words_of(value)
            .filter_map(|w| sieve.one(word(Some(&Value::from(w)))))
            .collect();
        let said: Vec<String> = sieve.cut(said, MAX_ALIASES);
        if !said.is_empty()
            && sieve.one(avatar_id(id)).is_some()
            && sieve.room(aliases.len(), MAX_AVATARS)
        {
            aliases.insert(id.clone(), said);
        }
    }
    let mut avatars = IndexMap::new();
    for (id, s) in db.setups.iter().filter(|(id, _)| mine(id)) {
        if sieve.one(avatar_id(id)).is_none() {
            continue;
        }
        let own = sieve.presets(&s.presets, |_| true);
        // A slot stands for the next preset of its kind, so it goes when that preset is left out.
        let mut next = [own.iter(), shared.iter()];
        let slots = s.slots.iter().flatten();
        let slots = slots
            .filter(|global| {
                let kind = &mut next[usize::from(**global)];
                kind.next().is_some_and(Option::is_some)
            })
            .map(|global| if *global { Slot::Shared } else { Slot::Own })
            .collect();
        let order = s.order.iter().flatten();
        let order = order
            .filter_map(|p| sieve.one(param(Some(&Value::from(p.as_str())))))
            .collect();
        let row = FileAvatar {
            controls: sieve.controls(&s.controls, |_| true),
            presets: own.into_iter().flatten().collect(),
            order: sieve.cut(order, MAX_CONTROLS),
            slots,
        };
        if !row.is_empty() && sieve.room(avatars.len(), MAX_AVATARS) {
            avatars.insert(id.clone(), row);
        }
    }
    let file = json!({
        "format": FORMAT,
        "version": VERSION,
        "aliases": aliases,
        "menus": menus,
        "renames": renames,
        "controls": controls,
        "presets": shared.iter().flatten().collect::<Vec<_>>(),
        "avatars": avatars,
    });
    (file, sieve.left)
}

// Merging.

/// Where a row of the file came from, to turn it down later.
#[derive(Debug)]
struct Origin {
    at: String,
    name: String,
    /// All of them, also the ones already turned down, since they are named by their place.
    aliases: Vec<String>,
}
/// For each row of the merged profile, which part of the file made it. Empty for the user's own.
type Traces = Vec<Option<Rc<Origin>>>;

/// VRCFury renumbers its tags with each upload, so names are compared without them, unless one side
/// has two controls that only the tag tells apart.
#[derive(Default)]
struct Identity(HashSet<String>);
impl Identity {
    fn add<'a>(&mut self, side: impl Iterator<Item = &'a String>) {
        let mut seen: HashMap<String, &String> = HashMap::new();
        for param in side {
            let key = key_of(param);
            if seen.get(&key).is_some_and(|other| *other != param) {
                self.0.insert(key.clone());
            }
            seen.insert(key, param);
        }
    }
    fn of(old: &[Control], incoming: &[(FileControl, Rc<Origin>)]) -> Self {
        let mut id = Identity::default();
        id.add(old.iter().map(|c| &c.param));
        id.add(incoming.iter().map(|(c, _)| &c.param));
        id
    }
    fn key(&self, param: &str) -> String {
        let key = key_of(param);
        if self.0.contains(&key) {
            param.into()
        } else {
            key
        }
    }
}
fn control_text(c: &FileControl, id: &Identity) -> String {
    let auto = c.auto_name == Some(true);
    let custom = c.custom == Some(true);
    json!([
        id.key(&c.param),
        c.kind,
        if auto { "" } else { &c.name },
        auto,
        c.aliases,
        c.links.iter().map(|p| id.key(p)).collect::<Vec<_>>(),
        // The avatar decides the menu of its own controls.
        c.menu.as_deref().filter(|_| custom).unwrap_or_default(),
        c.voice != Some(false),
        c.inverted,
        c.removed == Some(true),
        custom,
    ])
    .to_string()
}
fn preset_text(p: &FilePreset, id: &Identity) -> String {
    // OSC sends 32-bit numbers, and the profile's reader may change the last digit of a longer one.
    let value = |s: &FileStep| match (s.kind, s.value.as_f64()) {
        (Kind::Float, Some(n)) => json!((n as f32).to_bits()),
        (_, Some(n)) => number(n),
        _ => s.value.clone(),
    };
    let steps = p.steps.iter();
    let steps: Vec<_> = steps
        .map(|s| (id.key(&s.param), s.kind, value(s)))
        .collect();
    json!([name_key(&p.name), p.aliases, steps]).to_string()
}
/// Saving an avatar stores all its controls. One nobody changed is not the user's own work.
fn untouched(c: &FileControl) -> bool {
    c.auto_name == Some(true)
        && c.voice != Some(false)
        && c.aliases.is_empty()
        && c.links.is_empty()
        && c.removed != Some(true)
        && c.custom != Some(true)
}

/// How rows of one kind are matched. `S` is how the profile keeps them and `R` how the file does.
trait Rule<S, R> {
    fn read(&self, row: &S) -> R;
    fn made(&self, row: &R, old: Option<&S>) -> S;
    fn key(&self, row: &R) -> String;
    fn text(&self, row: &R) -> String;
    /// Holds nothing of the user's, so it can be filled in.
    fn blank(&self, _row: &R) -> bool {
        false
    }
    fn blocked(&self, _row: &R) -> bool {
        false
    }
    /// Differs from something other than the row it would replace.
    fn clash(&self, _row: &R) -> bool {
        false
    }
}
struct ControlRule<'a> {
    id: Identity,
    shared: bool,
    db: &'a Profile,
    /// The controls the user changed on any avatar.
    changed: &'a HashSet<String>,
}
impl Rule<Control, FileControl> for ControlRule<'_> {
    fn read(&self, row: &Control) -> FileControl {
        from_control(row)
    }
    fn made(&self, row: &FileControl, old: Option<&Control>) -> Control {
        let param = old.map(|c| &c.param).filter(|p| !p.is_empty());
        let mut c = to_control(row, self.shared, param.unwrap_or(&row.param));
        // Still the original of what it is for all avatars. A file doesn't say that.
        if let Some(old) = old.filter(|old| old.home) {
            c.home = true;
            c.source.clone_from(&old.source);
        }
        c
    }
    fn key(&self, row: &FileControl) -> String {
        self.id.key(&row.param)
    }
    fn text(&self, row: &FileControl) -> String {
        control_text(row, &self.id)
    }
    fn blank(&self, row: &FileControl) -> bool {
        !self.shared && untouched(row)
    }
    fn clash(&self, row: &FileControl) -> bool {
        let key = key_of(&row.param);
        // The user's name for this control on every avatar is theirs too, also where the avatar was
        // never saved.
        let name = self.db.renames.get(&key).filter(|name| !name.is_empty());
        let renamed = row.auto_name != Some(true)
            && row.custom != Some(true)
            && name.is_some_and(|name| *name != row.name);
        renamed || self.shared && self.changed.contains(&key)
    }
}
struct PresetRule<'a> {
    id: Identity,
    global: bool,
    /// The names that rules on the Automatic page run, normalized.
    rules: &'a HashSet<String>,
    /// What the user's presets for all avatars answer to.
    shared: &'a HashSet<String>,
}
impl Rule<Preset, FilePreset> for PresetRule<'_> {
    fn read(&self, row: &Preset) -> FilePreset {
        from_preset(row)
    }
    fn made(&self, row: &FilePreset, _old: Option<&Preset>) -> Preset {
        to_preset(row, self.global)
    }
    fn key(&self, row: &FilePreset) -> String {
        name_key(&row.name)
    }
    fn text(&self, row: &FilePreset) -> String {
        preset_text(row, &self.id)
    }
    // A rule finds its preset by name. Someone else's must not take that name, or it would run
    // without being asked for.
    fn blocked(&self, row: &FilePreset) -> bool {
        self.rules.contains(&normalize(&row.name))
    }
    // An avatar's own preset hides a shared one with the same phrase.
    fn clash(&self, row: &FilePreset) -> bool {
        !self.global && self.shared.contains(&name_key(&row.name))
    }
}

#[derive(Default)]
struct Tally {
    count: Count,
    blocked: usize,
}
/// Compares only with what was there before the import, so a file never conflicts with itself.
fn merge_rows<S: Clone, R>(
    old: &[S],
    incoming: &[(R, Rc<Origin>)],
    rule: &impl Rule<S, R>,
    mode: Merge,
    tally: &mut Tally,
) -> (Vec<S>, Traces) {
    struct Before {
        text: String,
        blank: bool,
        used: bool,
    }
    let mut out = old.to_vec();
    let mut traces: Traces = vec![None; old.len()];
    let mut places: HashMap<String, Vec<usize>> = HashMap::new();
    let mut before = Vec::with_capacity(old.len());
    for (i, row) in old.iter().enumerate() {
        let row = rule.read(row);
        places.entry(rule.key(&row)).or_default().push(i);
        before.push(Before {
            text: rule.text(&row),
            blank: rule.blank(&row),
            used: false,
        });
    }
    let texts: Vec<String> = incoming.iter().map(|(row, _)| rule.text(row)).collect();
    let wanted: HashSet<&String> = texts.iter().collect();
    for ((row, origin), text) in incoming.iter().zip(&texts) {
        let at = places.get(&rule.key(row)).map_or(&[][..], Vec::as_slice);
        let blank = rule.blank(row);
        if at
            .iter()
            .any(|i| before[*i].text == *text || before[*i].blank && blank)
        {
            continue;
        }
        if rule.blocked(row) {
            tally.blocked += 1;
            continue;
        }
        let free = |i: &&usize| !before[**i].used && !wanted.contains(&before[**i].text);
        let mut spare = at.iter().filter(free);
        let first = spare.clone().next().copied();
        let mut place = spare.find(|i| before[**i].blank).copied();
        if rule.clash(row) || (place.is_none() && !at.is_empty()) {
            tally.count.conflicts += 1;
            if mode == Merge::Keep {
                continue;
            }
            place = place.or(first);
        } else {
            tally.count.added += 1;
        }
        let made = rule.made(row, place.map(|i| &old[i]));
        let origin = Some(origin.clone());
        if let Some(i) = place {
            before[i].used = true;
            out[i] = made;
            traces[i] = origin;
        } else {
            out.push(made);
            traces.push(origin);
        }
    }
    (out, traces)
}
fn merge_map(
    old: &IndexMap<String, String>,
    incoming: &IndexMap<String, String>,
    mode: Merge,
    count: &mut Count,
) -> IndexMap<String, String> {
    let mut out = old.clone();
    for (k, v) in incoming {
        let now = out.get(k).filter(|now| !now.is_empty());
        if now == Some(v) {
            continue;
        }
        if now.is_some() {
            count.conflicts += 1;
            if mode == Merge::Keep {
                continue;
            }
        } else {
            count.added += 1;
        }
        out.insert(k.clone(), v.clone());
    }
    out
}
/// Avatars may have several voice names, so new ones are added. A name another avatar already
/// answers to is the conflict.
fn merge_aliases(
    old: &IndexMap<String, String>,
    incoming: &IndexMap<String, Vec<String>>,
    mode: Merge,
    count: &mut Count,
) -> IndexMap<String, String> {
    let mut out = old.clone();
    let mut owners: HashMap<String, Vec<&String>> = HashMap::new();
    for (id, value) in old {
        for w in words_of(value) {
            owners.entry(name_key(w)).or_default().push(id);
        }
    }
    let mut given: HashMap<String, HashSet<&String>> = HashMap::new();
    for (id, said) in incoming {
        for w in said {
            given.entry(name_key(w)).or_default().insert(id);
        }
    }
    for (id, said) in incoming {
        for w in said {
            let key = name_key(w);
            let have = owners.get(&key).map_or(&[][..], Vec::as_slice);
            if have.contains(&id) {
                continue;
            }
            if have.is_empty() {
                count.added += 1;
            } else {
                count.conflicts += 1;
                if mode == Merge::Keep {
                    continue;
                }
            }
            for other in have {
                if given.get(&key).is_some_and(|ids| ids.contains(*other)) {
                    continue;
                }
                if let Some(text) = out.get_mut(*other) {
                    let rest = words_of(text).filter(|o| name_key(o) != key);
                    *text = rest.collect::<Vec<_>>().join(", ");
                }
            }
            let text = out.entry(id.clone()).or_default();
            let all = words_of(text).chain([w.as_str()]);
            *text = all.collect::<Vec<_>>().join(", ");
        }
    }
    out
}

/// The file without what was turned down, and with each row's place in it.
struct Part<'a> {
    file: &'a Setup,
    dropped: &'a HashMap<String, Why>,
}
impl Part<'_> {
    fn has(&self, path: &str) -> bool {
        !self.dropped.contains_key(path)
    }
    fn map(&self, path: &str, all: &IndexMap<String, String>) -> IndexMap<String, String> {
        all.iter()
            .filter(|(k, _)| self.has(&format!("{path}/{k}")))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
    fn aliases(&self) -> IndexMap<String, Vec<String>> {
        let keep = |id: &str, w: &str| self.has(&format!("aliases/{id}/{}", normalize(w)));
        let all = self.file.aliases.iter();
        all.map(|(id, said)| {
            let said = said.iter().filter(|w| keep(id, w)).cloned().collect();
            (id.clone(), said)
        })
        .collect()
    }
    fn rows<R: Clone>(
        &self,
        list: &[R],
        path: &str,
        names: impl Fn(&mut R) -> (&String, &mut Vec<String>),
    ) -> Vec<(R, Rc<Origin>)> {
        let mut out = Vec::with_capacity(list.len());
        for (i, row) in list.iter().enumerate() {
            let at = format!("{path}/{i}");
            if !self.has(&at) {
                continue;
            }
            let mut row = row.clone();
            let (name, aliases) = names(&mut row);
            let origin = Origin {
                name: name.clone(),
                aliases: aliases.clone(),
                at,
            };
            let mut j = 0;
            aliases.retain(|_| {
                j += 1;
                self.has(&format!("{}/{}", origin.at, j - 1))
            });
            out.push((row, Rc::new(origin)));
        }
        out
    }
    fn controls(&self, list: &[FileControl], path: &str) -> Vec<(FileControl, Rc<Origin>)> {
        self.rows(list, path, |c| (&c.name, &mut c.aliases))
    }
    fn presets(&self, list: &[FilePreset], path: &str) -> Vec<(FilePreset, Rc<Origin>)> {
        self.rows(list, path, |p| (&p.name, &mut p.aliases))
    }
}

/// A merged profile that has not been looked at yet.
struct Merged {
    db: Profile,
    summary: Summary,
    shared: Traces,
    presets: Traces,
    /// The controls and presets of each avatar in the file.
    setups: HashMap<String, (Traces, Traces)>,
}
/// The order of controls and presets is one choice, the avatar's layout.
fn merge_layout(
    old: &AvatarSetup,
    incoming: &FileAvatar,
    mode: Merge,
    count: &mut Count,
) -> (Vec<String>, Vec<bool>) {
    let order = old.order.clone().unwrap_or_default();
    let slots = old.slots.clone().unwrap_or_default();
    let keys = |order: &[String]| order.iter().map(|p| key_of(p)).collect::<Vec<_>>();
    let first: HashSet<String> = keys(&incoming.order).into_iter().collect();
    let rest = order.iter().filter(|p| !first.contains(&key_of(p)));
    let new_order: Vec<String> = incoming.order.iter().chain(rest).cloned().collect();
    let new_slots = if incoming.slots.is_empty() {
        slots.clone()
    } else {
        incoming.slots.iter().map(|s| *s == Slot::Shared).collect()
    };
    if new_slots == slots && keys(&new_order) == keys(&order) {
        return (order, slots);
    }
    let fresh = order.is_empty() && slots.is_empty();
    if fresh {
        count.added += 1;
    } else {
        count.conflicts += 1;
    }
    if fresh || mode == Merge::Replace {
        (new_order, new_slots)
    } else {
        (order, slots)
    }
}
/// One pass over the rows, without looking at what their phrases do to each other.
fn merge_once(db: &Profile, part: &Part, mode: Merge) -> Merged {
    let file = part.file;
    let mut tallies: [Tally; 6] = Default::default();
    let [aliases, menus, renames, controls, presets, layouts] = &mut tallies;
    let rules = db.game.auto.values().flat_map(|r| [&r.start, &r.end]);
    let rules: HashSet<String> = rules
        .filter(|name| !name.is_empty())
        .map(|name| normalize(name))
        .collect();
    let phrases = db.presets.iter();
    let phrases: HashSet<String> = phrases
        .flat_map(|p| std::iter::once(&p.name).chain(&p.also))
        .map(|name| name_key(name))
        .collect();
    // A shared control overrides the avatars' own, so theirs count as already there.
    let changed = db.setups.values().flat_map(|s| &s.controls);
    let changed: HashSet<String> = changed
        .filter(|c| !untouched(&from_control(c)))
        .map(|c| key_of(&c.param))
        .collect();

    let mut next = db.clone();
    next.aliases = merge_aliases(&db.aliases, &part.aliases(), mode, &mut aliases.count);
    let wanted = part.map("menus", &file.menus);
    next.menus = merge_map(&db.menus, &wanted, mode, &mut menus.count);
    let wanted = part.map("renames", &file.renames);
    next.renames = merge_map(&db.renames, &wanted, mode, &mut renames.count);
    let wanted = part.controls(&file.controls, "controls");
    let rule = ControlRule {
        id: Identity::of(&db.shared, &wanted),
        shared: true,
        db,
        changed: &changed,
    };
    let shared_traces;
    (next.shared, shared_traces) = merge_rows(&db.shared, &wanted, &rule, mode, controls);
    let wanted = part.presets(&file.presets, "presets");
    let rule = PresetRule {
        id: Identity::default(),
        global: true,
        rules: &rules,
        shared: &phrases,
    };
    let preset_traces;
    (next.presets, preset_traces) = merge_rows(&db.presets, &wanted, &rule, mode, presets);

    let mut traces = HashMap::new();
    let mut touched: HashSet<&String> = file.aliases.keys().collect();
    let empty = AvatarSetup::default();
    for (id, incoming) in &file.avatars {
        if !part.has(&format!("avatars/{id}")) {
            continue;
        }
        touched.insert(id);
        let new_controls = part.controls(&incoming.controls, &format!("avatars/{id}/controls"));
        let new_presets = part.presets(&incoming.presets, &format!("avatars/{id}/presets"));
        if new_controls.is_empty()
            && new_presets.is_empty()
            && incoming.order.is_empty()
            && incoming.slots.is_empty()
        {
            continue;
        }
        let old = db.setups.get(id).unwrap_or(&empty);
        let rule = ControlRule {
            id: Identity::of(&old.controls, &new_controls),
            shared: false,
            db,
            changed: &changed,
        };
        let own_controls = merge_rows(&old.controls, &new_controls, &rule, mode, controls);
        let rule = PresetRule {
            id: rule.id,
            global: false,
            rules: &rules,
            shared: &phrases,
        };
        let own_presets = merge_rows(&old.presets, &new_presets, &rule, mode, presets);
        let (order, slots) = merge_layout(old, incoming, mode, &mut layouts.count);
        let merged = AvatarSetup {
            controls: own_controls.0,
            presets: own_presets.0,
            order: Some(order),
            slots: Some(slots),
            other: old.other.clone(),
        };
        next.setups.insert(id.clone(), merged);
        traces.insert(id.clone(), (own_controls.1, own_presets.1));
    }

    let names = [
        "aliases", "menus", "renames", "controls", "presets", "layouts",
    ];
    let counts = names.iter().zip(&tallies);
    let mut summary = Summary {
        avatars: touched.len(),
        added: tallies.iter().map(|t| t.count.added).sum(),
        conflicts: tallies.iter().map(|t| t.count.conflicts).sum(),
        automatic: tallies.iter().map(|t| t.blocked).sum(),
        counts: counts.map(|(k, t)| (k.to_string(), t.count)).collect(),
        ..Summary::default()
    };
    summary.changed = summary.added;
    if mode == Merge::Replace {
        summary.changed += summary.conflicts;
    }
    Merged {
        db: next,
        summary,
        shared: shared_traces,
        presets: preset_traces,
        setups: traces,
    }
}

/// What could be said before the import.
struct Before {
    view: View,
    list: Vec<Entry>,
}
/// One look at a merged profile, turning down the parts of the file that do harm.
struct Judge<'a, 'r> {
    db: &'a Profile,
    file: &'a Setup,
    next: &'a Merged,
    mode: Merge,
    dropped: &'a mut HashMap<String, Why>,
    reserved: &'a mut Reserved<'r>,
    /// Whether this look turned down anything.
    acted: bool,
    /// Whether something changed for every avatar.
    everywhere: bool,
    /// Whether the voice names changed.
    wearing: bool,
}
impl<'a> Judge<'a, '_> {
    /// This and the functions below that turn something down return whether that was new.
    fn drop(&mut self, path: String, why: Why) -> bool {
        let fresh = !self.dropped.contains_key(&path);
        if fresh {
            self.dropped.insert(path, why);
            self.acted = true;
        }
        fresh
    }
    fn drop_all(&mut self, paths: impl IntoIterator<Item = String>, why: Why) -> bool {
        let mut any = false;
        for path in paths {
            any |= self.drop(path, why);
        }
        any
    }
    /// Turns down the phrase in this row, or the row when that is its name.
    fn drop_from(&mut self, from: &Origin, name: &str, why: Why) -> bool {
        let also = from.aliases.iter().enumerate();
        let also: Vec<String> = also
            .filter(|(_, w)| normalize(w) == name)
            .map(|(j, _)| format!("{}/{j}", from.at))
            .collect();
        if also.is_empty() || normalize(&from.name) == name {
            self.drop(from.at.clone(), why)
        } else {
            self.drop_all(also, why)
        }
    }
    fn menu_changed(&self, key: &str) -> bool {
        map_changed(&self.file.menus, &self.db.menus, &self.next.db.menus, key)
    }
    fn drop_menus(&mut self, c: &Heard, why: Why) -> bool {
        let menu = c.control.menu_was.as_deref().unwrap_or_default();
        if self.menu_changed(menu) {
            return self.drop(format!("menus/{menu}"), why);
        }
        let all = self.file.menus.keys();
        let changed: Vec<String> = all
            .filter(|k| self.menu_changed(k))
            .map(|k| format!("menus/{k}"))
            .collect();
        self.drop_all(changed, why)
    }
    /// The rows of the file behind a control.
    fn rows_for(&self, id: &str, c: &Heard) -> Vec<(&'a Control, &'a Origin)> {
        let next = self.next;
        let own = next.db.setups.get(id).zip(next.setups.get(id));
        let own = own
            .into_iter()
            .flat_map(|(s, traces)| s.controls.iter().zip(&traces.0));
        let mut near: Vec<(&Control, &Origin)> = next
            .db
            .shared
            .iter()
            .zip(&next.shared)
            .chain(own)
            .filter_map(|(row, from)| Some((row, from.as_deref()?)))
            .filter(|(row, _)| key_of(&row.param) == c.key)
            .collect();
        if near.iter().any(|(row, _)| row.param == c.control.param) {
            near.retain(|(row, _)| row.param == c.control.param);
        }
        near
    }
    fn drop_control(&mut self, id: &str, c: &Heard, name: &str, why: Why) -> bool {
        let mine = self.rows_for(id, c);
        let auto = |c: &Control| c.auto == Some(true);
        let says = |row: &Control| {
            let main = if auto(row) { "" } else { &row.name };
            normalize(main) == name || row.also.iter().any(|w| normalize(w) == name)
        };
        let (mut found, mut done) = (false, false);
        for (_, from) in mine.iter().filter(|(row, _)| says(row)) {
            found = true;
            done |= self.drop_from(from, name, why);
        }
        if found {
            return done;
        }
        let (old, new) = (&self.db.renames, &self.next.db.renames);
        if map_changed(&self.file.renames, old, new, &c.key) {
            return self.drop(format!("renames/{}", c.key), why);
        }
        let named: Vec<String> = mine
            .iter()
            .filter(|(row, _)| !auto(row) || !auto(&c.control) || row.custom)
            .map(|(_, from)| from.at.clone())
            .collect();
        if !named.is_empty() {
            return self.drop_all(named, why);
        }
        self.drop_menus(c, why) || self.drop_all(mine.iter().map(|(_, from)| from.at.clone()), why)
    }
    /// Only for effects too indirect to trace. What the user has matters more than the rest of the
    /// file.
    fn give_up(&mut self, id: &str) {
        let (file, why) = (self.file, Why::Clashing);
        if file.avatars.contains_key(id) && self.drop(format!("avatars/{id}"), why) {
            return;
        }
        self.drop_all(
            (0..file.controls.len()).map(|i| format!("controls/{i}")),
            why,
        );
        self.drop_all((0..file.presets.len()).map(|i| format!("presets/{i}")), why);
        self.drop_all(file.menus.keys().map(|k| format!("menus/{k}")), why);
        self.drop_all(file.renames.keys().map(|k| format!("renames/{k}")), why);
    }
    /// The part of the file that made a preset, if any did.
    fn origin(&self, id: &str, owner: &Owner) -> Option<&'a Origin> {
        let next = self.next;
        let (traces, i) = match owner {
            Owner::Own(i) => (&next.setups.get(id)?.1, i),
            Owner::Shared(i) => (&next.presets, i),
            _ => return None,
        };
        traces.get(*i)?.as_deref()
    }

    /// `make` gives what can be said on this avatar with a profile. With `worn`, the presets have the
    /// steps they would send there.
    fn compare(
        &mut self,
        id: &str,
        worn: bool,
        before: &mut HashMap<(String, bool), Before>,
        make: &dyn Fn(&Profile) -> View,
    ) {
        let (db, next) = (self.db, self.next);
        let affected =
            self.everywhere || !id.is_empty() && db.setups.get(id) != next.db.setups.get(id);
        if !affected && !self.wearing {
            return;
        }
        let old = &*before.entry((id.into(), worn)).or_insert_with(|| {
            let view = make(db);
            let list = phrases_of(&view, &db.aliases);
            Before { view, list }
        });
        let made = affected.then(|| make(&next.db));
        let view = made.as_ref().unwrap_or(&old.view);
        let list = phrases_of(view, &next.db.aliases);
        let had: HashSet<_> = old.list.iter().map(meaning).collect();
        let fresh: Vec<bool> = list.iter().map(|e| !had.contains(&meaning(e))).collect();
        for (i, why) in collisions(&list, &fresh, self.reserved) {
            let entry = &list[i];
            let done = match (&entry.what, &entry.owner) {
                (What::Word(word), Owner::Wear(id)) => {
                    self.drop(format!("aliases/{id}/{word}"), why)
                }
                (What::Word(_), _) => false,
                (What::Control(c), _) => {
                    self.drop_control(id, &view.controls[*c], &entry.name, why)
                }
                (What::Preset(p), owner) => match self.origin(id, owner) {
                    Some(from) => self.drop_from(from, &entry.name, why),
                    None => self.revived(id, view, &view.presets[*p].1, why),
                },
            };
            if !done && !self.acted {
                self.give_up(id);
            }
        }
        if !affected {
            return;
        }

        let hidden = self.hidden(id, &old.view, view);
        if self.mode == Merge::Replace {
            return;
        }
        if worn {
            self.same_steps(id, &old.view, view, &hidden);
        }
        // And what the user changed still answers to every phrase it had.
        let has: HashSet<_> = list.iter().map(meaning).collect();
        for e in &old.list {
            let control = match e.what {
                What::Control(c) => Some(&old.view.controls[c]),
                _ => None,
            };
            let yours =
                control.is_none_or(|c| c.control.shared || !untouched(&from_control(&c.control)));
            if has.contains(&meaning(e)) || !yours || hidden.contains(&e.owner) {
                continue;
            }
            let done = control.is_some_and(|c| self.drop_control(id, c, &e.name, Why::Clashing));
            if !done && !self.acted {
                self.give_up(id);
            }
        }
    }
    /// The user's preset works again, because of a control in the file or because the file's preset
    /// took the place of the one that hid it.
    fn revived(&mut self, id: &str, view: &View, p: &Preset, why: Why) -> bool {
        let mut done = false;
        for s in &p.steps {
            let c = view.controls.iter().find(|c| c.control.param == s.param);
            if let Some(c) = c {
                done |= self.drop_control(id, c, "", why);
            }
        }
        if !done && let Some((_, own)) = self.next.setups.get(id) {
            done = self.drop_all(own.iter().flatten().map(|from| from.at.clone()), why);
        }
        done
    }
    /// An avatar's own preset hides a shared one with a common phrase. Only one with the same name
    /// may do that to the user's, and only in replace mode. Returns the ones that are hidden.
    fn hidden(&mut self, id: &str, old: &View, view: &View) -> HashSet<Owner> {
        let mut hidden = HashSet::new();
        let shown: HashSet<&Owner> = view.presets.iter().map(|(owner, _)| owner).collect();
        let own = self.next.db.setups.get(id);
        let own = own.map_or(&[][..], |s| &s.presets);
        for (owner, p) in &old.presets {
            if !matches!(owner, Owner::Shared(_))
                || shown.contains(owner)
                || self.origin(id, owner).is_some()
            {
                continue;
            }
            let mine: HashSet<String> = phrases::names(p).filter(|n| !n.is_empty()).collect();
            for (i, row) in own.iter().enumerate() {
                let allowed =
                    self.mode == Merge::Replace && normalize(&row.name) == normalize(&p.name);
                for n in phrases::names(row).filter(|n| mine.contains(n)) {
                    hidden.insert(owner.clone());
                    if !allowed && let Some(from) = self.origin(id, &Owner::Own(i)) {
                        self.drop_from(from, &n, Why::Clashing);
                    }
                }
            }
        }
        hidden
    }
    /// The user's presets still do what they did.
    fn same_steps(&mut self, id: &str, old: &View, view: &View, hidden: &HashSet<Owner>) {
        let (was, is) = (does(old), does(view));
        let now = view.presets.iter();
        let now: HashSet<(&Owner, &str)> = now
            .flat_map(|(owner, p)| p.steps.iter().map(move |s| (owner, s.param.as_str())))
            .collect();
        for (owner, p) in &old.presets {
            for param in p.steps.iter().map(|s| s.param.as_str()) {
                let there = hidden.contains(owner) || now.contains(&(owner, param));
                if there && is.get(param) == was.get(param) {
                    continue;
                }
                let c = old.controls.iter().find(|c| c.control.param == param);
                let done = c.is_some_and(|c| self.drop_control(id, c, "", Why::Clashing));
                if !done && !self.acted {
                    self.give_up(id);
                }
            }
        }
    }
}
/// What a step does with each control, besides its value: whether it is inverted, and its links.
fn does(view: &View) -> HashMap<&str, (bool, &[String])> {
    let mut all = HashMap::new();
    for c in view.controls.iter().map(|c| &c.control) {
        if !c.removed {
            all.entry(c.param.as_str())
                .or_insert((c.inverted, c.extra.as_slice()));
        }
    }
    all
}
/// Whether the file gave this key another value.
fn map_changed(
    file: &IndexMap<String, String>,
    old: &IndexMap<String, String>,
    new: &IndexMap<String, String>,
    key: &str,
) -> bool {
    let value = |map: &IndexMap<String, String>| map.get(key).cloned().unwrap_or_default();
    file.contains_key(key) && value(old) != value(new)
}
/// Which command an entry is. Another avatar taking over a voice name is still the same one.
fn meaning(e: &Entry) -> (Option<&Owner>, &str) {
    let worn = matches!(e.what, What::Word(_));
    ((!worn).then_some(&e.owner), &e.name)
}

/// What a phrase does depends on everything else an avatar has, so this merges, looks at what can be
/// said on each avatar before and after, turns down the parts that do harm, and starts over.
fn merge_safely(
    db: &Profile,
    file: &Setup,
    mode: Merge,
    scanned: &IndexMap<&str, &Avatar>,
    reserved: &mut Reserved,
) -> Merged {
    let mut dropped: HashMap<String, Why> = HashMap::new();
    let mut before = HashMap::new();
    loop {
        let part = Part {
            file,
            dropped: &dropped,
        };
        let mut next = merge_once(db, &part, mode);
        let mut judge = Judge {
            db,
            file,
            next: &next,
            mode,
            dropped: &mut dropped,
            reserved,
            acted: false,
            everywhere: db.menus != next.db.menus
                || db.renames != next.db.renames
                || db.shared != next.db.shared
                || db.presets != next.db.presets,
            wearing: db.aliases != next.db.aliases,
        };
        judge.compare("", false, &mut before, &|d| saved_view(d, "", false));
        // Avatars that only the file knows come last.
        let added = next.db.setups.keys();
        let added = added.filter(|id| !db.setups.contains_key(*id));
        for id in db.setups.keys().chain(added) {
            let seen = scanned.contains_key(id.as_str());
            judge.compare(id, false, &mut before, &|d| saved_view(d, id, seen));
        }
        for (id, a) in scanned {
            judge.compare(id, true, &mut before, &|d| worn_view(a, d));
        }
        if !judge.acted {
            let count = |why| dropped.values().filter(|w| **w == why).count();
            next.summary.reserved = count(Why::Reserved);
            next.summary.clashing = count(Why::Clashing);
            return next;
        }
    }
}
/// Rows whose tags differ mean the same control unless the avatar has several by that name. The one
/// with its tag counts, or else the first.
fn without_twins(file: &Setup, avatars: &[Avatar]) -> Setup {
    let mut out = file.clone();
    for a in avatars {
        let Some(row) = out.avatars.get_mut(&a.id) else {
            continue;
        };
        let mut times: HashMap<&str, usize> = HashMap::new();
        for p in &a.params {
            *times.entry(&p.key).or_default() += 1;
        }
        let there: HashSet<&str> = a.params.iter().map(|p| p.param.as_str()).collect();
        let exact = row.controls.iter().filter(|c| there.contains(&*c.param));
        let exact: HashSet<String> = exact.map(|c| key_of(&c.param)).collect();
        let mut seen = HashSet::new();
        row.controls.retain(|c| {
            let key = key_of(&c.param);
            if times.get(key.as_str()).is_some_and(|n| *n > 1) {
                return true;
            }
            let other = exact.contains(&key) && !there.contains(&*c.param);
            !other && seen.insert(key)
        });
    }
    out
}
/// The merged profile. `reserved` says which phrases belong to V2OSC itself.
pub fn merge_setup(
    db: &Profile,
    file: &SetupFile,
    mode: Merge,
    avatars: &[Avatar],
    reserved: &dyn Fn(&str) -> bool,
) -> (Profile, Summary) {
    let file = without_twins(&file.0, avatars);
    let scanned: IndexMap<&str, &Avatar> = avatars.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut reserved = Reserved::new(reserved);
    let first = merge_safely(db, &file, mode, &scanned, &mut reserved);
    let (mut db, mut summary) = (first.db, first.summary);
    let mut changed = summary.changed > 0;
    // What stood in the way of one part can itself be gone afterwards. Settling that here means a
    // second import finds nothing to do.
    for _ in 0..10 {
        if !changed {
            break;
        }
        let last = merge_safely(&db, &file, mode, &scanned, &mut reserved);
        db = last.db;
        changed = last.summary.changed > 0;
        if !changed {
            break;
        }
        summary.added += last.summary.added;
        summary.changed += last.summary.changed;
        for (part, c) in &last.summary.counts {
            let total = summary.counts.entry(part.clone()).or_default();
            total.added += c.added;
            if mode == Merge::Replace {
                total.conflicts += c.conflicts;
            }
        }
        if mode == Merge::Replace {
            summary.conflicts += last.summary.conflicts;
        }
    }
    (db, summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        actions::lookup,
        library,
        matching::match_control,
        model::{Editor, SaveActions},
        setup::{active, changes, enabled_presets, save_setup, shown},
    };

    const A: &str = "avtr_00000000-0000-0000-0000-000000000001";
    const B: &str = "avtr_00000000-0000-0000-0000-000000000002";
    const C: &str = "avtr_00000000-0000-0000-0000-000000000003";
    const MODES: [Merge; 2] = [Merge::Keep, Merge::Replace];

    fn scan_of(id: &str, tag: &str, names: &[&str]) -> Avatar {
        let mut params = Vec::new();
        let mut controls = Vec::new();
        for (index, entry) in names.iter().enumerate() {
            let (key, kind) = entry.split_once(':').unwrap_or((entry, "Bool"));
            let p = json!({"param": format!("{tag}{key}"), "key": key, "index": index, "type": kind,
                "label": format!("Clothes › {key}"),
                "address": format!("/avatar/parameters/{tag}{key}")});
            let mut c = p.clone();
            let more = json!({"menu": "Clothes", "menu_was": "Clothes", "inverted": false,
                "main": false, "use": true, "name": key, "also": [], "extra": [],
                "custom": false, "removed": false});
            extend(&mut c, more);
            params.push(p);
            controls.push(c);
        }
        read(json!({"id": id, "name": id, "params": params, "controls": controls}))
    }
    fn extend(to: &mut Value, more: Value) {
        let more = more.as_object().unwrap().clone();
        to.as_object_mut().unwrap().extend(more);
    }
    fn scan(id: &str, tag: &str) -> Avatar {
        scan_of(id, tag, &["Hat", "Coat", "Glow:Float", "Style:Int"])
    }
    fn a() -> Avatar {
        scan(A, "VF12_")
    }
    fn b() -> Avatar {
        scan(B, "VF3_")
    }
    fn read<T: serde::de::DeserializeOwned>(v: Value) -> T {
        serde_json::from_value(v).unwrap()
    }
    fn save(db: &mut Profile, avatar: &Avatar, v: Editor, presets: Vec<Preset>) {
        let actions = SaveActions {
            dragged: true,
            presets_dragged: true,
            ..SaveActions::default()
        };
        save_setup(db, avatar, v.controls, presets, &actions);
    }
    // Built the way the app does it, by saving editors.
    fn sample() -> Profile {
        let mut db: Profile = read(json!({"aliases": {A: "Fox, red fox", B: ""},
            "menus": {"Clothes": "Outfit", "Gone": ""}}));
        let mut v = editor(&a(), &db);
        let hat = &mut v.controls[0];
        hat.name = "Cap".into();
        hat.also = vec!["beanie".into()];
        hat.extra = vec!["VF12_Coat".into()];
        hat.inverted = true;
        let coat = &mut v.controls[1];
        coat.name = "Jacket".into();
        coat.shared = true;
        coat.voice = Some(false);
        v.controls[3].removed = true;
        v.controls.reverse();
        let presets = json!([
            {"name": "Winter", "global": true, "also": ["snow"], "steps": [
                {"param": "VF12_Hat", "value": true}, {"param": "VF12_Glow", "value": 1. / 3.}]},
            {"name": "Style two", "steps": [{"param": "VF12_Style", "value": 2, "int": true}]},
            {"name": "Style two", "steps": [{"param": "VF12_Style", "value": 3, "int": true}]},
        ]);
        save(&mut db, &a(), v, read(presets));
        let mut v = editor(&b(), &db);
        for c in &mut v.controls {
            if c.key.as_deref() == Some("Hat") {
                c.name = "Crown".into();
            }
        }
        let mut presets = v.presets.clone();
        let step = json!({"param": "VF3_Glow", "value": 1});
        presets.push(read(json!({"name": "Bright", "steps": [step]})));
        save(&mut db, &b(), v, presets);
        db
    }
    fn file(db: &Profile, avatar: Option<&Avatar>) -> SetupFile {
        read_setup(&export_setup(db, avatar).0.to_string()).unwrap()
    }
    fn setup_file(parts: Value) -> SetupFile {
        let mut all = json!({"format": FORMAT, "version": 1});
        extend(&mut all, parts);
        read_setup(&all.to_string()).unwrap()
    }
    fn merge(db: &Profile, f: &SetupFile, mode: Merge) -> (Profile, Summary) {
        merge_setup(db, f, mode, &[], &|_| false)
    }
    // The program's own commands, whether or not their group is on, as the engine gives them.
    fn reserved(cmd: &str) -> bool {
        let own = [
            "undo",
            "switch back",
            "stop listening",
            "stay awake",
            "stay awake off",
            "say",
        ];
        lookup(cmd).is_some() || own.contains(&cmd) || cmd.starts_with("say ")
    }
    fn safely(db: &Profile, f: &SetupFile, mode: Merge) -> (Profile, Summary) {
        merge_setup(db, f, mode, &[a(), b()], &reserved)
    }
    fn views(db: &Profile) -> [Editor; 2] {
        [a(), b()].map(|avatar| {
            let mut v = editor(&avatar, db);
            // The app works these out again each time an avatar is opened.
            for s in v.presets.iter_mut().flat_map(|p| &mut p.steps) {
                s.source = None;
            }
            v
        })
    }
    fn control_of<'a>(db: &'a Profile, id: &str, key: &str) -> &'a Control {
        let mut all = db.setups[id].controls.iter();
        all.find(|c| key_of(&c.param) == key).unwrap()
    }
    fn names(presets: &[Preset]) -> Vec<&str> {
        presets.iter().map(|p| p.name.as_str()).collect()
    }
    fn on(param: &str) -> Value {
        json!({"param": param, "type": "Bool", "value": true})
    }

    #[test]
    fn a_round_trip_into_an_empty_profile_loses_nothing() {
        let db = sample();
        let f = file(&db, None);
        assert_eq!(export_setup(&db, None).1, 0);
        let (copy, summary) = merge(&Profile::default(), &f, Merge::Keep);
        assert_eq!(file(&copy, None), f);
        // Compared as they are saved, since a file doesn't say which flags it left out.
        assert_eq!(json!(views(&copy)), json!(views(&db)));
        assert_eq!(copy.aliases[A], "Fox, red fox");
        assert_eq!(copy.setups[A].presets.len(), 2);
        assert_eq!(summary.conflicts, 0);
        assert_eq!(summary.avatars, 2);
        // The untouched original sees nothing new either.
        assert_eq!(merge(&db, &f, Merge::Replace).1.changed, 0);
    }
    #[test]
    fn a_profile_from_the_python_app_keeps_its_missing_flags() {
        let db: Profile = read(json!({"setups": {A: {
            "controls": [
                {"param": "VF9_Hat", "name": "Hat", "also": [], "extra": ["Coat"], "shared": false,
                    "use": true, "menu": "Clothes"},
                {"param": "VF9_Coat", "name": "Jacket", "also": [], "extra": [], "chosen": true, "use": true},
                {"param": "VF9_Style", "name": "Coat", "also": [], "extra": [], "custom": true, "use": true},
            ],
            "presets": [{"name": "Old", "also": [], "global": false,
                "steps": [{"param": "Hat", "name": null, "int": false, "value": true}]}],
            "order": [], "slots": [],
        }}}));
        let copy = merge(&Profile::default(), &file(&db, None), Merge::Keep).0;
        let plain = |db: &Profile| {
            let mut controls = editor(&a(), db).controls;
            for c in &mut controls {
                c.chosen = false;
                c.shared = false;
            }
            json!(controls)
        };
        assert_eq!(plain(&copy), plain(&db));
        assert_eq!(file(&copy, None), file(&db, None));
        // A file that doesn't say whether "on" sends off leaves that to the avatar.
        let rows = json!([{"param": "Hat Disabled", "type": "Bool", "name": "Hat"}]);
        let f = setup_file(json!({"avatars": {A: {"controls": rows}}}));
        let db = merge(&Profile::default(), &f, Merge::Keep).0;
        let avatar = scan_of(A, "", &["Hat Disabled"]);
        assert!(editor(&avatar, &db).controls[0].inverted);
        assert_eq!(file(&db, None), f);
    }
    #[test]
    fn the_example_in_the_documentation_is_valid() {
        let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/portable-format.md");
        let page = std::fs::read_to_string(page).unwrap();
        let page = page.replace("\r\n", "\n");
        let (_, start) = page.split_once("```json\n").unwrap();
        let (example, _) = start.split_once("```").unwrap();
        let f = read_setup(example).unwrap();
        let db = merge(&Profile::default(), &f, Merge::Keep).0;
        assert_eq!(file(&db, None), f);
        let (mut again, left) = export_setup(&db, None);
        assert_eq!(left, 0);
        let example: Value = serde_json::from_str(example).unwrap();
        for part in [
            "aliases", "menus", "renames", "controls", "presets", "avatars",
        ] {
            assert_eq!(again[part].take(), example[part], "{part}");
        }
    }
    #[test]
    fn importing_twice_changes_nothing_the_second_time() {
        let f = file(&sample(), None);
        let mut mine: Profile =
            read(json!({"aliases": {B: "fox"}, "menus": {"Clothes": "Wardrobe"}}));
        let mut v = editor(&a(), &mine);
        v.controls[0].name = "Bonnet".into();
        v.controls[0].also = vec!["mine".into()];
        let presets = json!([
            {"name": "winter!", "global": true, "steps": [{"param": "VF12_Hat", "value": false}]},
            {"name": "Style two", "steps": [{"param": "VF12_Style", "value": 9, "int": true}]},
        ]);
        save(&mut mine, &a(), v, read(presets));
        for mode in MODES {
            let once = merge(&mine, &f, mode);
            assert!(once.1.changed > 0);
            let twice = merge(&once.0, &f, mode);
            assert_eq!(twice.1.changed, 0, "{mode:?}");
            assert_eq!(twice.0, once.0, "{mode:?}");
            // Whatever was kept is still reported.
            let kept = if mode == Merge::Keep {
                once.1.conflicts
            } else {
                0
            };
            assert_eq!(twice.1.conflicts, kept);
        }
    }
    #[test]
    fn keep_leaves_yours_alone_and_replace_takes_the_files() {
        let f = file(&sample(), None);
        let mut mine: Profile = read(json!({"aliases": {A: "vixen", B: "fox, bat"},
            "menus": {"Clothes": "Wardrobe"}, "renames": {"Hat": "Lid"}}));
        let mut v = editor(&a(), &mine);
        v.controls[0].name = "Bonnet".into();
        let step = json!([{"param": "VF12_Hat", "value": false}]);
        let presets = json!([{"name": "WINTER", "global": true, "steps": step},
            {"name": "Mine only", "steps": step}]);
        save(&mut mine, &a(), v, read(presets));

        let (db, keep) = merge(&mine, &f, Merge::Keep);
        assert_eq!(db.aliases[A], "vixen, red fox");
        assert_eq!(db.aliases[B], "fox, bat");
        assert_eq!(db.menus["Clothes"], "Wardrobe");
        assert_eq!(db.renames["Hat"], "Bonnet");
        assert_eq!(control_of(&db, A, "Hat").name, "Bonnet");
        assert_eq!(names(&db.presets), ["WINTER"]);
        // Style was saved but never changed, so the file's removal is new rather than a conflict.
        assert!(control_of(&db, A, "Style").removed);
        assert_eq!(db.setups[A].order, mine.setups[A].order);
        let count = |added, conflicts| Count { added, conflicts };
        assert_eq!(keep.counts["aliases"], count(1, 1));
        assert_eq!(keep.counts["menus"], count(0, 1));
        assert_eq!(keep.counts["renames"], count(f.0.renames.len() - 1, 1));
        assert_eq!(keep.counts["presets"], count(3, 1));
        assert_eq!(keep.counts["layouts"], count(1, 1));
        // The hat of A, and B's name for a hat you call Bonnet everywhere.
        assert_eq!(keep.counts["controls"].conflicts, 2);

        let (db, replace) = merge(&mine, &f, Merge::Replace);
        assert_eq!(db.aliases[A], "vixen, Fox, red fox");
        assert_eq!(db.aliases[B], "bat");
        assert_eq!(db.menus["Clothes"], "Outfit");
        assert_eq!(control_of(&db, A, "Hat").name, "Cap");
        assert_eq!(names(&db.presets), ["Winter"]);
        assert!(names(&db.setups[A].presets).contains(&"Mine only"));
        assert_eq!(replace.counts, keep.counts);
    }
    #[test]
    fn vrcfury_tags_do_not_hide_a_match_and_tags_that_matter_are_kept_apart() {
        let f = file(&sample(), None);
        // The same avatar after another upload, saved with your own name for the hat.
        let again = scan(A, "VF77_");
        let mut mine = Profile::default();
        let mut v = editor(&again, &mine);
        v.controls[0].name = "Bonnet".into();
        save(&mut mine, &again, v, vec![]);
        let next = merge(&mine, &f, Merge::Replace).0;
        let hats = next.setups[A].controls.iter();
        let hats: Vec<_> = hats
            .filter(|c| c.param.ends_with("Hat"))
            .map(|c| (c.param.as_str(), c.name.as_str()))
            .collect();
        assert_eq!(hats, [("VF77_Hat", "Cap")]);
        let step: Step = read(json!({"param": "VF77_Hat", "value": true}));
        let sent = changes(&editor(&again, &next), &[step], &HashMap::new()).unwrap();
        let sent: Vec<_> = sent.iter().map(|p| p.param.as_str()).collect();
        assert_eq!(sent, ["VF77_Hat", "VF77_Coat"]);
        // The shared preset reaches another avatar through the name without the tag.
        let other = editor(&b(), &merge(&Profile::default(), &f, Merge::Keep).0);
        let winter = other.presets.iter().find(|p| p.name == "Winter").unwrap();
        assert_eq!(winter.steps[0].param, "VF3_Hat");

        let twins = |names: [&str; 2]| -> Profile {
            let row = |i| json!({"param": format!("VF_aaaaaaa{i}_Pocket"), "name": names[i]});
            read(json!({"setups": {A: {"controls": [row(0), row(1)]}}}))
        };
        let theirs = file(&twins(["One", "Two"]), None);
        let merged = merge(&twins(["Mine", "Also mine"]), &theirs, Merge::Replace).0;
        let names: Vec<_> = merged.setups[A].controls.iter().map(|c| &c.name).collect();
        assert_eq!(names, ["One", "Two"]);
    }
    #[test]
    fn of_two_tags_for_one_parameter_the_right_one_is_taken() {
        let row =
            |tag: &str, name| json!({"param": format!("{tag}Hat"), "type": "Bool", "name": name});
        let rows = [row("VF1_", "Old"), row("VF12_", "Now")];
        let f = setup_file(json!({"avatars": {A: {"controls": rows}}}));
        let db = safely(&Profile::default(), &f, Merge::Keep).0;
        assert_eq!(editor(&a(), &db).controls[0].name, "Now");
    }
    #[test]
    fn replacing_the_original_of_a_shared_control_keeps_it_the_original() {
        let mut db = Profile::default();
        let mut v = editor(&a(), &db);
        let added = json!({"param": "VF12_Glow", "name": "Shine", "custom": true, "shared": true});
        v.controls.retain(|c| c.param != "VF12_Glow");
        v.controls.push(read(added));
        save(&mut db, &a(), v, vec![]);
        let row = json!({"param": "VF1_Glow", "type": "Float", "name": "Tint", "custom": true});
        let f = setup_file(json!({"avatars": {A: {"controls": [row]}}}));
        let mut db = merge(&db, &f, Merge::Replace).0;
        let mine = control_of(&db, A, "Glow");
        assert_eq!((mine.name.as_str(), mine.home), ("Tint", true));
        // So deleting it from all avatars, here on another one, still finds it.
        let mut v = editor(&b(), &db);
        v.controls.retain(|c| !c.shared);
        let deleted = SaveActions {
            deleted: vec!["VF12_Glow".into()],
            ..SaveActions::default()
        };
        save_setup(&mut db, &b(), v.controls, vec![], &deleted);
        assert!(!editor(&a(), &db).controls.iter().any(|c| c.custom));
    }
    #[test]
    fn a_control_for_all_avatars_does_not_override_one_you_changed() {
        let row = json!({"param": "VF1_Hat", "type": "Bool", "name": "Lid"});
        let f = setup_file(json!({"controls": [row]}));
        let mut mine = Profile::default();
        let mut v = editor(&a(), &mine);
        save(&mut mine, &a(), v.clone(), vec![]);
        assert_eq!(merge(&mine, &f, Merge::Keep).0.shared.len(), 1);
        v.controls[0].also = vec!["mine".into()];
        save(&mut mine, &a(), v, vec![]);
        let (db, summary) = merge(&mine, &f, Merge::Keep);
        assert_eq!((db.shared.len(), summary.conflicts), (0, 1));
        let replaced = merge(&mine, &f, Merge::Replace).0;
        assert_eq!(editor(&a(), &replaced).controls[0].name, "Lid");
    }
    #[test]
    fn an_imported_preset_never_takes_a_name_an_automatic_rule_runs() {
        let f = file(&sample(), None);
        let rule = |start: &str, end: &str| -> Profile {
            let rule = json!({"start": start, "end": end, "restore": true});
            read(json!({"game": {"auto": {"afk": rule}}}))
        };
        for mode in MODES {
            for mine in [rule("winter", ""), rule("", "WINTER!")] {
                let (db, summary) = merge(&mine, &f, mode);
                assert_eq!(db.presets.len(), 0);
                assert_eq!(summary.automatic, 1);
                assert_eq!(db.game, mine.game);
            }
        }
        // Names normalize cannot read all look alike to a rule.
        let foreign = setup_file(json!({"presets": [{"name": "冬", "steps": [on("Hat")]}]}));
        let db = merge(&rule("夏", ""), &foreign, Merge::Replace).0;
        assert_eq!(db.presets.len(), 0);
        // Your own preset stays as it is, and an identical one is no news.
        let mut mine = sample();
        mine.game = rule("winter", "").game;
        assert_eq!(merge(&mine, &f, Merge::Replace).1.automatic, 0);
    }

    #[test]
    fn an_export_has_no_private_fields() {
        let secret = "PRIVATE";
        let mut db = json!(sample());
        extend(
            &mut db,
            json!({
                "importedFrom": "C:/PRIVATE", "previous": "avtr_PRIVATE", "future": secret,
                "settings": {"wake": secret, "mic": secret, "speaker": secret, "vrcx_path": secret,
                    "sttOrigin": secret, "ttsOrigin": secret, "vrcxdOrigin": secret, "token": secret},
                "game": {"height": 1.2345, "chat": [{"say": secret, "text": secret}],
                    "announce": {"on": true, "nickname": secret},
                    "auto": {"afk": {"start": secret, "end": secret}}, "groups": {secret: true}},
            }),
        );
        let own = format!("/setups/{A}");
        for at in [
            &own,
            &format!("{own}/controls/0"),
            "/shared/0",
            "/presets/0",
            "/presets/0/steps/0",
        ] {
            db.pointer_mut(at).unwrap()["note"] = secret.into();
        }
        db["presets"][0]["steps"][0]["source"] = secret.into();
        let db: Profile = read(db);
        assert!(json!(db).to_string().matches(secret).count() > 20);
        for avatar in [None, Some(&a())] {
            let (f, left) = export_setup(&db, avatar);
            let text = f.to_string();
            assert_eq!(left, 0);
            for private in [secret, "1.2345", "address"] {
                assert!(!text.contains(private));
            }
            let keys: Vec<_> = f.as_object().unwrap().keys().collect();
            let wanted = [
                "format", "version", "aliases", "menus", "renames", "controls", "presets",
                "avatars",
            ];
            assert_eq!(keys, wanted);
        }
    }
    #[test]
    fn one_avatars_export_has_only_what_it_uses() {
        let mut db = sample();
        db.renames.insert("Wings".into(), "Flaps".into());
        db.menus.insert("Wings".into(), "Flaps".into());
        let flaps = json!({"param": "Wings", "type": "Bool", "name": "Flaps"});
        db.shared.push(read(flaps));
        let step = json!({"param": "Wings", "value": true});
        let fly = json!({"name": "Fly", "global": true, "steps": [step]});
        db.presets.insert(0, read(fly));
        let f = file(&db, Some(&b())).0;
        assert_eq!(f.avatars.keys().collect::<Vec<_>>(), [B]);
        assert!(f.aliases.is_empty());
        assert_eq!(json!(f.menus), json!({"Clothes": "Outfit"}));
        assert!(!f.renames.contains_key("Wings"));
        assert!(f.controls.iter().map(|c| &c.name).eq(["Jacket"]));
        assert!(f.presets.iter().map(|p| &p.name).eq(["Winter"]));
        let copy = merge(&Profile::default(), &SetupFile(f), Merge::Keep).0;
        let theirs = &views(&copy)[1];
        assert_eq!(json!(theirs.controls), json!(views(&db)[1].controls));
        let mut presets = names(&theirs.presets);
        presets.sort();
        assert_eq!(presets, ["Bright", "Winter"]);
    }
    #[test]
    fn entries_that_could_not_be_imported_again_are_left_out_and_counted() {
        let mut db = sample();
        let step = json!({"param": "Style", "int": true, "value": 2.5});
        let half = json!({"name": "Half", "global": true, "steps": [step]});
        db.presets.push(read(half));
        db.aliases.insert("nonsense".into(), "x".into());
        db.renames.insert("constructor".into(), "x".into());
        let (f, left) = export_setup(&db, None);
        assert_eq!(left, 3);
        assert_eq!(f, export_setup(&sample(), None).0);
    }
    #[test]
    fn a_setup_with_more_than_a_file_may_hold_still_gives_a_file() {
        let mut db = sample();
        db.presets = vec![db.presets[0].clone(); MAX_PRESETS + 2];
        let setup = db.setups.get_mut(A).unwrap();
        setup.presets = vec![setup.presets[0].clone(); MAX_PRESETS + 1];
        setup.slots = Some([true, false].repeat(MAX_PRESETS + 3));
        setup.order = Some(vec!["Hat".into(); MAX_CONTROLS + 1]);
        db.aliases
            .insert(A.into(), ["fox"; MAX_ALIASES + 1].join(","));
        for i in 0..=MAX_MAP {
            db.renames.insert(format!("P{i}"), "x".into());
        }
        let (f, left) = export_setup(&db, None);
        let f = read_setup(&f.to_string()).unwrap().0;
        assert_eq!(left, 2 + 1 + 1 + 1 + db.renames.len() - MAX_MAP);
        assert_eq!(f.presets.len(), MAX_PRESETS);
        assert_eq!(f.avatars[A].slots.len(), MAX_PRESETS * 2);
    }

    fn valid() -> Value {
        json!({
            "format": "v2osc-setup",
            "version": 1,
            "aliases": {A: ["fox"]},
            "menus": {"Clothes": "Outfit"},
            "renames": {"Hat": "Cap"},
            "controls": [{"param": "Hat", "type": "Bool", "name": "Cap", "aliases": [],
                "links": ["Coat"], "menu": "Clothes"}],
            "presets": [{"name": "Winter", "aliases": [], "steps": [on("Hat")]}],
            "avatars": {A: {"controls": [], "presets": [], "order": ["Hat"], "slots": ["shared"]}},
        })
    }
    /// A valid file with one place changed.
    fn with(at: &str, v: Value) -> Value {
        let mut f = valid();
        let (parent, key) = at.rsplit_once('/').unwrap();
        match f.pointer_mut(at) {
            Some(old) => *old = v,
            None => f.pointer_mut(parent).unwrap()[key] = v,
        }
        f
    }
    fn without(parent: &str, key: &str) -> Value {
        let mut f = valid();
        let parent = f.pointer_mut(parent).unwrap().as_object_mut().unwrap();
        parent.remove(key).unwrap();
        f
    }
    #[test]
    fn unknown_fields_are_ignored_and_sections_are_optional() {
        let read = |f: Value| read_setup(&f.to_string()).unwrap();
        let avatar = format!("/avatars/{A}/future");
        for at in [
            "/settings",
            "/presets/0/future",
            "/presets/0/steps/0/address",
            "/controls/0/future",
            &avatar,
        ] {
            let f = with(at, json!({"wake": "x"}));
            assert_ne!(f, valid());
            assert_eq!(read(f), read(valid()), "{at}");
        }
        let mut twice = valid();
        let mut second = twice["controls"][0].clone();
        second["name"] = "Never shown".into();
        twice["controls"].as_array_mut().unwrap().push(second);
        assert_eq!(read(twice), read(valid()));
        let bare = read(json!({"format": "v2osc-setup", "version": 1}));
        assert_eq!(merge(&Profile::default(), &bare, Merge::Keep).1.changed, 0);
        // The same number to every other reader.
        assert_eq!(read(with("/version", json!(1.0))), read(valid()));
    }
    #[test]
    fn every_kind_of_bad_file_is_refused_with_a_reason() {
        let aliases = format!("/aliases/{A}");
        let avatar = format!("/avatars/{A}");
        let order = format!("{avatar}/order");
        let slots = format!("{avatar}/slots");
        let long = json!("x".repeat(501));
        let control = valid()["controls"][0].clone();
        let preset = valid()["presets"][0].clone();
        let step = |value: Value, kind: Value| {
            let step = json!({"param": "Hat", "type": kind, "value": value});
            with("/presets/0/steps/0", step)
        };
        let cases = [
            (with("/format", json!("other")), "not a V2OSC setup"),
            (without("", "version"), "no valid version"),
            (with("/version", json!("1")), "no valid version"),
            (with("/version", json!(0)), "no valid version"),
            (with("/version", json!(1.5)), "no valid version"),
            (with("/version", json!(2)), "newer V2OSC"),
            (with("/aliases", json!([])), "aliases must be an object"),
            (
                with("/aliases", json!({"avtr_../x": ["a"]})),
                "not an avatar ID",
            ),
            (
                with("/aliases", json!({"avtr_": ["a"]})),
                "not an avatar ID",
            ),
            (with(&aliases, json!("fox")), "must be a list"),
            (with(&aliases, json!(["a,b"])), "has a comma"),
            (with(&aliases, json!([" "])), "is empty"),
            (with(&aliases, json!(vec!["a"; 201])), "more than 200"),
            (with("/menus/Other", json!("x")), "menu Other"),
            (with("/menus/Clothes", json!("Other")), "menu Other"),
            (
                with("/menus/Clothes", json!(5)),
                "menus.Clothes must be text",
            ),
            (with("/renames/Hat", json!("")), "is empty"),
            (with("/renames/Hat", long.clone()), "longer than 200"),
            (
                with("/renames/constructor", json!("x")),
                "not an allowed name",
            ),
            (with("/menus/prototype", json!("x")), "not an allowed name"),
            (with("/menus/__proto__", json!("x")), "not an allowed name"),
            (with("/controls", json!({})), "controls must be a list"),
            (
                with("/controls", json!([null])),
                "controls[0] must be an object",
            ),
            (
                without("/controls/0", "param"),
                "controls[0].param must be text",
            ),
            (with("/controls/0/param", long), "longer than 500"),
            (without("/controls/0", "name"), "name must be text"),
            (
                with("/controls/0/type", json!("String")),
                "Bool, Int or Float",
            ),
            (
                with("/controls/0/voice", json!(1)),
                "voice must be true or false",
            ),
            (
                with("/controls/0/links", json!([1])),
                "links[0] must be text",
            ),
            (
                with("/controls/0/aliases", json!([{}])),
                "aliases[0] must be text",
            ),
            (
                with("/controls", json!(vec![control; 10001])),
                "more than 10000",
            ),
            (
                with("/presets/0/name", json!(" ")),
                "presets[0].name is empty",
            ),
            (with("/presets/0/steps", json!([])), "steps is empty"),
            (
                with("/presets", json!(vec![preset; 2001])),
                "more than 2000",
            ),
            (step(json!(1), json!("Bool")), "true or false"),
            (step(json!(256), json!("Int")), "0 to 255"),
            (step(json!(-1), json!("Int")), "0 to 255"),
            (step(json!(1.5), json!("Int")), "0 to 255"),
            (step(json!(1.01), json!("Float")), "0 to 1"),
            (step(json!(null), json!("Float")), "0 to 1"),
            (step(json!("1"), json!("Float")), "0 to 1"),
            (step(json!(true), json!(null)), "Bool, Int or Float"),
            (with("/avatars/x", json!({})), "not an avatar ID"),
            (with(&avatar, json!(null)), "must be an object"),
            (with(&order, json!([1])), "order[0] must be text"),
            (with(&slots, json!([true])), "own or shared"),
        ];
        for (f, reason) in cases {
            let error = read_setup(&f.to_string()).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        let deep = "[".repeat(200000);
        let nested = "{\"a\":".repeat(100000) + "1";
        for raw in ["", "{", "null", "[]", "5", &deep, &nested] {
            let error = read_setup(raw).unwrap_err();
            let known = ["not valid JSON", "not a V2OSC setup"];
            assert!(known.iter().any(|k| error.contains(k)), "{error}");
        }
        let huge = " ".repeat(MAX_FILE + 1);
        assert!(read_setup(&huge).unwrap_err().contains("too large"));
        let many = format!("[{}0]", "0,".repeat(MAX_VALUES));
        assert!(read_setup(&many).unwrap_err().contains("too large"));
        // What is inside text doesn't count.
        assert_eq!(values(r#"{"a[,\",{":["\\",1]}"#), 3);
    }
    #[test]
    fn lengths_and_spaces_are_counted_as_the_other_readers_do() {
        let name = |name: String| read_setup(&with("/presets/0/name", name.into()).to_string());
        // One character outside the basic plane has the length of two.
        assert!(name("𝄞".repeat(100)).is_ok());
        assert!(name("𝄞".repeat(101)).is_err());
        assert!(name("é".repeat(200)).is_ok());
        assert!(name("\u{feff} ".into()).is_err());
        assert!(name("\u{85}".into()).is_ok());
        let f = setup_file(json!({"aliases": {A: ["\u{feff} fox\n"]}}));
        assert_eq!(f.0.aliases[A], ["fox"]);
        // Keys are cut in the message, wherever a character ends.
        let f = with("/renames", json!({"冬".repeat(400): 1}));
        let error = read_setup(&f.to_string()).unwrap_err();
        assert!(error.contains(&format!("renames.{} must", "冬".repeat(60))));
    }

    /// What a command does while wearing an avatar: a text, None for nothing, or "ambiguous".
    /// The engine's `resolve`, with every group switched on.
    struct Hearing {
        aliases: Vec<(String, Vec<String>)>,
        view: Editor,
        /// Where each preset is among those of its kind.
        presets: Vec<(String, Preset)>,
    }
    impl Hearing {
        fn new(db: &Profile, avatar: &Avatar, avatars: &[Avatar]) -> Self {
            let view = editor(avatar, db);
            let mut at = [0, 0];
            let mut presets = view.presets.clone();
            for p in &mut presets {
                let kind = usize::from(p.global);
                let place = format!("{} {}", ["own", "shared"][kind], at[kind]);
                p.other.insert("at".into(), place.into());
                at[kind] += 1;
            }
            let presets = enabled_presets(presets).into_iter();
            let voices = avatars.iter();
            Hearing {
                aliases: voices
                    .map(|a| (a.id.clone(), library::aliases(db, &a.id)))
                    .collect(),
                view,
                presets: presets
                    .map(|p| (p.other["at"].as_str().unwrap().into(), p))
                    .collect(),
            }
        }
        fn hear(&self, cmd: &str) -> Option<String> {
            if cmd == "undo" {
                return Some("undo".into());
            }
            let mut found = Vec::new();
            for (id, said) in &self.aliases {
                let wears = |n: &String| ["wear ", "switch to "].map(|s| format!("{s}{n}"));
                if said.iter().any(|n| wears(n).iter().any(|w| w == cmd)) {
                    found.push(format!("wear {id}"));
                }
            }
            for (at, p) in &self.presets {
                if phrases::names(p).any(|n| n == cmd) {
                    found.push(format!("preset {at}"));
                }
            }
            for c in self.view.controls.iter().filter(|c| active(c)) {
                let menu = c.menu.as_deref().unwrap_or_default();
                let last = menu.rsplit('›').next().unwrap_or_default();
                let mut names = vec![normalize(&c.name)];
                names.extend(c.also.iter().map(|w| normalize(w)));
                names.push(normalize(&format!("{last} {}", c.name)));
                let kind = c.kind.unwrap();
                let now = if kind == Kind::Bool {
                    json!(false)
                } else {
                    json!(0)
                };
                let now = shown(c, Some(&now));
                let value = names
                    .iter()
                    .find_map(|n| match_control(cmd, n, kind, now.as_ref()).ok());
                if let Some(value) = value {
                    let (param, extra) = (&c.param, &c.extra);
                    found.push(format!("control|{param}|{value} {} {extra:?}", c.inverted));
                }
            }
            match found.len() {
                0 => lookup(cmd).map(|_| format!("app {cmd}")),
                1 => found.pop(),
                _ => Some("ambiguous".into()),
            }
        }
    }

    #[test]
    fn an_import_never_takes_one_of_the_apps_own_commands() {
        let words = [
            "panic",
            "Mute",
            "stop listening",
            "undo",
            "switch back",
            "stay awake off",
            "clear chatbox",
            "jump",
            "zoom fifty",
            "size 1.78",
            "size two meters",
            "say hello",
            "take a photo",
        ];
        let empty = Profile::default();
        let control = |param: &str, kind: &str, name: &str, aliases: &[&str]| json!({"param": param, "type": kind, "name": name, "aliases": aliases});
        for mode in MODES {
            for w in words {
                let f = setup_file(json!({"presets": [{"name": w, "steps": [on("Hat")]}]}));
                let (db, summary) = safely(&empty, &f, mode);
                assert_eq!((db.presets.len(), summary.reserved), (0, 1), "{w}");
                let row = json!({"name": "Fine", "aliases": [w, "good"], "steps": [on("Hat")]});
                let f = setup_file(json!({"avatars": {A: {"presets": [row]}}}));
                let (db, summary) = safely(&empty, &f, mode);
                assert_eq!(db.setups[A].presets[0].also, ["good"], "{w}");
                assert_eq!(summary.reserved, 1);
            }
            // What a control answers to depends on its type.
            let f = setup_file(json!({"controls": [
                control("Glow", "Float", "Zoom", &[]),
                control("Style", "Int", "Style", &["size", "look"]),
                control("Hat", "Bool", "Smooth camera", &[]),
                control("Coat", "Bool", "Zoom", &["smooth", "camera"]),
            ]}));
            let (db, summary) = safely(&empty, &f, mode);
            let left: Vec<_> = db.shared.iter().map(|c| (&c.param, &c.also)).collect();
            let wanted = json!([["Style", ["look"]], ["Coat", ["smooth", "camera"]]]);
            assert_eq!(json!(left), wanted);
            assert_eq!(summary.reserved, 3);
            let hearing = Hearing::new(&db, &a(), &[a(), b()]);
            assert_eq!(hearing.hear("zoom fifty").unwrap(), "app zoom fifty");
            assert_eq!(hearing.hear("size two").unwrap(), "app size two");
            // The type of a renamed control comes from the avatars that have it.
            let renames = json!({"Glow": "Size", "Hat": "Panic", "Coat": "Size"});
            let db = safely(&empty, &setup_file(json!({"renames": renames})), mode).0;
            assert_eq!(json!(db.renames), json!({"Coat": "Size"}));
            // An avatar no one has worn yet is checked too.
            let rows = json!([control("X", "Bool", "Mute", &[]), {"param": "Y", "name": "jump"}]);
            let f = setup_file(json!({"avatars": {C: {"controls": rows}}}));
            let db = safely(&empty, &f, mode).0;
            assert!(db.setups.get(C).is_none_or(|s| s.controls.is_empty()));
        }
        // Your own is yours, also when the file has it too.
        let step = json!({"param": "Hat", "value": true});
        let panic = json!({"name": "Panic", "also": ["mute"], "global": true, "steps": [step]});
        let mine: Profile = read(json!({"presets": [panic]}));
        let (db, summary) = safely(&mine, &file(&mine, None), Merge::Replace);
        assert_eq!(summary.changed + summary.reserved, 0);
        assert_eq!(db, mine);
    }
    #[test]
    fn your_phrases_keep_their_meaning() {
        let step = json!([{"param": "Hat", "value": true}]);
        let winter = json!({"name": "Winter", "also": ["snow"], "global": true, "steps": step});
        let mut mine: Profile = read(json!({"aliases": {B: "fox"}, "presets": [winter]}));
        let mut v = editor(&a(), &mine);
        v.controls[1].name = "Jacket".into();
        let mut presets = v.presets.clone();
        presets.push(read(
            json!({"name": "Dance", "also": ["boogie"], "steps": step}),
        ));
        save(&mut mine, &a(), v, presets);
        let coat = json!([on("Coat")]);
        let f = setup_file(json!({
            "aliases": {A: ["fox", "vixen"]},
            "presets": [
                {"name": "Blizzard", "aliases": ["snow", "storm"], "steps": coat},
                {"name": "Snow", "steps": coat},
                {"name": "Jacket", "steps": coat},
                {"name": "wear fox", "steps": coat},
            ],
            "avatars": {A: {
                "presets": [{"name": "Party", "aliases": ["boogie", "snow", "jacket on", "jam"],
                    "steps": coat}],
                "controls": [{"param": "VF1_Style", "type": "Int", "name": "Mode",
                    "aliases": ["dance", "jacket", "kind"]}],
            }},
        }));
        for mode in MODES {
            let (db, summary) = safely(&mine, &f, mode);
            let left: Vec<_> = db.presets.iter().map(|p| (&p.name, &p.also)).collect();
            let wanted = json!([["Winter", ["snow"]], ["Blizzard", ["storm"]]]);
            assert_eq!(json!(left), wanted, "{mode:?}");
            let style = control_of(&db, A, "Style");
            assert_eq!(style.name, "Mode");
            assert_eq!(style.also, ["kind"]);
            let avatars = [a(), b()];
            let is = Hearing::new(&db, &a(), &avatars);
            let was = Hearing::new(&mine, &a(), &avatars);
            for cmd in [
                "snow",
                "winter",
                "dance",
                "boogie",
                "jacket",
                "jacket on",
                "jacket off",
            ] {
                assert_eq!(is.hear(cmd), was.hear(cmd), "{mode:?}: {cmd}");
            }
            let fox = if mode == Merge::Keep { B } else { A };
            assert_eq!(is.hear("wear fox").unwrap(), format!("wear {fox}"));
            assert!(summary.clashing >= 7);
            assert_eq!(safely(&db, &f, mode).1.changed, 0);
        }
    }
    #[test]
    fn your_name_for_a_control_everywhere_beats_the_files_name_on_one_avatar() {
        let mine: Profile = read(json!({"renames": {"Hat": "Cap"}}));
        let f = |name: &str| {
            let row = json!({"param": "VF9_Hat", "type": "Bool", "name": name});
            setup_file(json!({"avatars": {B: {"controls": [row]}}}))
        };
        let (db, summary) = safely(&mine, &f("Topper"), Merge::Keep);
        assert_eq!(summary.counts["controls"].conflicts, 1);
        assert_eq!(editor(&b(), &db).controls[0].name, "Cap");
        let db = safely(&mine, &f("Topper"), Merge::Replace).0;
        assert_eq!(editor(&b(), &db).controls[0].name, "Topper");
        assert_eq!(safely(&mine, &f("Cap"), Merge::Keep).1.conflicts, 0);
    }
    #[test]
    fn a_file_cannot_change_what_your_own_preset_does() {
        let step = json!({"param": "Hat", "value": true});
        let winter = json!({"name": "Winter", "global": true, "steps": [step]});
        let mine: Profile = read(json!({"presets": [winter]}));
        for (key, value) in [
            ("inverted", json!(true)),
            ("links", json!(["Coat"])),
            ("removed", json!(true)),
        ] {
            let mut row = json!({"param": "Hat", "type": "Bool", "name": "Hat"});
            row[key] = value;
            let f = setup_file(json!({"avatars": {A: {"controls": [row]}}}));
            let (db, summary) = safely(&mine, &f, Merge::Keep);
            assert_eq!(editor(&a(), &db), editor(&a(), &mine), "{key}");
            assert_eq!(summary.clashing, 1);
        }
    }

    struct Random(u32);
    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
            ((u64::from(self.0) * n as u64) >> 32) as usize
        }
        fn pick<T: Clone>(&mut self, list: &[T]) -> T {
            list[self.below(list.len())].clone()
        }
        fn one_in(&mut self, n: usize) -> bool {
            self.below(n) == 0
        }
        fn many(&mut self, most: usize, mut make: impl FnMut(&mut Self) -> Value) -> Vec<Value> {
            (0..self.below(most + 1)).map(|_| make(self)).collect()
        }
        fn name(&mut self) -> Value {
            self.pick(&NAMES).into()
        }
        fn param(&mut self) -> (String, &'static str) {
            let (key, kind) = self.pick(&[
                ("Hat", "Bool"),
                ("Coat", "Bool"),
                ("Glow", "Float"),
                ("Style", "Int"),
                ("Mute", "Bool"),
                ("Coat Disabled", "Bool"),
            ]);
            (self.pick(&["", "VF1_"]).to_string() + key, kind)
        }
        fn step(&mut self) -> Value {
            let (param, kind) = self.param();
            let value = match kind {
                "Int" => json!(self.below(9)),
                "Float" => json!(self.below(9) as f64 / 9.),
                _ => json!(self.one_in(2)),
            };
            let mut step = json!({"param": param, "value": value, "int": kind == "Int"});
            if self.one_in(2) {
                step["name"] = self.name();
            }
            step
        }
        fn control(&mut self, shared: bool) -> Value {
            let (param, kind) = self.param();
            let extra: &[String] = if self.one_in(4) {
                &[self.param().0]
            } else {
                &[]
            };
            json!({"param": param, "type": kind, "name": self.name(), "shared": shared,
                "also": self.many(2, Self::name), "extra": extra, "use": !self.one_in(6),
                "auto": self.one_in(3), "removed": self.one_in(7), "inverted": self.one_in(6),
                "menu": self.pick(&["Clothes", "Other"])})
        }
        fn preset(&mut self, global: bool) -> Value {
            let mut steps = vec![self.step()];
            steps.extend(self.many(1, Self::step));
            json!({"name": self.name(), "also": self.many(2, Self::name), "global": global,
                "steps": steps})
        }
        fn profile(&mut self) -> Profile {
            let mut db = json!({"aliases": {}, "menus": {}, "renames": {}, "setups": {}});
            for _ in 0..self.below(3) {
                let said = self.many(2, Self::name);
                let said: Vec<_> = said.iter().filter_map(Value::as_str).collect();
                db["aliases"][self.pick(&[A, B])] = said.join(", ").into();
            }
            if self.one_in(3) {
                db["menus"]["Clothes"] = self.name();
            }
            for _ in 0..self.below(3) {
                db["renames"][self.pick(&["Hat", "Style", "Glow"])] = self.name();
            }
            db["shared"] = self.many(1, |r| r.control(true)).into();
            db["presets"] = self.many(2, |r| r.preset(true)).into();
            for _ in 0..self.below(3) {
                let controls = self.many(3, |r| r.control(false));
                let presets = self.many(2, |r| r.preset(false));
                let setup = json!({"controls": controls, "presets": presets});
                db["setups"][self.pick(&[A, B, C])] = setup;
            }
            read(db)
        }
    }
    const NAMES: [&str; 16] = [
        "hat",
        "Cap",
        "snow",
        "hat two",
        "Style",
        "fox",
        "wear fox",
        "mute",
        "Zoom",
        "size",
        "panic",
        "clothes",
        "Outfit Hat",
        "winter",
        "coat on",
        "undo",
    ];
    /// How many parts of the file answer to a command on this avatar.
    fn sharing(f: &Setup, id: &str, cmd: &str) -> usize {
        let none = FileAvatar::default();
        let own = f.avatars.get(id).unwrap_or(&none);
        let mut menus = vec!["Clothes", "Other"];
        menus.extend(f.menus.values().map(String::as_str));
        let is = |name: &str| normalize(name) == cmd;
        let said = |name: &str| phrases::is_said(&normalize(name), phrases::Takes::Any, cmd);
        let named = |name: &str| said(name) || menus.iter().any(|m| said(&format!("{m} {name}")));
        let presets = f.presets.iter().chain(&own.presets);
        let presets = presets.filter(|p| is(&p.name) || p.aliases.iter().any(|w| is(w)));
        let controls = f.controls.iter().chain(&own.controls);
        let controls = controls.filter(|c| named(&c.name) || c.aliases.iter().any(|w| said(w)));
        let renames = f.renames.values().filter(|n| named(n));
        let words = f.aliases.values().flatten();
        let words = words.filter(|w| is(&format!("wear {w}")));
        presets.count() + controls.count() + renames.count() + words.count()
    }
    #[test]
    fn whatever_the_file_your_phrases_survive_keep_no_import_takes_a_command_and_twice_is_once() {
        let number = |key: &str, or| std::env::var(key).map_or(or, |n| n.parse().unwrap());
        let mut r = Random(number("V2OSC_SEED", 11));
        let other = scan_of(B, "VF3_", &["Hat", "Coat Disabled", "Style:Int", "Mute"]);
        let avatars = [a(), other];
        let mut commands = HashSet::new();
        for n in NAMES.map(normalize) {
            for end in ["", " on", " off", " fifty", " two", " hat on"] {
                commands.insert(format!("{n}{end}"));
            }
            commands.insert(format!("set {n} to fifty"));
            commands.insert(format!("wear {n}"));
            commands.insert(format!("clothes {n} on"));
        }
        for _ in 0..number("V2OSC_FUZZ", 60) {
            let (mine, f) = (r.profile(), file(&r.profile(), None));
            for mode in MODES {
                let import = |db: &Profile| merge_setup(db, &f, mode, &avatars, &reserved);
                let (once, _) = import(&mine);
                let (twice, summary) = import(&once);
                let about = || format!("{mode:?} {}\n{}", json!(mine), json!(f.0));
                assert_eq!(summary.changed, 0, "{}", about());
                assert_eq!(twice, once, "{}", about());
                for avatar in &avatars {
                    let was = Hearing::new(&mine, avatar, &avatars);
                    let is = Hearing::new(&once, avatar, &avatars);
                    let auto = editor(avatar, &mine).controls.into_iter();
                    let auto: HashSet<String> = auto
                        .filter(|c| !c.shared && untouched(&from_control(c)))
                        .map(|c| c.param)
                        .collect();
                    for cmd in &commands {
                        let (old, now) = (was.hear(cmd), is.hear(cmd));
                        let why = || format!("{cmd}: {old:?} -> {now:?} {}", about());
                        let before = old.as_deref().unwrap_or_default();
                        if before.starts_with("app ") || before == "undo" {
                            assert_eq!(now, old, "{}", why());
                        }
                        if mode == Merge::Replace {
                            // Two parts of one file may still share a phrase, as they did for
                            // whoever made it.
                            let ambiguous = now.as_deref() == Some("ambiguous");
                            if ambiguous && old.is_some() && old != now {
                                assert!(sharing(&f.0, &avatar.id, cmd) > 1, "{}", why());
                            }
                            continue;
                        }
                        // The file may set up a control you never touched, but its phrase goes to
                        // nothing else.
                        let mut parts = before.split('|');
                        let free = parts.next() == Some("control")
                            && parts.next().is_some_and(|param| auto.contains(param));
                        if !free && !before.is_empty() && before != "ambiguous" {
                            assert_eq!(now, old, "{}", why());
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn damaged_files_never_panic() {
        let mut r = Random(5);
        let sample = sample();
        let base = [
            valid().to_string(),
            export_setup(&sample, None).0.to_string(),
        ];
        let bits = [
            "",
            "\"",
            "{",
            "}",
            "[",
            "]",
            ",",
            ":",
            "null",
            "1e999",
            "-0",
            "\\ud800",
            "\\u0000",
            "9",
            "\u{feff}",
            "冬",
            "x",
            "__proto__",
            "\"a\":",
            " ",
        ];
        let mut read = 0;
        for _ in 0..4000 {
            let mut text: Vec<char> = r.pick(&base).chars().collect();
            for _ in 0..=r.below(2) {
                let at = r.below(text.len() + 1);
                let end = at + r.below(3).min(text.len() - at);
                text.splice(at..end, r.pick(&bits).chars());
            }
            let text: String = text.into_iter().collect();
            if let Ok(f) = read_setup(&text) {
                read += 1;
                let (db, _) = safely(&sample, &f, r.pick(&MODES));
                assert_eq!(export_setup(&db, None).1, 0);
            }
        }
        assert!(read > 100, "{read}");
    }

    #[test]
    fn same_as_the_old_code() {
        let cases = match std::env::var("V2OSC_CASES") {
            Ok(path) => std::fs::read_to_string(path).unwrap(),
            Err(_) => include_str!("../tests/fixtures/share.json").into(),
        };
        let cases: Vec<Value> = serde_json::from_str(&cases).unwrap();
        let mut seen = [0; 3];
        for case in &cases {
            match case["kind"].as_str() {
                Some("merge") => {
                    let db: Profile = read(case["db"].clone());
                    let f = read_setup(case["file"].as_str().unwrap()).unwrap();
                    let avatars: Vec<Avatar> = read(case["avatars"].clone());
                    let mode = read(case["mode"].clone());
                    let (merged, summary) = merge_setup(&db, &f, mode, &avatars, &reserved);
                    let wanted: Profile = read(case["merged"].clone());
                    // As text, since maps are also equal in another order.
                    assert_eq!(
                        json!(merged).to_string(),
                        json!(wanted).to_string(),
                        "{case}"
                    );
                    assert_eq!(json!(summary), case["summary"], "{case}");
                    seen[0] += 1;
                }
                Some("export") => {
                    let db: Profile = read(case["db"].clone());
                    let avatar: Option<Avatar> = read(case["avatar"].clone());
                    let (f, left) = export_setup(&db, avatar.as_ref());
                    let text = serde_json::to_string_pretty(&f).unwrap();
                    assert_eq!(text, case["text"].as_str().unwrap(), "{case}");
                    assert_eq!(left, case["left"], "{case}");
                    seen[1] += 1;
                }
                Some("read") => {
                    match read_setup(case["raw"].as_str().unwrap()) {
                        Ok(f) => {
                            let mut wanted = case["file"].clone();
                            let fields = wanted.as_object_mut().expect("should be refused");
                            fields.retain(|k, _| k != "format" && k != "version");
                            assert_eq!(json!(f.0).to_string(), wanted.to_string(), "{case}");
                        }
                        Err(e) => assert_eq!(e, case["error"], "{case}"),
                    }
                    seen[2] += 1;
                }
                _ => {}
            }
        }
        assert!(seen.iter().all(|n| *n >= 10), "{seen:?}");
    }
}
