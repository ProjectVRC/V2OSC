//! The engine with a VRChat, files and microphone made up for it. Nothing here waits for real time
//! except for the thread that saves.

use super::*;
use crate::osc::MUTE;
use rosc::{OscPacket, OscType};
use serde_json::json;
use std::sync::mpsc::{Receiver, Sender, channel};
use v2osc_core::{
    model::{Control, Kind, Parameter, Preset, SaveActions},
    setup,
    share::Merge,
};

const A: &str = "avtr_00000000-0000-0000-0000-000000000001";
const B: &str = "avtr_00000000-0000-0000-0000-000000000002";
const HAT: &str = "/avatar/parameters/Hat";
const COAT: &str = "/avatar/parameters/Coat";
const AFK: &str = "/avatar/parameters/AFK";
const AGENT: &str = "VRCXD's PC agent";
const SERVER: &str = "https://vrcxd.example";

type Reads<T> = Arc<dyn Fn() -> Result<T> + Send + Sync>;
struct Fake {
    profile: Mutex<Result<Option<Value>>>,
    saves: Mutex<Vec<Value>>,
    save_error: Mutex<Option<String>>,
    /// Each save waits for one message here, when set.
    gate: Mutex<Option<Receiver<()>>>,
    /// Told when a save begins, when set.
    began: Mutex<Option<Sender<()>>>,
    copies: Mutex<Vec<String>>,
    unreadable: Result<String>,
    events: Mutex<Vec<(&'static str, Value)>>,
    avatars: Mutex<Vec<Avatar>>,
    scans: Mutex<Vec<bool>>,
    vrcx: Mutex<Reads<Vrcx>>,
    vrcxd: Mutex<Reads<Vec<VrcxdAvatar>>>,
    database: Mutex<Reads<Option<String>>>,
    file: Mutex<Option<String>>,
    exported: Mutex<Value>,
    python: Option<Value>,
    damaged: Vec<String>,
}
impl Default for Fake {
    fn default() -> Self {
        Fake {
            profile: Mutex::new(Ok(None)),
            saves: Mutex::default(),
            save_error: Mutex::default(),
            gate: Mutex::default(),
            began: Mutex::default(),
            copies: Mutex::default(),
            unreadable: Ok("unreadable-1.json".into()),
            events: Mutex::default(),
            avatars: Mutex::new(vec![avatar(A, "")]),
            scans: Mutex::default(),
            vrcx: Mutex::new(Arc::new(|| Ok(Vrcx::default()))),
            vrcxd: Mutex::new(Arc::new(|| Ok(vec![]))),
            database: Mutex::new(Arc::new(|| Ok(None))),
            file: Mutex::default(),
            exported: Mutex::default(),
            python: None,
            damaged: vec![],
        }
    }
}
impl World for Fake {
    fn emit(&self, event: &'static str, json: String) {
        lock(&self.events).push((event, serde_json::from_str(&json).unwrap()));
    }
    fn clock(&self) -> String {
        "12:00:00".into()
    }
    fn load(&self) -> Result<Option<Value>> {
        lock(&self.profile).clone()
    }
    fn save(&self, profile: &[u8]) -> Result<()> {
        if let Some(began) = &*lock(&self.began) {
            let _ = began.send(());
        }
        if let Some(gate) = &*lock(&self.gate) {
            let _ = gate.recv();
        }
        if let Some(e) = lock(&self.save_error).clone() {
            return Err(e);
        }
        lock(&self.saves).push(serde_json::from_slice(profile).unwrap());
        Ok(())
    }
    fn backup(&self, prefix: &str) -> Result<Option<String>> {
        let name = format!("{prefix}x.json");
        lock(&self.copies).push(name.clone());
        Ok(Some(name))
    }
    fn keep_unreadable(&self) -> Result<String> {
        self.unreadable.clone()
    }
    fn scan(&self, fix: &dyn Fn() -> bool) -> Result<Vec<Avatar>> {
        let fix = fix();
        lock(&self.scans).push(fix);
        Ok(lock(&self.avatars).clone())
    }
    fn find_python(&self) -> Result<Option<(Value, Vec<String>)>> {
        Ok(self.python.clone().map(|p| (p, self.damaged.clone())))
    }
    fn choose_python(&self) -> Result<Option<Value>> {
        Ok(self.python.clone())
    }
    fn export(&self, text: &str) -> Result<Option<String>> {
        *lock(&self.exported) = serde_json::from_str(text).unwrap();
        Ok(Some("C:/v2osc-setup.json".into()))
    }
    fn import(&self) -> Result<Option<String>> {
        Ok(lock(&self.file).clone())
    }
    fn vrcx(&self, _: &Settings, _: HashSet<String>) -> Result<Vrcx> {
        let read = lock(&self.vrcx).clone();
        read()
    }
    fn choose_vrcx(&self) -> Result<Option<String>> {
        let pick = lock(&self.database).clone();
        pick()
    }
    fn vrcxd(&self, allowed: &(dyn Fn() -> bool + Sync)) -> Result<Vec<VrcxdAvatar>> {
        assert!(allowed());
        let read = lock(&self.vrcxd).clone();
        read()
    }
}

/// Listens when it is told to, unless a rival does.
#[derive(Default)]
struct Ears {
    host: OnceLock<std::sync::Weak<Engine>>,
    open: AtomicBool,
    insists: AtomicBool,
    rival: AtomicBool,
    recording: AtomicBool,
    heard: Mutex<Vec<String>>,
}
impl Ears {
    fn said(&self, what: &str) -> bool {
        lock(&self.heard).iter().any(|h| h == what)
    }
}
struct Shared(Arc<Ears>);
impl Speaker for Shared {
    fn start(&self) {
        let ears = &self.0;
        let host = ears.host.get().unwrap().upgrade().unwrap();
        if !host.settings().listening {
            return;
        }
        if ears.rival.load(Ordering::SeqCst) && !ears.insists.load(Ordering::SeqCst) {
            return host.rival(AGENT, false);
        }
        ears.open.store(true, Ordering::SeqCst);
    }
    fn stop(&self) {
        self.0.open.store(false, Ordering::SeqCst);
    }
    fn record(&self) {
        self.0.recording.fetch_xor(true, Ordering::SeqCst);
        self.0.host.get().unwrap().upgrade().unwrap().changed();
    }
    fn recording(&self) -> bool {
        self.0.recording.load(Ordering::SeqCst)
    }
    fn insist(&self) {
        self.0.insists.store(true, Ordering::SeqCst);
    }
    fn status(&self) -> audio::Status {
        audio::Status::default()
    }
    fn microphones(&self) -> Vec<String> {
        vec!["Mic".into()]
    }
    fn speakers(&self) -> Vec<String> {
        vec![]
    }
    fn default_microphone(&self) -> String {
        "Mic".into()
    }
    fn default_speaker(&self) -> String {
        String::new()
    }
    fn chime(&self, sound: Sound, force: bool) {
        let force = if force { "!" } else { "" };
        lock(&self.0.heard).push(format!("{sound:?}{force}"));
    }
    fn speak(&self, text: &str) {
        lock(&self.0.heard).push(format!("say {text}"));
    }
}

struct Test {
    engine: Arc<Engine>,
    world: Arc<Fake>,
    osc: Arc<Osc>,
    ears: Arc<Ears>,
    sent: Arc<Mutex<Vec<(String, Value)>>>,
    clock: Arc<Mutex<Instant>>,
}
impl std::ops::Deref for Test {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.engine
    }
}
impl Test {
    fn start(world: Fake) -> Self {
        let providers = Providers {
            stt: "https://stt.example".into(),
            vrcxd: Server {
                origin: SERVER.into(),
                problem: String::new(),
            },
            ..Default::default()
        };
        Self::with(world, providers)
    }
    fn with(world: Fake, providers: Providers) -> Self {
        let t = Self::unread(world, providers);
        t.scan();
        t.database();
        t
    }
    /// Before the first look at the avatars and VRCX.
    fn unread(world: Fake, providers: Providers) -> Self {
        let sent = Arc::new(Mutex::new(vec![]));
        let clock = Arc::new(Mutex::new(Instant::now()));
        let (out, time) = (sent.clone(), clock.clone());
        let send = move |bytes: &[u8]| {
            let (_, packet) = rosc::decoder::decode_udp(bytes).unwrap();
            let OscPacket::Message(m) = packet else {
                panic!("a bundle")
            };
            let value = match &m.args[0] {
                OscType::Bool(v) => json!(v),
                OscType::Int(v) => json!(v),
                OscType::Float(v) => json!(v),
                OscType::String(v) => json!(v),
                other => panic!("{other:?}"),
            };
            lock(&out).push((m.addr, value));
            Ok(())
        };
        let osc = Arc::new(Osc::new(Arc::new(move || *lock(&time)), Box::new(send)));
        let (world, ears) = (Arc::new(world), Arc::new(Ears::default()));
        let engine = Engine::new(world.clone(), osc.clone(), providers, |engine| {
            let _ = ears.host.set(Arc::downgrade(&engine));
            Box::new(Shared(ears.clone()))
        });
        Test {
            engine,
            world,
            osc,
            ears,
            sent,
            clock,
        }
    }
    /// Wearing A, whose hat is off.
    fn worn(world: Fake) -> Self {
        let t = Self::start(world);
        t.wears(A);
        t.says(HAT, json!(false));
        t.says(AFK, json!(false));
        // An avatar that loads sets off no rules.
        *lock(&t.clock) += Duration::from_millis(3001);
        t
    }
    /// What the engine's thread does each time something happened.
    fn tick(&self) -> Option<Instant> {
        loop {
            let next = self.step();
            if !self.wants_scan() {
                return next;
            }
            self.rescan();
        }
    }
    fn wait(&self, millis: u64) {
        *lock(&self.clock) += Duration::from_millis(millis);
        self.tick();
    }
    fn says(&self, address: &str, value: Value) {
        self.osc.update(|live| live.observed(address.into(), value));
        self.tick();
    }
    fn wears(&self, id: &str) {
        self.osc.update(|live| live.wear(id.into()));
        self.tick();
    }
    fn value(&self, address: &str) -> Value {
        let live = lock(&self.osc.live);
        live.values.get(address).cloned().unwrap_or_default()
    }
    fn last(&self) -> (String, Value) {
        lock(&self.sent).last().cloned().unwrap()
    }
    fn count(&self) -> usize {
        lock(&self.sent).len()
    }
    fn shows(&self) -> Value {
        serde_json::from_str(&self.state()).unwrap()
    }
    fn events(&self, name: &str) -> Vec<Value> {
        let mut events = lock(&self.world.events);
        let (found, rest) = std::mem::take(&mut *events)
            .into_iter()
            .partition(|e| e.0 == name);
        *events = rest;
        let found: Vec<(&str, Value)> = found;
        found.into_iter().map(|e| e.1).collect()
    }
    fn saved(&self) -> Value {
        self.finish();
        lock(&self.world.saves).last().cloned().unwrap_or_default()
    }
    fn hears(&self, text: &str) -> Result<Outcome> {
        self.heard(text, true, false, self.osc.now())
    }
    fn heard(&self, text: &str, retry: bool, second: bool, started: Instant) -> Result<Outcome> {
        let generation = Host::generation(&*self.engine);
        Host::interpret(&*self.engine, text, retry, second, started, generation)
    }
    fn vrcx(&self, read: impl Fn() -> Result<Vrcx> + Send + Sync + 'static) {
        *lock(&self.world.vrcx) = Arc::new(read);
    }
    fn picks(&self, pick: impl Fn() -> Result<Option<String>> + Send + Sync + 'static) {
        *lock(&self.world.database) = Arc::new(pick);
    }
}

