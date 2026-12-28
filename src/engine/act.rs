//! What reaches VRChat, and how to take it back.

use super::{Effect, Engine, State, Undo};
use crate::{
    Result,
    audio::Sound,
    controls::{self, Change, Track},
    game,
    osc::{equal, lock, truthy},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use v2osc_core::{
    actions,
    model::{ChatRow, Kind, Step},
    setup,
};

pub type Extras = HashMap<String, Vec<String>>;
#[derive(Debug, Serialize)]
pub struct Sent {
    pub ok: bool,
    pub message: String,
}

pub fn step(param: &str, value: Value) -> Step {
    Step {
        param: param.into(),
        value,
        int: false,
        name: None,
        source: None,
        other: Default::default(),
    }
}

const CHATBOX: &str = "/chatbox/input";

/// A parameter's value as a number, to see how far it moved.
pub fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_bool().map(|on| f64::from(u8::from(on))))
}

impl State {
    fn available(&self, id: &str) -> Result<()> {
        if self.avatar != id || id.is_empty() {
            return Err("Wear this avatar first.".into());
        }
        Ok(())
    }
    fn transmit(
        &mut self,
        id: &str,
        updates: Vec<Change>,
        generation: u64,
        track: Track,
    ) -> Result<Vec<Change>> {
        self.available(id)?;
        if updates.is_empty() {
            return Err("Nothing to change".into());
        }
        let avatar = self.avatar(id).ok_or("Unknown avatar")?;
        let before = controls::send(&self.osc, avatar, updates.clone(), generation, track)?;
        self.resent();
        // Ours, so none of these is something you flipped. `before` also has the reactions.
        for u in updates {
            self.put(u.address, u.value);
        }
        for b in &before {
            if let Some(value) = &b.expected {
                self.put(b.address.clone(), value.clone());
            }
        }
        Ok(before)
    }
    fn put(&mut self, address: String, value: Value) {
        if let Some(n) = number(&value) {
            self.counted.insert(address.clone(), n);
        }
        self.sent_at.insert(address.clone(), self.osc.now());
        self.values.insert(address, value);
    }
    /// `auto` when a rule does it and not you, which undo leaves alone.
    pub fn apply(
        &mut self,
        id: &str,
        name: &str,
        steps: &[Step],
        extras: &Extras,
        auto: bool,
    ) -> Result<Vec<Change>> {
        self.available(id)?;
        let worn = self.worn();
        let updates = setup::changes(&worn.view, steps, extras)?;
        let unknown = updates
            .iter()
            .any(|u| self.values.get(&u.address).is_none_or(Value::is_null));
        let updates: Vec<_> = updates.iter().map(Change::from).collect();
        self.sequence += 1;
        let token = self.sequence;
        let track = if auto {
            Track::No
        } else {
            let watched = worn.view.controls.iter().filter(|c| !c.removed);
            Track::React(token, watched.filter_map(|c| c.address.clone()).collect())
        };
        let generation = self.generation;
        let before = self.transmit(id, updates.clone(), generation, track)?;
        if !auto {
            // You changed it since, so the rule doesn't put it back any more.
            for saved in self.restores.values_mut() {
                for u in &updates {
                    saved.shift_remove(&u.address);
                }
            }
            if !before.is_empty() {
                self.remember(Undo::Restore {
                    id: id.into(),
                    before: before.clone(),
                    generation,
                    token: Some(token),
                });
            } else if unknown {
                self.remember(Undo::Unknown);
            }
        }
        self.note(name);
        Ok(before)
    }
    pub fn wear(&mut self, id: &str) -> Result<()> {
        let name = self.avatar(id).ok_or("Unknown avatar")?.name.clone();
        controls::wear(&self.osc, id, self.generation)?;
        self.wearing = Some((id.into(), self.osc.now() + Duration::from_secs(6)));
        self.note(&format!("Wear {name}"));
        Ok(())
    }
    pub fn undo(&mut self) -> Result<()> {
        if let Some(Undo::Game { address, .. }) = self.history.front()
            && address == "/input/Voice"
        {
            // Before it is taken off the list, or the next undo would take back something older.
            game::mute_answered(&self.osc)?;
        }
        match self.history.pop_front().ok_or("Nothing to undo")? {
            Undo::Restore {
                id,
                before,
                generation,
                token,
            } => {
                let track = token.map_or(Track::No, Track::Undo);
                self.transmit(&id, before, generation, track)?;
            }
            Undo::Unknown => return Err("Previous values unknown".into()),
            Undo::Game {
                address,
                before,
                title,
            } => {
                let before = before.ok_or_else(|| format!("Cannot undo {title}"))?;
                if address == CHATBOX {
                    self.announcement = None;
                }
                self.game(&address, before, false)?;
            }
            Undo::Wear(id) => self.wear(&id)?,
        }
        self.note("Undo");
        Ok(())
    }

