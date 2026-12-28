//! The listening loop. It gets its samples, the recognizers, the sound output and the time through
//! `Io`, so all of it runs in tests without a device or a model.
//!
//! Every start and stop raises `State::epoch`. A thread remembers the epoch it was started for and
//! ends, throwing its answer away, once that has passed.

use super::{
    Host, Outcome, Sound, Status, calm,
    claim::Claim,
    device_name, lock,
    wav::{self, Pcm},
};
use crate::{Result, offline::Heard};
use std::{
    collections::{HashSet, VecDeque},
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A quarter of a second at 16 kHz. Vosk gets this much at a time.
pub const BLOCK: usize = 4000;
/// 8 seconds, the longest recording a speech service gets.
const LONGEST: usize = 128_000;
const LONGEST_TIME: Duration = Duration::from_secs(8);
/// Continuous listening gives up on what it couldn't keep up with after 10 seconds.
const BACKLOG: usize = 160_000;
/// 10 seconds of blocks, kept for a second try.
const HISTORY: usize = 40;
/// Louder than this is speech.
const LOUD: f64 = 0.018;
/// This much quiet ends an utterance, 0.6 seconds.
const QUIET: usize = 9600;
const LOST: &str = "Microphone disconnected";
const BROKEN: &str = "Voice recognition failed";
/// A microphone that works this long is fine, so the next problem with it is a new one.
const SETTLED: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Windows' id, which stays the same when the device is renamed.
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub devices: Vec<Device>,
    /// The id of the default device.
    pub default: Option<String>,
}
impl Side {
    pub fn names(&self) -> Vec<String> {
        self.devices.iter().map(|d| d.name.clone()).collect()
    }
    pub fn default_name(&self) -> String {
        self.devices
            .iter()
            .find(|d| Some(&d.id) == self.default.as_ref())
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }
    /// The id of the device with this saved name.
    fn find(&self, saved: &str) -> Option<String> {
        let named = |name: &str| self.devices.iter().find(|d| d.name == name);
        named(saved)
            .or_else(|| named(device_name(saved)))
            .map(|d| d.id.clone())
    }
    /// The device the settings mean: the one that is named, or the default.
    fn chosen(&self, saved: &str) -> Option<String> {
        if saved.is_empty() {
            self.default.clone()
        } else {
            self.find(saved)
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub inputs: Side,
    pub outputs: Side,
}

pub trait Source {
    /// Waits a moment for samples (16 kHz mono) and adds them to `out`. Adding none is fine, not
    /// returning is not: the caller checks in between whether it should still listen.
    fn read(&mut self, out: &mut Vec<i16>) -> Result<()>;
}
/// Everything outside this module. Calls may block, and come from many threads.
pub trait Io: Send + Sync + 'static {
    fn now(&self) -> Instant;
    fn devices(&self) -> Devices;
    /// Opens the microphone with this id, or the default one. It is used and dropped on the
    /// thread that opened it.
    fn open(&self, mic: Option<&str>) -> Result<Box<dyn Source>>;
    /// Continues what `session` heard before, or takes the audio as a whole without one. The words
    /// matter only when a session begins.
    fn recognize(&self, audio: &[i16], words: &[String], session: Option<u64>) -> Result<Heard>;
    fn has_whisper(&self) -> bool;
    fn whisper(&self, audio: &[i16], hint: &str) -> Result<String>;
    fn transcribes(&self) -> bool;
    fn transcribe(&self, audio: &[i16]) -> Result<String>;
    fn speaks(&self) -> bool;
    /// 24 kHz mono.
    fn speak(&self, text: &str) -> Result<Vec<i16>>;
    /// Returns when it has been heard. None is the default speaker.
    fn play(&self, speaker: Option<&str>, sound: &Pcm) -> Result<()>;
    fn rivals(&self, listening: bool, anyway: bool) -> Option<String>;
}

pub struct Timing {
    /// Between two looks for a rival.
    pub rival: Duration,
    /// Before a microphone that failed is tried again. Doubles each time, up to 64 times this.
    pub recover: Duration,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            rival: Duration::from_secs(4),
            recover: Duration::from_millis(500),
        }
    }
}

