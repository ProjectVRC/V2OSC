//! Changing a setting, and what else has to happen then.

use super::{Effect, Engine, State, profile::RIVAL_PAUSED};
use crate::Result;
use serde_json::{Value, json};
use v2osc_core::{model::Settings, text::normalize};

/// Set by the program itself: a page that could change these could approve another server, or have
/// any file opened.
const OURS: [&str; 4] = ["sttOrigin", "ttsOrigin", "vrcxdOrigin", "vrcx_path"];
/// The microphone has to start again for these.
const RESTARTS: [&str; 8] = [
    "wake",
    "mode",
    "mic",
    "listening",
    "remote",
    "retryRemote",
    "whisper",
    "forever",
];

/// The same, whichever way the numbers are written.
fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| alike(v, w)))
        }
        _ => a == b,
    }
}
/// The settings with one of them changed.
fn with(settings: &Settings, key: &str, value: &Value) -> Result<Settings> {
    let known = serde_json::to_value(Settings::default()).map_err(|e| e.to_string())?;
    if known.get(key).is_none() || OURS.contains(&key) {
        return Err(format!("Unknown setting {key}"));
    }
    // Reading is forgiving, so what comes out is held against what was meant to go in.
    let mut all = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    all[key] = value.clone();
    let new: Settings = serde_json::from_value(all).map_err(|e| e.to_string())?;
    let kept = serde_json::to_value(&new).map_err(|e| e.to_string())?;
    let volume = |n| key != "volume" || (0.0..=100.).contains(&n);
    let within = value.as_f64().is_none_or(volume);
    if !within || !alike(&kept[key], value) {
        return Err(format!("{value} isn't a value for {key}"));
    }
    Ok(new)
}

impl Engine {
    /// False when it can't be that: a wake word has to be something you can say.
    pub fn set_setting(&self, key: &str, value: Value) -> Result<bool> {
        if key == "wake" && value.as_str().is_some_and(|w| normalize(w).is_empty()) {
            return Ok(false);
        }
        let value = match value.as_f64() {
            Some(n) if key == "wait" => json!(n.round().clamp(1., 30.) as u8),
            _ => value,
        };
        let change = |s: &mut State| {
            let new = with(&s.db.settings, key, &value)?;
            let changes = new != s.db.settings;
            if changes {
                s.db().settings = new;
            }
            Ok::<_, String>(changes)
        };
        let then = |s: &mut State| {
            if key == "listening" {
                s.rival.clear();
                // From here on it is your choice.
                s.db().settings.other.remove(RIVAL_PAUSED);
            }
            if matches!(key, "mic" | "speaker") {
                s.notice.clear();
            }
            if RESTARTS.contains(&key) {
                s.sleep();
                s.effects.extend([Effect::Stop, Effect::Start]);
            }
        };
        // Pausing or no longer allowing something can't wait for the disk, whatever becomes of it.
        let changed = if key == "listening" || value == false {
            let ticket = self.act(|s| {
                Ok::<_, String>(change(s)?.then(|| {
                    then(s);
                    s.saver.ticket(s.db.clone(), None)
                }))
            })?;
            ticket.map(|t| t.wait()).transpose()?.is_some()
        } else {
            self.change_then(change, then)?
        };
        if !changed {
            return Ok(true);
        }
        if key == "use_vrcx" {
            self.database();
        }
        // Switching VRCXD off takes its names away again.
        if matches!(key, "fix_files" | "use_vrcxd") {
            self.scan();
        }
        Ok(true)
    }
    pub fn listen_anyway(&self) -> Result<bool> {
        if let Some(audio) = self.audio() {
            audio.insist();
        }
        self.set_setting("listening", true.into())
    }
    pub fn clear_log(&self) {
        self.act(|s| s.log.clear());
    }
}
