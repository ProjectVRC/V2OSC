//! Everything V2OSC does, whether or not a page is open: it owns the profile, the avatars and what
//! is going on, and tells the pages. The only lock is around `State`. It is never held while
//! calling `Speaker`, the network, a dialog or the disk.

mod act;
mod files;
mod profile;
mod saver;
mod settings;
mod snapshot;
#[cfg(test)]
mod tests;
mod voice;
mod watch;
mod worn;

pub use act::{Extras, Sent};
pub use files::{Applied, PythonSettings, Renamed, Saved, VrcxStatus};

use crate::{
    Result,
    audio::{self, Host, Outcome, Sound},
    controls::Change,
    osc::{Osc, lock},
};
use indexmap::IndexMap;
use saver::Saver;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use v2osc_core::{
    library::{Catalog, VrcxRow, VrcxdAvatar},
    model::{Avatar, ChatRow, Profile, Settings, Values},
    share::SetupFile,
};
use worn::Worn;

/// The speech services and VRCXD server that are set up, by address. "" when there is none.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Providers {
    pub stt: String,
    pub tts: String,
    pub local_whisper: bool,
    pub vrcxd: Server,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub origin: String,
    pub problem: String,
}
/// What was found of VRCX.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Vrcx {
    pub path: Option<String>,
    pub rows: HashMap<String, VrcxRow>,
    pub installed: bool,
    pub problem: String,
}

/// Files, dialogs, other programs and the pages. Tests put their own behind it.
pub trait World: Send + Sync + 'static {
    fn emit(&self, event: &'static str, json: String);
    /// The time of day as the user writes it.
    fn clock(&self) -> String;

    /// None when there is no profile yet.
    fn load(&self) -> Result<Option<Value>>;
    fn save(&self, profile: &[u8]) -> Result<()>;
    /// Copies the saved profile beside itself. Returns the copy's name, or None without a profile.
    fn backup(&self, prefix: &str) -> Result<Option<String>>;
    /// Copies a profile that can't be used, once. Returns the copy's name.
    fn keep_unreadable(&self) -> Result<String>;

    /// The avatars VRChat has files for. `fix` tells whether repairing the next one is allowed.
    fn scan(&self, fix: &dyn Fn() -> bool) -> Result<Vec<Avatar>>;
    /// The Python app's settings, and what is wrong with the files that were left out.
    fn find_python(&self) -> Result<Option<(Value, Vec<String>)>>;
    /// Asks for the Python app's folder.
    fn choose_python(&self) -> Result<Option<Value>>;
    /// Asks where to save a setup. Returns where that was.
    fn export(&self, text: &str) -> Result<Option<String>>;
    /// Asks for a setup file and reads it.
    fn import(&self) -> Result<Option<String>>;
    fn vrcx(&self, settings: &Settings, wanted: HashSet<String>) -> Result<Vrcx>;
    /// Asks for VRCX's database. Only a file that works is returned.
    fn choose_vrcx(&self) -> Result<Option<String>>;
    /// `allowed` is asked again before each request.
    fn vrcxd(&self, allowed: &(dyn Fn() -> bool + Sync)) -> Result<Vec<VrcxdAvatar>>;
}

/// `Audio`, or what tests put in its place.
pub trait Speaker: Send + Sync + 'static {
    fn start(&self);
    fn stop(&self);
    fn record(&self);
    fn recording(&self) -> bool;
    fn insist(&self);
    fn status(&self) -> audio::Status;
    fn microphones(&self) -> Vec<String>;
    fn speakers(&self) -> Vec<String>;
    fn default_microphone(&self) -> String;
    fn default_speaker(&self) -> String;
    fn chime(&self, sound: Sound, force: bool);
    fn speak(&self, text: &str);
}
impl Speaker for audio::Audio {
    fn start(&self) {
        self.start()
    }
    fn stop(&self) {
        self.stop()
    }
    fn record(&self) {
        self.record()
    }
    fn recording(&self) -> bool {
        self.recording()
    }
    fn insist(&self) {
        self.insist()
    }
    fn status(&self) -> audio::Status {
        self.status()
    }
    fn microphones(&self) -> Vec<String> {
        self.microphones()
    }
    fn speakers(&self) -> Vec<String> {
        self.speakers()
    }
    fn default_microphone(&self) -> String {
        self.default_microphone()
    }
    fn default_speaker(&self) -> String {
        self.default_speaker()
    }
    fn chime(&self, sound: Sound, force: bool) {
        self.chime(sound, force)
    }
    fn speak(&self, text: &str) {
        self.speak(text)
    }
}