#[derive(Default)]
struct State {
    epoch: u64,
    /// The microphone is open or on its way.
    active: bool,
    /// Record is on.
    manual: bool,
    /// A whole recording is being transcribed.
    busy: bool,
    /// How many sounds are playing.
    playing: u32,
    warn: Vec<String>,
    mic: String,
    sound: String,
    /// What is being recorded, once the microphone is open, and the device it comes from.
    take: Option<Arc<Take>>,
    device: Option<String>,
    /// How often the microphone has failed in a row, and what was said about it.
    failures: u32,
    reported: Option<String>,
    /// The recognizer failed, which a microphone that is tried again won't help.
    hopeless: bool,
}
/// The samples of one start, between the thread that reads the microphone and the others.
struct Take {
    ticket: u64,
    once: bool,
    samples: Mutex<Samples>,
    ready: Condvar,
}
#[derive(Default)]
struct Samples {
    audio: Vec<i16>,
    /// The avatar's generation these belong to.
    stamp: u64,
    /// Samples were thrown away, so what follows isn't the same utterance.
    broken: bool,
    /// An utterance is under way.
    hot: bool,
    quiet: usize,
    closed: bool,
}

pub struct Listener {
    host: Arc<dyn Host>,
    io: Box<dyn Io>,
    timing: Timing,
    state: Mutex<State>,
    /// Signalled when something starts or stops.
    moved: Condvar,
    claim: Claim,
    known: Mutex<Option<Devices>>,
    sessions: AtomicU64,
}

/// Undoes something when a thread is done, also when it panics.
struct Finally<F: FnMut()>(F);
impl<F: FnMut()> Drop for Finally<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Listener {
    pub fn new(host: Arc<dyn Host>, io: Box<dyn Io>, timing: Timing) -> Arc<Self> {
        Arc::new_cyclic(|this: &Weak<Self>| {
            let (asking, stopping) = (this.clone(), this.clone());
            let claim = Claim::new(
                Box::new(move |listening, anyway| asking.upgrade()?.io.rivals(listening, anyway)),
                Box::new(move |ticket, name, started| {
                    if let Some(listener) = stopping.upgrade()
                        && listener.end(ticket, "")
                    {
                        listener.host.rival(name, started);
                    }
                }),
                timing.rival,
            );
            Self {
                host,
                io,
                timing,
                state: Mutex::default(),
                moved: Condvar::new(),
                claim,
                known: Mutex::default(),
                sessions: AtomicU64::new(0),
            }
        })
    }

    fn current(&self, ticket: u64) -> bool {
        lock(&self.state).epoch == ticket
    }
    /// Whether an answer still counts: nothing was started, stopped or worn since.
    fn valid(&self, ticket: u64, generation: u64) -> bool {
        self.current(ticket) && self.host.generation() == generation
    }
    /// The claim is asked for and released under the same lock that raises the epoch, so that the
    /// two can't end up in another order.
    fn halt(&self, state: &mut State) {
        state.epoch += 1;
        state.active = false;
        state.hopeless = false;
        self.claim.release();
        self.moved.notify_all();
        state.take = None;
        state.device = None;
        state.manual = false;
        state.mic.clear();
    }
    /// Stops, unless that start is over already.
    fn end(&self, ticket: u64, mic: &str) -> bool {
        let mut state = lock(&self.state);
        if state.epoch != ticket {
            return false;
        }
        self.halt(&mut state);
        state.mic = mic.into();
        drop(state);
        self.host.changed();
        true
    }
    pub fn stop(&self) -> u64 {
        let mut state = lock(&self.state);
        self.halt(&mut state);
        let epoch = state.epoch;
        drop(state);
        self.host.changed();
        epoch
    }
    pub fn insist(&self) {
        self.claim.insist();
    }
    pub fn recording(&self) -> bool {
        lock(&self.state).manual
    }
    pub fn status(&self) -> Status {
        let settings = self.host.settings();
        let missing = settings.whisper && !settings.retry_remote && !self.io.has_whisper();
        let state = lock(&self.state);
        Status {
            warn: state.warn.clone(),
            mic: state.mic.clone(),
            sound: state.sound.clone(),
            whisper: if missing {
                "Local Whisper model missing. Run prepare-offline.ps1.".into()
            } else {
                String::new()
            },
        }
    }

