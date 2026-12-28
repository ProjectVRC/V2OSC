//! VRChat's own commands: camera, size, mute, chatbox and the rest.

use crate::{
    Result,
    model::{Editor, GameSettings, Profile, Values},
    text::{normalize, words},
};
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

const ICON: &str = "🤖";
const HIDDEN_LINE: &str = "Consider it done.";
const HEIGHT: &str = "/avatar/eyeheight";
const ZOOM: &str = "/usercamera/Zoom";

/// data/game-data.json, read once.
pub fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../data/game-data.json")).unwrap())
}

/// The same file with types.
#[derive(Clone, Debug, Deserialize)]
pub struct GameData {
    /// Action, argument, group and the phrases for it. Pages show the first phrase.
    pub commands: Vec<(String, Value, String, Vec<String>)>,
    /// Key, title and whether it is on at first.
    pub groups: Vec<(String, String, bool)>,
    /// Key, VRChat's parameter, and what starts and ends it in words.
    pub triggers: Vec<(String, String, String, String)>,
    /// Address and title.
    pub buttons: HashMap<String, (String, String)>,
    pub defaults: GameSettings,
}
pub fn game_data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::deserialize(data()).unwrap())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub action: String,
    pub arg: Value,
    pub group: String,
}

/// Whole numbers without a decimal point, as JavaScript wrote them.
fn number(n: f64) -> Value {
    if n.fract() == 0. && n.abs() < 1e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

fn phrases() -> &'static HashMap<String, Command> {
    static PHRASES: OnceLock<HashMap<String, Command>> = OnceLock::new();
    PHRASES.get_or_init(|| {
        let mut all = HashMap::new();
        let mut add = |phrase: String, action: &str, arg: Value, group: &str| {
            let (action, group) = (action.into(), group.into());
            all.insert(phrase, Command { action, arg, group });
        };
        for (action, arg, group, phrases) in &game_data().commands {
            for phrase in phrases {
                add(phrase.clone(), action, arg.clone(), group);
            }
        }
        add("clear chatbox".into(), "clear", Value::Null, "chat");
        for n in 20..=100 {
            add(format!("zoom {}", words(n)), "zoom", json!(n), "camera");
        }
        let mut size = |said: String, meters: f64| {
            add(format!("size {said}"), "size", number(meters), "size");
        };
        size("half a".into(), 0.5);
        for n in 1..=100 {
            size(words(n), n.into());
        }
        for n in 0..=9 {
            let whole = f64::from(n);
            if n > 0 {
                size(format!("{} and a half", words(n)), whole + 0.5);
            }
            for k in 1..100 {
                let part = f64::from(k) / 100.;
                let mut digits = words(k / 10);
                if k % 10 > 0 {
                    digits = format!("{digits} {}", words(k % 10));
                }
                size(format!("{} point {digits}", words(n)), whole + part);
                if n == 0 {
                    size(format!("point {digits}"), part);
                } else {
                    let oh = if k < 10 { "oh " } else { "" };
                    size(format!("{} {oh}{}", words(n), words(k)), whole + part);
                }
            }
        }
        all
    })
}

/// The command a phrase stands for, whether or not its group is on.
pub fn lookup(phrase: &str) -> Option<Command> {
    let short = if phrase.starts_with("size ") {
        phrase
            .strip_suffix(" meters")
            .or_else(|| phrase.strip_suffix(" meter"))
    } else {
        None
    };
    phrases().get(short.unwrap_or(phrase)).cloned()
}