/// What to do once the lock is let go.
enum Effect {
    Stop,
    Start,
    Chime(Sound),
    Speak(String),
    Emit(&'static str, String),
}
enum Undo {
    /// What a preset or control changed, and the number its reactions were remembered under.
    Restore {
        id: String,
        before: Vec<Change>,
        generation: u64,
        token: Option<u64>,
    },
    /// Something changed that VRChat had never told the value of.
    Unknown,
    /// VRChat's own controls. None when it can't be taken back.
    Game {
        address: String,
        before: Option<Value>,
        title: String,
    },
    Wear(String),
}
#[derive(Clone, Copy)]
enum Awake {
    Until(Instant),
    Forever,
}
#[derive(Clone, Serialize)]
struct LogEntry {
    time: String,
    /// What was heard, or "" when it wasn't a voice command.
    said: String,
    result: String,
}
struct Pick {
    /// Addresses that changed, newest first.
    list: Vec<String>,
    /// Those that keep changing by themselves.
    noisy: HashSet<String>,
    fresh: bool,
}
/// The avatar the page wants live values of.
struct Reading {
    id: String,
    sent: Option<String>,
    at: Option<Instant>,
    stale: bool,
}

struct State {
    osc: Arc<Osc>,
    world: Arc<dyn World>,
    saver: Arc<Saver>,
    vrcxd_server: bool,

    db: Arc<Profile>,
    avatars: Arc<Vec<Avatar>>,
    catalog: Catalog,
    vrcx: Vrcx,
    /// Goes up with each read of VRCX, so that a slow one can't replace a newer one.
    vrcx_turn: u64,
    vrcx_reads: u64,
    worn: Option<Arc<Worn>>,

    // What VRChat said when we last looked.
    avatar: String,
    generation: u64,
    values: Values,
    port_error: String,

    history: VecDeque<Undo>,
    log: VecDeque<LogEntry>,
    message: String,
    notice: String,
    heard: String,
    /// The voice command being carried out.
    said: String,
    rival: String,
    awake: Option<Awake>,
    expired: Option<Instant>,
    /// The avatar we asked for, until VRChat confirms it or it takes too long.
    wearing: Option<(String, Instant)>,
    /// What an Automatic rule changed, by rule and address.
    restores: HashMap<String, IndexMap<String, Change>>,
    /// When VRChat told us of this avatar.
    loaded_at: Option<Instant>,
    /// The last three times each parameter changed, not counting what we sent.
    recent: HashMap<String, VecDeque<Instant>>,
    /// What each parameter was when it last counted as changed.
    counted: HashMap<String, f64>,
    /// When we last sent to each parameter.
    sent_at: HashMap<String, Instant>,
    pick: Option<Pick>,
    reading: Option<Reading>,
    /// Counts what can be undone.
    sequence: u64,
    /// The height before the first change on this avatar.
    normal: Option<f64>,
    announcement: Option<(Instant, String)>,
    last_announcement: Option<Instant>,
    /// When you last said something in the chatbox. Announcements don't count.
    last_chat: Option<Instant>,

    python: Option<Profile>,
    setup_file: Option<Arc<SetupFile>>,