fn avatar(id: &str, tag: &str) -> Avatar {
    with_params(id, tag, &["Hat", "Coat"])
}
fn with_params(id: &str, tag: &str, names: &[&str]) -> Avatar {
    let params: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let (key, float) = match entry.strip_suffix(":Float") {
                Some(key) => (key, true),
                None => (*entry, false),
            };
            Parameter {
                param: format!("{tag}{key}"),
                key: key.into(),
                index,
                kind: if float { Kind::Float } else { Kind::Bool },
                address: format!("/avatar/parameters/{tag}{key}"),
                label: format!("Clothes › {key}"),
                other: Default::default(),
            }
        })
        .collect();
    let controls = params
        .iter()
        .map(|p| {
            let control = json!({
                "param": p.param, "key": p.key, "index": p.index, "type": p.kind,
                "address": p.address, "label": p.label, "name": p.key, "menu": "Clothes",
                "menu_was": "Clothes",
            });
            serde_json::from_value(control).unwrap()
        })
        .collect();
    Avatar {
        id: id.into(),
        name: "Unnamed".into(),
        params,
        controls,
    }
}
fn preset(name: &str, param: &str) -> Preset {
    let preset = json!({"name": name, "steps": [{"param": param, "value": true}]});
    serde_json::from_value(preset).unwrap()
}
fn profile(value: Value) -> Fake {
    Fake {
        profile: Mutex::new(Ok(Some(value))),
        ..Default::default()
    }
}
fn save(t: &Test, controls: Vec<Control>, presets: Vec<Preset>) -> Saved {
    t.save(A, controls, presets, &SaveActions::default())
        .unwrap()
}

#[test]
fn commands_automatic_presets_manual_overrides_and_chat() {
    let t = Test::worn(Fake {
        python: Some(json!({
            "importedFrom": "fixture", "settings": {"theme": "forest"}, "aliases": {A: "Fox"},
        })),
        ..Default::default()
    });
    let state = t.shows();
    assert_eq!(state["settings"]["theme"], "forest");
    assert_eq!(state["importedFrom"], "fixture");
    assert!(
        state["notice"]
            .as_str()
            .unwrap()
            .starts_with("Imported Python settings.")
    );
    let mut v = t.editor(A).unwrap();
    v.controls[0].also = vec!["cap".into()];
    save(&t, v.controls, vec![preset("Summer", "Hat")]);
    t.submit("computer cap on");
    assert_eq!(t.last(), (HAT.into(), json!(true)));
    t.submit("computer undo");
    assert_eq!(t.last(), (HAT.into(), json!(false)));

    t.set_auto("afk", "Summer".into(), String::new(), true)
        .unwrap();
    t.says(AFK, json!(true));
    assert_eq!(t.value(HAT), true);
    t.says(AFK, json!(false));
    assert_eq!(t.value(HAT), false);
    t.says(AFK, json!(true));
    t.press(A, "Hat", json!(true));
    t.says(AFK, json!(false));
    assert_eq!(t.value(HAT), true, "you wanted it on");

    let row = ChatRow {
        say: "hi".into(),
        text: "Hello!".into(),
        other: Default::default(),
    };
    t.save_chat(vec![row], false).unwrap();
    t.submit("computer say hi");
    assert_eq!(t.last(), ("/chatbox/input".into(), json!("Hello!")));
    t.submit("computer zoom fifty");
    assert_eq!(t.last(), ("/usercamera/Zoom".into(), json!(50.)));
    let count = t.count();
    t.submit("computer jump");
    assert_eq!(t.count(), count, "movement starts switched off");
    t.set_group("moves", true).unwrap();
    t.submit("computer jump");
    assert_eq!(t.last(), ("/input/Jump".into(), json!(1)));
    assert_eq!(t.saved()["game"]["groups"]["moves"], true);

    // Not an echo of what was sent above.
    t.wait(2000);
    assert_eq!(t.pick_start(A, &[HAT.into()]), "");
    t.says(HAT, json!(false));
    assert_eq!(t.events("picked"), [json!([HAT])]);
}
#[test]
fn undo_goes_back_step_by_step_and_takes_linked_toggles_with_it() {
    let t = Test::worn(Fake::default());
    t.says(COAT, json!(true));
    t.submit("computer hat on");
    // The avatar takes the coat off when the hat goes on.
    t.says(COAT, json!(false));
    t.submit("computer zoom fifty");
    t.undo();
    assert_eq!(t.shows()["notice"], "Cannot undo zoom fifty");
    t.undo();
    assert_eq!((t.value(HAT), t.value(COAT)), (json!(false), json!(true)));
    t.undo();
    assert_eq!(t.shows()["notice"], "Nothing to undo");
    // Whatever the last avatar wore is no business of this one.
    t.submit("computer hat on");
    t.wears(A);
    t.undo();
    assert_eq!(t.shows()["notice"], "Nothing to undo");
}
#[test]
fn a_switch_is_confirmed_by_vrchat_or_reported() {
    let t = Test::worn(Fake {
        avatars: Mutex::new(vec![avatar(A, ""), avatar(B, "")]),
        ..profile(json!({"aliases": {B: "fox"}}))
    });
    t.submit("computer wear fox");
    assert_eq!(t.last(), ("/avatar/change".into(), json!(B)));
    t.wears(B);
    assert_eq!(t.saved()["previous"], A);
    t.wait(7000);
    assert_eq!(t.shows()["notice"], "");
    t.undo();
    assert_eq!(t.last(), ("/avatar/change".into(), json!(A)));
    t.wait(5900);
    assert_eq!(t.shows()["notice"], "");
    t.wait(200);
    let late = "Avatar change not confirmed by VRChat";
    assert_eq!(t.shows()["notice"], late);
    assert!(t.ears.said("Failed"));
    t.wait(60000);
    assert_eq!(t.shows()["log"][1]["result"], "Undo", "it is said once");
    t.submit("computer switch back");
    assert_eq!(t.last(), ("/avatar/change".into(), json!(A)));
    assert_eq!(t.wear("avtr_abc"), "Unknown avatar");
}
#[test]
fn a_toggle_vrchat_does_not_confirm_is_reported_once() {
    let t = Test::worn(Fake::default());
    t.press(A, "Hat", json!(true));
    let next = t.tick().unwrap();
    assert!(next <= t.osc.now() + Duration::from_secs(4));
    t.wait(4000);
    assert_eq!(
        t.shows()["notice"],
        "VRChat didn't respond to Hat, so it may not have changed."
    );
    let count = t.shows()["log"].as_array().unwrap().len();
    t.wait(4000);
    assert_eq!(t.shows()["log"].as_array().unwrap().len(), count);
    t.press(A, "Hat", json!(false));
    t.says(HAT, json!(false));
    t.clear_log();
    t.wait(5000);
    assert_eq!(t.shows()["log"], json!([]));
}

/// How often the mute button was pressed, not counting that it is let go of.
fn mute_presses(t: &Test) -> usize {
    let press = ("/input/Voice".into(), json!(1));
    lock(&t.sent).iter().filter(|m| **m == press).count()
}
const NO_ANSWER: &str =
    "VRChat didn't respond to the mute button, so your mute may not have changed";
const WAITING: &str = "Still waiting for VRChat to answer the last one";

#[test]
fn mute_only_presses_when_something_must_change() {
    let t = Test::worn(Fake::default());
    // Not known yet, so pressing could do the opposite.
    assert!(
        t.hears("computer mute")
            .unwrap_err()
            .starts_with("Can't tell")
    );
    t.says(MUTE, json!(true));
    assert_eq!(t.hears("computer mute").unwrap_err(), "Already muted");
    assert_eq!(mute_presses(&t), 0);
    t.hears("computer unmute").unwrap();
    assert_eq!(mute_presses(&t), 1);
}
#[test]
fn you_can_mute_again_as_soon_as_vrchat_has_answered() {
    let t = Test::worn(Fake::default());
    t.says(MUTE, json!(true));
    t.hears("computer unmute").unwrap();
    t.says(MUTE, json!(false));
    t.hears("computer mute").unwrap();
    assert_eq!(t.hears("computer undo").unwrap_err(), WAITING);
    lock(&t.ears.heard).clear();
    t.says(MUTE, json!(true));
    t.hears("computer undo").unwrap();
    t.says(MUTE, json!(false));
    assert_eq!(mute_presses(&t), 3);
    t.wait(10000);
    assert_eq!(t.shows()["notice"], "");
    assert!(!t.ears.said("Failed"));
}
#[test]
fn mute_is_not_pressed_twice_while_vrchat_is_slow() {
    let t = Test::worn(Fake::default());
    t.says(MUTE, json!(true));
    t.hears("computer unmute").unwrap();
    t.wait(2000);
    assert_eq!(t.hears("computer unmute").unwrap_err(), WAITING);
    // From before VRChat had unmuted you, so it is no answer.
    t.says(MUTE, json!(true));
    assert_eq!(t.hears("computer unmute").unwrap_err(), WAITING);
    // Not "already muted", as that is just about to change.
    assert_eq!(t.hears("computer mute").unwrap_err(), WAITING);
    // Another avatar doesn't make a second press any safer.
    t.wears(A);
    t.says(MUTE, json!(true));
    assert_eq!(t.hears("computer unmute").unwrap_err(), WAITING);
    assert_eq!(mute_presses(&t), 1);
}
#[test]
fn an_ignored_mute_is_reported_and_can_be_tried_again() {
    let t = Test::worn(Fake::default());
    t.says(MUTE, json!(false));
    t.hears("computer mute").unwrap();
    t.says(MUTE, json!(false));
    t.wait(3900);
    assert!(!t.ears.said("Failed"));
    t.wait(100);
    assert_eq!(t.shows()["notice"], NO_ANSWER);
    assert!(t.ears.said("Failed"));
    // VRChat says you still aren't muted, so pressing again is right.
    t.hears("computer mute").unwrap();
    assert_eq!(mute_presses(&t), 2);
}
#[test]
fn a_mute_without_any_answer_is_not_tried_again_blindly() {
    let t = Test::worn(Fake::default());
    t.says(MUTE, json!(false));
    t.hears("computer mute").unwrap();
    t.wait(4000);
    assert_eq!(t.shows()["notice"], NO_ANSWER);
    assert!(
        t.hears("computer mute")
            .unwrap_err()
            .starts_with("Can't tell")
    );
    assert_eq!(mute_presses(&t), 1);
    t.says(MUTE, json!(false));
    t.hears("computer mute").unwrap();
    assert_eq!(mute_presses(&t), 2);
}
#[test]
fn a_command_is_not_called_done_when_vrchat_is_not_there() {
    let t = Test::start(profile(json!({"game": {"announce": {"on": true}}})));
    for command in ["panic", "safe mode", "take a photo", "clear chatbox"] {
        let sent = t.count();
        let error = t.hears(&format!("computer {command}")).unwrap_err();
        assert!(error.starts_with("VRChat wasn't found"), "{error}");
        assert!(t.count() > sent, "{command} is sent all the same");
    }
    assert!(t.game_press("panic").starts_with("VRChat wasn't found"));
    assert!(!t.ears.said("Done") && !t.ears.said("say panic"));
    assert!(t.ears.said("Error") && !t.ears.said("Failed"));
    t.wait(5000);
    assert_ne!(t.last().0, "/chatbox/input", "nothing is announced");
    t.wears(A);
    t.hears("computer panic").unwrap();
    assert!(t.ears.said("Done"));
}

