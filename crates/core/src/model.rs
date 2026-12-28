//! The shapes that are saved in profile.json and shown on the pages. web/src/lib/types mirrors
//! them. Fields this version doesn't know are kept in `other`, so saving never drops them.
//! Reading is as forgiving as the JavaScript that wrote these files was, see `lenient`.

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value};

pub type Other = Map<String, Value>;
/// Live values by OSC address, as VRChat last reported them.
pub type Values = std::collections::HashMap<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Bool,
    Int,
    Float,
}

/// One thing an avatar lets us change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub param: String,
    /// The parameter without its VRCFury tag, which stays the same after an upload.
    pub key: String,
    pub index: usize,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub address: String,
    #[serde(default)]
    pub label: String,
    #[serde(flatten)]
    pub other: Other,
}

/// Where a saved extra is on this avatar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub saved: String,
    pub param: String,
}

/// The flags a saved control doesn't mention. The editor then takes what the avatar's file says.
/// Settings from the Python app never have them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unset {
    pub main: bool,
    pub inverted: bool,
}

/// A toggle, slider or number with the names that change it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Control {
    /// Empty for one that was just added and isn't pointed at anything yet.
    #[serde(deserialize_with = "lenient::text")]
    pub param: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub key: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::index"
    )]
    pub index: Option<usize>,
    #[serde(
        rename = "type",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::kind"
    )]
    pub kind: Option<Kind>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub address: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub label: Option<String>,
    #[serde(deserialize_with = "lenient::text")]
    pub name: String,
    #[serde(deserialize_with = "lenient::texts")]
    pub also: Vec<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub menu: Option<String>,
    /// The menu's own name, before it was renamed.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub menu_was: Option<String>,
    /// `Some(false)` when voice may not use it.
    #[serde(
        rename = "use",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::only_flag"
    )]
    pub voice: Option<bool>,
    #[serde(deserialize_with = "lenient::flag")]
    pub main: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub inverted: bool,
    /// Added by the user, rather than found in the avatar's menus.
    #[serde(deserialize_with = "lenient::flag")]
    pub custom: bool,
    /// Its settings apply on every avatar that has it.
    #[serde(deserialize_with = "lenient::flag")]
    pub shared: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub removed: bool,
    /// The name follows the avatar's file. Unknown in profiles from before this was kept.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_flag"
    )]
    pub auto: Option<bool>,
    #[serde(deserialize_with = "lenient::flag")]
    pub chosen: bool,
    /// The parameter that an entry for all avatars was saved with, when this row comes from one.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub source: Option<String>,
    /// The user's own control that was then set for all avatars, under `source`. Deleting it there
    /// deletes this one too.
    #[serde(
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "lenient::flag"
    )]
    pub home: bool,
    /// Other parameters that change along with it, as saved.
    #[serde(deserialize_with = "lenient::texts")]
    pub extra: Vec<String>,
    #[serde(deserialize_with = "lenient::rows")]
    pub more: Vec<Moved>,
    /// Set when reading, so saving leaves the same flags out again.
    #[serde(skip)]
    pub unset: Unset,
    #[serde(flatten)]
    pub other: Other,
}
impl<'de> Deserialize<'de> for Control {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut row = Map::deserialize(from)?;
        let unset = Unset {
            main: !row.contains_key("main"),
            inverted: !row.contains_key("inverted"),
        };
        // A type nobody knows fits no parameter, which is not the same as having none. It stays in
        // `other`, where `editor` and the next save find it.
        let odd = row
            .get("type")
            .is_some_and(|v| lenient::truthy(v) && Kind::deserialize(v).is_err());
        let odd = if odd { row.shift_remove("type") } else { None };
        let mut control =
            Control::deserialize(Value::Object(row)).map_err(serde::de::Error::custom)?;
        control.unset = unset;
        if let Some(kind) = odd {
            control.other.insert("type".into(), kind);
        }
        Ok(control)
    }
}
impl Serialize for Control {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let main = self.unset.main && !self.main;
        let inverted = self.unset.inverted && !self.inverted;
        if !main && !inverted {
            return Control::serialize(self, to);
        }
        let row = Control::serialize(self, serde_json::value::Serializer)
            .map_err(serde::ser::Error::custom)?;
        let mut map = to.serialize_map(None)?;
        for (key, value) in row.as_object().into_iter().flatten() {
            if !(main && key == "main" || inverted && key == "inverted") {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    #[serde(deserialize_with = "lenient::text")]
    pub param: String,
    /// A bool, or a number from 0 to 1 for a slider and 0 to 255 for an Int.
    pub value: Value,
    #[serde(
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "lenient::flag"
    )]
    pub int: bool,
    /// The control's name, to find it on other avatars.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub name: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub source: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    #[serde(deserialize_with = "lenient::text")]
    pub name: String,
    #[serde(deserialize_with = "lenient::texts")]
    pub also: Vec<String>,
    #[serde(deserialize_with = "lenient::rows")]
    pub steps: Vec<Step>,
    /// Used on every avatar.
    #[serde(deserialize_with = "lenient::flag")]
    pub global: bool,
    /// Steps for things this avatar doesn't have.
    #[serde(deserialize_with = "lenient::rows")]
    pub elsewhere: Vec<Step>,
    #[serde(flatten)]
    pub other: Other,
}

