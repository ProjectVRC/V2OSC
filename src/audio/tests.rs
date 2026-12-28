//! The listening loop with a made-up microphone, recognizers, clock and engine.

use super::{
    claim::tests::{AGENT, Backend},
    listen::{BLOCK, Device, Devices, Io, Listener, Side, Source, Timing, hint},
    wav::Pcm,
    *,
};
use crate::{
    Result,
    offline::{Heard, Word},
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::SeqCst},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

/// Waits for another thread to get there.
pub fn eventually(done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "it never happened");
        thread::sleep(Duration::from_millis(1));
    }
}
/// Long enough for something wrong to happen.
fn settle() {
    thread::sleep(Duration::from_millis(40));
}
fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

#[derive(Debug, PartialEq)]
struct Interpreted {
    text: String,
    retry: bool,
    second: bool,
    /// Milliseconds on the test's clock.
    started: u64,
    generation: u64,
}
#[derive(Debug, Clone, PartialEq)]
enum Call {
    Vosk {
        audio: Vec<i16>,
        words: Vec<String>,
        session: Option<u64>,
    },
    Whisper(usize, String),
    Transcribe(usize),
}

struct World {
    settings: Mutex<Settings>,
    vocabulary: Mutex<Vec<String>>,
    generation: AtomicU64,
    heard: Mutex<Vec<Interpreted>>,
    errors: Mutex<Vec<String>>,
    rivals: Mutex<Vec<(String, bool)>>,
    changes: AtomicU64,
    /// Answers for `interpret`, from the first. Then it is always Done.
    outcomes: Mutex<Vec<Result<Outcome>>>,

