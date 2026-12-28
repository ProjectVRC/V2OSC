use crate::Result;
use libloading::Library;
use serde::Deserialize;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::PathBuf,
    sync::Mutex,
};

/// What Vosk made of the audio so far.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Heard {
    /// Somebody may still be speaking.
    Partial(#[serde(deserialize_with = "partial")] String),
    /// An utterance is over, or the recording is.
    Final {
        #[serde(default)]
        text: String,
        #[serde(default, rename = "result")]
        words: Vec<Word>,
        /// Words of the vocabulary that the recognizer doesn't know.
        #[serde(default)]
        unknown: Vec<String>,
    },
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Word {
    pub word: String,
    pub conf: f64,
}
fn partial<'de, D: serde::Deserializer<'de>>(source: D) -> std::result::Result<String, D::Error> {
    #[derive(Deserialize)]
    struct Partial {
        partial: String,
    }
    Partial::deserialize(source).map(|p| p.partial)
}

type Handle = *mut c_void;
/// The functions of libvosk that are used. They are valid as long as the library is loaded.
struct Vosk {
    find_word: unsafe extern "C" fn(Handle, *const c_char) -> i32,
    new_recognizer: unsafe extern "C" fn(Handle, f32, *const c_char) -> Handle,
    set_words: unsafe extern "C" fn(Handle, i32),
    accept: unsafe extern "C" fn(Handle, *const i16, i32) -> i32,
    partial: unsafe extern "C" fn(Handle) -> *const c_char,
    result: unsafe extern "C" fn(Handle) -> *const c_char,
    finish: unsafe extern "C" fn(Handle) -> *const c_char,
    free: unsafe extern "C" fn(Handle),
    _library: Library,
}
struct Stream {
    session: u64,
    recognizer: Handle,
    unknown: Vec<String>,
}
struct Model {
    vosk: Vosk,
    ptr: Handle,
    stream: Option<Stream>,
}
// SAFETY: Vosk permits sharing a model across recognizers and threads. Access is additionally
// serialized by MODEL, and each session owns its own recognizer.
unsafe impl Send for Model {}
static MODEL: Mutex<Option<Model>> = Mutex::new(None);
pub(crate) fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| {
        let installed = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(default);
        if installed.exists() || !cfg!(debug_assertions) {
            installed
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(default)
        }
    })
}
impl Model {
    fn open() -> Result<Self> {
        let dir = path("V2OSC_RUNTIME", "runtime");
        let model = path("V2OSC_MODEL", "model/vosk-model-en-us-0.22-lgraph");
        if !model.is_dir() || !dir.is_absolute() {
            return Err("Set V2OSC_MODEL and V2OSC_RUNTIME for offline speech".into());
        }
        let name = CString::new(model.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        // Load dependent DLLs from the trusted runtime directory, never the working directory.
        // SAFETY: the library is the one we ship, and the types are those of its vosk_api.h. The
        // functions are kept together with the library, which is never unloaded.
        unsafe {
            #[cfg(windows)]
            let library: Library =
                libloading::os::windows::Library::load_with_flags(dir.join("libvosk.dll"), 0x1100)
                    .map_err(|e| e.to_string())?
                    .into();
            #[cfg(not(windows))]
            let library = Library::new(dir.join("libvosk.so")).map_err(|e| e.to_string())?;
            macro_rules! symbol {
                ($name:literal) => {
                    *library.get($name).map_err(|e| e.to_string())?
                };
            }
            let quiet: unsafe extern "C" fn(i32) = symbol!(b"vosk_set_log_level");
            let new: unsafe extern "C" fn(*const c_char) -> Handle = symbol!(b"vosk_model_new");
            let vosk = Vosk {
                find_word: symbol!(b"vosk_model_find_word"),
                new_recognizer: symbol!(b"vosk_recognizer_new_grm"),
                set_words: symbol!(b"vosk_recognizer_set_words"),
                accept: symbol!(b"vosk_recognizer_accept_waveform_s"),
                partial: symbol!(b"vosk_recognizer_partial_result"),
                result: symbol!(b"vosk_recognizer_result"),
                finish: symbol!(b"vosk_recognizer_final_result"),
                free: symbol!(b"vosk_recognizer_free"),
                _library: library,
            };
            quiet(-1);
            let ptr = new(name.as_ptr());
            if ptr.is_null() {
                return Err("Cannot load Vosk model".into());
            }
            Ok(Self {
                vosk,
                ptr,
                stream: None,
            })
        }
    }
    /// The phrases Vosk can hear, and the words that kept others out.
    fn known<'a>(&self, phrases: &'a [String]) -> (Vec<&'a str>, Vec<String>) {
        let mut unknown = std::collections::BTreeSet::new();
        let mut known: Vec<&str> = phrases
            .iter()
            .map(String::as_str)
            .filter(|p| {
                !p.is_empty()
                    && p.len() < 100
                    && p.chars().all(|c| c.is_ascii_lowercase() || c == ' ')
            })
            .collect();
        known.retain(|phrase| {
            phrase.split_whitespace().all(|word| {
                // SAFETY: the lookup only borrows the model and the nul-terminated word.
                let found = CString::new(word)
                    .is_ok_and(|w| unsafe { (self.vosk.find_word)(self.ptr, w.as_ptr()) } >= 0);
                if !found {
                    unknown.insert(word.to_string());
                }
                found
            })
        });
        (known, unknown.into_iter().collect())
    }
    fn begin(&self, session: u64, phrases: &[String]) -> Result<Stream> {
        let (mut known, unknown) = self.known(phrases);
        known.push("[unk]");
        let grammar = serde_json::to_string(&known).map_err(|e| e.to_string())?;
        let grammar = CString::new(grammar).map_err(|e| e.to_string())?;
        // SAFETY: Vosk copies the grammar. The model outlives its recognizers, since it is never
        // freed.
        let recognizer = unsafe { (self.vosk.new_recognizer)(self.ptr, 16000., grammar.as_ptr()) };
        if recognizer.is_null() {
            return Err("Cannot create recognizer".into());
        }
        // SAFETY: the recognizer was just made.
        unsafe { (self.vosk.set_words)(recognizer, 1) };
        Ok(Stream {
            session,
            recognizer,
            unknown,
        })
    }
    fn free(&self, stream: Stream) {
        // SAFETY: a stream owns its recognizer, and is used up here.
        unsafe { (self.vosk.free)(stream.recognizer) };
    }
    fn recognize(
        &mut self,
        audio: &[i16],
        phrases: &[String],
        session: Option<u64>,
    ) -> Result<Heard> {
        let stream = match self.stream.take() {
            Some(stream) if Some(stream.session) == session => stream,
            old => {
                if let Some(old) = old {
                    self.free(old);
                }
                // Looks up each word and compiles the grammar, so only once per session.
                self.begin(session.unwrap_or_default(), phrases)?
            }
        };
        let vosk = &self.vosk;
        // SAFETY: the recognizer is alive, and the length is that of the audio. The text a result
        // points at is valid until the recognizer is used again, and is copied before that.
        let json = unsafe {
            let accepted = (vosk.accept)(stream.recognizer, audio.as_ptr(), audio.len() as i32);
            if accepted == -1 {
                self.free(stream);
                return Err("Vosk failed to process audio".into());
            }
            let result = match (session, accepted) {
                (None, _) => (vosk.finish)(stream.recognizer),
                (_, 0) => (vosk.partial)(stream.recognizer),
                _ => (vosk.result)(stream.recognizer),
            };
            if result.is_null() {
                vec![]
            } else {
                CStr::from_ptr(result).to_bytes().to_vec()
            }
        };
        let mut heard = serde_json::from_slice(&json).map_err(|e| e.to_string());
        if let Ok(Heard::Final { unknown, .. }) = &mut heard {
            unknown.clone_from(&stream.unknown);
        }
        if session.is_some() {
            self.stream = Some(stream);
        } else {
            self.free(stream);
        }
        heard
    }
}
/// Continues what `session` heard before, with the words it began with. Without a session the audio
/// is taken as a whole. Blocks, for seconds when the model isn't loaded yet.
pub fn recognize(audio: &[i16], phrases: &[String], session: Option<u64>) -> Result<Heard> {
    if audio.is_empty() || audio.len() > 128000 || phrases.len() > 10000 {
        return Err("Invalid recording or vocabulary".into());
    }
    let mut slot = MODEL.lock().unwrap_or_else(|e| e.into_inner());
    let model = match &mut *slot {
        Some(model) => model,
        empty => empty.insert(Model::open()?),
    };
    model.recognize(audio, phrases, session)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn phrases(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }
    fn read(json: &str) -> Heard {
        serde_json::from_str(json).unwrap()
    }
    #[test]
    fn answers_of_vosk_are_read() {
        assert_eq!(
            read(r#"{"partial": "computer"}"#),
            Heard::Partial("computer".into())
        );
        let Heard::Final { text, words, .. } =
            read(r#"{"result":[{"conf":0.5,"end":1.2,"start":0.9,"word":"hat"}],"text":"hat"}"#)
        else {
            panic!("not a final result")
        };
        assert_eq!(text, "hat");
        assert_eq!((words[0].word.as_str(), words[0].conf), ("hat", 0.5));
        let silence = Heard::Final {
            text: String::new(),
            words: vec![],
            unknown: vec![],
        };
        assert_eq!(read(r#"{"text": ""}"#), silence);
    }
    #[test]
    fn a_recording_of_the_wrong_length_is_refused() {
        assert!(recognize(&[], &[], None).is_err());
        assert!(recognize(&vec![0; 128001], &[], None).is_err());
    }
    #[test]
    #[ignore = "needs native Vosk runtime and model"]
    fn silence() {
        let words = phrases(&["computer", "Not This", "hat xqzzt"]);
        let heard = recognize(&vec![0; 16000], &words, None).unwrap();
        let expected = Heard::Final {
            text: String::new(),
            words: vec![],
            unknown: phrases(&["xqzzt"]),
        };
        assert_eq!(heard, expected);
    }

    /// Has a Windows voice say this into a WAV file, at the voice's own rate.
    #[cfg(windows)]
    pub fn synthesize(text: &str, file: &std::path::Path) {
        let status = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                r#"
            Add-Type -AssemblyName System.Speech
            $speaker=New-Object System.Speech.Synthesis.SpeechSynthesizer
            $speaker.SetOutputToWaveFile($env:TEST_AUDIO)
            $speaker.Speak($env:TEST_TEXT)
            $speaker.Dispose()
            "#,
            ])
            .env("TEST_AUDIO", file)
            .env("TEST_TEXT", text)
            .status()
            .unwrap();
        assert!(status.success());
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "needs native Vosk and Windows speech synthesis"]
    fn synthesized_command() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.wav");
        synthesize("computer hat on", &file);
        let mut samples = crate::audio::speech_samples(&std::fs::read(file).unwrap()).unwrap();
        samples.extend(vec![0; 16000]);
        let transcript =
            crate::whisper::recognize(&samples, "Computer, hat, glasses, coat").unwrap();
        assert!(transcript.to_lowercase().contains("hat"), "{transcript}");
        let words = phrases(&["computer", "hat", "on", "off", "stop listening", "undo"]);
        let mut heard = vec![];
        for chunk in samples.chunks(4000) {
            if let Heard::Final { text, words, .. } = recognize(chunk, &words, Some(1)).unwrap()
                && !text.is_empty()
            {
                heard.push((text, words.len()));
            }
        }
        assert_eq!(heard, [("computer hat on".to_string(), 3)]);
    }
}