/// An avatar as it is read from VRChat's OSC files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Avatar {
    pub id: String,
    pub name: String,
    pub params: Vec<Parameter>,
    pub controls: Vec<Control>,
}

/// An avatar with the user's names and presets applied.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Editor {
    pub id: String,
    pub name: String,
    pub params: Vec<Parameter>,
    pub controls: Vec<Control>,
    pub presets: Vec<Preset>,
}

/// A row as the page opened with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    #[serde(deserialize_with = "lenient::text")]
    pub param: String,
    #[serde(deserialize_with = "lenient::text")]
    pub name: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub source: Option<String>,
}

/// What a save has to know besides the rows themselves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveActions {
    #[serde(deserialize_with = "lenient::flag")]
    pub dragged: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub presets_dragged: bool,
    /// Shared controls that were deleted, which go from every avatar.
    #[serde(deserialize_with = "lenient::texts")]
    pub deleted: Vec<String>,
    /// The rows the page opened with, to tell what the user changed from what changed since. None
    /// when that is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Vec<Shown>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AvatarSetup {
    #[serde(deserialize_with = "lenient::rows")]
    pub controls: Vec<Control>,
    #[serde(deserialize_with = "lenient::rows")]
    pub presets: Vec<Preset>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::order"
    )]
    pub order: Option<Vec<String>>,
    /// For each preset in order, whether it is a global one.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::slots"
    )]
    pub slots: Option<Vec<bool>>,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoRule {
    #[serde(deserialize_with = "lenient::text")]
    pub start: String,
    #[serde(deserialize_with = "lenient::text")]
    pub end: String,
    /// Put back what the start preset changed, instead of running another.
    #[serde(deserialize_with = "lenient::flag")]
    pub restore: bool,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatRow {
    #[serde(deserialize_with = "lenient::text")]
    pub say: String,
    #[serde(deserialize_with = "lenient::text")]
    pub text: String,
    #[serde(flatten)]
    pub other: Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Announce {
    #[serde(deserialize_with = "lenient::flag")]
    pub on: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub hide: bool,
    #[serde(deserialize_with = "lenient::text")]
    pub nickname: String,
    #[serde(flatten)]
    pub other: Other,
}

/// Defaults are the "defaults" of data/game-data.json, see `actions::data`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    #[serde(deserialize_with = "lenient::groups")]
    pub groups: IndexMap<String, bool>,
    #[serde(deserialize_with = "lenient::rows")]
    pub chat: Vec<ChatRow>,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound: bool,
    #[serde(deserialize_with = "lenient::auto")]
    pub auto: IndexMap<String, AutoRule>,
    #[serde(deserialize_with = "lenient::or_default")]
    pub announce: Announce,
    #[serde(
        deserialize_with = "lenient::height",
        serialize_with = "lenient::maybe_number"
    )]
    pub height: Option<f64>,
    #[serde(flatten)]
    pub other: Other,
}
impl Default for GameSettings {
    fn default() -> Self {
        let groups = [
            ("camera", true),
            ("chat", true),
            ("size", true),
            ("mute", true),
            ("safe", true),
            ("moves", false),
        ];
        GameSettings {
            groups: groups.map(|(key, on)| (key.into(), on)).into(),
            chat: Vec::new(),
            sound: true,
            auto: ["afk", "sit", "mute"]
                .map(|key| (key.into(), AutoRule::default()))
                .into(),
            announce: Announce::default(),
            height: None,
            other: Other::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The wake word before each command.
    #[default]
    Each,
    /// Awake for a while after the wake word.
    Stay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "lenient::wake")]
    pub wake: String,
    #[serde(deserialize_with = "lenient::or_default")]
    pub mode: Mode,
    #[serde(deserialize_with = "lenient::text")]
    pub mic: String,
    #[serde(deserialize_with = "lenient::text")]
    pub speaker: String,
    #[serde(deserialize_with = "lenient::text")]
    pub theme: String,
    #[serde(deserialize_with = "lenient::text")]
    pub size: String,
    #[serde(deserialize_with = "lenient::text")]
    pub sort: String,
    #[serde(
        deserialize_with = "lenient::widths",
        serialize_with = "lenient::write_widths"
    )]
    pub widths: IndexMap<String, f64>,
    /// Seconds to stay awake.
    #[serde(deserialize_with = "lenient::wait", serialize_with = "lenient::number")]
    pub wait: f64,
    #[serde(deserialize_with = "lenient::flag")]
    pub forever: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub stay_commands: bool,
    #[serde(
        deserialize_with = "lenient::volume",
        serialize_with = "lenient::number"
    )]
    pub volume: f64,
    #[serde(deserialize_with = "lenient::flag")]
    pub whisper: bool,
    #[serde(deserialize_with = "lenient::granted")]
    pub remote: bool,
    #[serde(rename = "retryRemote", deserialize_with = "lenient::granted")]
    pub retry_remote: bool,
    #[serde(deserialize_with = "lenient::granted")]
    pub feedback: bool,
    /// Kept, so the next start listens or stays paused as you left it.
    #[serde(deserialize_with = "lenient::flag")]
    pub listening: bool,
    #[serde(deserialize_with = "lenient::granted")]
    pub fix_files: bool,
    #[serde(deserialize_with = "lenient::granted")]
    pub use_vrcx: bool,
    #[serde(deserialize_with = "lenient::granted")]
    pub use_vrcxd: bool,
    #[serde(deserialize_with = "lenient::text")]
    pub vrcx_path: String,
    #[serde(rename = "vrcxdOrigin", deserialize_with = "lenient::text")]
    pub vrcxd_origin: String,
    #[serde(rename = "sttOrigin", deserialize_with = "lenient::maybe_text")]
    pub stt_origin: Option<String>,
    #[serde(rename = "ttsOrigin", deserialize_with = "lenient::maybe_text")]
    pub tts_origin: Option<String>,
    #[serde(deserialize_with = "lenient::flag")]
    pub skip_welcome: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound_heard: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound_asleep: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound_done: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound_failed: bool,
    #[serde(deserialize_with = "lenient::flag")]
    pub sound_error: bool,
    #[serde(flatten)]
    pub other: Other,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            wake: "computer".into(),
            mode: Mode::Each,
            mic: String::new(),
            speaker: String::new(),
            theme: "midnight".into(),
            size: String::new(),
            sort: String::new(),
            widths: IndexMap::new(),
            wait: 10.,
            forever: false,
            stay_commands: true,
            volume: 50.,
            whisper: false,
            remote: false,
            retry_remote: false,
            feedback: false,
            listening: false,
            fix_files: false,
            use_vrcx: false,
            use_vrcxd: false,
            vrcx_path: String::new(),
            vrcxd_origin: String::new(),
            stt_origin: None,
            tts_origin: None,
            skip_welcome: false,
            sound_heard: false,
            sound_asleep: false,
            sound_done: false,
            sound_failed: false,
            sound_error: false,
            other: Other::new(),
        }
    }
}