#[test]
fn staying_awake_ends_after_the_wait() {
    let world = profile(json!({"settings": {"mode": "stay", "wait": 8}}));
    let t = Test::worn(world);
    assert_eq!(t.hears("hat on"), Ok(Outcome::Done));
    assert_eq!(t.value(HAT), false, "it is asleep");
    assert_eq!(t.hears("computer"), Ok(Outcome::Done));
    assert!(t.ears.said("Heard"));
    t.hears("hat on").unwrap();
    assert_eq!(t.value(HAT), true);
    assert!(t.ears.said("Done") && t.ears.said("say hat on"));
    let began = t.osc.now() + Duration::from_secs(7);
    t.wait(7900);
    assert!(!t.ears.said("Asleep"));
    t.wait(200);
    assert!(t.ears.said("Asleep"));
    // Begun in time, understood too late.
    t.heard("hat off", true, false, began).unwrap();
    assert_eq!(t.value(HAT), false);
    t.wait(9000);
    t.hears("hat on").unwrap();
    assert_eq!(t.value(HAT), false);
    t.submit("hat on");
    assert_eq!(t.shows()["notice"], "Start with computer");

    t.hears("computer hat on").unwrap();
    t.hears("stop listening").unwrap();
    t.hears("hat off").unwrap();
    assert_eq!(t.value(HAT), true);
    t.hears("computer stay awake off").unwrap();
    assert_eq!(t.saved()["settings"]["mode"], "each");
    t.hears("computer hat on").unwrap();
    t.hears("hat off").unwrap();
    assert_eq!(t.value(HAT), true);
}
/// Going by "When each sound plays" in the guide.
#[test]
fn every_voice_command_has_its_sound() {
    let t = Test::worn(Fake::default());
    let sounds = |said: &str| {
        lock(&t.ears.heard).clear();
        // Without Whisper there is no second try.
        let _ = t.heard(said, false, false, t.osc.now());
        let heard = lock(&t.ears.heard).join(" ");
        (said.to_owned(), heard)
    };
    for (said, wanted) in [
        ("computer undo", "Failed"),
        ("computer switch back", "Failed"),
        ("computer dance", "Failed"),
        ("computer", ""),
        ("computer stay awake", "Heard"),
        ("computer stay awake", "Heard"),
        ("computer", "Heard"),
        ("hat on", "Done say hat on"),
        ("computer stay awake off", "Asleep"),
        ("computer stay awake off", "Done"),
        ("computer hat off", "Done say hat off"),
        ("hat on", ""),
    ] {
        assert_eq!(sounds(said), (said.to_owned(), wanted.to_owned()));
    }
}
#[test]
fn an_unclear_command_is_tried_again_before_it_fails() {
    let t = Test::worn(Fake::default());
    assert_eq!(t.hears("computer hats onn"), Ok(Outcome::Retry));
    let second = |text: &str| t.heard(text, false, true, t.osc.now());
    assert_eq!(second("computor hats on"), Ok(Outcome::Done));
    assert_eq!(t.value(HAT), true);
    let entry = &t.shows()["log"][0];
    assert_eq!(entry["said"], "computer hat on (second try)");
    assert_eq!(entry["time"], "12:00:00");
    lock(&t.ears.heard).clear();
    second("I love hats").unwrap();
    assert!(t.ears.said("Failed"));
    assert_eq!(t.shows()["log"].as_array().unwrap().len(), 1);
    let wrong = t.heard("computer dance", false, false, t.osc.now());
    assert_eq!(wrong, Err("No matching command".into()));
    assert!(t.ears.said("Failed"));
    assert_eq!(t.hears("computers hat off"), Ok(Outcome::Done));
    assert_eq!(t.value(HAT), true, "computers isn't the wake word");
}
#[test]
fn two_things_of_one_name_are_refused() {
    let t = Test::worn(Fake::default());
    let v = t.editor(A).unwrap();
    save(&t, v.controls, vec![preset("Hat", "Coat")]);
    let result = t.hears("computer hat");
    assert_eq!(result, Err("Ambiguous command".into()));
    assert_eq!(t.shows()["clashes"], json!(["hat"]));
    assert_eq!(t.count(), 0);
}
#[test]
fn announcements_wait_for_each_other_and_for_what_you_said() {
    let t = Test::worn(Fake::default());
    t.set_announce(true, "Fox".into(), false).unwrap();
    let chats = || {
        let sent = lock(&t.sent);
        sent.iter().filter(|p| p.0 == "/chatbox/input").count()
    };
    t.hears("computer hat on").unwrap();
    t.tick();
    assert_eq!(chats(), 1);
    assert!(t.last().1.as_str().unwrap().contains("Fox"));
    t.hears("computer hat off").unwrap();
    t.wait(2900);
    assert_eq!(chats(), 1);
    t.wait(100);
    assert_eq!(chats(), 2);
    t.wait(5000);
    t.send_chat("Hello");
    t.hears("computer hat on").unwrap();
    t.wait(5000);
    assert_eq!(chats(), 3, "yours stays for ten seconds");
    t.wait(5000);
    t.hears("computer hat off").unwrap();
    t.tick();
    assert_eq!(chats(), 4);
    t.press(A, "Hat", json!(true));
    t.wait(5000);
    assert_eq!(chats(), 4, "only voice commands are announced");
}

#[test]
fn your_own_message_is_never_too_soon_after_an_announcement() {
    let t = Test::worn(profile(json!({"game": {"announce": {"on": true}}})));
    let chat = |text: &str| ("/chatbox/input".to_owned(), json!(text));
    t.hears("computer hat on").unwrap();
    t.wait(500);
    assert_eq!(t.last().0, "/chatbox/input");
    assert_eq!(t.send_chat("Hello"), "Chatbox");
    assert_eq!(t.last(), chat("Hello"));
    // Undo and clearing are never too soon.
    t.wait(500);
    t.undo();
    assert_eq!(t.last(), chat(""));
    assert_eq!(t.shows()["notice"], "");
    t.wait(1100);
    assert_eq!(t.send_chat("Again"), "Chatbox");
    t.wait(500);
    let count = t.count();
    t.hears("computer clear chatbox").unwrap();
    assert_eq!((t.count(), t.last()), (count + 1, chat("")));
}
#[test]
fn a_message_that_is_too_soon_changes_nothing() {
    let t = Test::worn(profile(json!({"game": {"announce": {"on": true}}})));
    assert_eq!(t.send_chat("One"), "Chatbox");
    t.wait(1400);
    let count = t.count();
    assert!(t.send_chat("Two").starts_with("Too soon"));
    assert_eq!(t.count(), count);
    // Ten seconds after the one that was sent.
    t.wait(8600);
    t.hears("computer hat on").unwrap();
    t.tick();
    assert!(t.last().1.as_str().unwrap().ends_with("hat on"));
    // Neither does it take the place of an announcement that is waiting.
    let t = Test::worn(profile(json!({"game": {"announce": {"on": true}}})));
    t.hears("computer hat on").unwrap();
    t.tick();
    t.hears("computer hat off").unwrap();
    t.act(|s| s.last_chat = Some(s.osc.now()));
    assert!(t.send_chat("Two").starts_with("Too soon"));
    t.wait(3000);
    assert!(t.last().1.as_str().unwrap().ends_with("hat off"));
}
#[test]
fn a_photo_with_a_closed_camera_is_not_called_done() {
    let t = Test::worn(profile(json!({"game": {"announce": {"on": true}}})));
    t.says("/usercamera/Mode", json!(0));
    for command in ["take a photo", "timed photo"] {
        let count = t.count();
        let error = t.hears(&format!("computer {command}")).unwrap_err();
        assert!(error.starts_with("Your camera is closed."), "{error}");
        assert!(t.count() > count, "it is sent all the same");
        assert!(t.game_press(command).starts_with("Your camera is closed."));
    }
    t.wait(5000);
    assert!(!t.ears.said("Done") && !t.ears.said("say take a photo"));
    assert_ne!(t.last().0, "/chatbox/input", "nothing is announced");
    t.says("/usercamera/Mode", json!(1));
    t.hears("computer take a photo").unwrap();
    assert!(t.ears.said("Done"));
}

/// Wearing A since just now, with a rule that puts the hat on while you are AFK.
fn with_rule(presets: Vec<Preset>, start: &str) -> Test {
    let t = Test::worn(Fake::default());
    save(&t, t.editor(A).unwrap().controls, presets);
    t.set_auto("afk", start.into(), String::new(), false)
        .unwrap();
    t.wears(A);
    t.says(HAT, json!(false));
    t.says(AFK, json!(false));
    t
}
#[test]
fn an_avatar_that_loads_starts_no_rule() {
    let t = with_rule(vec![preset("Summer", "Hat")], "Summer");
    t.wait(3000);
    t.says(AFK, json!(true));
    assert_eq!(t.value(HAT), false);
    assert_eq!(t.shows()["live"]["states"]["AFK"], true);
    t.says(AFK, json!(false));
    t.wait(1);
    t.says(AFK, json!(true));
    assert_eq!(t.value(HAT), true);
}
#[test]
fn a_rule_takes_its_preset_by_the_exact_name() {
    // What can be said of these is the same, or nothing at all.
    for (named, wanted, runs) in [
        ("Outfit two", "Outfit 2", false),
        ("\u{5e3d}\u{5b50}", "\u{732b}", false),
        ("\u{732b}", "\u{732b}", true),
        ("\u{c9}T\u{c9}", "\u{e9}t\u{e9}", true),
    ] {
        let t = with_rule(vec![preset(named, "Hat")], wanted);
        t.wait(4000);
        t.says(AFK, json!(true));
        assert_eq!(t.value(HAT), runs, "{named} {wanted}");
    }
    let both = vec![preset("Outfit two", "Coat"), preset("Outfit 2", "Hat")];
    let t = with_rule(both, "outfit 2");
    t.wait(4000);
    t.says(AFK, json!(true));
    assert_eq!((t.value(HAT), t.value(COAT)), (json!(true), Value::Null));
}