    /// A stop by the user or the engine: problems from before are told again.
    fn restart(&self) -> u64 {
        let ticket = self.stop();
        let mut state = lock(&self.state);
        state.failures = 0;
        state.reported = None;
        ticket
    }
    pub fn start(self: &Arc<Self>) {
        let ticket = self.restart();
        self.begin(ticket, false);
    }
    pub fn record(self: &Arc<Self>) {
        let (manual, take) = {
            let state = lock(&self.state);
            (state.manual, state.take.clone())
        };
        if !manual {
            let ticket = self.restart();
            self.begin(ticket, true);
        } else if let Some(take) = take {
            self.finish(&take);
        }
    }
    /// Starts after the stop that gave `ticket`. The settings are read in between, so a pause
    /// that comes while they are read wins.
    fn begin(self: &Arc<Self>, ticket: u64, once: bool) {
        if !once && !self.host.settings().listening {
            return;
        }
        let mut state = lock(&self.state);
        if state.epoch != ticket || state.active {
            return;
        }
        state.active = true;
        self.moved.notify_all();
        state.manual = once;
        // A problem stays there until the microphone works again.
        if state.mic.is_empty() {
            state.mic = "Starting microphone…".into();
        }
        // Record is deliberate, so only continuous listening has to be alone.
        let claim = (!once).then(|| self.claim.take(ticket));
        drop(state);
        self.host.changed();
        let this = self.clone();
        thread::spawn(move || {
            if claim.is_some_and(|answer| !answer.recv().unwrap_or(true)) {
                return;
            }
            if calm(|| this.listen(ticket, once)).is_none() {
                this.fail(ticket, BROKEN, true);
            }
        });
    }

    /// None when this start is over.
    fn microphone(&self, ticket: u64) -> Result<Option<Box<dyn Source>>> {
        if !self.current(ticket) {
            return Ok(None);
        }
        let saved = self.host.settings().mic;
        // Not from the list that is kept, which may be a moment behind.
        let device = self.io.devices().inputs.chosen(&saved);
        if !saved.is_empty() && device.is_none() {
            return Err(LOST.into());
        }
        let source = self.io.open(device.as_deref())?;
        let mut state = lock(&self.state);
        if state.epoch != ticket {
            return Ok(None);
        }
        state.device = device;
        Ok(Some(source))
    }
    /// Reads the microphone until this start is over.
    fn listen(self: &Arc<Self>, ticket: u64, once: bool) {
        let mut source = match self.microphone(ticket) {
            Ok(Some(source)) => source,
            Ok(None) => return,
            Err(problem) => {
                self.fail(ticket, &problem, true);
                return;
            }
        };
        let began = self.io.now();
        let take = Arc::new(Take {
            ticket,
            once,
            samples: Mutex::new(Samples {
                stamp: self.host.generation(),
                hot: once,
                ..Samples::default()
            }),
            ready: Condvar::new(),
        });
        {
            let mut state = lock(&self.state);
            if state.epoch != ticket {
                return;
            }
            state.take = Some(take.clone());
            state.mic = "ok".into();
        }
        self.host.changed();
        let _close = Finally(|| {
            lock(&take.samples).closed = true;
            take.ready.notify_all();
        });
        let streaming = !once && !self.host.settings().remote;
        if streaming {
            let (this, take) = (self.clone(), take.clone());
            thread::spawn(move || this.keep_pumping(&take));
        }
        let mut data = vec![];
        let mut settled = false;
        while self.current(ticket) {
            data.clear();
            if source.read(&mut data).is_err() {
                drop(source);
                // Also when only the format of the device was changed.
                self.fail(ticket, LOST, false);
                return;
            }
            self.hear(&take, streaming, &data);
            let age = self.io.now().saturating_duration_since(began);
            if !settled && age >= SETTLED {
                settled = true;
                let mut state = lock(&self.state);
                if state.epoch == ticket {
                    state.failures = 0;
                    state.reported = None;
                }
            }
            if once && age >= LONGEST_TIME {
                self.finish(&take);
            }
        }
    }
    /// Ends a start whose microphone failed, and tries again for as long as listening is wanted.
    /// Blocks until then, or until something else was started or stopped.
    fn fail(self: &Arc<Self>, ticket: u64, problem: &str, tell: bool) {
        let mut state = lock(&self.state);
        if state.epoch != ticket {
            return;
        }
        self.halt(&mut state);
        state.mic = problem.into();
        let ticket = state.epoch;
        // Each try may fail the same way.
        let tell = tell && state.reported.as_deref() != Some(problem);
        if tell {
            state.reported = Some(problem.into());
        }
        drop(state);
        self.host.changed();
        if tell {
            self.host.report(problem);
            self.chime(Sound::Error, false);
        }
        loop {
            let mut state = lock(&self.state);
            let delay = self.timing.recover * (1 << state.failures.min(6));
            state.failures = state.failures.saturating_add(1);
            let (state, _) = self
                .moved
                .wait_timeout_while(state, delay, |s| s.epoch == ticket && !s.active)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.epoch != ticket || state.active {
                return;
            }
            drop(state);
            let settings = self.host.settings();
            if !settings.listening {
                return;
            }
            if self.io.devices().inputs.chosen(&settings.mic).is_some() {
                self.begin(ticket, false);
                return;
            }
        }
    }