    effects: Vec<Effect>,
    /// The pages may have something new to show.
    dirty: bool,
    /// The last snapshot the pages have, and since when.
    shown: String,
    shown_at: Option<Instant>,
    /// Counts the snapshots, so that a page can tell which of two is newer.
    seq: u64,
    rescan: bool,
    next_scan: Instant,
}
impl State {
    /// For changing the profile. Say `persist` afterwards.
    fn db(&mut self) -> &mut Profile {
        self.worn = None;
        Arc::make_mut(&mut self.db)
    }
    fn persist(&mut self) {
        self.saver.save(self.db.clone());
    }
    fn avatar(&self, id: &str) -> Option<&Avatar> {
        self.avatars.iter().find(|a| a.id == id)
    }
    fn set_avatars(&mut self, mut avatars: Vec<Avatar>) {
        self.catalog.name(self.vrcxd_allowed(), &mut avatars);
        self.avatars = Arc::new(avatars);
        self.worn = None;
    }
    fn worn(&mut self) -> Arc<Worn> {
        if let Some(worn) = &self.worn {
            return worn.clone();
        }
        let avatar = self.avatar(&self.avatar);
        let worn = Arc::new(Worn::new(avatar, &self.avatars, &self.db));
        self.worn = Some(worn.clone());
        worn
    }
    fn vrcxd_allowed(&self) -> bool {
        self.vrcxd_server && self.db.settings.use_vrcxd
    }
    fn group(&self, key: &str) -> bool {
        self.db.game.groups.get(key).copied().unwrap_or(false)
    }
    fn note(&mut self, result: &str) {
        self.log.push_front(LogEntry {
            time: self.world.clock(),
            said: self.said.clone(),
            result: result.into(),
        });
        self.log.truncate(100);
    }
    fn error(&mut self, e: &str) {
        self.notice = e.into();
        self.message = e.into();
        self.note(e);
    }
    /// For a call that shows its problems as its answer.
    fn told(&mut self, result: Result<String>) -> String {
        result.unwrap_or_else(|e| {
            self.error(&e);
            e
        })
    }
    fn remember(&mut self, undo: Undo) {
        self.history.push_front(undo);
        self.history.truncate(20);
    }
    fn sleep(&mut self) {
        self.expired = None;
        self.awake = None;
    }
}

pub struct Engine {
    pub providers: Providers,
    osc: Arc<Osc>,
    world: Arc<dyn World>,
    saver: Arc<Saver>,
    audio: OnceLock<Box<dyn Speaker>>,
    state: Mutex<State>,
    /// One scan at a time: it may repair the files it reads.
    scanning: Mutex<()>,
    /// One `replace` at a time, as each begins with what the last one saved.
    replacing: Mutex<()>,
    /// Whether VRCX has been looked for yet.
    looked: (Mutex<bool>, Condvar),
    /// A file dialog is open.
    asking: AtomicBool,
    started: Instant,
}
impl Engine {
    pub fn new(
        world: Arc<dyn World>,
        osc: Arc<Osc>,
        providers: Providers,
        audio: impl FnOnce(Arc<Engine>) -> Box<dyn Speaker>,
    ) -> Arc<Self> {
        let saver = Arc::new(Saver::default());
        let (db, notice) = profile::first(&*world, &saver, &providers);
        let now = osc.now();
        let engine = Arc::new(Engine {
            state: Mutex::new(State {
                osc: osc.clone(),
                world: world.clone(),
                saver: saver.clone(),
                vrcxd_server: !providers.vrcxd.origin.is_empty(),
                db: Arc::new(db),
                avatars: Arc::default(),
                catalog: Catalog::default(),
                vrcx: Vrcx::default(),
                vrcx_turn: 0,
                vrcx_reads: 0,
                worn: None,
                avatar: String::new(),
                generation: 0,
                values: Values::new(),
                port_error: String::new(),
                history: VecDeque::new(),
                log: VecDeque::new(),
                message: greeting(&providers),
                notice,
                heard: String::new(),
                said: String::new(),
                rival: String::new(),
                awake: None,
                expired: None,
                wearing: None,
                restores: HashMap::new(),
                loaded_at: None,
                recent: HashMap::new(),
                counted: HashMap::new(),
                sent_at: HashMap::new(),
                pick: None,
                reading: None,
                sequence: 0,
                normal: None,
                announcement: None,
                last_announcement: None,
                last_chat: None,
                python: None,
                setup_file: None,
                effects: vec![],
                dirty: true,
                shown: String::new(),
                shown_at: None,
                seq: 0,
                rescan: false,
                next_scan: now,
            }),
            providers,
            osc,
            world: world.clone(),
            saver: saver.clone(),
            audio: OnceLock::new(),
            scanning: Mutex::new(()),
            replacing: Mutex::new(()),
            looked: Default::default(),
            asking: AtomicBool::new(false),
            started: now,
        });
        let _ = engine.audio.set(audio(engine.clone()));
        let weak = Arc::downgrade(&engine);
        saver.run(world, move |e| {
            if let Some(engine) = weak.upgrade() {
                engine.act(|s| s.error(e));
            }
        });
        // You left it listening, so carry on.
        if engine.look(|s| s.db.settings.listening)
            && let Some(audio) = engine.audio()
        {
            audio.start();
        }
        engine
    }
    /// Works until the program ends. Without anything to do it sleeps.
    pub fn run(self: &Arc<Self>) {
        let engine = self.clone();
        std::thread::spawn(move || {
            engine.scan();
            engine.database();
        });
        let engine = self.clone();
        std::thread::spawn(move || {
            loop {
                let start = Instant::now();
                // Whatever went wrong, voice control should still be there for the next command.
                let step = std::panic::AssertUnwindSafe(|| engine.step());
                let next = std::panic::catch_unwind(step)
                    .unwrap_or_else(|_| Some(start + Duration::from_secs(1)));
                if engine.wants_scan() {
                    // Hundreds of files take a while, and commands and rules can't wait for them.
                    let engine = engine.clone();
                    std::thread::spawn(move || engine.rescan());
                }
                engine.osc.bell.wait(next, start + SNAPSHOT_GAP);
            }
        });
    }
    /// Everything is saved when this returns.
    pub fn finish(&self) {
        self.saver.flush();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }
    fn audio(&self) -> Option<&dyn Speaker> {
        self.audio.get().map(|a| &**a)
    }
    /// Runs `f` with everything VRChat said so far taken in, then does what came out of it.
    fn enter<T>(&self, changes: bool, f: impl FnOnce(&mut State) -> T) -> T {
        let mut s = self.lock();
        s.sync();
        let result = f(&mut s);
        s.dirty |= changes;
        let ring = s.dirty || s.rescan;
        let effects = std::mem::take(&mut s.effects);
        drop(s);
        self.perform(effects);
        if ring {
            self.osc.bell.now();
        }
        result
    }
    fn act<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        self.enter(true, f)
    }
    fn look<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        self.enter(false, f)
    }
    /// Changes the profile, which is used once it is on the disk.
    fn change<T>(&self, f: impl FnMut(&mut State) -> Result<T>) -> Result<T> {
        self.change_then(f, |_| {})
    }
    /// The same, and `then` runs together with the change. `f` may change only `db`, and runs again
    /// when something else changed that meanwhile. Nothing waits for the disk but the caller.
    fn change_then<T>(
        &self,
        mut f: impl FnMut(&mut State) -> Result<T>,
        then: impl FnOnce(&mut State),
    ) -> Result<T> {
        let _one = lock(&self.replacing);
        let mut then = Some(then);
        loop {
            let (result, old, new, ticket) = self.look(|s| {
                let old = s.db.clone();
                let result = f(s);
                let new = std::mem::replace(&mut s.db, old.clone());
                if Arc::ptr_eq(&old, &new) {
                    return Ok::<_, String>((result?, old, new, None));
                }
                s.worn = None;
                let result = result?;
                let ticket = s.saver.ticket(new.clone(), None);
                Ok((result, old, new, Some(ticket)))
            })?;
            let Some(ticket) = ticket else {
                return Ok(result);
            };
            ticket.wait()?;
            let done = self.act(|s| {
                if !Arc::ptr_eq(&s.db, &old) {
                    return false;
                }
                s.worn = None;
                s.db = new;
                if let Some(then) = then.take() {
                    then(s);
                }
                true
            });
            if done {
                return Ok(result);
            }
        }
    }
    /// Puts what `make` makes of the profile in its place, once that is on the disk, so that nothing
    /// refused by the disk is used or saved later. `copy` keeps the profile there was. `then` runs
    /// together with the change. Returns the copy's name, or None when `make` had nothing to change.
    fn replace(
        &self,
        copy: Option<&'static str>,
        mut make: impl FnMut(&Profile) -> Result<Option<Profile>>,
        then: impl FnOnce(&mut State),
    ) -> Result<Option<Option<String>>> {
        let _one = lock(&self.replacing);
        let mut then = Some(then);
        loop {
            let old = self.look(|s| s.db.clone());
            let Some(new) = make(&old)? else {
                return Ok(None);
            };
            let new = Arc::new(new);
            // Anything changed from here on is saved after this, without the new profile in it.
            let ticket =
                self.look(|s| Arc::ptr_eq(&s.db, &old).then(|| s.saver.ticket(new.clone(), copy)));
            let Some(ticket) = ticket else { continue };
            let copied = ticket.wait()?;
            let done = self.act(|s| {
                if !Arc::ptr_eq(&s.db, &old) {
                    return false;
                }
                s.worn = None;
                s.db = new;
                if let Some(then) = then.take() {
                    then(s);
                }
                true
            });
            // Otherwise it is made again, of the profile with that change.
            if done {
                return Ok(Some(copied));
            }
        }
    }
    fn perform(&self, effects: Vec<Effect>) {
        for effect in effects {
            match (effect, self.audio()) {
                (Effect::Emit(event, json), _) => self.world.emit(event, json),
                (_, None) => {}
                (Effect::Stop, Some(audio)) => audio.stop(),
                (Effect::Start, Some(audio)) => audio.start(),
                (Effect::Chime(sound), Some(audio)) => audio.chime(sound, false),
                (Effect::Speak(text), Some(audio)) => audio.speak(&text),
            }
        }
    }
    /// None while another dialog is open.
    fn ask(&self) -> Option<Asking<'_>> {
        (!self.asking.swap(true, Ordering::SeqCst)).then(|| Asking(&self.asking))
    }
}
struct Asking<'a>(&'a AtomicBool);
impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The pages hear about changes at most this often, and what VRChat keeps changing is looked at
/// this often.
const SNAPSHOT_GAP: Duration = Duration::from_millis(100);
/// The same for live values, of which there can be hundreds.
const READINGS_GAP: Duration = Duration::from_millis(250);