#[test]
fn your_own_names_come_before_the_built_in_commands() {
    let t = Test::worn(Fake::default());
    let mut v = t.editor(A).unwrap();
    v.controls[0].name = "Mute".into();
    v.controls[1].name = "Panic".into();
    save(&t, v.controls, vec![]);
    t.says(MUTE, json!(false));
    // The coat's value isn't known, so it can't be flipped, but the word is still yours.
    let unknown = "Can't flip Panic yet: say \"on\" or \"off\" once";
    assert_eq!(t.hears("computer panic").unwrap_err(), unknown);
    assert_eq!(t.count(), 0);
    t.hears("computer panic on").unwrap();
    t.hears("computer panic").unwrap();
    assert_eq!(t.last(), (COAT.into(), json!(false)));
    t.hears("computer mute").unwrap();
    assert_eq!(t.last(), (HAT.into(), json!(true)));
    assert_eq!(mute_presses(&t), 0);
}
#[test]
fn a_name_that_begins_with_the_wake_word_is_not_a_built_in_command_while_awake() {
    for (mode, presses) in [("stay", 0), ("each", 1)] {
        let t = Test::worn(profile(json!({"settings": {"mode": mode}})));
        let controls = t.editor(A).unwrap().controls;
        let names = ["Computer unmute", "Computer stop listening"];
        save(&t, controls, names.map(|n| preset(n, "Hat")).into());
        t.says(MUTE, json!(true));
        let result = t.hears("computer unmute");
        assert_eq!(result.is_ok(), presses == 1);
        assert_eq!(mute_presses(&t), presses);
        t.hears("computer computer unmute").unwrap();
        assert_eq!(t.value(HAT), true);
        assert_eq!(t.hears("computer stop listening").is_ok(), presses == 1);
    }
}
#[test]
fn switch_back_can_be_yours_until_there_is_an_avatar_to_go_back_to() {
    let t = Test::worn(Fake::default());
    let count = t.count();
    let none = t.hears("computer switch back").unwrap_err();
    assert_eq!((&*none, t.count()), ("No avatar to switch back to", count));
    let controls = t.editor(A).unwrap().controls;
    save(&t, controls, vec![preset("Switch back", "Hat")]);
    t.hears("computer switch back").unwrap();
    assert_eq!(t.last(), (HAT.into(), json!(true)));
    t.act(|s| s.db().previous = Some(A.into()));
    t.hears("computer switch back").unwrap();
    assert_eq!(t.last(), ("/avatar/change".into(), json!(A)));
}

#[test]
fn nothing_is_used_that_could_not_be_saved() {
    let t = Test::worn(Fake::default());
    save(
        &t,
        t.editor(A).unwrap().controls,
        vec![preset("Summer", "Hat")],
    );
    let saved = t.saved();
    *lock(&t.world.save_error) = Some("disk full".into());
    let row = ChatRow {
        text: "Hello!".into(),
        ..Default::default()
    };
    t.set_auto("afk", "Summer".into(), String::new(), true)
        .unwrap_err();
    t.set_group("moves", true).unwrap_err();
    t.set_announce(true, "Fox".into(), false).unwrap_err();
    t.save_chat(vec![row], false).unwrap_err();
    t.save_height(Some(2.)).unwrap_err();
    t.set_voice_name(A, "fox").unwrap_err();
    t.adopt_aliases([(A.into(), "fox".into())].into())
        .unwrap_err();
    t.rename_menu(A, "Clothes", "Outfit").unwrap_err();
    t.set_setting("wake", json!("fox")).unwrap_err();
    t.says(AFK, json!(true));
    assert_eq!(t.value(HAT), false);
    assert_eq!(t.hears("fox hat on"), Ok(Outcome::Done));
    for command in ["jump", "say hello", "wear fox"] {
        let result = t.hears(&format!("computer {command}"));
        assert_eq!(result, Ok(Outcome::Retry), "{command}");
    }
    assert_eq!(t.count(), 0);
    let now = t.look(|s| serde_json::to_value(&*s.db).unwrap());
    assert_eq!(now, saved);
    // Nor is it saved along with something else later.
    *lock(&t.world.save_error) = None;
    t.set_setting("theme", json!("forest")).unwrap();
    let mut only = saved;
    only["settings"]["theme"] = json!("forest");
    assert_eq!(t.saved(), only);
}
#[test]
fn a_refused_rule_leaves_what_the_old_one_puts_back() {
    let t = with_rule(vec![preset("Summer", "Hat")], "");
    t.wait(4000);
    t.set_auto("afk", "Summer".into(), String::new(), true)
        .unwrap();
    t.says(AFK, json!(true));
    *lock(&t.world.save_error) = Some("disk full".into());
    t.set_auto("afk", String::new(), String::new(), false)
        .unwrap_err();
    t.says(AFK, json!(false));
    assert_eq!(t.value(HAT), false);
}
#[test]
fn what_you_no_longer_allow_stops_even_if_it_cannot_be_saved() {
    let t = with_vrcx();
    t.set_setting("listening", json!(true)).unwrap();
    assert!(t.ears.open.load(Ordering::SeqCst));
    *lock(&t.world.save_error) = Some("disk full".into());
    t.set_setting("listening", json!(false)).unwrap_err();
    assert!(!t.ears.open.load(Ordering::SeqCst));
    t.set_setting("use_vrcx", json!(false)).unwrap_err();
    assert!(!t.may_show_pictures());
    t.set_setting("use_vrcx", json!(true)).unwrap_err();
    assert!(!t.may_show_pictures());
}
#[test]
fn commands_do_not_wait_for_a_slow_disk() {
    let t = Test::worn(Fake::default());
    t.set_setting("listening", json!(true)).unwrap();
    let (go, began) = step_by_step(&t);
    std::thread::scope(|scope| {
        let go = go;
        let group = scope.spawn(|| t.set_group("moves", true));
        began.recv().unwrap();
        assert_eq!(t.shows()["game"]["groups"]["moves"], Value::Null);
        t.hears("computer jump").unwrap();
        assert_eq!(t.count(), 0);
        t.hears("computer hat on").unwrap();
        assert_eq!(t.value(HAT), true);
        // Pausing neither, although it is saved as well.
        let pause = scope.spawn(|| t.set_setting("listening", json!(false)));
        let end = Instant::now() + Duration::from_secs(10);
        while t.ears.open.load(Ordering::SeqCst) {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
        // The group, the pause, and the group again with that in it.
        for _ in 0..3 {
            go.send(()).unwrap();
        }
        assert_eq!(pause.join().unwrap(), Ok(true));
        group.join().unwrap().unwrap();
    });
    let saved = t.saved();
    assert_eq!(saved["game"]["groups"]["moves"], true);
    assert_eq!(saved["settings"]["listening"], false);
    t.hears("computer jump").unwrap();
}

#[test]
fn a_missed_toggle_is_named_as_you_know_it() {
    let t = Test::worn(Fake::default());
    let mut v = t.editor(A).unwrap();
    v.controls[0].name = "Top hat".into();
    save(&t, v.controls, vec![]);
    t.press(A, "Hat", json!(true));
    t.wait(4000);
    let missed = "VRChat didn't respond to Top hat, so it may not have changed.";
    assert_eq!(t.shows()["notice"], missed);
    assert!(t.ears.said("Failed"));
    // Without VRChat's port nothing is ever confirmed.
    let t = Test::worn(Fake::default());
    t.osc.update(|live| live.error = "Port taken".into());
    t.press(A, "Hat", json!(true));
    t.wait(5000);
    assert_eq!(t.shows()["notice"], "");
    assert!(!t.ears.said("Failed"));
}

/// Picks and returns what is found when VRChat then says these values.
fn picks(t: &Test, says: &[(&str, Value)]) -> Vec<Value> {
    t.events("picked");
    assert_eq!(t.pick_start(A, &[]), "");
    for (address, value) in says {
        t.says(address, value.clone());
    }
    t.pick_stop();
    t.events("picked")
}
#[test]
fn what_we_sent_ourselves_is_not_picked() {
    let t = Test::worn(Fake::default());
    t.press(A, "Hat", json!(true));
    t.wait(1900);
    // An echo, and an answer from just before it took.
    let echo = [(HAT, json!(true)), (HAT, json!(false)), (COAT, json!(true))];
    assert_eq!(picks(&t, &echo), [json!([COAT])]);
    t.wait(100);
    assert_eq!(picks(&t, &[(HAT, json!(true))]), [json!([HAT])]);
}
#[test]
fn a_slider_that_hardly_moves_is_not_picked() {
    let t = Test::worn(Fake::default());
    t.says(COAT, json!(0.5));
    let still = [(COAT, json!(0.503)), (COAT, json!(0.498))];
    assert!(picks(&t, &still).is_empty());
    // Moved slowly it still adds up.
    let slowly = [(COAT, json!(0.503)), (COAT, json!(0.507))];
    assert_eq!(picks(&t, &slowly), [json!([COAT])]);
}
#[test]
fn how_far_back_counts_as_moving_by_itself() {
    // Without VRChat's port, changes are seen only every 3 seconds.
    for (error, passed, noisy) in [
        ("", 4900, true),
        ("", 5000, false),
        ("Port taken", 5000, true),
        ("Port taken", 9900, true),
        ("Port taken", 10000, false),
    ] {
        let t = Test::worn(Fake::default());
        t.osc.update(|live| live.error = error.into());
        for on in [true, false, true] {
            t.says(HAT, json!(on));
        }
        t.wait(passed);
        let found = picks(&t, &[(HAT, json!(false))]);
        assert_eq!(found.is_empty(), noisy, "{error} {passed}");
    }
    // Twice is you trying it.
    let t = Test::worn(Fake::default());
    t.wait(5000);
    t.says(HAT, json!(true));
    t.says(HAT, json!(false));
    assert_eq!(picks(&t, &[(HAT, json!(true))]), [json!([HAT])]);
}

#[test]
fn snapshots_are_sent_when_they_differ_and_not_too_often() {
    let t = Test::worn(Fake::default());
    // The first one is what start-up left to tell.
    t.wait(100);
    t.wait(100);
    t.events("snapshot");
    t.says(HAT, json!(true));
    let shown = t.events("snapshot");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0]["controls"][0]["value"], true);
    assert_eq!(shown[0]["defaults"], json!(["Mic", ""]));
    t.says(HAT, json!(false));
    t.says(COAT, json!(true));
    assert_eq!(t.events("snapshot").len(), 0);
    assert_eq!(t.tick(), Some(t.osc.now() + SNAPSHOT_GAP));
    t.wait(100);
    assert_eq!(t.events("snapshot").len(), 1);
    // There and back between two looks, and something no page shows.
    t.says(HAT, json!(true));
    t.says(HAT, json!(false));
    t.wait(100);
    t.says("/avatar/parameters/VelocityX", json!(0.4));
    t.wait(100);
    assert_eq!(t.events("snapshot").len(), 0);
    assert_eq!(t.tick(), None, "then there is nothing to wake up for");
    // A page that asked has it already.
    t.says(HAT, json!(true));
    t.events("snapshot");
    t.says(HAT, json!(false));
    t.state();
    t.wait(100);
    assert_eq!(t.events("snapshot").len(), 0);
    t.record();
    t.tick();
    assert_eq!(t.events("snapshot")[0]["recording"], true);
}
#[test]
fn readings_follow_the_avatar_that_is_watched() {
    let t = Test::worn(Fake::default());
    t.watch_readings(Some(B.into()));
    t.tick();
    assert_eq!(t.events("readings"), [Value::Null]);
    t.watch_readings(Some(A.into()));
    t.tick();
    assert_eq!(t.events("readings"), [json!({AFK: false, HAT: false})]);
    t.says(HAT, json!(true));
    t.says(COAT, json!(true));
    assert_eq!(t.events("readings").len(), 0);
    t.wait(250);
    let all = json!({AFK: false, HAT: true, COAT: true});
    assert_eq!(t.events("readings"), [all]);
    t.wait(250);
    // VRChat has no reason to repeat what we sent, so our own changes count as well.
    t.press(A, "Hat", json!(false));
    t.tick();
    assert_eq!(t.events("readings")[0][HAT], false);
    t.wait(250);
    assert_eq!(t.events("readings").len(), 0);
    t.wears(B);
    t.wait(250);
    assert_eq!(t.events("readings"), [Value::Null]);
    t.page_left();
    t.wears(A);
    t.wait(250);
    assert_eq!(t.events("readings").len(), 0);

    assert_eq!(t.current_values(B), None);
    t.says(HAT, json!(true));
    let values = t.current_values(A).unwrap();
    assert_eq!(
        values.into_iter().collect::<Vec<_>>(),
        [("Hat".into(), json!(true))]
    );
}
#[test]
fn what_moves_by_itself_is_not_picked() {
    let t = Test::worn(Fake::default());
    let blink = "/avatar/parameters/Blink";
    for i in 0..6 {
        t.says(blink, json!(i % 2 == 0));
        t.wait(600);
    }
    let sway = "/avatar/parameters/Sway";
    for i in 1..10 {
        t.says(sway, json!(f64::from(i) / 10.));
    }
    assert_eq!(t.pick_start(B, &[]), "Wear this avatar first");
    let gone = t.pick_start(A, &["/avatar/parameters/Gone".into()]);
    assert_eq!(gone, "Reopen this avatar after its update.");
    assert_eq!(t.pick_start(A, &[HAT.into()]), "");
    t.tick();
    assert_eq!(t.events("picked").len(), 0);
    t.says(blink, json!(true));
    t.says(sway, json!(1.));
    t.says(HAT, json!(true));
    t.says(COAT, json!(1.));
    t.says("/avatar/eyeheight", json!(1.5));
    // Each is listed once, where it was found.
    t.says(HAT, json!(false));
    assert!(lock(&t.osc.live).moves.is_empty(), "taken each time");
    let picked = t.events("picked");
    assert_eq!(picked, [json!([HAT]), json!([COAT, HAT])]);
    t.wears(A);
    assert_eq!(t.events("picked"), [Value::Null]);
    t.says(HAT, json!(true));
    assert_eq!(t.pick_start(A, &[]), "");
    t.pick_stop();
    t.says(HAT, json!(false));
    assert_eq!(t.events("picked").len(), 0);
}
#[test]
fn an_avatar_without_a_file_is_looked_for_again() {
    let t = Test::worn(Fake::default());
    t.wears("avtr_abc");
    let state = t.shows();
    assert_eq!(
        state["avatar"],
        json!({"id": "avtr_abc", "name": "avtr_abc", "loaded": false})
    );
    let scans = || lock(&t.world.scans).len();
    let before = scans();
    t.wait(900);
    assert_eq!(scans(), before);
    t.wait(100);
    assert_eq!(scans(), before + 1);
    lock(&t.world.avatars).push(avatar("avtr_abc", ""));
    t.wait(4900);
    assert_eq!(scans(), before + 1);
    t.wait(100);
    assert_eq!(t.shows()["avatar"]["loaded"], true);
    t.wait(60000);
    assert_eq!(scans(), before + 2);
}

