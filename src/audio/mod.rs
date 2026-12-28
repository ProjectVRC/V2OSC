//! The microphone, the sounds and the loop that turns speech into commands.

mod claim;
#[cfg(windows)]
pub(crate) mod device;
mod listen;
mod pc;
#[cfg(test)]
mod tests;
mod wav;

use listen::{Listener, Timing};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};
use v2osc_core::model::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It was a command, or nothing to do with one.
    Done,
    /// It was meant for us but wasn't clear, so listen to the clip again.
    Retry,
}

/// What the listener needs from the engine. The engine never holds its own lock while it calls
/// `Audio`, and `Audio` never holds a lock while it calls these, so neither can wait for the other.
pub trait Host: Send + Sync + 'static {
    fn settings(&self) -> Settings;
    /// Every phrase worth hearing, normalized, the wake word first.
    fn vocabulary(&self) -> Vec<String>;
    /// Goes up when the avatar changes. What was heard before that is thrown away.
    fn generation(&self) -> u64;
    /// Acts on what was heard. `started` is when the speaking began. Err is shown to the user.
    /// `generation` is the one it was heard under. Nothing is done when that has passed.
    fn interpret(
        &self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
        generation: u64,
    ) -> crate::Result<Outcome>;
    fn report(&self, error: &str);
    /// Another program takes voice commands, so listening stopped, or never started.
    fn rival(&self, name: &str, started: bool);
    /// `status()` or `recording()` answers differently now.
    fn changed(&self);
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Status {
    /// Words the recognizer doesn't know.
    pub warn: Vec<String>,
    /// "ok" while the microphone works, otherwise what is going on.
    pub mic: String,
    pub sound: String,
    pub whisper: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    Heard,
    Asleep,
    Done,
    Failed,
    Error,
}

impl Sound {
    fn file(self) -> &'static [u8] {
        match self {
            Sound::Heard => include_bytes!("../../sounds/heard.wav"),
            Sound::Asleep => include_bytes!("../../sounds/asleep.wav"),
            Sound::Done => include_bytes!("../../sounds/done.wav"),
            Sound::Failed => include_bytes!("../../sounds/failed.wav"),
            Sound::Error => include_bytes!("../../sounds/error.wav"),
        }
    }
    fn wanted(self, settings: &Settings) -> bool {
        match self {
            Sound::Heard => settings.sound_heard,
            Sound::Asleep => settings.sound_asleep,
            Sound::Done => settings.sound_done,
            Sound::Failed => settings.sound_failed,
            Sound::Error => settings.sound_error,
        }
    }
}

/// A thread that panicked must not take the others with it. Nothing here is left half done under
/// a lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the test microphone makes of a WAV file.
#[cfg(test)]
pub(crate) fn speech_samples(file: &[u8]) -> crate::Result<Vec<i16>> {
    Ok(wav::parse(file)?.for_speech())
}

/// The answer, or None when it panicked. A bug in one command must not end listening for good.
fn calm<T>(work: impl FnOnce() -> T) -> Option<T> {
    // What a thread leaves behind here is only what `lock` guards, see there.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok()
}

/// Windows' name of a device that an older version saved. The browser added the USB ids to it, as in
/// "Microphone (HD Webcam) (046d:0a8f)", or "(Bluetooth)".
pub fn device_name(saved: &str) -> &str {
    let Some((name, added)) = saved
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
    else {
        return saved;
    };
    let id = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let usb = added
        .split_once(':')
        .is_some_and(|(vendor, product)| id(vendor) && id(product));
    if usb || added == "Bluetooth" {
        name
    } else {
        saved
    }
}

/// Cheap to clone. All methods return at once and work on threads of their own.
#[derive(Clone)]
pub struct Audio(Arc<Listener>);
impl Audio {
    pub fn new(host: Arc<dyn Host>) -> Self {
        let listener = Listener::new(host, Box::new(pc::Pc::new()), Timing::default());
        #[cfg(windows)]
        if pc::test_microphone().is_none() {
            let listener = Arc::downgrade(&listener);
            device::watch(move || match listener.upgrade() {
                Some(listener) => {
                    calm(|| listener.devices_changed());
                    true
                }
                None => false,
            });
        }
        Self(listener)
    }
    /// Listens until `stop`, when `settings.listening` is on and no other program takes commands.
    pub fn start(&self) {
        self.0.start();
    }
    pub fn stop(&self) {
        self.0.stop();
    }
    /// Records one command of up to 8 seconds, or stops recording and uses it.
    pub fn record(&self) {
        self.0.record();
    }
    pub fn recording(&self) -> bool {
        self.0.recording()
    }
    /// Listen although another program does, until V2OSC is closed.
    pub fn insist(&self) {
        self.0.insist();
    }
    pub fn status(&self) -> Status {
        self.0.status()
    }
    pub fn microphones(&self) -> Vec<String> {
        self.0.devices().inputs.names()
    }
    pub fn speakers(&self) -> Vec<String> {
        self.0.devices().outputs.names()
    }
    pub fn default_microphone(&self) -> String {
        self.0.devices().inputs.default_name()
    }
    pub fn default_speaker(&self) -> String {
        self.0.devices().outputs.default_name()
    }
    /// Plays it when its setting is on, or always with `force`.
    pub fn chime(&self, sound: Sound, force: bool) {
        self.0.chime(sound, force);
    }
    /// Says it with the text-to-speech service, when that is set up and switched on.
    pub fn speak(&self, text: &str) {
        self.0.speak(text);
    }
}