/// Everything that is saved, in profile.json.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Voice names by avatar, comma separated.
    #[serde(deserialize_with = "lenient::names")]
    pub aliases: IndexMap<String, String>,
    /// New names by the menu's own name. "" is the original again.
    #[serde(deserialize_with = "lenient::names")]
    pub menus: IndexMap<String, String>,
    /// Names that follow a parameter to other avatars.
    #[serde(deserialize_with = "lenient::names")]
    pub renames: IndexMap<String, String>,
    #[serde(deserialize_with = "lenient::rows")]
    pub shared: Vec<Control>,
    #[serde(deserialize_with = "lenient::rows")]
    pub presets: Vec<Preset>,
    #[serde(deserialize_with = "lenient::map")]
    pub setups: IndexMap<String, AvatarSetup>,
    #[serde(deserialize_with = "lenient::or_default")]
    pub game: GameSettings,
    #[serde(deserialize_with = "lenient::or_default")]
    pub settings: Settings,
    /// The avatar worn before this one, for "switch back".
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub previous: Option<String>,
    #[serde(
        rename = "importedFrom",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::maybe_text"
    )]
    pub imported_from: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

pub(crate) use lenient::{plain, truthy};

/// How saved values are read. Every version so far kept whatever its pages held, and JavaScript took
/// a missing list, a null or a 1.0 as it came. A profile that loaded there has to load here, and one
/// odd entry may cost that entry at most, never the whole profile.
mod lenient {
    use super::*;
    use serde::de::DeserializeOwned;