    start: Instant,
    clock: AtomicU64,
    devices: Mutex<Devices>,
    /// Into the microphone that was opened last. Dropping it unplugs the microphone.
    microphone: Mutex<Option<Sender<Vec<i16>>>>,
    opened: Mutex<Vec<Option<String>>>,
    streams: AtomicI64,
    /// Pieces that were said, and how many of them the loop is done with.
    said: AtomicU64,
    taken: AtomicU64,
    denied: AtomicBool,
    calls: Mutex<Vec<Call>>,
    /// Answers for Vosk, from the first. Then it hears nothing.
    vosk: Mutex<Vec<Result<Heard>>>,
    second: Mutex<Result<String>>,
    /// While this is locked, the second recognizer has no answer.
    gate: Mutex<()>,
    remote: AtomicBool,
    speaks: AtomicBool,
    played: Mutex<Vec<(Option<String>, Pcm)>>,
    speaker_gate: Mutex<()>,
    broken_speaker: AtomicBool,
    claim: Backend,
}
struct AsHost(Arc<World>);
impl Host for AsHost {
    fn settings(&self) -> Settings {
        lock(&self.0.settings).clone()
    }
    fn vocabulary(&self) -> Vec<String> {
        lock(&self.0.vocabulary).clone()
    }
    fn generation(&self) -> u64 {
        self.0.generation.load(SeqCst)
    }
    fn interpret(
        &self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
        generation: u64,
    ) -> Result<Outcome> {
        lock(&self.0.heard).push(Interpreted {
            text: text.into(),
            retry,
            second,
            started: started.duration_since(self.0.start).as_millis() as u64,
            generation,
        });
        if text == "panic" {
            panic!("on purpose");
        }
        let mut outcomes = lock(&self.0.outcomes);
        if outcomes.is_empty() {
            return Ok(Outcome::Done);
        }
        outcomes.remove(0)
    }
    fn report(&self, error: &str) {
        lock(&self.0.errors).push(error.into());
    }
    fn rival(&self, name: &str, started: bool) {
        lock(&self.0.settings).listening = false;
        lock(&self.0.rivals).push((name.into(), started));
    }
    fn changed(&self) {
        self.0.changes.fetch_add(1, SeqCst);
    }
}
struct Fake(Arc<World>);
struct Line {
    samples: Receiver<Vec<i16>>,
    /// The loop has a piece that it may still be working on.
    given: bool,
    world: Arc<World>,
}
impl Source for Line {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<()> {
        if std::mem::take(&mut self.given) {
            self.world.taken.fetch_add(1, SeqCst);
        }
        match self.samples.recv_timeout(Duration::from_millis(2)) {
            Ok(samples) => {
                out.extend(samples);
                self.given = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("gone".into()),
        }
        Ok(())
    }
}
impl Drop for Line {
    fn drop(&mut self) {
        let left = u64::from(self.given) + self.samples.try_iter().count() as u64;
        self.world.taken.fetch_add(left, SeqCst);
        self.world.streams.fetch_sub(1, SeqCst);
    }
}
impl Io for Fake {
    fn now(&self) -> Instant {
        self.0.start + Duration::from_millis(self.0.clock.load(SeqCst))
    }
    fn devices(&self) -> Devices {
        lock(&self.0.devices).clone()
    }
    fn open(&self, mic: Option<&str>) -> Result<Box<dyn Source>> {
        if self.0.denied.load(SeqCst) {
            return Err("Denied".into());
        }
        let (sender, samples) = channel();
        *lock(&self.0.microphone) = Some(sender);
        lock(&self.0.opened).push(mic.map(Into::into));
        self.0.streams.fetch_add(1, SeqCst);
        Ok(Box::new(Line {
            samples,
            given: false,
            world: self.0.clone(),
        }))
    }
    fn recognize(&self, audio: &[i16], words: &[String], session: Option<u64>) -> Result<Heard> {
        lock(&self.0.calls).push(Call::Vosk {
            audio: audio.into(),
            words: words.into(),
            session,
        });
        let mut answers = lock(&self.0.vosk);
        if answers.is_empty() {
            return Ok(Heard::Partial(String::new()));
        }
        answers.remove(0)
    }
    fn has_whisper(&self) -> bool {
        false
    }
    fn whisper(&self, audio: &[i16], hint: &str) -> Result<String> {
        lock(&self.0.calls).push(Call::Whisper(audio.len(), hint.into()));
        drop(lock(&self.0.gate));
        lock(&self.0.second).clone()
    }
    fn transcribes(&self) -> bool {
        self.0.remote.load(SeqCst)
    }
    fn transcribe(&self, audio: &[i16]) -> Result<String> {
        lock(&self.0.calls).push(Call::Transcribe(audio.len()));
        drop(lock(&self.0.gate));
        lock(&self.0.second).clone()
    }
    fn speaks(&self) -> bool {
        self.0.speaks.load(SeqCst)
    }
    fn speak(&self, text: &str) -> Result<Vec<i16>> {
        if text == "fail" {
            return Err("No voice".into());
        }
        Ok(vec![1000; text.len()])
    }
    fn play(&self, speaker: Option<&str>, sound: &Pcm) -> Result<()> {
        lock(&self.0.played).push((speaker.map(Into::into), sound.clone()));
        drop(lock(&self.0.speaker_gate));
        if self.0.broken_speaker.load(SeqCst) {
            return Err("Cannot play audio".into());
        }
        Ok(())
    }
    fn rivals(&self, listening: bool, anyway: bool) -> Option<String> {
        self.0.claim.ask(listening, anyway)
    }
}

fn side(names: &[&str]) -> Side {
    let device = |name: &&str| Device {
        id: format!("id of {name}"),
        name: name.to_string(),
    };
    Side {
        devices: names.iter().map(device).collect(),
        default: names.first().map(|name| format!("id of {name}")),
    }
}
struct Setup {
    world: Arc<World>,
    audio: Arc<Listener>,
}
impl std::ops::Deref for Setup {
    type Target = World;
    fn deref(&self) -> &World {
        &self.world
    }
}
impl Drop for Setup {
    fn drop(&mut self) {
        self.audio.stop();
    }
}
/// Listening is on, but nothing was started yet.
fn setup() -> Setup {
    setup_with(Duration::from_millis(10))
}
fn setup_with(recover: Duration) -> Setup {
    let world = Arc::new(World {
        settings: Mutex::new(Settings {
            listening: true,
            ..Settings::default()
        }),
        vocabulary: Mutex::new(strings(&["computer", "hat on"])),
        generation: AtomicU64::new(1),
        heard: Mutex::default(),
        errors: Mutex::default(),
        rivals: Mutex::default(),
        changes: AtomicU64::new(0),
        outcomes: Mutex::default(),
        start: Instant::now(),
        clock: AtomicU64::new(10_000),
        devices: Mutex::new(Devices {
            inputs: side(&["Desk", "Headset"]),
            outputs: side(&["Speakers", "Headphones"]),
        }),
        microphone: Mutex::default(),
        opened: Mutex::default(),
        streams: AtomicI64::new(0),
        said: AtomicU64::new(0),
        taken: AtomicU64::new(0),
        denied: AtomicBool::new(false),
        calls: Mutex::default(),
        vosk: Mutex::default(),
        second: Mutex::new(Ok("computer hat on".into())),
        gate: Mutex::default(),
        remote: AtomicBool::new(false),
        speaks: AtomicBool::new(false),
        played: Mutex::default(),
        speaker_gate: Mutex::default(),
        broken_speaker: AtomicBool::new(false),
        claim: Backend::default(),
    });
    let audio = Listener::new(
        Arc::new(AsHost(world.clone())),
        Box::new(Fake(world.clone())),
        Timing {
            rival: Duration::from_millis(25),
            recover,
        },
    );
    Setup { world, audio }
}
impl Setup {
    fn set(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut lock(&self.settings));
    }
    fn listen(&self) {
        self.audio.start();
        eventually(|| self.audio.status().mic == "ok");
    }
    fn record(&self) {
        self.audio.record();
        eventually(|| self.audio.status().mic == "ok");
    }
    /// Returns when the loop has stored them, or thrown them away.
    fn say(&self, samples: Vec<i16>) {
        self.said.fetch_add(1, SeqCst);
        let sent = lock(&self.microphone)
            .as_ref()
            .is_some_and(|m| m.send(samples).is_ok());
        assert!(sent, "no microphone is open");
        eventually(|| self.taken.load(SeqCst) == self.said.load(SeqCst));
    }
    fn streams(&self) -> i64 {
        self.world.streams.load(SeqCst)
    }
    fn calls(&self) -> usize {
        lock(&self.world.calls).len()
    }
    fn texts(&self) -> Vec<String> {
        lock(&self.heard).iter().map(|h| h.text.clone()).collect()
    }
    fn vosk(&self, i: usize) -> (Vec<i16>, Vec<String>, Option<u64>) {
        match lock(&self.world.calls).get(i) {
            Some(Call::Vosk {
                audio,
                words,
                session,
            }) => (audio.clone(), words.clone(), *session),
            other => panic!("{other:?}"),
        }
    }
    fn answer(&self, answers: Vec<Heard>) {
        lock(&self.world.vosk).extend(answers.into_iter().map(Ok));
    }
}
fn partial(text: &str) -> Heard {
    Heard::Partial(text.into())
}
fn done(words: &[(&str, f64)]) -> Heard {
    Heard::Final {
        text: words.iter().map(|w| w.0).collect::<Vec<_>>().join(" "),
        words: words
            .iter()
            .map(|&(word, conf)| Word {
                word: word.into(),
                conf,
            })
            .collect(),
        unknown: vec![],
    }
}
fn unclear() -> Heard {
    done(&[("computer", 1.), ("[unk]", 0.)])
}
const CLEAR: [(&str, f64); 3] = [("computer", 1.), ("hat", 0.9), ("on", 0.9)];