fn message(started: bool) -> String {
    rival_message(AGENT, started)
}
#[test]
fn the_message_names_the_program_and_says_what_to_do() {
    let not = "Not listening. VRCXD's PC agent is already ";
    assert!(message(false).starts_with(not) && message(false).ends_with("press Resume."));
    let paused = "Paused. VRCXD's PC agent started ";
    assert!(message(true).starts_with(paused) && message(true).ends_with("press Resume."));
}
#[test]
fn it_pauses_for_a_rival_says_so_and_can_listen_anyway() {
    let t = Test::start(Fake::default());
    let open = || t.ears.open.load(Ordering::SeqCst);
    let shows = |listening: bool, rival: &str| {
        let s = t.shows();
        assert_eq!(s["settings"]["listening"], listening);
        assert_eq!(s["status"]["rival"], rival);
        assert_eq!(open(), listening);
    };
    t.ears.rival.store(true, Ordering::SeqCst);
    t.set_setting("listening", json!(true)).unwrap();
    shows(false, &message(false));
    t.ears.rival.store(false, Ordering::SeqCst);
    t.set_setting("listening", json!(true)).unwrap();
    shows(true, "");
    t.ears.rival.store(true, Ordering::SeqCst);
    Host::rival(&*t.engine, AGENT, true);
    shows(false, &message(true));
    t.listen_anyway().unwrap();
    shows(true, "");
    assert!(!t.saved().to_string().contains("anyway"));
    t.set_setting("listening", json!(false)).unwrap();
    shows(false, "");
}

const OLD: &str = "C:/old.sqlite3";
fn found() -> Vrcx {
    Vrcx {
        path: Some(OLD.into()),
        installed: true,
        ..Default::default()
    }
}
fn with_vrcx() -> Test {
    let t = Test::start(profile(
        json!({"settings": {"use_vrcx": true, "vrcx_path": OLD}}),
    ));
    t.vrcx(|| Ok(found()));
    t.database();
    t
}
#[test]
fn a_failed_or_cancelled_pick_keeps_the_old_vrcx_database() {
    let t = with_vrcx();
    let bad = "That file isn't a database. Nothing was changed.";
    t.picks(move || Err(bad.into()));
    assert_eq!(t.choose_vrcx(false).unwrap(), bad);
    t.picks(|| Ok(None));
    assert_eq!(t.choose_vrcx(false), None);
    assert_eq!(t.saved(), Value::Null);
    t.picks(|| Ok(Some("C:/new.sqlite3".into())));
    *lock(&t.world.save_error) = Some("disk full".into());
    assert!(t.choose_vrcx(false).unwrap().contains("disk full"));
    assert!(t.choose_vrcx(true).unwrap().contains("disk full"));
    *lock(&t.world.save_error) = None;
    assert_eq!(t.shows()["settings"]["vrcx_path"], OLD);
    t.set_setting("use_vrcx", json!(false)).unwrap();
    assert_eq!(t.saved()["settings"]["vrcx_path"], OLD);
    assert_eq!(
        t.choose_vrcx(false).unwrap(),
        "Allow V2OSC to use VRCX first."
    );
}
/// Something that says when it began and then takes until it is told to end.
fn slow() -> (Sender<()>, Receiver<()>, impl Fn() + Send + Sync) {
    let (began, on_begin) = channel();
    let (end, on_end) = channel();
    let on_end = Mutex::new(on_end);
    let run = move || {
        began.send(()).unwrap();
        let _ = lock(&on_end).recv();
    };
    (end, on_begin, run)
}
#[test]
fn only_one_file_dialog_opens_at_a_time() {
    let t = with_vrcx();
    let (close, opened, dialog) = slow();
    t.picks(move || {
        dialog();
        Ok(None)
    });
    std::thread::scope(|scope| {
        let first = scope.spawn(|| t.choose_vrcx(false));
        opened.recv().unwrap();
        assert_eq!(t.choose_vrcx(false), None);
        assert_eq!(t.read_setup(), Ok(None));
        close.send(()).unwrap();
        assert_eq!(first.join().unwrap(), None);
    });
    assert!(opened.try_recv().is_err());
}
#[test]
fn a_good_pick_is_saved_and_find_automatically_forgets_it() {
    let t = with_vrcx();
    t.picks(|| Ok(Some("C:/new.sqlite3".into())));
    assert_eq!(t.choose_vrcx(false).unwrap(), "");
    assert_eq!(t.saved()["settings"]["vrcx_path"], "C:/new.sqlite3");
    assert!(t.vrcx_status().chosen);
    t.picks(|| panic!("no dialog"));
    t.vrcx(|| Ok(Vrcx::default()));
    assert_eq!(t.choose_vrcx(true).unwrap(), "");
    assert_eq!(t.saved()["settings"]["vrcx_path"], "");
    assert!(!t.vrcx_status().chosen);
}
#[test]
fn a_slow_old_answer_does_not_replace_a_newer_one() {
    let t = with_vrcx();
    let (finish, began, read) = slow();
    t.vrcx(move || {
        read();
        Ok(found())
    });
    std::thread::scope(|scope| {
        let old = scope.spawn(|| t.avatars());
        began.recv().unwrap();
        t.vrcx(|| {
            Ok(Vrcx {
                installed: true,
                ..Default::default()
            })
        });
        t.set_setting("use_vrcx", json!(false)).unwrap();
        finish.send(()).unwrap();
        old.join().unwrap();
    });
    assert_eq!(t.vrcx_status().path, None);
}
#[test]
fn the_vrcx_text_says_what_is_known() {
    let t = with_vrcx();
    let text = |on: bool, installed: bool, path: Option<&str>| {
        let vrcx = Vrcx {
            path: path.map(String::from),
            installed,
            ..Default::default()
        };
        t.vrcx(move || Ok(vrcx.clone()));
        t.set_setting("use_vrcx", json!(!on)).unwrap();
        t.set_setting("use_vrcx", json!(on)).unwrap();
        t.vrcx_status().text
    };
    assert_eq!(text(false, true, None), "VRCX is on this PC.");
    assert!(text(false, false, None).starts_with("VRCX wasn't found"));
    assert!(text(true, true, None).contains("its database wasn't found"));
    assert_eq!(text(true, true, Some(OLD)), format!("VRCX database: {OLD}"));
}
#[test]
fn an_avatar_first_seen_while_running_gets_its_vrcx_details() {
    let t = with_vrcx();
    let url = "https://api.vrchat.cloud/new.png";
    let reads = Arc::new(Mutex::new(0));
    let count = reads.clone();
    t.vrcx(move || {
        *lock(&count) += 1;
        let row = VrcxRow {
            url: url.into(),
            ..Default::default()
        };
        Ok(Vrcx {
            rows: HashMap::from([(B.into(), row)]),
            ..found()
        })
    });
    lock(&t.world.avatars).push(avatar(B, ""));
    t.wears(B);
    assert_eq!(*lock(&reads), 1);
    assert_eq!(t.picture_url(B).unwrap(), url);
    assert_eq!(t.picture_url(A).unwrap(), "");
    t.wears(B);
    assert_eq!(*lock(&reads), 1);
    t.set_setting("use_vrcx", json!(false)).unwrap();
    assert_eq!(t.picture_url(B), None);
    assert!(!t.may_show_pictures());
}

