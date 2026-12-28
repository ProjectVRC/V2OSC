use crate::Result;
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::PathBuf,
    sync::Mutex,
};

type Handle = *mut c_void;
struct Model {
    lib: Library,
    ptr: Handle,
    stream: Option<(String, Handle)>,
}
// Vosk permits sharing a model across recognizers. Access is additionally
// serialized by MODEL, and each utterance owns its own recognizer.
unsafe impl Send for Model {}
static MODEL: Mutex<Option<Model>> = Mutex::new(None);
pub(crate) fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| {
        let installed = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(default.strip_prefix("python/").unwrap_or(default));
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
        let model = path("V2OSC_MODEL", "python/model/vosk-model-en-us-0.22-lgraph");
        if !model.is_dir() || !dir.is_absolute() {
            return Err("Set V2OSC_MODEL and V2OSC_RUNTIME for offline speech".into());
        }
        let name = CString::new(model.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        // Load dependent DLLs from the trusted runtime directory, never the working directory.
        unsafe {
            #[cfg(windows)]
            let lib: Library =
                libloading::os::windows::Library::load_with_flags(dir.join("libvosk.dll"), 0x1100)
                    .map_err(|e| e.to_string())?
                    .into();
            #[cfg(not(windows))]
            let lib = Library::new(dir.join("libvosk.so")).map_err(|e| e.to_string())?;
            lib.get::<unsafe extern "C" fn(i32)>(b"vosk_set_log_level")
                .map_err(|e| e.to_string())?(-1);
            let new = lib
                .get::<unsafe extern "C" fn(*const c_char) -> Handle>(b"vosk_model_new")
                .map_err(|e| e.to_string())?;
            let ptr = new(name.as_ptr());
            if ptr.is_null() {
                return Err("Cannot load Vosk model".into());
            }
            Ok(Self {
                lib,
                ptr,
                stream: None,
            })
        }
    }
    fn filter(&self, words: &mut Vec<String>) -> Result<Vec<String>> {
        let mut unknown = std::collections::BTreeSet::new();
        // The word lookup only borrows the model and the nul-terminated word.
        unsafe {
            let find = self
                .lib
                .get::<unsafe extern "C" fn(Handle, *const c_char) -> i32>(b"vosk_model_find_word")
                .map_err(|e| e.to_string())?;
            words.retain(|s| {
                s.split_whitespace().all(|w| {
                    let ok = find(self.ptr, CString::new(w).unwrap().as_ptr()) >= 0;
                    if !ok {
                        unknown.insert(w.to_string());
                    }
                    ok
                })
            });
        }
        Ok(unknown.into_iter().collect())
    }
    fn recognize(
        &mut self,
        audio: &[i16],
        grammar: &str,
        session: Option<String>,
    ) -> Result<serde_json::Value> {
        let words = CString::new(grammar).map_err(|e| e.to_string())?;
        // Pointers returned by final_result are valid only until recognizer_free.
        unsafe {
            macro_rules! symbol {
                ($name:literal,$t:ty) => {
                    self.lib.get::<$t>($name).map_err(|e| e.to_string())?
                };
            }
            let new = symbol!(
                b"vosk_recognizer_new_grm",
                unsafe extern "C" fn(Handle, f32, *const c_char) -> Handle
            );
            let feed = symbol!(
                b"vosk_recognizer_accept_waveform_s",
                unsafe extern "C" fn(Handle, *const i16, i32) -> i32
            );
            let finish = symbol!(
                b"vosk_recognizer_final_result",
                unsafe extern "C" fn(Handle) -> *const c_char
            );
            let free = symbol!(b"vosk_recognizer_free", unsafe extern "C" fn(Handle));
            let set_words = symbol!(
                b"vosk_recognizer_set_words",
                unsafe extern "C" fn(Handle, i32)
            );
            let partial = symbol!(
                b"vosk_recognizer_partial_result",
                unsafe extern "C" fn(Handle) -> *const c_char
            );
            let result_json = symbol!(
                b"vosk_recognizer_result",
                unsafe extern "C" fn(Handle) -> *const c_char
            );
            let rec = match self.stream.take() {
                Some((key, rec)) if Some(&key) == session.as_ref() => rec,
                prev => {
                    if let Some((_, old)) = prev {
                        free(old)
                    }
                    new(self.ptr, 16000., words.as_ptr())
                }
            };
            if rec.is_null() {
                return Err("Cannot create recognizer".into());
            }
            set_words(rec, 1);
            let accepted = feed(rec, audio.as_ptr(), audio.len() as i32);
            let result = match (accepted, session.as_ref()) {
                (-1, _) => {
                    free(rec);
                    return Err("Vosk failed to process audio".into());
                }
                (_, None) => finish(rec),
                (0, Some(_)) => partial(rec),
                (_, Some(_)) => result_json(rec),
            };
            let data = if result.is_null() {
                vec![]
            } else {
                CStr::from_ptr(result).to_bytes().to_vec()
            };
            if let Some(key) = session {
                self.stream = Some((key, rec))
            } else {
                free(rec)
            }
            let obj: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            Ok(obj)
        }
    }
}
#[tauri::command]
pub async fn offline(
    audio: Vec<i16>,
    mut words: Vec<String>,
    session: Option<String>,
) -> Result<serde_json::Value> {
    if audio.is_empty() || audio.len() > 128000 || words.len() > 10000 {
        return Err("Invalid recording or vocabulary".into());
    }
    words.retain(|w| {
        !w.is_empty() && w.len() < 100 && w.chars().all(|c| c.is_ascii_lowercase() || c == ' ')
    });

    tauri::async_runtime::spawn_blocking(move || {
        let mut slot = MODEL.lock().unwrap();
        if slot.is_none() {
            *slot = Some(Model::open()?)
        }
        let m = slot.as_mut().unwrap();
        let unknown = m.filter(&mut words)?;
        words.push("[unk]".into());
        let mut result = m.recognize(&audio, &serde_json::to_string(&words).unwrap(), session)?;
        result["unknown"] = serde_json::json!(unknown);
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
#[ignore = "needs native Vosk runtime and model"]
fn silence() {
    let mut m = Model::open().unwrap();
    assert_eq!(
        m.recognize(&vec![0; 16000], r#"["computer","[unk]"]"#, None)
            .unwrap()["text"],
        ""
    );
}

#[cfg(windows)]
#[test]
#[ignore = "needs native Vosk and Windows speech synthesis"]
fn synthesized_command() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.wav");
    let status = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            r#"
        Add-Type -AssemblyName System.Speech
        $speaker=New-Object System.Speech.Synthesis.SpeechSynthesizer
        $fmt=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000,'Sixteen','Mono')
        $speaker.SetOutputToWaveFile($env:TEST_AUDIO,$fmt)
        $speaker.Speak('computer hat on')
        $speaker.Dispose()
        "#,
        ])
        .env("TEST_AUDIO", &file)
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = std::fs::read(file).unwrap();
    let offset = bytes.windows(4).position(|s| s == b"data").unwrap() + 8;
    let mut samples: Vec<i16> = bytes[offset..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect();
    samples.extend(vec![0; 16000]);
    let transcript = tauri::async_runtime::block_on(crate::whisper::local_whisper(
        samples.clone(),
        "Computer, hat, glasses, coat".into(),
    ))
    .unwrap();
    assert!(transcript.to_lowercase().contains("hat"), "{transcript}");
    let mut heard = vec![];
    for chunk in samples.chunks(4000) {
        let result = tauri::async_runtime::block_on(offline(
            chunk.to_vec(),
            ["computer", "hat", "on", "off", "stop listening", "undo"]
                .map(str::to_owned)
                .to_vec(),
            Some("synthesis".into()),
        ))
        .unwrap();
        if result["text"].as_str().is_some_and(|t| !t.is_empty()) {
            heard.push(result)
        }
    }
    assert_eq!(heard.len(), 1);
    let result = &heard[0];
    assert_eq!(result["text"], "computer hat on");
    assert_eq!(result["result"].as_array().unwrap().len(), 3);
}
