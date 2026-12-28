use crate::{Result, offline::path};
use std::sync::{Mutex, MutexGuard};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

static CONTEXT: Mutex<Option<WhisperContext>> = Mutex::new(None);

/// A panic while it was used leaves the model as it was, since each use has a state of its own.
fn context() -> MutexGuard<'static, Option<WhisperContext>> {
    CONTEXT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn available() -> bool {
    path("V2OSC_WHISPER_MODEL", "runtime/ggml-base.en.bin").is_file()
}

/// Listens to 16 kHz mono as a whole. The hint has words to expect.
pub fn recognize(audio: &[i16], hint: &str) -> Result<String> {
    if audio.is_empty() || audio.len() > 160000 || hint.len() > 2048 || hint.contains('\0') {
        return Err("Invalid Whisper input".into());
    }
    let mut context = context();
    if context.is_none() {
        whisper_rs::install_logging_hooks();
        let mut options = WhisperContextParameters::default();
        options.use_gpu(false);
        let file = path("V2OSC_WHISPER_MODEL", "runtime/ggml-base.en.bin");
        if !file.is_file() {
            return Err("Missing local Whisper model. Run prepare-offline.ps1.".into());
        }
        *context = Some(WhisperContext::new_with_params(file, options).map_err(|e| e.to_string())?);
    }
    let mut state = context
        .as_ref()
        .unwrap()
        .create_state()
        .map_err(|e| e.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(
        (std::thread::available_parallelism().map_or(2, usize::from) / 2).clamp(1, 4) as i32,
    );
    params.set_language(Some("en"));
    params.set_temperature(0.);
    params.set_temperature_inc(0.);
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_initial_prompt(hint);
    let pcm: Vec<_> = audio.iter().map(|&v| v as f32 / 32768.).collect();
    state.full(params, &pcm).map_err(|e| e.to_string())?;
    let mut parts = vec![];
    for part in state.as_iter() {
        let n = part.n_tokens();
        let logp: f32 = (0..n)
            .filter_map(|i| part.get_token(i))
            .map(|t| t.token_probability().ln())
            .sum();
        if n > 0 && logp > -(n as f32) {
            parts.push(
                part.to_str_lossy()
                    .map_err(|e| e.to_string())?
                    .trim()
                    .to_owned(),
            );
        }
    }
    Ok(parts.join(" "))
}

#[test]
fn a_panic_does_not_end_whisper() {
    let broken = std::thread::spawn(|| {
        let _context = context();
        panic!("on purpose");
    });
    assert!(broken.join().is_err());
    assert!(CONTEXT.is_poisoned());
    drop(context());
}
