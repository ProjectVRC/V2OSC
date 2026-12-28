//! This PC's microphones and speakers, and the recognizers.

use super::{
    listen::{Devices, Io, Source},
    wav::{self, Pcm},
};
use crate::{
    Result,
    offline::{self, Heard},
    rivals, speech, whisper,
};
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

/// A WAV file to listen to once instead of a microphone, for the end-to-end test. While it is set,
/// no device is listed, recorded from or played on.
pub fn test_microphone() -> Option<PathBuf> {
    std::env::var_os("V2OSC_TEST_WAV_MIC").map(PathBuf::from)
}

pub struct Pc {
    test: Option<PathBuf>,
}
impl Pc {
    pub fn new() -> Self {
        Self {
            test: test_microphone(),
        }
    }
    #[cfg(test)]
    pub fn playing(file: PathBuf) -> Self {
        Self { test: Some(file) }
    }
}
impl Io for Pc {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn devices(&self) -> Devices {
        #[cfg(windows)]
        if self.test.is_none() {
            // Without Windows' audio service there are none, and that is what the pages show.
            return super::device::list().unwrap_or_default();
        }
        Devices::default()
    }
    fn open(&self, mic: Option<&str>) -> Result<Box<dyn Source>> {
        if let Some(file) = &self.test {
            let file = std::fs::read(file).map_err(|e| format!("Cannot read test audio: {e}"))?;
            return Ok(Box::new(Recording::new(wav::parse(&file)?.for_speech())));
        }
        #[cfg(windows)]
        return match super::device::Microphone::open(mic) {
            Ok(microphone) => Ok(Box::new(microphone)),
            Err(e) => Err(format!(
                "Cannot open the microphone: {}",
                super::device::problem(&e)
            )),
        };
        #[cfg(not(windows))]
        Err(format!("Cannot open {mic:?} on this system"))
    }
    fn recognize(&self, audio: &[i16], words: &[String], session: Option<u64>) -> Result<Heard> {
        offline::recognize(audio, words, session)
    }
    fn has_whisper(&self) -> bool {
        whisper::available()
    }
    fn whisper(&self, audio: &[i16], hint: &str) -> Result<String> {
        whisper::recognize(audio, hint)
    }
    fn transcribes(&self) -> bool {
        speech::available(false)
    }
    fn transcribe(&self, audio: &[i16]) -> Result<String> {
        tauri::async_runtime::block_on(speech::transcribe(audio))
    }
    fn speaks(&self) -> bool {
        speech::available(true)
    }
    fn speak(&self, text: &str) -> Result<Vec<i16>> {
        tauri::async_runtime::block_on(speech::speak(text)).map(|pcm| wav::samples(&pcm))
    }
    fn play(&self, speaker: Option<&str>, sound: &Pcm) -> Result<()> {
        if self.test.is_some() {
            return Ok(());
        }
        #[cfg(windows)]
        return super::device::play(speaker, sound)
            .map_err(|e| format!("Cannot play audio: {}", super::device::problem(&e)));
        #[cfg(not(windows))]
        Err(format!("Cannot play {} Hz on {speaker:?}", sound.rate))
    }
    fn rivals(&self, listening: bool, anyway: bool) -> Option<String> {
        rivals::rivals(listening, anyway)
    }
}

/// Plays a recording as a microphone would, in real time, and is quiet after it.
struct Recording {
    samples: std::vec::IntoIter<i16>,
    due: Instant,
}
impl Recording {
    fn new(samples: Vec<i16>) -> Self {
        Self {
            samples: samples.into_iter(),
            due: Instant::now(),
        }
    }
}
impl Source for Recording {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<()> {
        self.due += Duration::from_millis(10);
        thread::sleep(self.due.saturating_duration_since(Instant::now()));
        out.extend((0..160).map(|_| self.samples.next().unwrap_or(0)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_heard_in_real_time_once() {
        let start = Instant::now();
        let mut source = Recording::new(vec![5; 200]);
        let mut out = vec![];
        for _ in 0..3 {
            source.read(&mut out).unwrap();
        }
        assert!(start.elapsed() >= Duration::from_millis(30));
        assert_eq!(out.len(), 480);
        assert!(out[..200].iter().all(|&s| s == 5) && out[200..].iter().all(|&s| s == 0));
    }
    #[test]
    fn a_test_recording_takes_the_place_of_all_devices() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mic.wav");
        let sound = Pcm {
            rate: 16000,
            channels: 1,
            samples: vec![0; 160],
        };
        assert!(Pc::playing(file.clone()).open(None).is_err());
        std::fs::write(&file, include_bytes!("../../sounds/done.wav")).unwrap();
        let pc = Pc::playing(file.clone());
        assert!(pc.open(None).is_ok());
        assert_eq!(pc.devices(), Devices::default());
        assert_eq!(pc.play(None, &sound), Ok(()));
    }
}