    fn game(&mut self, address: &str, value: Value, sound: bool) -> Result<()> {
        if address == "/input/Voice" {
            game::mute_answered(&self.osc)?;
        }
        game::game(&self.osc, address, value, sound, self.generation)?;
        let osc = self.osc.clone();
        let live = lock(&osc.live);
        if let Some(value) = live.values.get(address) {
            self.values.insert(address.into(), value.clone());
        }
        self.resent();
        // Sent all the same, in case VRChat is there and only wasn't heard yet. But most of these
        // are never confirmed, and "done" for a panic that reached nobody would be a lie.
        if !live.found() {
            return Err("VRChat wasn't found, so this may not have worked".into());
        }
        Ok(())
    }
    /// VRChat may not repeat what we sent, so the live values have to be told by us.
    fn resent(&mut self) {
        if let Some(reading) = &mut self.reading {
            reading.stale = true;
        }
    }
    /// One of VRChat's own controls.
    pub fn run(&mut self, action: &str, arg: &Value, title: &str) -> Result<String> {
        if action == "mute" {
            // Before the plan, which would call you "already muted" while that is changing.
            game::mute_answered(&self.osc)?;
        }
        let plan = actions::plan(action, arg, title, &self.db, &self.values, &mut self.normal)?;
        if action == "chat" {
            let now = self.osc.now();
            // VRChat ignores messages that come too often.
            let soon = |t| now.saturating_duration_since(t) < Duration::from_millis(1500);
            if self.last_chat.is_some_and(soon) {
                return Err("Too soon after the last message, so it wasn't sent".into());
            }
            self.last_chat = Some(now);
        }
        if plan.address == CHATBOX {
            self.announcement = None;
        }
        self.game(&plan.address, plan.value, plan.sound)?;
        self.remember(Undo::Game {
            address: plan.address,
            before: plan.before,
            title: plan.title,
        });
        // Sent all the same, in case that is out of date.
        let mode = self.values.get("/usercamera/Mode");
        if matches!(action, "photo" | "timed") && mode.is_some_and(|m| equal(m, &json!(0))) {
            let closed = "Your camera is closed. Open it in VRChat first: apps aren't allowed to";
            return Err(closed.into());
        }
        self.note(title);
        Ok(title.into())
    }
    pub fn press_game(&mut self, phrase: &str) -> Result<String> {
        let cmd = actions::lookup(phrase).ok_or("No matching command")?;
        self.run(&cmd.action, &cmd.arg, phrase)
    }
    /// Says in the chatbox what a voice command did, but not over something you just said there.
    pub fn announce(&mut self, result: &str) {
        self.announcement = None;
        let now = self.osc.now();
        let chatted = |t| now.saturating_duration_since(t) < Duration::from_secs(10);
        if self.last_chat.is_some_and(chatted) {
            return;
        }
        if let Some(line) = actions::announcement(&self.db, result) {
            let last = self.last_announcement;
            let at = last.map_or(now, |t| now.max(t + Duration::from_secs(3)));
            self.announcement = Some((at, line));
        }
    }
    pub fn announce_now(&mut self, line: String) {
        if !self.db.game.announce.on {
            return;
        }
        self.last_announcement = Some(self.osc.now());
        if let Err(e) = self.game(CHATBOX, json!(line), false) {
            self.note(&e);
        }
    }

    /// VRChat says that a rule's state began or ended.
    pub fn automatic(&mut self, key: &str, on: bool) -> Result<()> {
        let rule = self.db.game.auto.get(key).cloned().unwrap_or_default();
        let id = self.avatar.clone();
        if !on && rule.restore {
            let saved = self.restores.remove(key).unwrap_or_default();
            // Only what still is as the rule left it.
            let as_left = |c: &Change| {
                let now = self.values.get(&c.address);
                now.zip(c.expected.as_ref())
                    .is_some_and(|(now, then)| controls::same(now, then))
            };
            let updates: Vec<_> = saved.into_values().filter(as_left).collect();
            if !updates.is_empty() {
                self.transmit(&id, updates, self.generation, Track::No)?;
            }
            return Ok(());
        }
        let name = if on { &rule.start } else { &rule.end };
        if name.is_empty() {
            return Ok(());
        }
        // By its exact name: "Outfit 2" and "Outfit two" sound alike but aren't the same preset.
        let (worn, wanted) = (self.worn(), name.to_lowercase());
        let presets = worn.view.presets.iter();
        let mut found = presets.filter(|p| p.name.to_lowercase() == wanted);
        let (Some(preset), None) = (found.next(), found.next()) else {
            return Ok(());
        };
        let before = self.apply(&id, name, &preset.steps, &Extras::new(), true)?;
        if on && rule.restore {
            let saved = before.into_iter().map(|c| (c.address.clone(), c));
            self.restores.insert(key.into(), saved.collect());
        }
        Ok(())
    }