/// One message to VRChat and how to take it back.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub address: String,
    pub value: Value,
    pub sound: bool,
    /// The value that undoes it, or None when it can't be undone.
    pub before: Option<Value>,
    pub title: String,
}
/// `normal` is the height before the first change on this avatar. It is filled in when needed and
/// the caller clears it when the avatar changes.
pub fn plan(
    action: &str,
    arg: &Value,
    title: &str,
    db: &Profile,
    values: &Values,
    normal: &mut Option<f64>,
) -> Result<Plan> {
    let unknown = || "Unknown action".to_string();
    let known = |address: &str| values.get(address).filter(|v| !v.is_null()).cloned();
    let mut sound = false;
    let (address, value, before) = match action {
        "photo" => ("/usercamera/Capture".into(), arg.clone(), None),
        "timed" => ("/usercamera/CaptureDelayed".into(), arg.clone(), None),
        "close" => ("/usercamera/Mode".into(), json!(0), None),
        "button" => {
            let button = arg.as_str().and_then(|key| game_data().buttons.get(key));
            (button.ok_or_else(unknown)?.0.clone(), arg.clone(), None)
        }
        "switch" => {
            let name = arg.get(0).and_then(Value::as_str).ok_or_else(unknown)?;
            let on = arg.get(1).ok_or_else(unknown)?.clone();
            let address = format!("/usercamera/{name}");
            let before = known(&address);
            (address, on, before)
        }
        "zoom" | "zoom_by" => {
            let by = arg.as_f64().ok_or("Number required")?;
            let before = known(ZOOM);
            let now = before.as_ref().and_then(Value::as_f64).unwrap_or(45.);
            let zoom = if action == "zoom" { by } else { now + by };
            (ZOOM.into(), number(zoom.clamp(20., 150.)), before)
        }
        "grow" | "normal" | "size" => {
            let now = live(values).height;
            if normal.is_none() {
                *normal = now;
            }
            let meters = match action {
                "grow" => now.zip(arg.as_f64()).map(|(now, by)| now * by),
                "normal" => db.game.height.or(*normal),
                _ => arg.as_f64(),
            }
            .filter(|m| *m != 0. && !m.is_nan())
            .ok_or("Height unknown. Save a default first.")?;
            let before = now.and(known(HEIGHT));
            (HEIGHT.into(), number(meters.clamp(0.1, 100.)), before)
        }
        "mute" => {
            let muted = live(values).states.get("MuteSelf").copied();
            if muted.is_some() && muted == arg.as_bool() {
                let state = if muted == Some(true) {
                    "Already muted"
                } else {
                    "Already unmuted"
                };
                return Err(state.into());
            }
            ("/input/Voice".into(), arg.clone(), muted.map(Value::Bool))
        }
        "chat" => {
            sound = truthy(arg) && db.game.sound;
            ("/chatbox/input".into(), arg.clone(), Some(json!("")))
        }
        "clear" => ("/chatbox/input".into(), json!(""), None),
        _ => return Err(unknown()),
    };
    Ok(Plan {
        address,
        value,
        sound,
        before,
        title: title.into(),
    })
}
/// The chatbox line that says what a voice command did, or None when announcing is off.
pub fn announcement(db: &Profile, result: &str) -> Option<String> {
    let announce = &db.game.announce;
    let who = if announce.nickname.is_empty() {
        &db.settings.wake
    } else {
        &announce.nickname
    };
    let what = if announce.hide { HIDDEN_LINE } else { result };
    announce.on.then(|| format!("{ICON} {who} >> {what}"))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LiveState {
    pub states: IndexMap<String, bool>,
    pub height: Option<f64>,
    pub scaling: bool,
}
/// VRChat reports a state as a bool or a number.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}
pub fn live(values: &Values) -> LiveState {
    let states = game_data().triggers.iter().filter_map(|(_, state, ..)| {
        let value = values.get(&format!("/avatar/parameters/{state}"))?;
        (!value.is_null()).then(|| (state.clone(), truthy(value)))
    });
    LiveState {
        states: states.collect(),
        height: values
            .get(HEIGHT)
            .and_then(Value::as_f64)
            .filter(|h| *h != 0.),
        scaling: values.get("/avatar/eyeheightscalingallowed") != Some(&Value::Bool(false)),
    }
}
/// What the VRChat, Chatbox and Automatic pages show: `GamePage` in web/src/lib/types/snapshot.ts.
/// `taken` holds the normalized names of the worn avatar's own toggles and presets.
pub fn page(
    view: &Editor,
    db: &Profile,
    values: &Values,
    wearing: bool,
    taken: &HashSet<String>,
) -> Value {
    let (data, game) = (game_data(), &db.game);
    let groups = data.groups.iter().map(|(key, title, _)| {
        let commands = data.commands.iter().filter(|c| c.2 == *key);
        let commands = commands
            .filter_map(|c| c.3.first())
            .map(|say| json!({"say": say, "taken": taken.contains(say)}));
        json!({
            "key": key,
            "title": title,
            "on": game.groups.get(key).copied().unwrap_or(false),
            "commands": commands.collect::<Vec<_>>(),
        })
    });
    let said = game.chat.iter().map(|row| {
        let say = if row.say.is_empty() {
            &row.text
        } else {
            &row.say
        };
        format!("say {}", normalize(say))
    });
    let said: Vec<String> = said.collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for say in &said {
        *count.entry(say).or_default() += 1;
    }
    let chat = game.chat.iter().zip(&said).map(|(row, say)| {
        let problem = if row.text.is_empty() {
            "Enter both a phrase and message"
        } else if taken.contains(say) || lookup(say).is_some() {
            "Phrase already in use"
        } else if count[say.as_str()] > 1 {
            "Duplicate phrase"
        } else {
            ""
        };
        let mut shown = json!(row);
        shown["problem"] = json!(problem);
        shown
    });
    let auto = data.triggers.iter().map(|(key, state, starts, ends)| {
        let rule = game.auto.get(key).cloned().unwrap_or_default();
        json!({
            "key": key,
            "state": state,
            "starts": starts,
            "ends": ends,
            "start": rule.start,
            "end": rule.end,
            "restore": rule.restore,
        })
    });
    let everywhere = db.setups.values().flat_map(|setup| &setup.presets);
    let presets: IndexSet<&str> = db
        .presets
        .iter()
        .chain(everywhere)
        .map(|p| p.name.as_str())
        .collect();
    json!({
        "groups": groups.collect::<Vec<_>>(),
        "chat": chat.collect::<Vec<_>>(),
        "sound": game.sound,
        "height": game.height,
        "announce": {
            "on": game.announce.on,
            "hide": game.announce.hide,
            "nickname": game.announce.nickname,
            "icon": ICON,
            "hidden_line": HIDDEN_LINE,
        },
        "auto": auto.collect::<Vec<_>>(),
        "live": live(values),
        "wearing": wearing,
        "here": view.presets.iter().map(|p| &p.name).collect::<Vec<_>>(),
        "presets": presets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChatRow, Preset, Settings};

    #[derive(Deserialize)]
    struct Fixture {
        phrases: HashMap<String, (String, Value, String)>,
        misses: Vec<String>,
        plans: Vec<Session>,
        pages: Vec<Page>,
    }
    #[derive(Deserialize)]
    struct Session {
        game: GameSettings,
        wake: String,
        steps: Vec<Step>,
        announcement: Option<String>,
    }
    #[derive(Deserialize)]
    struct Step {
        reset: bool,
        values: Values,
        action: String,
        arg: Value,
        answer: Value,
    }
    #[derive(Deserialize)]
    struct Page {
        db: Profile,
        values: Values,
        wearing: bool,
        here: Vec<Preset>,
        taken: HashSet<String>,
        page: Value,
    }
    /// Answers of the old JavaScript.
    fn fixture() -> Fixture {
        serde_json::from_str(include_str!("../tests/fixtures/actions.json")).unwrap()
    }
    /// JavaScript has one kind of number, so 2 and 2.0 are the same. VRChat takes them as f32, and
    /// serde_json may read the last digit of an f64 differently.
    fn plain(value: &Value) -> Value {
        match value {
            Value::Number(n) => n
                .as_f64()
                .map_or(Value::Null, |n| number(f64::from(n as f32))),
            Value::Array(list) => list.iter().map(plain).collect(),
            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), plain(v))).collect(),
            other => other.clone(),
        }
    }
    fn values(rows: &[(&str, Value)]) -> Values {
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }
    fn profile() -> Profile {
        Profile {
            game: game_data().defaults.clone(),
            ..Default::default()
        }
    }

    #[test]
    fn phrases_mean_what_they_did() {
        let f = fixture();
        for (phrase, (action, arg, group)) in f.phrases {
            let found = lookup(&phrase).unwrap_or_else(|| panic!("{phrase}"));
            let found = (found.action, plain(&found.arg), found.group);
            assert_eq!(found, (action, plain(&arg), group), "{phrase}");
        }
        for phrase in f.misses {
            assert_eq!(lookup(&phrase), None, "{phrase}");
        }
    }
    #[test]
    fn plans_match_the_old_program() {
        for session in fixture().plans {
            let db = Profile {
                game: session.game,
                settings: Settings {
                    wake: session.wake,
                    ..Default::default()
                },
                ..Default::default()
            };
            assert_eq!(announcement(&db, "hat on"), session.announcement);
            let mut normal = None;
            for step in session.steps {
                if step.reset {
                    normal = None;
                }
                let got = plan(
                    &step.action,
                    &step.arg,
                    "It",
                    &db,
                    &step.values,
                    &mut normal,
                );
                let got = match got {
                    Err(error) => json!({"error": error}),
                    Ok(p) => {
                        assert_eq!(p.title, "It");
                        let mut got =
                            json!({"address": p.address, "value": p.value, "sound": p.sound});
                        if let Some(before) = &p.before {
                            got["before"] = before.clone();
                        }
                        got["undo"] = json!(p.before.is_some());
                        got
                    }
                };
                assert_eq!(
                    plain(&got),
                    plain(&step.answer),
                    "{} {}",
                    step.action,
                    step.arg
                );
            }
        }
    }
    #[test]
    fn pages_match_the_old_program() {
        for case in fixture().pages {
            let view = Editor {
                presets: case.here,
                ..Default::default()
            };
            let got = page(&view, &case.db, &case.values, case.wearing, &case.taken);
            // As text too, since the pages show lists in this order.
            assert_eq!(plain(&got), plain(&case.page));
            assert_eq!(plain(&got).to_string(), plain(&case.page).to_string());
        }
    }
    // The part of "desktop bridge handles commands, automatic presets, manual overrides and chat"
    // that is decided here.
    #[test]
    fn commands_have_an_address_value_and_group() {
        let (mut db, none) = (profile(), Values::new());
        let run = |db: &Profile, phrase: &str| {
            let c = lookup(phrase).unwrap();
            (
                plan(&c.action, &c.arg, phrase, db, &none, &mut None).unwrap(),
                c.group,
            )
        };
        let (zoom, group) = run(&db, "zoom fifty");
        assert_eq!(
            (zoom.address.as_str(), zoom.value),
            ("/usercamera/Zoom", json!(50))
        );
        assert!(db.game.groups[&group]);
        let (jump, group) = run(&db, "jump");
        assert_eq!(jump.address, "/input/Jump");
        assert!(!db.game.groups[&group]);
        db.game.sound = false;
        let hello = plan("chat", &json!("Hello!"), "Chatbox", &db, &none, &mut None).unwrap();
        assert_eq!((hello.value, hello.sound), (json!("Hello!"), false));
        assert_eq!(hello.before, Some(json!("")));
    }
    #[test]
    fn reset_size_goes_back_to_the_first_height() {
        let (db, mut normal) = (profile(), None);
        let at = |h: f64| values(&[(HEIGHT, json!(h))]);
        let size = plan("size", &json!(3), "", &db, &at(1.5), &mut normal).unwrap();
        assert_eq!((size.value, size.before), (json!(3), Some(json!(1.5))));
        let back = plan("normal", &Value::Null, "", &db, &at(3.), &mut normal).unwrap();
        assert_eq!(back.value, json!(1.5));
        let lost = plan("normal", &Value::Null, "", &db, &Values::new(), &mut None);
        assert_eq!(lost.unwrap_err(), "Height unknown. Save a default first.");
    }
    #[test]
    fn mute_is_a_toggle_so_it_is_not_sent_twice() {
        let (db, muted) = (
            profile(),
            values(&[("/avatar/parameters/MuteSelf", json!(true))]),
        );
        let go = |on: bool| plan("mute", &json!(on), "", &db, &muted, &mut None);
        assert_eq!(go(true).unwrap_err(), "Already muted");
        assert_eq!(go(false).unwrap().before, Some(json!(true)));
    }
    #[test]
    fn bad_arguments_are_errors() {
        for (action, arg) in [
            ("zoom", json!("x")),
            ("zoom_by", Value::Null),
            ("size", json!("x")),
            ("grow", json!([])),
            ("switch", json!([])),
            ("switch", json!("Lock")),
            ("button", json!(1)),
            ("", Value::Null),
        ] {
            let got = plan(
                action,
                &arg,
                "",
                &profile(),
                &values(&[(HEIGHT, json!(1))]),
                &mut None,
            );
            assert!(got.is_err(), "{action} {arg}");
        }
    }
    #[test]
    fn chat_rows_keep_fields_this_version_does_not_know() {
        let mut db = profile();
        let mut row = ChatRow {
            text: "Hi".into(),
            ..Default::default()
        };
        row.other.insert("color".into(), json!("red"));
        db.game.chat = vec![row];
        let got = page(
            &Editor::default(),
            &db,
            &Values::new(),
            false,
            &HashSet::new(),
        );
        assert_eq!(
            got["chat"],
            json!([{"say": "", "text": "Hi", "color": "red", "problem": ""}])
        );
    }
}