fn continuous_recognition_and_retry(mode: &str) {
    let s = setup();
    s.set(|settings| {
        settings.whisper = true;
        settings.retry_remote = mode == "remote";
    });
    s.remote.store(true, SeqCst);
    s.answer(vec![partial("computer"), unclear()]);
    lock(&s.outcomes).push(Ok(Outcome::Retry));
    let gate = lock(&s.gate);
    s.listen();
    s.say(vec![0; 8000]);
    eventually(|| s.calls() == 3);
    let (first, _, session) = s.vosk(0);
    assert_eq!(first.len(), BLOCK);
    assert!(session.is_some());
    assert_eq!(s.vosk(1).2, session);
    let expected = if mode == "remote" {
        Call::Transcribe(8000)
    } else {
        Call::Whisper(8000, "computer, hat on".into())
    };
    assert_eq!(lock(&s.world.calls)[2], expected);
    match mode {
        "pause" => drop(s.audio.stop()),
        "avatar" => drop(s.generation.fetch_add(1, SeqCst)),
        _ => {}
    }
    drop(gate);
    let late = matches!(mode, "pause" | "avatar");
    if late {
        settle();
        assert_eq!(s.texts(), ["computer [unk]"]);
    } else {
        eventually(|| s.texts().len() == 2);
        // Vosk's first word came at 10 s, and takes half a second.
        let expected = |text: &str, retry, second| Interpreted {
            text: text.into(),
            retry,
            second,
            started: 9500,
            generation: 1,
        };
        assert_eq!(
            *lock(&s.heard),
            [
                expected("computer [unk]", true, false),
                expected("computer hat on", false, true)
            ]
        );
    }
    assert!(lock(&s.errors).is_empty());
}
#[test]
fn continuous_recognition_and_retry_local() {
    continuous_recognition_and_retry("local");
}
#[test]
fn continuous_recognition_and_retry_remote() {
    continuous_recognition_and_retry("remote");
}
#[test]
fn continuous_recognition_and_retry_pause() {
    continuous_recognition_and_retry("pause");
}
#[test]
fn continuous_recognition_and_retry_avatar() {
    continuous_recognition_and_retry("avatar");
}

#[test]
fn only_sure_results_or_a_clear_wake_word_count() {
    let s = setup();
    s.set(|settings| settings.whisper = true);
    s.answer(vec![
        done(&[]),
        done(&[("computer", 0.5), ("hat", 0.9), ("on", 0.3)]),
        // Not sure, but it was meant for us.
        done(&[("computer", 0.6), ("hat", 0.1), ("on", 0.1)]),
        done(&[("computer", 0.5), ("hat", 0.1)]),
        done(&[("[unk]", 1.), ("computer", 1.)]),
        // Nothing after the wake word to listen to again.
        done(&[("computer", 1.)]),
        done(&CLEAR),
    ]);
    s.listen();
    s.say(vec![0; 7 * BLOCK]);
    eventually(|| s.texts().len() == 3);
    let heard: Vec<_> = lock(&s.heard)
        .iter()
        .map(|h| (h.text.clone(), h.retry))
        .collect();
    let expected = [
        ("computer [unk]", true),
        ("computer", false),
        ("computer hat on", true),
    ];
    assert_eq!(heard, expected.map(|(t, r)| (t.to_string(), r)));
}
#[test]
fn without_second_tries_no_clip_is_used() {
    let s = setup();
    s.answer(vec![unclear()]);
    lock(&s.outcomes).push(Ok(Outcome::Retry));
    s.listen();
    s.say(vec![0; 2 * BLOCK]);
    eventually(|| s.calls() == 2);
    settle();
    assert_eq!(s.calls(), 2);
    assert!(!lock(&s.heard)[0].retry);
}
#[test]
fn a_clip_has_the_last_ten_seconds() {
    let s = setup();
    s.set(|settings| settings.whisper = true);
    s.answer(vec![partial(""); 49]);
    s.answer(vec![unclear()]);
    lock(&s.outcomes).push(Ok(Outcome::Retry));
    s.listen();
    for i in 0..50 {
        s.say(vec![0; BLOCK]);
        eventually(|| s.calls() > i);
    }
    eventually(|| matches!(lock(&s.world.calls).last(), Some(Call::Whisper(160_000, _))));
}
#[test]
fn a_command_that_fails_is_reported_and_listening_goes_on() {
    // The engine has played its sound for it, so the listener adds none.
    let s = setup();
    s.set(|settings| settings.sound_error = true);
    s.answer(vec![done(&CLEAR), done(&CLEAR)]);
    lock(&s.outcomes).push(Err("No matching command".into()));
    s.listen();
    s.say(vec![0; BLOCK]);
    eventually(|| *lock(&s.errors) == ["No matching command"]);
    s.say(vec![0; BLOCK]);
    eventually(|| s.texts().len() == 2);
    settle();
    assert_eq!(lock(&s.played).len(), 0);
    assert_eq!(s.audio.status().mic, "ok");
}
#[test]
fn a_lost_microphone_is_heard_once() {
    let s = setup();
    s.set(|settings| settings.sound_error = true);
    s.denied.store(true, SeqCst);
    s.audio.start();
    eventually(|| lock(&s.played).len() == 1);
    // It is tried again and again meanwhile.
    settle();
    assert_eq!(lock(&s.played).len(), 1);
}
#[test]
fn a_recognizer_that_fails_stops_listening() {
    let s = setup();
    s.set(|settings| settings.sound_error = true);
    lock(&s.world.vosk).push(Err("Cannot load Vosk model".into()));
    s.listen();
    s.say(vec![0; BLOCK]);
    eventually(|| s.streams() == 0);
    assert_eq!(s.audio.status().mic, "Cannot load Vosk model");
    eventually(|| *lock(&s.errors) == ["Cannot load Vosk model"]);
    eventually(|| lock(&s.played).len() == 1);
    eventually(|| !s.claim.held());
}
#[test]
fn unknown_words_are_in_the_status() {
    let s = setup();
    s.answer(vec![Heard::Final {
        text: String::new(),
        words: vec![],
        unknown: strings(&["xqzzt"]),
    }]);
    s.listen();
    let before = s.changes.load(SeqCst);
    s.say(vec![0; BLOCK]);
    eventually(|| s.audio.status().warn == ["xqzzt"]);
    eventually(|| s.changes.load(SeqCst) > before);
}

