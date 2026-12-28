//! Everything the pages show: `Snapshot` in web/src/lib/types/snapshot.ts.

use super::{Engine, LogEntry, SNAPSHOT_GAP, State};
use crate::audio::Status;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use v2osc_core::{
    actions::{self, LiveState},
    model::{Control, Preset, Settings},
    setup,
};

/// What `Audio` says about itself, asked for before the engine's lock is taken.
#[derive(Default)]
struct Heard {
    recording: bool,
    status: Status,
    defaults: [String; 2],
}

#[derive(Serialize)]
struct Snapshot<'a> {
    release: &'static str,
    #[serde(rename = "vrcxReads")]
    vrcx_reads: u64,
    #[serde(rename = "importedFrom")]
    imported_from: Option<&'a str>,
    message: &'a str,
    recording: bool,
    avatar: Option<Wearing<'a>>,
    controls: Vec<Shown<'a>>,
    presets: &'a [Preset],
    settings: &'a Settings,
    heard: &'a str,
    notice: &'a str,
    log: &'a VecDeque<LogEntry>,
    clashes: &'a [String],
    live: LiveState,
    status: Statuses<'a>,
    defaults: [String; 2],
}
#[derive(Serialize)]
struct Wearing<'a> {
    id: &'a str,
    name: &'a str,
    /// False while VRChat hasn't written the avatar's file.
    loaded: bool,
}
#[derive(Serialize)]
struct Shown<'a> {
    #[serde(flatten)]
    control: &'a Control,
    value: Option<Value>,
}
#[derive(Serialize)]
struct Statuses<'a> {
    game: bool,
    port: &'a str,
    rival: &'a str,
    #[serde(flatten)]
    audio: Status,
}

impl State {
    fn snapshot(&mut self, heard: Heard) -> String {
        let worn = self.worn();
        let avatar = self.avatar(&self.avatar);
        let controls = worn.controls.iter().map(|(i, _)| {
            let control = &worn.view.controls[*i];
            let value = control.address.as_ref().and_then(|a| self.values.get(a));
            Shown {
                control,
                value: setup::shown(control, value),
            }
        });
        let snapshot = Snapshot {
            release: env!("CARGO_PKG_VERSION"),
            vrcx_reads: self.vrcx_reads,
            imported_from: self.db.imported_from.as_deref(),
            message: &self.message,
            recording: heard.recording,
            avatar: (!self.avatar.is_empty()).then(|| Wearing {
                id: &self.avatar,
                name: avatar
                    .map(|a| a.name.as_str())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&self.avatar),
                loaded: avatar.is_some(),
            }),
            controls: controls.collect(),
            presets: &worn.view.presets,
            settings: &self.db.settings,
            heard: &self.heard,
            notice: &self.notice,
            log: &self.log,
            clashes: &worn.clashes,
            live: actions::live(&self.values),
            status: Statuses {
                game: !self.avatar.is_empty(),
                port: &self.port_error,
                rival: &self.rival,
                audio: heard.status,
            },
            defaults: heard.defaults,
        };
        // Only a map with keys that aren't text can fail here, and there is none.
        serde_json::to_string(&snapshot).unwrap_or_default()
    }
    /// Takes note that the pages get this one, and numbers it. The number isn't in what is compared.
    fn sent(&mut self, json: String) -> String {
        self.seq += 1;
        let numbered = format!(
            "{{\"seq\":{},{}",
            self.seq,
            json.get(1..).unwrap_or_default()
        );
        self.shown = json;
        self.shown_at = Some(self.osc.now());
        numbered
    }
}
impl Engine {
    fn heard(&self) -> Heard {
        self.audio().map_or_else(Heard::default, |a| Heard {
            recording: a.recording(),
            status: a.status(),
            defaults: [a.default_microphone(), a.default_speaker()],
        })
    }
    /// The snapshot for a page that asks. The next event waits as if this had been one, so that it
    /// can't overtake this answer on its way to the page.
    pub fn state(&self) -> String {
        let heard = self.heard();
        self.look(|s| {
            let json = s.snapshot(heard);
            s.sent(json)
        })
    }
    /// Sends the snapshot when it differs from what the pages have, and not too often.
    pub fn publish(&self) {
        let due = |s: &State| {
            let soon = |t| s.osc.now().saturating_duration_since(t) < SNAPSHOT_GAP;
            s.dirty && !s.shown_at.is_some_and(soon)
        };
        // Taken back first: what `Audio` changes from here on has to be asked for again.
        let mut s = self.lock();
        if !due(&s) {
            return;
        }
        s.dirty = false;
        drop(s);
        let heard = self.heard();
        let mut s = self.lock();
        let json = s.snapshot(heard);
        if json == s.shown {
            return;
        }
        let json = s.sent(json);
        drop(s);
        self.world.emit("snapshot", json);
    }
}