    fn hear(self: &Arc<Self>, take: &Arc<Take>, streaming: bool, data: &[i16]) {
        let generation = self.host.generation();
        {
            // Our own sounds aren't commands, and one recording is dealt with before the next.
            let state = lock(&self.state);
            if state.epoch != take.ticket || state.busy || state.playing > 0 {
                return;
            }
        }
        let mut samples = lock(&take.samples);
        if streaming {
            if samples.stamp != generation || samples.audio.len() > BACKLOG {
                samples.audio.clear();
                samples.broken = true;
                samples.stamp = generation;
            }
            samples.audio.extend(data);
            if samples.audio.len() >= BLOCK {
                take.ready.notify_all();
            }
            return;
        }
        // The browser gave 128 samples at a time, which the loudness was measured over.
        for part in data.chunks(128) {
            let power: f64 = part.iter().map(|&s| (f64::from(s) / 32768.).powi(2)).sum();
            if (power / part.len() as f64).sqrt() > LOUD {
                if !samples.hot {
                    samples.stamp = generation;
                }
                samples.hot = true;
                samples.quiet = 0;
            } else {
                samples.quiet += part.len();
            }
            samples.audio.extend(part);
            let length = samples.audio.len();
            if !samples.hot && length > BLOCK {
                samples.audio.drain(..length - BLOCK);
            }
            if length >= LONGEST || (!take.once && samples.hot && samples.quiet > QUIET) {
                drop(samples);
                self.finish(take);
                return;
            }
        }
    }
    /// Uses what was recorded as a whole: the end of an utterance, or of Record.
    fn finish(self: &Arc<Self>, take: &Take) {
        let mut state = lock(&self.state);
        if state.epoch != take.ticket || state.busy {
            return;
        }
        if take.once {
            self.halt(&mut state);
        }
        state.busy = true;
        let ticket = state.epoch;
        drop(state);
        if take.once {
            self.host.changed();
        }
        let (audio, generation) = {
            let mut samples = lock(&take.samples);
            samples.hot = false;
            samples.quiet = 0;
            let mut audio = std::mem::take(&mut samples.audio);
            audio.truncate(LONGEST);
            (audio, samples.stamp)
        };
        let (this, once) = (self.clone(), take.once);
        // The microphone is still read meanwhile, or it would hold old samples afterwards.
        thread::spawn(move || {
            {
                let _idle = Finally(|| lock(&this.state).busy = false);
                let result = calm(|| this.whole(&audio, once, ticket, generation));
                if let Err(problem) = result.unwrap_or_else(|| Err(BROKEN.into())) {
                    this.failed(&problem);
                }
            }
            if once {
                // Does nothing when it was started or stopped since.
                this.begin(ticket, false);
            }
        });
    }
    fn whole(&self, audio: &[i16], once: bool, ticket: u64, generation: u64) -> Result<()> {
        if audio.len() < 2500 {
            return Ok(());
        }
        if once && !self.io.transcribes() {
            let words = self.host.vocabulary();
            let heard = self.io.recognize(audio, &words, None)?;
            return self.handle(heard, audio, ticket, generation, self.io.now());
        }
        let text = self.io.transcribe(audio)?;
        if self.valid(ticket, generation) {
            self.interpret(&text, false, false, self.io.now(), generation);
        }
        Ok(())
    }
    fn failed(self: &Arc<Self>, problem: &str) {
        self.host.report(problem);
        self.chime(Sound::Error, false);
    }