#[test]
fn new_words_wait_for_the_end_of_an_utterance_and_lose_nothing() {
    let s = setup();
    let new = strings(&["computer", "glasses on"]);
    s.answer(vec![partial(""), partial("computer"), partial("computer")]);
    s.answer(vec![done(&CLEAR)]);
    s.listen();
    s.say(vec![1; BLOCK]);
    s.say(vec![2; BLOCK]);
    eventually(|| s.calls() == 2);
    *lock(&s.vocabulary) = new.clone();
    s.say(vec![3; BLOCK]);
    s.say(vec![4; BLOCK]);
    eventually(|| s.texts().len() == 1);
    let old = s.vosk(0);
    for i in 1..4 {
        let (_, words, session) = s.vosk(i);
        assert_eq!((words, session), (old.1.clone(), old.2), "while speaking");
    }
    for n in 5..8 {
        s.say(vec![n; BLOCK]);
    }
    eventually(|| s.calls() == 7);
    let (audio, words, session) = s.vosk(4);
    assert_eq!(
        audio,
        vec![5; BLOCK],
        "the last utterance isn't heard again"
    );
    assert_eq!(words, new);
    assert_ne!(session, old.2);
    // In silence, the last half second goes to the new recognizer too.
    *lock(&s.vocabulary) = strings(&["computer", "shoes on"]);
    s.say(vec![8; BLOCK]);
    s.say(vec![9; BLOCK]);
    eventually(|| s.calls() == 9);
    let (audio, _, renewed) = s.vosk(7);
    assert_eq!(audio, [[6; BLOCK], [7; BLOCK], [8; BLOCK]].concat());
    assert_ne!(renewed, session);
    assert_eq!(
        s.vosk(8),
        (vec![9; BLOCK], strings(&["computer", "shoes on"]), renewed)
    );
}
#[test]
fn the_order_of_the_words_changes_nothing() {
    let s = setup();
    s.listen();
    s.say(vec![0; BLOCK]);
    eventually(|| s.calls() == 1);
    *lock(&s.vocabulary) = strings(&["hat on", "computer", "hat on"]);
    s.say(vec![0; BLOCK]);
    eventually(|| s.calls() == 2);
    assert_eq!(s.vosk(0).2, s.vosk(1).2);
}
#[test]
fn another_avatar_starts_afresh() {
    let s = setup();
    s.answer(vec![partial("computer")]);
    s.listen();
    s.say(vec![1; BLOCK + 100]);
    eventually(|| s.calls() == 1);
    s.generation.fetch_add(1, SeqCst);
    s.say(vec![2; BLOCK]);
    eventually(|| s.calls() == 2);
    let (audio, _, session) = s.vosk(1);
    assert_eq!(audio, vec![2; BLOCK], "nothing from before");
    assert_ne!(session, s.vosk(0).2);
}
#[test]
fn our_own_sounds_are_not_listened_to() {
    let s = setup();
    s.set(|settings| {
        settings.sound_done = true;
        settings.volume = 0.;
    });
    s.listen();
    let gate = lock(&s.speaker_gate);
    s.audio.chime(Sound::Done, false);
    s.say(vec![1; BLOCK]);
    settle();
    assert_eq!(s.calls(), 0);
    drop(gate);
    eventually(|| {
        s.say(vec![2; BLOCK]);
        s.calls() > 0
    });
    assert_eq!(s.vosk(0).0, vec![2; BLOCK]);
}