fn with_vrcxd(origin: &str) -> Test {
    let t = Test::start(profile(
        json!({"settings": {"use_vrcxd": true, "vrcxdOrigin": origin}}),
    ));
    let fox = json!([{"id": A, "name": "Fox", "author": "Maker", "own": false, "sources": [],
        "lastWorn": "2026-12-01T10:00:00Z"}]);
    let fox: Vec<VrcxdAvatar> = serde_json::from_value(fox).unwrap();
    *lock(&t.world.vrcxd) = Arc::new(move || Ok(fox.clone()));
    t.wears(A);
    t
}
#[test]
fn vrcxd_is_only_asked_when_told_to_and_vrcxs_dates_stay() {
    let t = with_vrcxd(SERVER);
    t.vrcx(|| {
        let row = VrcxRow {
            uploaded: "2020".into(),
            updated: "2021".into(),
            ..Default::default()
        };
        Ok(Vrcx {
            rows: HashMap::from([(A.into(), row)]),
            ..Default::default()
        })
    });
    assert_eq!(t.avatars()[0].name, "Unnamed");
    let rows = t.vrcxd_refresh().unwrap();
    let row = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(
        (&row["name"], &row["author"]),
        (&json!("Fox"), &json!("Maker"))
    );
    assert_eq!(row["lastWorn"], "2026-12-01T10:00:00.000Z");
    assert_eq!(
        (&row["uploaded"], &row["updated"]),
        (&json!("2020"), &json!("2021"))
    );
    assert_eq!(t.shows()["avatar"]["name"], "Fox");
    assert!(t.vrcxd_refresh().is_none(), "once a minute");
    t.set_setting("use_vrcxd", json!(false)).unwrap();
    assert_eq!(t.shows()["avatar"]["name"], "Unnamed");
}
#[test]
fn a_changed_vrcxd_server_needs_a_new_approval() {
    let t = with_vrcxd("https://old.example");
    assert_eq!(t.shows()["settings"]["use_vrcxd"], false);
    assert!(t.vrcxd_refresh().is_none());
    t.set_setting("use_vrcxd", json!(true)).unwrap();
    assert_eq!(t.saved()["settings"]["vrcxdOrigin"], SERVER);
    assert_eq!(t.vrcxd_refresh().unwrap().len(), 1);
}
#[test]
fn a_vrcxd_server_that_is_down_changes_nothing_but_the_note() {
    let t = with_vrcxd(SERVER);
    *lock(&t.world.vrcxd) = Arc::new(|| Err("VRCXD did not answer".into()));
    assert!(t.vrcxd_refresh().is_none());
    let state = t.shows();
    assert_eq!((&state["notice"], &state["log"]), (&json!(""), &json!([])));
    assert_eq!(state["avatar"]["name"], "Unnamed");
    assert_eq!(t.vrcxd_note(), "VRCXD did not answer");
}

#[test]
fn an_import_asks_first_backs_up_and_puts_everything_back_when_saving_fails() {
    let t = Test::worn(profile(json!({
        "aliases": {A: "vixen"}, "renames": {"Hat": "Cap"},
        "presets": [{"name": "Winter", "global": true, "steps": [{"param": "Hat", "value": true}]}],
    })));
    let steps = json!([{"param": "Hat", "type": "Bool", "value": true}]);
    let file = json!({
        "format": "v2osc-setup", "version": 1, "aliases": {A: ["fox"]}, "menus": {"Tail": "Back"},
        "renames": {"Hat": "Lid"}, "presets": [{"name": "Snow", "steps": steps}],
    });
    let choose = |text: &str| *lock(&t.world.file) = Some(text.into());
    assert!(t.export_setup("").unwrap().starts_with("Saved C:"));
    let exported = lock(&t.world.exported).clone();
    assert_eq!(exported["aliases"], json!({A: ["vixen"]}));
    assert!(
        t.export_setup("avtr_gone")
            .unwrap_err()
            .contains("can't be read")
    );
    assert_eq!(t.read_setup(), Ok(None));
    assert!(t.apply_setup(Merge::Keep).is_err());
    choose("{}");
    assert!(t.read_setup().unwrap_err().contains("not a V2OSC setup"));

    choose(&file.to_string());
    let before = serde_json::to_string(&t.editor(A)).unwrap();
    let found = t.read_setup().unwrap().unwrap();
    assert!(found.added > 0 && found.conflicts > 0);
    assert_eq!(t.saved(), Value::Null, "nothing yet");
    *lock(&t.world.save_error) = Some("disk full".into());
    assert_eq!(t.apply_setup(Merge::Replace).unwrap_err(), "disk full");
    assert_eq!(serde_json::to_string(&t.editor(A)).unwrap(), before);
    assert_eq!(t.avatars()[0].voice, "vixen");
    t.export_setup("").unwrap();
    assert_eq!(*lock(&t.world.exported), exported);

    *lock(&t.world.save_error) = None;
    t.set_setting("listening", json!(true)).unwrap();
    let done = t.apply_setup(Merge::Keep).unwrap();
    assert!(done.paused);
    assert_eq!(t.shows()["settings"]["listening"], false);
    assert_eq!(t.saved()["settings"]["listening"], false);
    assert!(!t.ears.open.load(Ordering::SeqCst));
    assert_eq!(done.backup.unwrap(), "before-setup-import-x.json");
    assert_eq!(t.saved()["menus"]["Tail"], "Back");
    assert_eq!(t.saved()["aliases"][A], "vixen, fox");
    let saves = lock(&t.world.saves).len();
    assert_eq!(t.apply_setup(Merge::Keep).unwrap().backup, None);
    assert_eq!(lock(&t.world.saves).len(), saves);

    // The app's own commands are refused, with the group switched off or on.
    let taken = json!({"format": "v2osc-setup", "version": 1,
        "presets": [{"name": "Jump", "steps": steps}]});
    choose(&taken.to_string());
    for on in [false, true] {
        t.set_group("moves", on).unwrap();
        assert_eq!(t.read_setup().unwrap().unwrap().reserved, 1);
    }
}
#[test]
fn an_automatic_import_says_what_was_damaged() {
    let notice = |damaged: &[&str]| {
        let t = Test::start(Fake {
            python: Some(json!({"settings": {"theme": "forest", "listening": true}})),
            damaged: damaged.iter().map(|d| (*d).into()).collect(),
            ..Default::default()
        });
        assert_eq!(t.shows()["settings"]["theme"], "forest");
        assert_eq!(t.shows()["settings"]["listening"], false);
        assert_eq!(t.saved()["settings"]["listening"], false);
        t.shows()["notice"].as_str().unwrap().to_owned()
    };
    let fine = "Imported Python settings. Review permissions and audio before resuming.";
    assert_eq!(notice(&[]), fine);
    assert_eq!(
        notice(&["menus.json: EOF", "avatars/avtr_b.json: EOF"]),
        format!(
            "{fine} Left out, because it is damaged: menus.json: EOF, avatars/avtr_b.json: EOF"
        )
    );
}
#[test]
fn python_settings_replace_the_profile_after_a_copy() {
    let t = Test::worn(Fake {
        python: Some(json!({
            "importedFrom": "C:/python", "setups": {A: {"controls": [], "presets": []}},
            "settings": {"listening": true, "remote": true, "wake": "fox"},
        })),
        ..profile(json!({"aliases": {A: "vixen"}}))
    });
    assert_eq!(
        t.import_python(),
        Err("Choose the Python folder first.".into())
    );
    let found = t.choose_python().unwrap().unwrap();
    assert_eq!((found.setups, &*found.imported_from), (1, "C:/python"));
    assert_eq!(t.saved(), Value::Null);
    *lock(&t.world.save_error) = Some("disk full".into());
    assert_eq!(t.import_python(), Err("disk full".into()));
    assert_eq!(t.avatars()[0].voice, "vixen");
    *lock(&t.world.save_error) = None;
    t.press(A, "Hat", json!(true));
    t.import_python().unwrap();
    assert_eq!(*lock(&t.world.copies), ["before-import-x.json"; 2]);
    let s = t.shows();
    assert_eq!(s["settings"]["wake"], "fox");
    assert_eq!(s["settings"]["listening"], false);
    assert_eq!(t.saved()["settings"]["listening"], false);
    assert_eq!(
        s["settings"]["remote"], false,
        "that was allowed for another server"
    );
    assert_eq!(s["log"], json!([]));
    assert_eq!(t.saved()["aliases"], json!({}));
}