    /// Goes on with a new recognizer after a panic. One soon after another ends listening, rather
    /// than leaving a microphone open that nobody listens to.
    fn keep_pumping(self: &Arc<Self>, take: &Take) {
        let mut last: Option<Instant> = None;
        while calm(|| self.pump(take)).is_none() {
            let now = self.io.now();
            let again = last
                .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_secs(10));
            if again {
                self.give_up(take.ticket, BROKEN);
                return;
            }
            last = Some(now);
            if self.current(take.ticket) {
                self.host.report(BROKEN);
            }
        }
    }
    /// Stops until the user or another device starts it again.
    fn give_up(self: &Arc<Self>, ticket: u64, problem: &str) {
        if self.end(ticket, problem) {
            let mut state = lock(&self.state);
            if state.epoch == ticket + 1 {
                state.hopeless = true;
            }
            drop(state);
            self.host.report(problem);
            self.chime(Sound::Error, false);
        }
    }
    /// Feeds Vosk in order, including silence. Never across avatars.
    fn pump(self: &Arc<Self>, take: &Take) {
        let mut words: Option<Vec<String>> = None;
        let mut session = 0;
        let mut spoken = Spoken::default();
        while let Some((block, stamp, broken)) = take.next() {
            if !self.current(take.ticket) {
                return;
            }
            let stale = stamp != self.host.generation();
            if broken || stale {
                words = None;
                spoken = Spoken::default();
            }
            if stale {
                // From before the avatar changed. The rest goes when the next samples arrive.
                continue;
            }
            // Only the set counts for Vosk. The order changes whenever another avatar is worn.
            let mut latest = self.host.vocabulary();
            latest.sort_unstable();
            latest.dedup();
            // Vosk can't change the words of a recognizer, and a new one knows nothing of what was
            // said so far. So it waits for the end of an utterance, and then hears the last
            // half second again, in case somebody had just started to speak.
            let renew = words
                .as_ref()
                .is_none_or(|old| *old != latest && spoken.began.is_none());
            let mut audio = vec![];
            if renew {
                session = self.sessions.fetch_add(1, Ordering::Relaxed);
                words = Some(latest);
                audio.extend(spoken.recent.iter().flatten());
            }
            audio.extend(&block);
            let known = words.as_deref().unwrap_or_default();
            let heard = match self.io.recognize(&audio, known, Some(session)) {
                Ok(heard) => heard,
                Err(problem) => {
                    self.give_up(take.ticket, &problem);
                    return;
                }
            };
            if !self.valid(take.ticket, stamp) {
                words = None;
                spoken = Spoken::default();
                continue;
            }
            // The clip is only for a second try.
            spoken.add(block, self.host.settings().whisper);
            let now = self.io.now();
            if let Heard::Partial(text) = &heard {
                if !text.is_empty() && spoken.began.is_none() {
                    // It takes Vosk about this long to come up with a first word.
                    spoken.began = Some(now.checked_sub(Duration::from_millis(500)).unwrap_or(now));
                }
                continue;
            }
            let Spoken { clip, began, .. } = std::mem::take(&mut spoken);
            let clip: Vec<i16> = clip.into_iter().flatten().collect();
            let started = began.unwrap_or(now);
            if let Err(problem) = self.handle(heard, &clip, take.ticket, stamp, started) {
                self.failed(&problem);
            }
        }
    }

    /// Decides whether Vosk was sure enough, and otherwise has the clip listened to again.
    fn handle(
        &self,
        heard: Heard,
        audio: &[i16],
        ticket: u64,
        generation: u64,
        started: Instant,
    ) -> Result<()> {
        let valid = || self.valid(ticket, generation);
        let Heard::Final {
            text,
            words,
            unknown,
        } = heard
        else {
            return Ok(());
        };
        if !valid() {
            return Ok(());
        }
        let changed = {
            let mut state = lock(&self.state);
            let changed = state.warn != unknown;
            state.warn = unknown;
            changed
        };
        if changed {
            self.host.changed();
        }
        let vocabulary = self.host.vocabulary();
        let Some(wake) = vocabulary.first() else {
            return Ok(());
        };
        let confident = !words.is_empty()
            && words.iter().all(|w| w.word != "[unk]")
            && words.iter().map(|w| w.conf).sum::<f64>() >= 0.6 * words.len() as f64;
        let retryable = words.len() > wake.split(' ').count()
            && wake
                .split(' ')
                .zip(&words)
                .all(|(wake, w)| w.word == wake && w.conf >= 0.6);
        if !confident && !retryable {
            return Ok(());
        }
        let text = if confident {
            text
        } else {
            format!("{wake} [unk]")
        };
        let retry = retryable && self.host.settings().whisper;
        let outcome = self.interpret(&text, retry, false, started, generation);
        if outcome != Outcome::Retry || !retry || !valid() {
            return Ok(());
        }
        let second = if self.host.settings().retry_remote && self.io.transcribes() {
            let latest = audio.len().saturating_sub(LONGEST);
            self.io.transcribe(&audio[latest..])?
        } else {
            self.io.whisper(audio, &hint(&vocabulary, &text))?
        };
        if valid() && self.host.settings().whisper {
            self.interpret(&second, false, true, started, generation);
        }
        Ok(())
    }

    /// A command that can't be done is shown. The engine has played its sound already.
    fn interpret(
        &self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
        generation: u64,
    ) -> Outcome {
        let result = self
            .host
            .interpret(text, retry, second, started, generation);
        result.unwrap_or_else(|problem| {
            self.host.report(&problem);
            Outcome::Done
        })
    }

    /// Plays it, at its volume already, on the chosen speaker.
    fn play(&self, sound: &Pcm) -> Result<()> {
        let settings = self.host.settings();
        // A speaker that isn't there now is replaced by the default one.
        let speaker = if settings.speaker.is_empty() {
            None
        } else {
            self.devices().outputs.find(&settings.speaker)
        };
        self.io.play(speaker.as_deref(), sound)
    }
    fn set_sound(&self, problem: String) {
        let changed = {
            let mut state = lock(&self.state);
            let changed = state.sound != problem;
            state.sound = problem;
            changed
        };
        if changed {
            self.host.changed();
        }
    }
    /// Until the answer is dropped, the microphone isn't listened to.
    fn deaf(self: &Arc<Self>) -> impl Drop + Send + use<> {
        lock(&self.state).playing += 1;
        let this = self.clone();
        Finally(move || lock(&this.state).playing -= 1)
    }
    pub fn chime(self: &Arc<Self>, sound: Sound, force: bool) {
        if !force && !sound.wanted(&self.host.settings()) {
            return;
        }
        let (this, deaf) = (self.clone(), self.deaf());
        thread::spawn(move || {
            let volume = this.host.settings().volume;
            let result =
                wav::parse(sound.file()).and_then(|pcm| this.play(&pcm.chime_at_volume(volume)));
            drop(deaf);
            this.set_sound(result.err().unwrap_or_default());
        });
    }
    pub fn speak(self: &Arc<Self>, text: &str) {
        if !self.host.settings().feedback || !self.io.speaks() {
            return;
        }
        let (this, text) = (self.clone(), text.to_owned());
        thread::spawn(move || {
            let result = this.io.speak(&text).and_then(|samples| {
                let _deaf = this.deaf();
                let speech = Pcm {
                    rate: 24000,
                    channels: 1,
                    samples,
                };
                this.play(&speech.at_volume(this.host.settings().volume))
            });
            match result {
                Ok(()) => this.set_sound(String::new()),
                Err(problem) => this.host.report(&problem),
            }
        });
    }

    pub fn devices(&self) -> Devices {
        let known = lock(&self.known).clone();
        known.unwrap_or_else(|| self.io.devices())
    }
    /// Call this once when changes are being followed, and for each change. From the first call on
    /// the list is kept, since the pages ask for it all the time.
    pub fn devices_changed(self: &Arc<Self>) {
        let latest = self.io.devices();
        let before = lock(&self.known).replace(latest.clone());
        // Only from now on are changes followed.
        let Some(before) = before else { return };
        let changed = before != latest;
        if changed {
            self.host.changed();
        }
        let settings = self.host.settings();
        if !settings.listening {
            return;
        }
        let wanted = latest.inputs.chosen(&settings.mic);
        let (ticket, active) = {
            let state = lock(&self.state);
            // One plug makes Windows tell us many things. Starting again for each would lose words,
            // so a microphone that is open stays open unless another one is meant now.
            let leave = if state.active {
                state.manual || !changed || (state.device.is_some() && state.device == wanted)
            } else {
                wanted.is_none() || (state.hopeless && !changed)
            };
            if leave {
                return;
            }
            (state.epoch, state.active)
        };
        // Not when it was started or stopped since. Starting what is stopped keeps the epoch, so a
        // recording that is still being transcribed counts.
        if !active {
            self.begin(ticket, false);
        } else if self.end(ticket, "") {
            self.begin(ticket + 1, false);
        }
    }
}