/// Loud and quiet samples, which are 0.5 and 0.01 of the loudest.
fn loud(n: usize) -> Vec<i16> {
    vec![16384; n]
}
fn quiet(n: usize) -> Vec<i16> {
    vec![328; n]
}
fn remote() -> Setup {
    let s = setup();
    s.set(|settings| settings.remote = true);
    s.remote.store(true, SeqCst);
    s
}
#[test]
fn a_remote_service_gets_each_utterance_until_it_is_quiet() {
    let s = remote();
    s.listen();
    s.say(quiet(12800));
    s.say(loud(6400));
    s.say(quiet(9600));
    settle();
    assert_eq!(s.calls(), 0);
    s.say(quiet(128));
    eventually(|| s.texts() == ["computer hat on"]);
    // A quarter of a second from before the speaking is kept.
    assert_eq!(
        *lock(&s.world.calls),
        [Call::Transcribe(4000 + 6400 + 9728)]
    );
    let heard = &lock(&s.heard)[0];
    assert_eq!(
        (heard.retry, heard.second, heard.generation),
        (false, false, 1)
    );
}
#[test]
fn a_remote_utterance_ends_after_8_seconds() {
    let s = remote();
    let gate = lock(&s.gate);
    s.listen();
    s.say(loud(130_000));
    eventually(|| s.calls() == 1);
    assert_eq!(*lock(&s.world.calls), [Call::Transcribe(128_000)]);
    // What is said while it is transcribed is not kept.
    s.say(loud(130_000));
    settle();
    assert_eq!(s.calls(), 1);
    s.generation.fetch_add(1, SeqCst);
    drop(gate);
    settle();
    assert_eq!(s.texts(), [""; 0], "it was for the last avatar");
}
#[test]
fn a_remote_service_that_fails_is_reported() {
    let s = remote();
    *lock(&s.second) = Err("Missing transcript".into());
    s.listen();
    s.say(loud(6400));
    s.say(quiet(9728));
    eventually(|| *lock(&s.errors) == ["Missing transcript"]);
    assert_eq!(s.audio.status().mic, "ok");
}

#[test]
fn record_uses_vosk_and_then_listens_again() {
    let s = setup();
    s.answer(vec![done(&CLEAR)]);
    s.listen();
    s.record();
    assert!(s.audio.recording());
    eventually(|| s.streams() == 1 && !s.claim.held());
    s.say(vec![7; 5000]);
    settle();
    assert_eq!(s.calls(), 0);
    s.audio.record();
    assert!(!s.audio.recording());
    eventually(|| s.texts() == ["computer hat on"]);
    assert_eq!(
        s.vosk(0),
        (vec![7; 5000], strings(&["computer", "hat on"]), None)
    );
    eventually(|| s.audio.status().mic == "ok" && s.claim.held());
    assert!(!s.audio.recording());
}
#[test]
fn record_ends_by_itself_and_ignores_what_is_too_short() {
    let s = setup();
    s.set(|settings| settings.listening = false);
    s.remote.store(true, SeqCst);
    s.record();
    s.say(vec![1; 2499]);
    settle();
    s.clock.fetch_add(8000, SeqCst);
    eventually(|| !s.audio.recording() && s.streams() == 0);
    settle();
    assert_eq!(s.calls(), 0);
    s.record();
    s.say(loud(130_000));
    eventually(|| s.texts() == ["computer hat on"]);
    assert_eq!(*lock(&s.world.calls), [Call::Transcribe(128_000)]);
    settle();
    assert_eq!(s.audio.status().mic, "", "it was paused before");
}
#[test]
fn a_pause_throws_away_a_late_recording() {
    let s = setup();
    s.remote.store(true, SeqCst);
    let gate = lock(&s.gate);
    s.record();
    s.say(vec![1; 5000]);
    settle();
    s.audio.record();
    eventually(|| s.calls() == 1);
    s.set(|settings| settings.listening = false);
    s.audio.stop();
    drop(gate);
    settle();
    assert!(s.texts().is_empty());
    assert_eq!(s.streams(), 0);
}