    fn try_param(&mut self, id: &str, param: &str, extra: &[String]) -> Result<String> {
        self.available(id)?;
        let avatar = self.avatar(id).ok_or("Unknown avatar")?;
        let mut params = avatar.params.iter();
        let first = params.find(|p| p.param == param).ok_or("Missing control")?;
        let on = !self.values.get(&first.address).is_some_and(truthy);
        let value = match first.kind {
            Kind::Bool => json!(on),
            _ => json!(u8::from(on)),
        };
        let linked = setup::linked(avatar, extra);
        let updates = avatar
            .params
            .iter()
            .filter(|p| {
                let linked = linked.iter().any(|extra| extra.param == p.param);
                p.kind == first.kind && (p.param == param || linked)
            })
            .map(|p| Change {
                index: p.index,
                address: p.address.clone(),
                value: value.clone(),
                expected: None,
            })
            .collect();
        let generation = self.generation;
        let before = self.transmit(id, updates, generation, Track::No)?;
        self.remember(Undo::Restore {
            id: id.into(),
            before,
            generation,
            token: None,
        });
        Ok("Sent".into())
    }
    pub fn game_page(&mut self) -> Value {
        let worn = self.worn();
        let wearing = !self.avatar.is_empty();
        actions::page(&worn.view, &self.db, &self.values, wearing, &worn.taken)
    }
    pub fn chime(&mut self, sound: Sound) {
        self.effects.push(Effect::Chime(sound));
    }
}

/// What the pages ask for. Those that answer with a text show it, also when it is a problem.
impl Engine {
    pub fn wear(&self, id: &str) -> String {
        self.act(|s| {
            let result = s.wear(id).map(|_| String::new());
            s.told(result)
        })
    }
    pub fn undo(&self) {
        self.act(|s| {
            if let Err(e) = s.undo() {
                s.error(&e);
            }
        })
    }
    pub fn press(&self, id: &str, param: &str, value: Value) {
        self.act(|s| {
            let steps = [step(param, value)];
            if let Err(e) = s.apply(id, param, &steps, &Extras::new(), false) {
                s.error(&e);
            }
        })
    }
    pub fn try_param(&self, id: &str, param: &str, extra: &[String]) -> String {
        self.act(|s| {
            let result = s.try_param(id, param, extra);
            s.told(result)
        })
    }
    pub fn apply_preset(&self, id: &str, name: &str, steps: &[Step], extras: &Extras) -> Sent {
        self.act(|s| {
            let result = s.apply(id, name, steps, extras, false);
            let ok = result.is_ok();
            let message = s.told(result.map(|_| "Sent".into()));
            Sent { ok, message }
        })
    }
    pub fn game_press(&self, phrase: &str) -> String {
        self.act(|s| {
            let result = s.press_game(phrase);
            s.told(result)
        })
    }
    pub fn set_zoom(&self, value: f64) -> String {
        self.act(|s| {
            let result = s.run("zoom", &json!(value), &format!("Zoom {value}"));
            s.told(result)
        })
    }
    pub fn send_chat(&self, text: &str) -> String {
        self.act(|s| {
            let result = s.run("chat", &json!(text), "Chatbox");
            s.told(result)
        })
    }
    pub fn game_page(&self) -> Value {
        self.look(State::game_page)
    }
    pub fn save_height(&self, value: Option<f64>) -> Result<String> {
        self.change(|s| {
            s.db().game.height = value.map(|n| n.clamp(0.1, 100.));
            Ok(match value {
                Some(n) if n != 0. => "Default saved".into(),
                _ => "Default forgotten".into(),
            })
        })
    }
    pub fn set_group(&self, key: &str, on: bool) -> Result<()> {
        self.change(|s| {
            if !actions::game_data().groups.iter().any(|g| g.0 == key) {
                return Err(format!("Unknown group {key}"));
            }
            s.db().game.groups.insert(key.into(), on);
            Ok(())
        })
    }
    pub fn set_announce(&self, on: bool, nickname: String, hide: bool) -> Result<()> {
        self.change(|s| {
            let announce = &mut s.db().game.announce;
            (announce.on, announce.hide) = (on, hide);
            announce.nickname.clone_from(&nickname);
            Ok(())
        })
    }
    pub fn save_chat(&self, rows: Vec<ChatRow>, sound: bool) -> Result<Value> {
        self.change(|s| {
            let game = &mut s.db().game;
            (game.chat, game.sound) = (rows.clone(), sound);
            Ok(s.game_page()["chat"].take())
        })
    }
    pub fn set_auto(&self, key: &str, start: String, end: String, restore: bool) -> Result<()> {
        let rule = |s: &mut State| {
            if !actions::game_data().triggers.iter().any(|t| t.0 == key) {
                return Err(format!("Unknown rule {key}"));
            }
            let rule = s.db().game.auto.entry(key.into()).or_default();
            (rule.start, rule.end) = (start.clone(), end.clone());
            rule.restore = restore;
            Ok(())
        };
        self.change_then(rule, |s| drop(s.restores.remove(key)))
    }
    pub fn play_sound(&self, sound: Sound) {
        if let Some(audio) = self.audio() {
            audio.chime(sound, true);
        }
    }
    pub fn record(&self) {
        if let Some(audio) = self.audio() {
            audio.record();
        }
    }
    pub fn microphones(&self) -> Vec<String> {
        self.audio().map(|a| a.microphones()).unwrap_or_default()
    }
    pub fn speakers(&self) -> Vec<String> {
        self.audio().map(|a| a.speakers()).unwrap_or_default()
    }
}