impl Take {
    /// Waits for the next block, with its generation and whether the ones before it are missing.
    /// None when the microphone was closed.
    fn next(&self) -> Option<(Vec<i16>, u64, bool)> {
        let mut samples = self
            .ready
            .wait_while(lock(&self.samples), |s| !s.closed && s.audio.len() < BLOCK)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if samples.closed {
            return None;
        }
        let block = samples.audio.drain(..BLOCK).collect();
        let broken = std::mem::take(&mut samples.broken);
        Some((block, samples.stamp, broken))
    }
}

/// What was heard since the last result.
#[derive(Default)]
struct Spoken {
    clip: VecDeque<Vec<i16>>,
    /// The last two blocks.
    recent: VecDeque<Vec<i16>>,
    /// When the speaking began.
    began: Option<Instant>,
}
impl Spoken {
    fn add(&mut self, block: Vec<i16>, keep: bool) {
        if keep {
            self.clip.push_back(block.clone());
            if self.clip.len() > HISTORY {
                self.clip.pop_front();
            }
        }
        self.recent.push_back(block);
        if self.recent.len() > 2 {
            self.recent.pop_front();
        }
    }
}

/// Words for Whisper to expect: the wake word, and up to 80 names, those with a word that was heard
/// first and then the latest.
pub fn hint(vocabulary: &[String], text: &str) -> String {
    let Some((wake, names)) = vocabulary.split_first() else {
        return String::new();
    };
    let heard: HashSet<_> = text.split(' ').collect();
    let mut names: Vec<_> = names
        .iter()
        .filter(|name| !name.contains(|c: char| c.is_ascii_digit()))
        .rev()
        .collect();
    names.sort_by_key(|name| !name.split(' ').any(|word| heard.contains(word)));
    let mut hint = wake.clone();
    for name in names.into_iter().take(80) {
        hint.push_str(", ");
        hint.push_str(name);
    }
    if let Some((end, _)) = hint.char_indices().nth(480) {
        hint.truncate(end);
    }
    hint
}