#[test]
fn pausing_while_the_claim_is_on_its_way_opens_no_microphone() {
    let s = setup();
    let gate = lock(&s.claim.gate);
    s.audio.start();
    settle();
    assert_eq!(s.streams(), 0, "no microphone before the claim");
    s.audio.stop();
    drop(gate);
    eventually(|| s.claim.calls() == 2);
    settle();
    assert!(lock(&s.opened).is_empty());
    assert!(!s.claim.held());
}
#[test]
fn quick_resume_pause_resume_ends_listening_once_with_the_claim() {
    let s = setup();
    let gate = lock(&s.claim.gate);
    s.audio.start();
    s.audio.stop();
    s.audio.start();
    drop(gate);
    eventually(|| s.audio.status().mic == "ok");
    settle();
    assert_eq!(s.streams(), 1);
    assert_eq!(lock(&s.opened).len(), 1);
    assert!(s.claim.held());
    // A settings change stops and starts again.
    s.audio.stop();
    s.listen();
    eventually(|| s.streams() == 1);
    assert!(s.claim.held());
    s.audio.stop();
    eventually(|| s.streams() == 0 && !s.claim.held());
}
#[test]
fn a_microphone_that_fails_or_goes_away_releases_the_claim() {
    let s = setup();
    s.denied.store(true, SeqCst);
    s.audio.start();
    eventually(|| *lock(&s.errors) == ["Denied"]);
    assert_eq!(s.audio.status().mic, "Denied");
    eventually(|| s.claim.calls() > 2 && !s.claim.held());
    s.denied.store(false, SeqCst);
    eventually(|| s.audio.status().mic == "ok");
    assert!(s.claim.held());
    lock(&s.devices).inputs = side(&[]);
    *lock(&s.microphone) = None;
    eventually(|| !s.claim.held() && s.streams() == 0);
    settle();
    assert_eq!(s.audio.status().mic, "Microphone disconnected");
    assert_eq!(lock(&s.opened).len(), 1, "there is none to open");
}
#[test]
fn a_microphone_that_fails_is_tried_again_and_reported_once() {
    let s = setup();
    s.denied.store(true, SeqCst);
    s.audio.start();
    // Each try asks for the claim and gives it up.
    eventually(|| s.claim.calls() >= 8);
    assert_eq!(s.audio.status().mic, "Denied", "not Starting in between");
    s.denied.store(false, SeqCst);
    eventually(|| s.audio.status().mic == "ok");
    assert_eq!(*lock(&s.errors), ["Denied"]);
    // It worked for a while, so the same problem is a new one.
    s.clock.fetch_add(2000, SeqCst);
    s.say(vec![0; 10]);
    s.denied.store(true, SeqCst);
    *lock(&s.microphone) = None;
    eventually(|| *lock(&s.errors) == ["Denied", "Denied"]);
    // Pausing ends the tries.
    s.set(|settings| settings.listening = false);
    s.audio.stop();
    s.denied.store(false, SeqCst);
    s.set(|settings| settings.listening = true);
    settle();
    assert_eq!(s.streams(), 0);
    assert_eq!(s.audio.status().mic, "");
}
#[test]
fn a_stream_that_fails_at_once_is_opened_again() {
    let s = setup();
    s.listen();
    for n in 2..5 {
        *lock(&s.microphone) = None;
        eventually(|| lock(&s.opened).len() == n && s.audio.status().mic == "ok");
    }
    assert!(lock(&s.errors).is_empty());
}
#[test]
fn a_microphone_that_is_back_before_anybody_looked_is_used() {
    // The tries by themselves are far away here.
    let s = setup_with(Duration::from_secs(1000));
    s.audio.devices_changed();
    s.listen();
    *lock(&s.microphone) = None;
    eventually(|| s.audio.status().mic == "Microphone disconnected");
    s.audio.devices_changed();
    eventually(|| s.audio.status().mic == "ok");
    assert_eq!(lock(&s.opened).len(), 2);
    // What is open or opening is left alone.
    s.audio.devices_changed();
    settle();
    assert_eq!(lock(&s.opened).len(), 2);
}
#[test]
fn a_plug_does_not_throw_away_a_recording_that_is_transcribed() {
    let s = setup();
    s.audio.devices_changed();
    s.remote.store(true, SeqCst);
    let gate = lock(&s.gate);
    s.record();
    s.say(vec![1; 5000]);
    s.audio.record();
    eventually(|| s.calls() == 1);
    lock(&s.devices).inputs = side(&["Headset"]);
    s.audio.devices_changed();
    drop(gate);
    eventually(|| s.texts() == ["computer hat on"]);
    eventually(|| s.audio.status().mic == "ok");
}
#[test]
fn listening_goes_on_after_a_panic_and_stops_after_another() {
    let s = setup();
    let trap = || done(&[("panic", 1.)]);
    s.answer(vec![trap(), done(&CLEAR)]);
    s.listen();
    s.say(vec![0; 2 * BLOCK]);
    eventually(|| s.texts() == ["panic", "computer hat on"]);
    assert_eq!(*lock(&s.errors), ["Voice recognition failed"]);
    assert_ne!(s.vosk(0).2, s.vosk(1).2, "with a new recognizer");
    assert_eq!(lock(&s.opened).len(), 1);
    // Much later, it is a first one again.
    s.clock.fetch_add(60_000, SeqCst);
    s.answer(vec![trap(), trap()]);
    s.say(vec![0; BLOCK]);
    eventually(|| lock(&s.errors).len() == 2);
    assert_eq!(s.audio.status().mic, "ok");
    s.say(vec![0; BLOCK]);
    eventually(|| s.streams() == 0 && !s.claim.held());
    settle();
    assert_eq!(s.audio.status().mic, "Voice recognition failed");
    assert_eq!(lock(&s.opened).len(), 1, "a microphone doesn't help");
}
#[test]
fn a_panic_after_record_goes_back_to_listening() {
    let s = setup();
    s.remote.store(true, SeqCst);
    *lock(&s.second) = Ok("panic".into());
    s.record();
    s.say(vec![1; 5000]);
    s.audio.record();
    eventually(|| *lock(&s.errors) == ["Voice recognition failed"]);
    eventually(|| s.audio.status().mic == "ok" && !s.audio.recording());
}
#[test]
fn record_works_beside_a_rival_and_claims_nothing() {
    let s = setup();
    s.set(|settings| settings.listening = false);
    *lock(&s.claim.rival) = Some(AGENT.into());
    s.record();
    assert_eq!(s.streams(), 1);
    assert_eq!(s.claim.calls(), 0);
}
#[test]
fn a_rival_pauses_listening_until_the_user_insists() {
    let s = setup();
    *lock(&s.claim.rival) = Some(AGENT.into());
    s.audio.start();
    eventually(|| *lock(&s.rivals) == [(AGENT.to_string(), false)]);
    assert!(lock(&s.opened).is_empty());
    assert_eq!(s.audio.status().mic, "");

    *lock(&s.claim.rival) = None;
    s.set(|settings| settings.listening = true);
    s.listen();
    *lock(&s.claim.rival) = Some(AGENT.into());
    eventually(|| lock(&s.rivals).len() == 2);
    assert_eq!(lock(&s.rivals)[1], (AGENT.to_string(), true));
    eventually(|| s.streams() == 0);

    s.audio.insist();
    s.set(|settings| settings.listening = true);
    s.listen();
    settle();
    assert_eq!(s.streams(), 1);
    assert_eq!(lock(&s.rivals).len(), 2);
}
#[test]
fn nothing_starts_while_listening_is_off() {
    let s = setup();
    s.set(|settings| settings.listening = false);
    s.audio.start();
    settle();
    assert_eq!(s.claim.calls(), 0);
    assert_eq!(s.audio.status().mic, "");
}