fn greeting(providers: &Providers) -> String {
    if providers.stt.is_empty() {
        "Record uses offline Vosk".into()
    } else {
        format!("Record sends audio to {}", providers.stt)
    }
}
/// What is said for a chatbox row.
fn say(row: &ChatRow) -> &str {
    if row.say.is_empty() {
        &row.text
    } else {
        &row.say
    }
}
fn rival_message(rival: &str, started: bool) -> String {
    let what = if started {
        format!("Paused. {rival} started taking voice commands")
    } else {
        format!("Not listening. {rival} is already taking voice commands")
    };
    what + ", so each command would run twice. Turn off voice there, then press Resume."
}

impl Host for Engine {
    fn settings(&self) -> Settings {
        self.lock().db.settings.clone()
    }
    fn vocabulary(&self) -> Vec<String> {
        self.look(|s| s.worn().vocabulary.clone())
    }
    fn generation(&self) -> u64 {
        lock(&self.osc.live).generation
    }
    fn interpret(
        &self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
        generation: u64,
    ) -> Result<Outcome> {
        // Checked in here, where the avatar can't change any more before the command is carried out.
        self.act(|s| {
            if s.generation != generation {
                return Ok(Outcome::Done);
            }
            s.interpret(text, retry, second, started)
        })
    }
    fn report(&self, error: &str) {
        self.act(|s| s.error(error));
    }
    fn rival(&self, name: &str, started: bool) {
        self.act(|s| {
            // `Audio` has stopped by itself. This is for a start that was still on its way.
            s.effects.push(Effect::Stop);
            let settings = &mut s.db().settings;
            settings.listening = false;
            settings
                .other
                .insert(profile::RIVAL_PAUSED.into(), true.into());
            s.sleep();
            s.rival = rival_message(name, started);
            let text = s.rival.clone();
            s.note(&text);
        });
    }
    fn changed(&self) {
        self.lock().dirty = true;
        self.osc.bell.now();
    }
}