#[test]
fn the_next_start_listens_only_if_you_left_it_listening() {
    // What V2OSC does when opened again with what it saved.
    let again = |t: &Test| {
        let saved = t.saved();
        let next = Test::start(profile(saved));
        let listening = next.shows()["settings"]["listening"] == true;
        assert_eq!(next.ears.open.load(Ordering::SeqCst), listening);
        listening
    };
    let t = Test::start(Fake::default());
    assert!(!t.ears.open.load(Ordering::SeqCst), "paused at first");
    t.set_setting("listening", json!(true)).unwrap();
    assert!(again(&t));
    t.set_setting("listening", json!(false)).unwrap();
    assert!(!again(&t));

    // A pause another program caused isn't your choice, also when it was saved.
    t.set_setting("listening", json!(true)).unwrap();
    Host::rival(&*t.engine, AGENT, true);
    t.set_setting("theme", json!("forest")).unwrap();
    assert_eq!(t.saved()["settings"]["listening"], false);
    assert!(again(&t));
}
#[test]
fn every_start_allows_only_the_servers_you_know() {
    let settings = |stt: &str| {
        let t = Test::start(profile(json!({"settings": {
            "listening": true, "remote": true, "retryRemote": true, "feedback": true,
            "sttOrigin": stt, "ttsOrigin": "",
        }})));
        let s = t.shows();
        assert_eq!(s["message"], "Record sends audio to https://stt.example");
        s["settings"].clone()
    };
    let same = settings("https://stt.example");
    assert_eq!(same["listening"], true);
    assert_eq!(
        [&same["remote"], &same["retryRemote"], &same["feedback"]],
        [true; 3]
    );
    let other = settings("https://old.example");
    assert_eq!([&other["remote"], &other["retryRemote"]], [false; 2]);
    assert_eq!(other["feedback"], true);
    let t = Test::with(Fake::default(), Providers::default());
    assert_eq!(t.shows()["message"], "Record uses offline Vosk");
    assert_eq!(t.shows()["settings"]["use_vrcxd"], false);
}
#[test]
fn a_profile_that_cannot_be_read_is_never_overwritten_without_a_copy() {
    for broken in [Err("expected value".to_owned()), Ok(Some(json!([1])))] {
        let t = Test::start(Fake {
            profile: Mutex::new(broken),
            python: Some(json!({"settings": {"theme": "forest"}})),
            ..Default::default()
        });
        let s = t.shows();
        assert!(
            s["notice"]
                .as_str()
                .unwrap()
                .contains("kept as unreadable-1.json")
        );
        assert_ne!(
            s["settings"]["theme"], "forest",
            "Python's are for the first start"
        );
        t.set_setting("theme", json!("forest")).unwrap();
        assert_eq!(t.saved()["settings"]["theme"], "forest");
    }
    let t = Test::start(Fake {
        profile: Mutex::new(Err("Access is denied".into())),
        unreadable: Err("Access is denied".into()),
        ..Default::default()
    });
    assert!(
        t.shows()["notice"]
            .as_str()
            .unwrap()
            .contains("Nothing is saved")
    );
    let e = t.set_setting("theme", json!("forest")).unwrap_err();
    assert!(e.contains("Nothing is saved"));
    assert_eq!(t.saved(), Value::Null);
}
#[test]
fn settings_are_checked() {
    let t = Test::start(Fake::default());
    for (key, value) in [
        ("nonsense", json!(1)),
        ("other", json!({})),
        ("vrcx_path", json!("//server/share")),
        ("vrcxdOrigin", json!(SERVER)),
        ("sttOrigin", json!("")),
        ("ttsOrigin", json!("")),
        ("use_vrcx", json!("true")),
        ("use_vrcx", json!(1)),
        ("listening", json!(null)),
        ("mode", json!("always")),
        ("wait", json!("8")),
        ("volume", json!(101)),
        ("theme", json!(["forest"])),
        ("widths", json!({"a": "wide"})),
        ("wake", json!(7)),
    ] {
        let result = t.set_setting(key, value.clone());
        assert!(result.is_err(), "{key} {value} {result:?}");
    }
    assert_eq!(t.set_setting("wake", json!(" ?! ")), Ok(false));
    assert_eq!(t.saved(), Value::Null);
    for (key, value) in [
        ("wait", json!(12)),
        ("volume", json!(0)),
        ("widths", json!({"a": 120, "b": 80.5})),
        ("mode", json!("stay")),
        ("wake", json!("Hey Fox")),
        ("mic", json!("Mic")),
        ("use_vrcx", json!(true)),
    ] {
        assert_eq!(t.set_setting(key, value.clone()), Ok(true), "{key}");
        assert_eq!(t.saved()["settings"][key], value, "{key}");
    }
    for (seconds, kept) in [(-1., 1), (0., 1), (2.4, 2), (31., 30), (1e300, 30)] {
        assert_eq!(t.set_setting("wait", json!(seconds)), Ok(true));
        assert_eq!(t.saved()["settings"]["wait"], kept);
    }
    assert!(t.set_group("nonsense", true).is_err());
    assert!(
        t.set_auto("nonsense", String::new(), String::new(), false)
            .is_err()
    );
    assert_eq!(Host::vocabulary(&*t.engine)[0], "hey fox");
}
#[test]
fn a_failed_save_of_the_editor_is_taken_back() {
    let t = Test::worn(Fake::default());
    let before = t.editor(A).unwrap();
    let mut controls = before.controls.clone();
    controls[0].name = "Cap".into();
    *lock(&t.world.save_error) = Some("disk full".into());
    let result = t.save(A, controls.clone(), vec![], &SaveActions::default());
    assert_eq!(result.err().unwrap(), "disk full");
    assert_eq!(t.editor(A).unwrap().controls[0].name, "Hat");
    *lock(&t.world.save_error) = None;
    let saved = save(&t, controls, vec![]);
    assert_eq!(saved.editor.controls[0].name, "Cap");
    t.hears("computer cap on").unwrap();
    assert_eq!(t.value(HAT), true);
    assert!(
        t.save("avtr_abc", vec![], vec![], &SaveActions::default())
            .is_err()
    );
    assert_eq!(t.defaults(A, vec![]).unwrap()[0].name, "Hat");
    assert!(t.editor("avtr_abc").is_none() && t.defaults("avtr_abc", vec![]).is_none());
}
#[test]
fn voice_names() {
    let t = Test::start(Fake {
        avatars: Mutex::new(vec![avatar(A, ""), avatar(B, "")]),
        ..Default::default()
    });
    assert_eq!(t.set_voice_name(A, "Fox, vixen").unwrap(), "");
    assert_eq!(
        t.set_voice_name(B, "VIXEN").unwrap(),
        "Duplicate voice name"
    );
    let old = [(A, "old"), ("avtr_abc", "wolf")].map(|(a, b)| (a.into(), b.into()));
    t.adopt_aliases(old.into()).unwrap();
    let saved = t.saved();
    assert_eq!(saved["aliases"][A], "Fox, vixen");
    assert_eq!(saved["aliases"]["avtr_abc"], "wolf");
}
#[test]
fn saves_keep_their_order_and_the_last_one_survives_the_end() {
    let t = Test::start(Fake::default());
    let (go, gate) = channel();
    *lock(&t.world.gate) = Some(gate);
    let themes = ["one", "two", "three", "four"];
    for theme in themes {
        t.act(|s| {
            s.db().settings.theme = theme.into();
            s.persist();
        });
    }
    let copied = t.act(|s| {
        s.db().settings.theme = "five".into();
        s.saver.ticket(s.db.clone(), Some("before-"))
    });
    for _ in 0..5 {
        go.send(()).unwrap();
    }
    assert_eq!(copied.wait(), Ok(Some("before-x.json".into())));
    t.finish();
    let saves = lock(&t.world.saves).clone();
    let saved: Vec<_> = saves.iter().map(|s| &s["settings"]["theme"]).collect();
    assert_eq!(saved.last().unwrap(), &"five");
    assert_eq!(
        saved[saved.len() - 2],
        "four",
        "the copy needs it on the disk"
    );
    let mut order = themes.iter().chain(&["five"]);
    assert!(saved.iter().all(|s| order.any(|o| *s == o)), "{saved:?}");

    // Nobody waits for this one, so the error is told.
    *lock(&t.world.save_error) = Some("disk full".into());
    drop(go);
    t.act(|s| s.persist());
    t.finish();
    assert_eq!(t.shows()["notice"], "disk full");
}
#[test]
fn the_thread_reacts_by_itself_and_then_rests() {
    let t = Test::worn(Fake::default());
    t.submit("computer hat on");
    save(
        &t,
        t.editor(A).unwrap().controls,
        vec![preset("Summer", "Coat")],
    );
    t.set_auto("afk", "Summer".into(), String::new(), false)
        .unwrap();
    t.engine.run();
    let until = |done: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end);
            *lock(&t.clock) = Instant::now() + Duration::from_secs(4);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    t.osc.update(|live| live.observed(AFK.into(), json!(true)));
    until(&|| t.value(COAT) == true);
    until(&|| {
        t.events("snapshot")
            .iter()
            .any(|s| s["live"]["states"]["AFK"] == true)
    });
}
/// Run with `cargo test --release -- --ignored --nocapture measure`.
#[test]
#[ignore = "measures, checks nothing"]
fn measure() {
    let names: Vec<_> = (0..500)
        .map(|i| format!("Toggle {}", v2osc_core::text::words(i)))
        .collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let t = Test::start(Fake {
        avatars: Mutex::new(vec![with_params(A, "", &names)]),
        ..Default::default()
    });
    t.wears(A);
    let time = |what: &str, f: &mut dyn FnMut()| {
        let start = Instant::now();
        for _ in 0..20 {
            f();
        }
        println!("{what}: {:?}", start.elapsed() / 20);
    };
    time("prepare the avatar", &mut || {
        t.act(|s| {
            s.worn = None;
            s.worn();
        })
    });
    time("command", &mut || {
        t.hears("computer toggle four hundred ninety nine on")
            .unwrap();
    });
    time("no command", &mut || {
        t.hears("computer make me a sandwich").ok();
    });
    time("second try", &mut || {
        t.heard(
            "computer toggles four hundred ninety on",
            false,
            true,
            t.osc.now(),
        )
        .ok();
    });
    time("snapshot", &mut || {
        t.state();
    });
    let view = t.editor(A).unwrap();
    assert!(view.controls.iter().all(setup::active));
    t.wait(10000);
    println!("next wake-up when idle: {:?}", t.tick());
    // VRChat tells how you move about 60 times a second, for each of a handful of parameters.
    time("300 values from VRChat", &mut || {
        for i in 0..300 {
            let value = json!(f64::from(i) / 300.);
            let address = format!("/avatar/parameters/Velocity{}", i % 5);
            t.osc.update(|live| live.observed(address, value));
            if i % 50 == 0 {
                t.step();
            }
        }
    });
}