#[test]
fn a_saved_microphone_is_found_by_its_old_name() {
    let s = setup();
    s.set(|settings| settings.mic = "Headset (046d:0a8f)".into());
    s.listen();
    assert_eq!(*lock(&s.opened), [Some("id of Headset".to_string())]);
    s.set(|settings| settings.mic = "Webcam".into());
    s.audio.start();
    eventually(|| *lock(&s.errors) == ["Microphone disconnected"]);
    assert_eq!(s.audio.status().mic, "Microphone disconnected");
}
#[test]
fn names_from_the_browser_lose_only_what_it_added() {
    for (saved, name) in [
        (
            "Microphone (HD Webcam) (046d:0a8f)",
            "Microphone (HD Webcam)",
        ),
        ("Headset (WH-1000) (Bluetooth)", "Headset (WH-1000)"),
        ("Microphone (HD Webcam)", "Microphone (HD Webcam)"),
        ("Line (12:34)", "Line (12:34)"),
        ("Line (046d:0a8g)", "Line (046d:0a8g)"),
        ("(046d:0a8f)", "(046d:0a8f)"),
        ("Mikrofon (Größe) (046D:0A8F)", "Mikrofon (Größe)"),
        ("", ""),
    ] {
        assert_eq!(device_name(saved), name);
    }
    // A device that is really called that comes first.
    let s = setup();
    lock(&s.devices).inputs = side(&["Desk", "Mic", "Mic (Bluetooth)"]);
    s.set(|settings| settings.mic = "Mic (Bluetooth)".into());
    s.listen();
    assert_eq!(
        *lock(&s.opened),
        [Some("id of Mic (Bluetooth)".to_string())]
    );
}
#[test]
fn listening_follows_the_default_device_and_a_plug() {
    let s = setup();
    s.audio.devices_changed();
    s.listen();
    let opened = || lock(&s.opened).len();
    // Told again, and about devices that don't matter here.
    s.audio.devices_changed();
    lock(&s.devices).outputs = side(&["Speakers"]);
    s.audio.devices_changed();
    settle();
    assert_eq!(opened(), 1);
    assert_eq!(s.audio.devices().outputs.names(), ["Speakers"]);

    lock(&s.devices).inputs = side(&["Headset", "Desk"]);
    s.audio.devices_changed();
    eventually(|| opened() == 2 && s.audio.status().mic == "ok");
    assert_eq!(lock(&s.opened)[1].as_deref(), Some("id of Headset"));
    eventually(|| s.streams() == 1);

    // The chosen one goes away and comes back.
    s.set(|settings| settings.mic = "Headset".into());
    lock(&s.devices).inputs = side(&["Desk"]);
    s.audio.devices_changed();
    eventually(|| s.audio.status().mic == "Microphone disconnected");
    lock(&s.devices).inputs = side(&["Desk", "Headset"]);
    s.audio.devices_changed();
    eventually(|| s.audio.status().mic == "ok");

    s.set(|settings| settings.listening = false);
    s.audio.stop();
    lock(&s.devices).inputs = side(&["Desk"]);
    s.audio.devices_changed();
    settle();
    assert_eq!(s.streams(), 0);
}
#[test]
fn a_plug_does_not_end_a_recording() {
    let s = setup();
    s.audio.devices_changed();
    s.record();
    lock(&s.devices).inputs = side(&["Headset"]);
    s.audio.devices_changed();
    settle();
    assert!(s.audio.recording());
    assert_eq!(lock(&s.opened).len(), 1);
}
#[test]
fn a_stream_that_ends_while_its_device_stays_is_opened_again() {
    let s = setup();
    s.listen();
    s.clock.fetch_add(5000, SeqCst);
    *lock(&s.microphone) = None;
    eventually(|| lock(&s.opened).len() == 2 && s.audio.status().mic == "ok");
    s.clock.fetch_add(5000, SeqCst);
    lock(&s.devices).inputs = side(&["Headset"]);
    *lock(&s.microphone) = None;
    eventually(|| lock(&s.opened).len() == 3 && s.audio.status().mic == "ok");
    assert_eq!(lock(&s.opened)[2].as_deref(), Some("id of Headset"));
}