    /// What JavaScript takes for true.
    pub fn truthy(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.),
            Value::String(s) => !s.is_empty(),
            Value::Array(_) | Value::Object(_) => true,
        }
    }
    fn string(value: Value) -> Option<String> {
        match value {
            Value::String(s) => Some(s),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    fn float(value: &Value) -> Option<f64> {
        match value {
            Value::String(s) => s.trim().parse().ok(),
            _ => value.as_f64(),
        }
        .filter(|n: &f64| n.is_finite())
    }
    fn list(value: Value) -> Option<Vec<Value>> {
        match value {
            Value::Array(list) => Some(list),
            _ => None,
        }
    }
    fn table(value: Value) -> Option<Map<String, Value>> {
        match value {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }
    fn row<T: DeserializeOwned>(value: Value) -> Option<T> {
        value.is_object().then(|| T::deserialize(value).ok())?
    }

    pub fn text<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
        Ok(maybe_text(from)?.unwrap_or_default())
    }
    pub fn maybe_text<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
        Value::deserialize(from).map(string)
    }
    pub fn wake<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
        Ok(maybe_text(from)?.unwrap_or_else(|| Settings::default().wake))
    }
    pub fn flag<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
        Value::deserialize(from).map(|v| truthy(&v))
    }
    pub fn maybe_flag<'de, D: Deserializer<'de>>(from: D) -> Result<Option<bool>, D::Error> {
        Value::deserialize(from).map(|v| (!v.is_null()).then(|| truthy(&v)))
    }
    /// For a flag where only true and false themselves count.
    pub fn only_flag<'de, D: Deserializer<'de>>(from: D) -> Result<Option<bool>, D::Error> {
        Value::deserialize(from).map(|v| v.as_bool())
    }
    /// A permission, which nothing but true gives.
    pub fn granted<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
        Value::deserialize(from).map(|v| v == true)
    }
    pub fn index<'de, D: Deserializer<'de>>(from: D) -> Result<Option<usize>, D::Error> {
        let whole = |n: &f64| n.fract() == 0. && (0. ..=f64::from(u32::MAX)).contains(n);
        Value::deserialize(from).map(|v| float(&v).filter(whole).map(|n| n as usize))
    }
    pub fn kind<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Kind>, D::Error> {
        Value::deserialize(from).map(|v| Kind::deserialize(v).ok())
    }
    pub fn texts<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
        Ok(order(from)?.unwrap_or_default())
    }
    pub fn order<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<String>>, D::Error> {
        let found = list(Value::deserialize(from)?);
        Ok(found.map(|list| list.into_iter().filter_map(string).collect()))
    }
    pub fn slots<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<bool>>, D::Error> {
        let found = list(Value::deserialize(from)?);
        Ok(found.map(|list| list.iter().map(truthy).collect()))
    }
    pub fn rows<'de, D: Deserializer<'de>, T: DeserializeOwned>(
        from: D,
    ) -> Result<Vec<T>, D::Error> {
        let found = list(Value::deserialize(from)?).unwrap_or_default();
        Ok(found.into_iter().filter_map(row).collect())
    }
    pub fn map<'de, D: Deserializer<'de>, T: DeserializeOwned>(
        from: D,
    ) -> Result<IndexMap<String, T>, D::Error> {
        let found = table(Value::deserialize(from)?).unwrap_or_default();
        let rows = found.into_iter();
        Ok(rows.filter_map(|(k, v)| Some((k, row(v)?))).collect())
    }
    pub fn names<'de, D: Deserializer<'de>>(from: D) -> Result<IndexMap<String, String>, D::Error> {
        let found = table(Value::deserialize(from)?).unwrap_or_default();
        let names = found.into_iter();
        Ok(names.filter_map(|(k, v)| Some((k, string(v)?))).collect())
    }
    pub fn or_default<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
        from: D,
    ) -> Result<T, D::Error> {
        Value::deserialize(from).map(|v| T::deserialize(v).unwrap_or_default())
    }
    pub fn groups<'de, D: Deserializer<'de>>(from: D) -> Result<IndexMap<String, bool>, D::Error> {
        Ok(match table(Value::deserialize(from)?) {
            Some(found) => found.into_iter().map(|(k, v)| (k, truthy(&v))).collect(),
            None => GameSettings::default().groups,
        })
    }
    pub fn auto<'de, D: Deserializer<'de>>(
        from: D,
    ) -> Result<IndexMap<String, AutoRule>, D::Error> {
        Ok(match table(Value::deserialize(from)?) {
            Some(found) => found
                .into_iter()
                .map(|(k, v)| (k, row(v).unwrap_or_default()))
                .collect(),
            None => GameSettings::default().auto,
        })
    }
    pub fn height<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
        Value::deserialize(from).map(|v| float(&v))
    }
    pub fn wait<'de, D: Deserializer<'de>>(from: D) -> Result<f64, D::Error> {
        Ok(height(from)?.unwrap_or_else(|| Settings::default().wait))
    }
    pub fn volume<'de, D: Deserializer<'de>>(from: D) -> Result<f64, D::Error> {
        Ok(height(from)?.unwrap_or_else(|| Settings::default().volume))
    }
    pub fn widths<'de, D: Deserializer<'de>>(from: D) -> Result<IndexMap<String, f64>, D::Error> {
        let found = table(Value::deserialize(from)?).unwrap_or_default();
        let widths = found.iter();
        Ok(widths
            .filter_map(|(k, v)| Some((k.clone(), float(v)?)))
            .collect())
    }

    /// 10 rather than 10.0, as JavaScript writes it.
    pub fn plain(n: f64) -> Value {
        if n.fract() == 0. && n.abs() < 9e15 {
            Value::from(n as i64)
        } else {
            Value::from(n)
        }
    }
    pub fn number<S: Serializer>(n: &f64, to: S) -> Result<S::Ok, S::Error> {
        plain(*n).serialize(to)
    }
    pub fn maybe_number<S: Serializer>(n: &Option<f64>, to: S) -> Result<S::Ok, S::Error> {
        n.map(plain).serialize(to)
    }
    pub fn write_widths<S: Serializer>(
        widths: &IndexMap<String, f64>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        to.collect_map(widths.iter().map(|(k, n)| (k, plain(*n))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load(value: &Value) -> Profile {
        serde_json::from_str(&value.to_string()).unwrap()
    }
    /// As the old app wrote it, with something in every field.
    fn full() -> Value {
        let step = json!({"param": "VF1_Hat", "value": true, "int": true, "name": "Hat", "source": "Hat", "future": 1});
        let control = json!({
            "param": "VF1_Hat", "key": "Hat", "index": 3, "type": "Bool",
            "address": "/avatar/parameters/VF1_Hat", "label": "Clothes › Hat", "name": "Cap",
            "also": ["beanie"], "menu": "Outfit", "menu_was": "Clothes", "use": false, "main": true,
            "inverted": true, "custom": true, "shared": true, "removed": true, "auto": false,
            "chosen": true, "source": "VF2_Hat", "extra": ["Coat"],
            "more": [{"saved": "Coat", "param": "VF1_Coat"}], "future": {"a": [null]}
        });
        let preset = json!({
            "name": "Winter", "also": ["snow"], "steps": [step], "global": true,
            "elsewhere": [step], "shown": {"x": 1}
        });
        let mut settings = serde_json::to_value(Settings {
            wait: 12.5,
            volume: 35.,
            mode: Mode::Stay,
            widths: [("editLeft".to_owned(), 210.)].into(),
            stt_origin: Some("http://stt".into()),
            ..Settings::default()
        })
        .unwrap();
        settings["ttsOrigin"] = json!("http://tts");
        settings["future"] = json!("x");
        json!({
            "aliases": {"avtr_a": "Fox, red fox", "avtr_b": ""},
            "menus": {"Clothes": "Outfit", "Gone": ""},
            "renames": {"Hat": "Cap"},
            "shared": [control],
            "presets": [preset],
            "setups": {"avtr_a": {
                "controls": [control], "presets": [preset], "order": ["VF1_Hat"],
                "slots": [true, false], "future": 1
            }},
            "game": {
                "groups": {"camera": false, "chat": true},
                "chat": [{"say": "hi", "text": "Hello", "future": 1}],
                "sound": false,
                "auto": {"afk": {"start": "Winter", "end": "", "restore": true, "future": 1}},
                "announce": {"on": true, "hide": true, "nickname": "Bot", "future": 1},
                "height": 1.5, "future": 1
            },
            "settings": settings,
            "previous": "avtr_b",
            "importedFrom": "C:/x",
            "future": {"a": 1}
        })
    }
    /// Every place in the value, as the steps to it.
    fn places(value: &Value, at: &str, out: &mut Vec<String>) {
        let mut child = |key: &str, v: &Value| {
            let here = format!("{at}/{key}");
            places(v, &here, out);
            out.push(here);
        };
        match value {
            Value::Object(map) => map.iter().for_each(|(k, v)| child(k, v)),
            Value::Array(list) => {
                let list = list.iter().enumerate();
                list.for_each(|(i, v)| child(&i.to_string(), v));
            }
            _ => {}
        }
    }

    #[test]
    fn a_full_profile_comes_back_as_it_was() {
        let full = full();
        assert_eq!(serde_json::to_value(load(&full)).unwrap(), full);
    }
    #[test]
    fn an_empty_profile_has_the_defaults() {
        let db = load(&json!({}));
        assert_eq!(db, Profile::default());
        let data: Value = serde_json::from_str(include_str!("../data/game-data.json")).unwrap();
        assert_eq!(serde_json::to_value(&db.game).unwrap(), data["defaults"]);
        assert_eq!(db.settings.wake, "computer");
        assert!(serde_json::from_str::<Profile>("[]").is_err());
    }
    /// Whatever stands in one place, everything beside it is still there, and what was read is
    /// written and read the same from then on.
    #[test]
    fn one_odd_entry_never_costs_the_profile() {
        let full = full();
        let mut all = vec![];
        places(&full, "", &mut all);
        assert!(all.len() > 100);
        let odd = [
            json!(null),
            json!(true),
            json!(false),
            json!(1),
            json!(1.0),
            json!(-2.5),
            json!(1e300),
            json!(""),
            json!("x"),
            json!([]),
            json!([null, 1, "x", {}, []]),
            json!({}),
            json!({"x": null, "y": 1, "z": []}),
        ];
        for place in &all {
            for value in &odd {
                let mut profile = full.clone();
                *profile.pointer_mut(place).unwrap() = value.clone();
                let db = load(&profile);
                let saved = serde_json::to_value(&db).unwrap();
                assert_eq!(load(&saved), db, "{place} {value}");
                let top = place.split('/').nth(1).unwrap();
                for (key, was) in full.as_object().unwrap() {
                    if key != top {
                        assert_eq!(&saved[key], was, "{place} {value}");
                    }
                }
            }
        }
    }
    #[test]
    fn a_missing_field_never_costs_the_profile() {
        let full = full();
        let mut all = vec![];
        places(&full, "", &mut all);
        for place in &all {
            let (parent, key) = place.rsplit_once('/').unwrap();
            let mut profile = full.clone();
            let Some(map) = profile.pointer_mut(parent).unwrap().as_object_mut() else {
                continue;
            };
            map.shift_remove(key);
            let db = load(&profile);
            assert_eq!(load(&serde_json::to_value(&db).unwrap()), db, "{place}");
        }
    }
    #[test]
    fn odd_values_mean_what_they_meant_to_javascript() {
        let db = load(&json!({
            "aliases": {"a": null, "b": 5, "c": "x"},
            "setups": {"a": null, "b": {
                "controls": [null, 5, {"param": "Hat", "index": 1.0, "type": "Text", "also": null,
                    "extra": null, "use": null, "removed": 1, "auto": null}],
                "presets": [{"name": "A", "steps": [{"param": "Hat", "value": 1.0, "name": null, "int": 1.0}, null]}],
                "order": null, "slots": [1, 0, null]
            }},
            "game": null,
            "settings": {"wait": 10.0, "volume": 50, "mode": "odd", "widths": {"a": 200.0, "b": null},
                "use_vrcx": 1, "whisper": 1, "wake": null},
            "previous": null
        }));
        assert_eq!(db.aliases.keys().collect::<Vec<_>>(), ["b", "c"]);
        let setup = &db.setups["b"];
        assert_eq!((db.setups.len(), setup.controls.len()), (1, 1));
        let c = &setup.controls[0];
        assert_eq!(
            (c.index, c.kind, c.voice, c.auto, c.removed),
            (Some(1), None, None, None, true)
        );
        assert_eq!(serde_json::to_value(c).unwrap()["type"], "Text");
        assert!(setup.presets[0].steps.len() == 1 && setup.presets[0].steps[0].int);
        assert_eq!(
            (&setup.order, &setup.slots),
            (&None, &Some(vec![true, false, false]))
        );
        assert_eq!(db.game, GameSettings::default());
        assert_eq!((db.settings.wait, db.settings.mode), (10., Mode::Each));
        assert_eq!(db.settings.wake, "computer");
        // Nothing but true allows something.
        assert!(db.settings.whisper && !db.settings.use_vrcx);
        // 10 and not 10.0, as before.
        let saved = serde_json::to_string(&db.settings).unwrap();
        assert!(saved.contains(r#""wait":10,"#) && saved.contains(r#""widths":{"a":200}"#));
    }
}
