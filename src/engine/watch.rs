//! What happens by itself: VRChat's changes, the deadlines, and telling the pages.

use super::{
    Awake, Effect, Engine, Pick, READINGS_GAP, Reading, SNAPSHOT_GAP, State, Undo, act::number,
};
use crate::{
    audio::Sound,
    osc::{MUTE, lock, trigger},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use v2osc_core::setup;

/// So many changes in a row, up to when you begin to pick, are noise and not you flipping something.
const NOISE: usize = 3;
/// What VRChat reports this soon after we sent it is an echo, or from just before that.
const ECHO: Duration = Duration::from_secs(2);
/// A slider moved by no more than this didn't move.
const SAME: f64 = 0.005;
/// While an avatar loads, VRChat tells how things are and not what you just did.
const LOADING: Duration = Duration::from_secs(3);

impl State {
    /// Takes in what VRChat said since the last time.
    pub fn sync(&mut self) {
        let osc = self.osc.clone();
        let mut live = lock(&osc.live);
        if live.error != self.port_error {
            self.port_error.clone_from(&live.error);
            self.dirty = true;
        }
        let changed = std::mem::take(&mut live.changed);
        let flips = std::mem::take(&mut live.flips);
        let moves = std::mem::take(&mut live.moves);
        if live.generation != self.generation {
            self.generation = live.generation;
            self.values.clone_from(&live.values);
            let previous = std::mem::replace(&mut self.avatar, live.avatar.clone());
            drop(live);
            self.switched(previous);
        } else {
            for address in &changed {
                if let Some(value) = live.values.get(address) {
                    self.values.insert(address.clone(), value.clone());
                }
            }
            drop(live);
            if !changed.is_empty() {
                self.moved(changed);
            }
        }
        for (address, old, new) in moves {
            self.noticed(address, old.as_ref(), &new);
        }
        let now = self.osc.now();
        let loading = |t| now.saturating_duration_since(t) <= LOADING;
        let loading = self.loaded_at.is_some_and(loading);
        for (key, on) in flips {
            if !loading && let Err(e) = self.automatic(key, on) {
                self.error(&e);
            }
            self.dirty = true;
        }
    }
    /// Another avatar, or the same one again: nothing remembered about the last one holds.
    fn switched(&mut self, previous: String) {
        self.worn = None;
        if self.pick.take().is_some() {
            self.effects.push(Effect::Emit("picked", "null".into()));
        }
        self.history.clear();
        self.restores.clear();
        self.loaded_at = Some(self.osc.now());
        self.recent.clear();
        self.counted.clear();
        self.sent_at.clear();
        self.normal = None;
        self.announcement = None;
        self.sleep();
        let wearing = self.wearing.take();
        if !previous.is_empty() && previous != self.avatar {
            if wearing.is_some_and(|(id, _)| id == self.avatar) {
                self.remember(Undo::Wear(previous.clone()));
            }
            self.db().previous = Some(previous);
            self.persist();
        }
        if let Some(reading) = &mut self.reading {
            reading.stale = true;
        }
        self.dirty = true;
        self.rescan = true;
        // VRChat writes the file of a new avatar a moment later.
        self.next_scan = self.osc.now() + Duration::from_secs(1);
    }
    fn moved(&mut self, changed: indexmap::IndexSet<String>) {
        let worn = self.worn();
        for address in changed {
            // Most of what VRChat reports is about how you move, and shown nowhere.
            self.dirty |= worn.addresses.contains(&address)
                || address.starts_with("/avatar/eyeheight")
                || trigger(&address).is_some();
        }
        if let Some(reading) = &mut self.reading {
            reading.stale = true;
        }
    }
    /// Whether this is something you flipped, for picking it.
    fn noticed(&mut self, address: String, old: Option<&Value>, new: &Value) {
        let Some(new) = number(new) else { return };
        let now = self.osc.now();
        // From the last value that counted, so that a slider moved slowly still adds up.
        let last = self.counted.get(&address).copied();
        let last = last.or_else(|| old.and_then(number));
        let sent = self.sent_at.get(&address);
        let ours = sent.is_some_and(|t| now.saturating_duration_since(*t) < ECHO);
        if !ours
            && let Some(last) = last
            && (last - new).abs() <= SAME
        {
            self.counted.insert(address, last);
            return;
        }
        self.counted.insert(address.clone(), new);
        if ours {
            return;
        }
        let times = self.recent.entry(address.clone()).or_default();
        times.push_back(now);
        if times.len() > NOISE {
            times.pop_front();
        }
        if let Some(pick) = &mut self.pick
            && !pick.noisy.contains(&address)
            && !pick.list.contains(&address)
        {
            pick.list.insert(0, address);
            pick.fresh = true;
        }
    }
    fn timers(&mut self, now: Instant) {
        if let Some(Awake::Until(end)) = self.awake
            && now > end
        {
            self.awake = None;
            // Something you began to say before this still counts.
            self.expired = Some(end);
            self.chime(Sound::Asleep);
        }
        if self.wearing.as_ref().is_some_and(|(_, until)| now > *until) {
            self.wearing = None;
            self.error("Avatar change not confirmed by VRChat");
            self.chime(Sound::Failed);
            self.dirty = true;
        }
        let osc = self.osc.clone();
        let mut live = lock(&osc.live);
        let mut missed = live.missed(now);
        let mute = live.values.get(MUTE).cloned();
        drop(live);
        if let Some(i) = missed.iter().position(|address| address == MUTE) {
            missed.remove(i);
            if mute.is_none() {
                self.values.remove(MUTE);
            }
            self.error(
                "VRChat didn't respond to the mute button, so your mute may not have changed",
            );
            self.chime(Sound::Failed);
            self.dirty = true;
        }
        // Answers are only heard when the port is ours.
        if !missed.is_empty() && self.port_error.is_empty() {
            for address in &missed {
                let name = self.name_of(address);
                self.error(&format!(
                    "VRChat didn't respond to {name}, so it may not have changed."
                ));
            }
            self.chime(Sound::Failed);
            self.dirty = true;
        }
        if let Some((_, line)) = self.announcement.take_if(|(at, _)| now >= *at) {
            self.announce_now(line);
            self.dirty = true;
        }
        if self.unknown() && now >= self.next_scan {
            self.next_scan = now + Duration::from_secs(5);
            self.rescan = true;
        }
    }
    /// What you know a parameter as.
    fn name_of(&mut self, address: &str) -> String {
        let worn = self.worn();
        let mut controls = worn.view.controls.iter();
        if let Some(c) = controls.find(|c| c.address.as_deref() == Some(address))
            && !c.name.is_empty()
        {
            return c.name.clone();
        }
        let mut params = self
            .avatar(&self.avatar)
            .into_iter()
            .flat_map(|a| &a.params);
        let label = params.find(|p| p.address == address).map(|p| &p.label);
        let name = label.and_then(|label| label.rsplit('\u{203a}').next());
        let name = name.map(str::trim).filter(|name| !name.is_empty());
        name.or(address.rsplit('/').next())
            .unwrap_or(address)
            .into()
    }
    /// Wearing an avatar VRChat hasn't written a file for yet.
    fn unknown(&self) -> bool {
        !self.avatar.is_empty() && self.avatar(&self.avatar).is_none()
    }
    /// When there is something to do again, if nothing happens before that.
    fn deadline(&self) -> Option<Instant> {
        // The timers above want these to have passed, so ask an instant later.
        let after = |t: Instant| t + Duration::from_millis(1);
        let awake = match self.awake {
            Some(Awake::Until(end)) => Some(after(end)),
            _ => None,
        };
        let snapshot = self.dirty.then(|| self.shown_at.map(|t| t + SNAPSHOT_GAP));
        let reading = self.reading.as_ref().filter(|r| r.stale);
        [
            awake,
            self.wearing.as_ref().map(|(_, until)| after(*until)),
            lock(&self.osc.live).deadline(),
            self.announcement.as_ref().map(|(at, _)| *at),
            self.unknown().then_some(self.next_scan),
            snapshot.flatten(),
            reading.and_then(|r| r.at).map(|t| t + READINGS_GAP),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    /// What the open picker and the editor want to know, when it changed.
    fn tell(&mut self, now: Instant) {
        if let Some(pick) = self.pick.as_mut().filter(|pick| pick.fresh)
            && let Ok(list) = serde_json::to_string(&pick.list)
        {
            pick.fresh = false;
            self.effects.push(Effect::Emit("picked", list));
        }
        if let Some(reading) = self.reading.as_mut().filter(|r| r.stale)
            && reading
                .at
                .is_none_or(|t| now.saturating_duration_since(t) >= READINGS_GAP)
        {
            reading.stale = false;
            let json = if reading.id == self.avatar {
                let sorted: BTreeMap<_, _> = self.values.iter().collect();
                serde_json::to_string(&sorted).unwrap_or_default()
            } else {
                "null".into()
            };
            if reading.sent.as_ref() != Some(&json) {
                reading.at = Some(now);
                reading.sent = Some(json.clone());
                self.effects.push(Effect::Emit("readings", json));
            }
        }
    }
}
impl Engine {
    /// Does everything that is due and returns when that is again.
    pub fn step(&self) -> Option<Instant> {
        let mut s = self.lock();
        s.sync();
        s.timers(self.osc.now());
        s.tell(self.osc.now());
        let effects = std::mem::take(&mut s.effects);
        drop(s);
        self.perform(effects);
        self.publish();
        self.lock().deadline()
    }
    /// Whether the avatars have to be read again, which the caller then has to do.
    pub fn wants_scan(&self) -> bool {
        std::mem::take(&mut self.lock().rescan)
    }

    pub fn current_values(&self, id: &str) -> Option<BTreeMap<String, Value>> {
        self.look(|s| {
            let worn = s.worn();
            (!id.is_empty() && s.avatar == id).then(|| {
                let shown = |c: &v2osc_core::model::Control| {
                    let value = s.values.get(c.address.as_ref()?)?;
                    Some((c.param.clone(), setup::shown(c, Some(value))?))
                };
                worn.view.controls.iter().filter_map(shown).collect()
            })
        })
    }
    pub fn watch_readings(&self, id: Option<String>) {
        self.act(|s| {
            s.reading = id.map(|id| Reading {
                id,
                sent: None,
                at: None,
                stale: true,
            })
        });
    }
    /// "" when it started, or why it can't. `known` is what the page thinks the avatar has.
    pub fn pick_start(&self, id: &str, known: &[String]) -> String {
        self.act(|s| {
            if id.is_empty() || s.avatar != id {
                return "Wear this avatar first".into();
            }
            let params = s.avatar(id).map_or(&[][..], |a| &a.params);
            if !known.iter().all(|k| params.iter().any(|p| p.address == *k)) {
                return "Reopen this avatar after its update.".into();
            }
            // Already moving before you asked, face tracking say. When VRChat's port isn't ours,
            // changes are seen only every 3 seconds, so that looks back further.
            let span = Duration::from_secs(if s.port_error.is_empty() { 5 } else { 10 });
            let now = s.osc.now();
            let late = |t: &Instant| now.saturating_duration_since(*t) < span;
            let noisy = s.recent.iter();
            let noisy =
                noisy.filter(|(_, times)| times.len() == NOISE && times.front().is_some_and(late));
            s.pick = Some(Pick {
                noisy: noisy.map(|(address, _)| address.clone()).collect(),
                list: vec![],
                fresh: false,
            });
            String::new()
        })
    }
    pub fn pick_stop(&self) {
        self.act(|s| s.pick = None);
    }
    /// The page is gone or starts again, so nobody waits for these any more.
    pub fn page_left(&self) {
        self.act(|s| {
            s.pick = None;
            s.reading = None;
        });
    }
}