#[test]
fn sounds_play_when_wanted_at_the_volume_on_the_speaker() {
    let s = setup();
    s.set(|settings| {
        settings.sound_done = true;
        settings.speaker = "Headphones (1234:abcd)".into();
        settings.volume = 50.;
    });
    s.audio.chime(Sound::Heard, false);
    s.audio.chime(Sound::Done, false);
    eventually(|| lock(&s.played).len() == 1);
    {
        let played = lock(&s.played);
        let whole = wav::parse(include_bytes!("../../sounds/done.wav")).unwrap();
        assert_eq!(played[0].0.as_deref(), Some("id of Headphones"));
        assert_eq!(played[0].1, whole.chime_at_volume(50.));
        assert_eq!((played[0].1.channels, played[0].1.rate), (2, 48000));
    }
    // One that isn't there is replaced by the default.
    s.set(|settings| settings.speaker = "Gone".into());
    s.audio.chime(Sound::Heard, true);
    eventually(|| lock(&s.played).len() == 2);
    assert_eq!(lock(&s.played)[1].0, None);
}
#[test]
fn every_sound_is_there() {
    use Sound::*;
    let mut settings = Settings::default();
    for sound in [Heard, Asleep, Done, Failed, Error] {
        assert!(!wav::parse(sound.file()).unwrap().samples.is_empty());
        assert!(!sound.wanted(&settings));
    }
    settings.sound_asleep = true;
    assert!(Asleep.wanted(&settings) && !Heard.wanted(&settings));
}
#[test]
fn a_sound_that_fails_is_in_the_status_until_one_works() {
    let s = setup();
    s.broken_speaker.store(true, SeqCst);
    s.audio.chime(Sound::Done, true);
    eventually(|| s.audio.status().sound == "Cannot play audio");
    s.broken_speaker.store(false, SeqCst);
    s.audio.chime(Sound::Done, true);
    eventually(|| s.audio.status().sound.is_empty());
    assert!(lock(&s.errors).is_empty());
}
#[test]
fn text_is_spoken_when_that_is_set_up_and_on() {
    let s = setup();
    s.audio.speak("hat on");
    s.set(|settings| settings.feedback = true);
    s.audio.speak("hat on");
    settle();
    assert!(lock(&s.played).is_empty());
    s.speaks.store(true, SeqCst);
    s.audio.speak("hat on");
    eventually(|| lock(&s.played).len() == 1);
    let spoken = Pcm {
        rate: 24000,
        channels: 1,
        samples: vec![500; 6],
    };
    assert_eq!(*lock(&s.played), [(None, spoken)]);
    s.audio.speak("fail");
    eventually(|| *lock(&s.errors) == ["No voice"]);
}

#[test]
fn a_missing_whisper_model_is_in_the_status() {
    let s = setup();
    assert_eq!(s.audio.status().whisper, "");
    s.set(|settings| settings.whisper = true);
    assert_eq!(
        s.audio.status().whisper,
        "Local Whisper model missing. Run prepare-offline.ps1."
    );
    s.set(|settings| settings.retry_remote = true);
    assert_eq!(s.audio.status().whisper, "");
}
#[test]
fn whisper_is_told_the_likely_names() {
    let words = strings(&["computer", "undo", "point 5", "hat", "red hat", "coat"]);
    assert_eq!(
        hint(&words, "computer hat [unk]"),
        "computer, red hat, hat, coat, undo"
    );
    assert_eq!(hint(&[], "x"), "");
    let mut many = strings(&["computer"]);
    many.extend((0..100u8).map(|i| {
        let letter = |n| char::from(b'a' + n);
        format!("{}{}", letter(i / 26), letter(i % 26))
    }));
    assert_eq!(hint(&many, "computer").split(", ").count(), 81);
    many.extend(vec!["long name of a thing".repeat(4); 20]);
    assert_eq!(hint(&many, "computer").chars().count(), 480);
}
/// The whole way from a WAV file through this loop to Vosk, without a device. By Record, because
/// continuous listening would take the voice commands from a program that runs here.
#[cfg(windows)]
#[test]
#[ignore = "needs native Vosk and Windows speech synthesis"]
fn a_test_recording_is_recognized() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mic.wav");
    crate::offline::tests::synthesize("computer hat on", &file);
    let s = setup();
    s.set(|settings| settings.listening = false);
    *lock(&s.vocabulary) = strings(&["computer", "hat", "on", "off", "undo"]);
    let audio = Listener::new(
        Arc::new(AsHost(s.world.clone())),
        Box::new(pc::Pc::playing(file)),
        Timing::default(),
    );
    audio.record();
    eventually(|| audio.status().mic == "ok");
    thread::sleep(Duration::from_secs(4));
    audio.record();
    let end = Instant::now() + Duration::from_secs(60);
    while s.texts().is_empty() && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(s.texts(), ["computer hat on"]);
}
#[test]
fn everything_ends_when_it_is_stopped_and_dropped() {
    let s = setup();
    s.listen();
    let world = s.world.clone();
    drop(s);
    // The threads and their fakes are gone, only this reference is left.
    eventually(|| Arc::strong_count(&world) == 1);
    assert_eq!(world.streams.load(SeqCst), 0);
}