#[test]
fn a_menu_is_renamed_by_the_name_it_shows() {
    let mut a = with_params(A, "", &["Hat", "Coat", "Tail"]);
    let menus = ["Clothes", "Head", "Other"];
    for (control, menu) in a.controls.iter_mut().zip(menus) {
        control.menu = Some(menu.into());
        control.menu_was = Some(menu.into());
    }
    let mut b = avatar(B, "");
    b.controls[0].menu = Some("Outfit".into());
    let t = Test::start(Fake {
        avatars: Mutex::new(vec![a, b]),
        ..Default::default()
    });
    let rename = |menu: &str, name: &str| t.rename_menu(A, menu, name).unwrap();
    let shown = |r: &Renamed| {
        let controls = &r.editor.as_ref().unwrap().controls;
        let menus = controls.iter().map(|c| c.menu.clone().unwrap());
        menus.collect::<Vec<_>>()
    };
    let done = rename("Clothes", "  My   outfit ");
    assert_eq!((&*done.name, &*done.warning), ("My outfit", ""));
    assert_eq!(shown(&done), ["My outfit", "Head", "Other"]);
    let saves = lock(&t.world.saves).len();

    let taken = rename("My outfit", "Head");
    assert_eq!(taken.name, "My outfit");
    assert_eq!(taken.warning, "This avatar already has a menu called Head.");
    assert_eq!(shown(&taken), ["My outfit", "Head", "Other"]);
    for (menu, name) in [("Head", "Other"), ("Other", "Things"), ("Gone", "Things")] {
        let refused = rename(menu, name);
        assert_eq!(refused.name, menu);
        assert_eq!(refused.warning, "This menu cannot be renamed.");
    }
    let gone = t.rename_menu("avtr_abc", "Head", "Hair").unwrap();
    assert!(gone.editor.is_none() && gone.warning.contains("can't be read"));
    assert_eq!(lock(&t.world.saves).len(), saves);

    // Its own name can be in use by now.
    assert_eq!(rename("Head", "Clothes").warning, "");
    let back = rename("My outfit", "");
    assert_eq!(
        back.warning,
        "This avatar already has a menu called Clothes."
    );
    assert_eq!(rename("Clothes", "").name, "Head");
    assert_eq!(rename("My outfit", "").name, "Clothes");
    assert_eq!(t.saved()["menus"], json!({"Clothes": "", "Head": ""}));

    // The name of a menu that is only on another avatar is free, and so is that of removed rows.
    assert_eq!(rename("Clothes", "Outfit").warning, "");
    let mut v = t.editor(A).unwrap();
    v.controls[1].removed = true;
    save(&t, v.controls, vec![]);
    let all = rename("Outfit", "Head");
    assert_eq!(all.warning, "");
}
#[test]
fn names_are_reset_in_the_order_of_the_editor() {
    let t = Test::start(Fake::default());
    let mut rows = t.editor(A).unwrap().controls;
    rows[0].name = "Cap".into();
    rows.reverse();
    let reset = t.defaults(A, rows).unwrap();
    let names: Vec<_> = reset.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Coat", "Hat"]);
    assert_eq!(t.saved(), Value::Null);
}
#[test]
fn what_was_said_to_the_last_avatar_does_nothing_to_this_one() {
    let t = Test::worn(Fake::default());
    let heard_under = Host::generation(&*t.engine);
    t.osc.update(|live| live.wear(A.into()));
    t.osc.update(|live| live.observed(HAT.into(), json!(false)));
    for second in [false, true] {
        let text = "computer hat on";
        let result = Host::interpret(&*t.engine, text, true, second, t.osc.now(), heard_under);
        assert_eq!(result, Ok(Outcome::Done));
    }
    assert_eq!((t.count(), &t.shows()["heard"]), (0, &json!("")));
    t.hears("computer hat on").unwrap();
    assert_eq!(t.count(), 1);
}
#[test]
fn snapshots_are_numbered_and_the_number_is_no_change() {
    let t = Test::worn(Fake::default());
    let first = t.shows()["seq"].as_u64().unwrap();
    assert_eq!(t.shows()["seq"], first + 1);
    t.wait(200);
    t.wait(200);
    t.events("snapshot");
    t.clear_log();
    t.wait(200);
    assert_eq!(t.events("snapshot").len(), 0);
    t.says(HAT, json!(true));
    let sent = &t.events("snapshot")[0];
    assert!(sent["seq"].as_u64().unwrap() > first + 1);
    assert_eq!(sent["controls"][0]["value"], true);
    assert!(t.shows()["seq"].as_u64() > sent["seq"].as_u64());
}
#[test]
fn vrcx_is_not_missing_before_it_was_looked_for() {
    let t = Test::unread(Fake::default(), Providers::default());
    let (finish, began, read) = slow();
    t.vrcx(move || {
        read();
        Ok(found())
    });
    assert_eq!(t.shows()["vrcxReads"], 0);
    std::thread::scope(|scope| {
        let finish = finish;
        let reading = scope.spawn(|| t.database());
        began.recv().unwrap();
        let status = scope.spawn(|| t.vrcx_status());
        std::thread::sleep(Duration::from_millis(50));
        assert!(!status.is_finished());
        assert_eq!(t.shows()["vrcxReads"], 0, "nothing else waits");
        finish.send(()).unwrap();
        assert_eq!(status.join().unwrap().path.unwrap(), OLD);
        reading.join().unwrap();
    });
    assert_eq!(t.shows()["vrcxReads"], 1);
    // A page is told, so it can ask for pictures again.
    t.wait(200);
    t.wait(200);
    t.events("snapshot");
    t.vrcx(|| Ok(found()));
    t.database();
    t.tick();
    assert_eq!(t.events("snapshot")[0]["vrcxReads"], 2);
}

/// Lets go of one save at a time, and says when each began.
fn step_by_step(t: &Test) -> (Sender<()>, Receiver<()>) {
    let (go, gate) = channel();
    let (began, on_begin) = channel();
    *lock(&t.world.gate) = Some(gate);
    *lock(&t.world.began) = Some(began);
    (go, on_begin)
}
fn python() -> Test {
    let t = Test::start(Fake {
        python: Some(json!({"importedFrom": "C:/python", "settings": {"wake": "fox"}})),
        ..profile(json!({"aliases": {A: "vixen"}}))
    });
    t.choose_python().unwrap();
    t
}
#[test]
fn a_refused_import_is_not_saved_by_a_change_made_meanwhile() {
    let file = json!({"format": "v2osc-setup", "version": 1, "menus": {"Tail": "Back"}});
    let import: [fn(&Test) -> Option<String>; 3] = [
        |t| t.import_python().err(),
        |t| t.apply_setup(Merge::Keep).err(),
        |t| {
            let mut controls = t.editor(A).unwrap().controls;
            controls[0].name = "Refused".into();
            let actions = SaveActions::default();
            t.save(A, controls, vec![], &actions).err()
        },
    ];
    for import in import {
        let t = python();
        *lock(&t.world.file) = Some(file.to_string());
        t.read_setup().unwrap();
        let (go, began) = step_by_step(&t);
        *lock(&t.world.save_error) = Some("disk full".into());
        std::thread::scope(|scope| {
            // Let go of when an assertion fails, or the other thread would wait for ever.
            let go = go;
            let result = scope.spawn(|| import(&t));
            began.recv().unwrap();
            // Nothing of it is in use before it is saved.
            assert_eq!(t.shows()["settings"]["wake"], "computer");
            t.act(|s| {
                s.db().settings.theme = "forest".into();
                s.persist();
            });
            go.send(()).unwrap();
            began.recv().unwrap();
            *lock(&t.world.save_error) = None;
            go.send(()).unwrap();
            assert_eq!(result.join().unwrap().unwrap(), "disk full");
        });
        let saved = t.saved();
        assert_eq!(saved["settings"]["theme"], "forest");
        assert_eq!(saved["settings"]["wake"], "computer");
        assert_eq!(saved["aliases"][A], "vixen");
        let saved = saved.to_string();
        assert!(!saved.contains("Back") && !saved.contains("Refused"));
    }
}
#[test]
fn a_change_made_during_an_import_is_kept() {
    let t = python();
    let file = json!({"format": "v2osc-setup", "version": 1, "menus": {"Tail": "Back"}});
    *lock(&t.world.file) = Some(file.to_string());
    t.read_setup().unwrap();
    let during = |import: &(dyn Fn() + Sync), theme: &str| {
        let (go, began) = step_by_step(&t);
        std::thread::scope(|scope| {
            let go = go;
            let result = scope.spawn(import);
            began.recv().unwrap();
            t.act(|s| {
                s.db().settings.theme = theme.into();
                s.persist();
            });
            // The import, that change, and the import again.
            for _ in 0..3 {
                go.send(()).unwrap();
            }
            result.join().unwrap();
        });
        *lock(&t.world.gate) = None;
        *lock(&t.world.began) = None;
        let saves = lock(&t.world.saves);
        saves[saves.len() - 2..].to_vec()
    };
    let setup = during(&|| drop(t.apply_setup(Merge::Keep).unwrap()), "forest");
    assert_eq!(setup[1]["settings"]["theme"], "forest");
    assert_eq!(setup[1]["menus"]["Tail"], "Back");
    assert_eq!(t.shows()["settings"]["theme"], "forest");
    // Python's settings replace yours, so there the copy made right before has it.
    let python = during(&|| t.import_python().unwrap(), "candle");
    assert_eq!(python[0]["settings"]["theme"], "candle");
    assert_eq!(python[1]["settings"]["wake"], "fox");
    let copies = lock(&t.world.copies);
    let made = |name: &str| copies.iter().filter(|c| c.starts_with(name)).count();
    assert_eq!((made("before-setup"), made("before-import")), (2, 2));
}
#[test]
fn every_failed_save_is_shown_once() {
    let changes: [fn(&Test) -> bool; 11] = [
        |t| {
            let none = String::new;
            t.set_auto("afk", none(), none(), true).is_err()
        },
        |t| t.set_setting("use_vrcx", json!(true)).is_err(),
        |t| t.set_setting("theme", json!("forest")).is_err(),
        |t| t.set_group("moves", true).is_err(),
        |t| t.set_voice_name(A, "fox").is_err(),
        |t| t.save_height(Some(2.)).is_err(),
        |t| t.save_chat(vec![], true).is_err(),
        |t| t.rename_menu(A, "Clothes", "Outfit").is_err(),
        |t| t.save(A, vec![], vec![], &SaveActions::default()).is_err(),
        |t| t.choose_vrcx(true).is_some_and(|e| e == "disk full"),
        |t| t.import_python().is_err(),
    ];
    for (i, change) in changes.iter().enumerate() {
        let t = python();
        *lock(&t.world.save_error) = Some("disk full".into());
        assert!(change(&t), "{i}");
        t.finish();
        let s = t.shows();
        assert_eq!(s["message"], "disk full", "{i}");
        assert_eq!(s["log"].as_array().unwrap().len(), 1, "{i}");
    }
}
#[test]
fn trying_a_control_follows_its_extras_to_another_tag() {
    let names = ["Hat", "Coat", "Hue:Float"];
    for tag in ["VF9_", "VF_a1b2c3d4_"] {
        let world = Fake {
            avatars: Mutex::new(vec![with_params(A, tag, &names)]),
            ..Fake::default()
        };
        let t = Test::start(world);
        t.wears(A);
        lock(&t.sent).clear();
        // As saved on an earlier upload. A slider can't take a switch's value.
        let extra = ["VF1_Coat".to_owned(), "VF1_Hue".to_owned()];
        assert_eq!(t.try_param(A, &format!("{tag}Hat"), &extra), "Sent");
        let mut sent: Vec<_> = lock(&t.sent).iter().map(|m| m.0.clone()).collect();
        sent.sort();
        let on = |key| format!("/avatar/parameters/{tag}{key}");
        assert_eq!(sent, [on("Coat"), on("Hat")]);
    }
}
