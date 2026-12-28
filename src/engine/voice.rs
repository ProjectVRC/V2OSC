//! What a phrase means, and doing it.

use super::{Awake, Effect, Engine, Extras, State, act::step, say, worn::Worn};
use crate::{
    Result,
    audio::{Outcome, Sound},
    osc::lock,
};
use indexmap::IndexSet;
use serde_json::Value;
use std::time::{Duration, Instant};
use v2osc_core::{
    actions,
    matching::match_control,
    model::{Kind, Mode},
    retry::retried_command,
    setup,
    text::normalize,
};

#[derive(Debug)]
enum Action {
    Undo,
    Wear(String),
    /// By its place among the worn presets.
    Preset(usize),
    /// By its place among the worn controls.
    Control(usize, Value),
    Game,
    Chat(String),
}

impl State {
    /// What it means among your own names, one entry for each thing. An error for one that can't
    /// be done yet.
    fn own(&self, worn: &Worn, cmd: &str) -> Vec<Result<Action>> {
        let mut choices = vec![];
        if let Some(name) = cmd
            .strip_prefix("wear ")
            .or_else(|| cmd.strip_prefix("switch to "))
        {
            let named = worn
                .wear
                .iter()
                .filter(|(_, names)| names.iter().any(|n| n == name));
            choices.extend(named.map(|(id, _)| Ok(Action::Wear(id.clone()))));
        }
        for (i, names) in worn.presets.iter().enumerate() {
            if names.iter().any(|n| n == cmd) {
                choices.push(Ok(Action::Preset(i)));
            }
        }
        for (i, names) in &worn.controls {
            let c = &worn.view.controls[*i];
            let (Some(kind), Some(address)) = (c.kind, &c.address) else {
                continue;
            };
            for name in names.iter().filter(|n| cmd.contains(n.as_str())) {
                let current = setup::shown(c, self.values.get(address));
                if let Ok(value) = match_control(cmd, name, kind, current.as_ref()) {
                    choices.push(Ok(Action::Control(*i, value)));
                    break;
                }
                if cmd == name && kind != Kind::Float && current.is_none() {
                    let name = &c.name;
                    let error = format!("Can't flip {name} yet: say \"on\" or \"off\" once");
                    choices.push(Err(error));
                    break;
                }
            }
        }
        choices
    }
    /// None when it isn't a command. An error when it could be more than one.
    fn resolve(&self, worn: &Worn, cmd: &str) -> Result<Option<Action>> {
        if cmd == "undo" {
            return Ok(Some(Action::Undo));
        }
        let back = self.db.previous.clone().filter(|id| !id.is_empty());
        if cmd == "switch back"
            && let Some(id) = back
        {
            return Ok(Some(Action::Wear(id)));
        }
        let mut choices = self.own(worn, cmd);
        if choices.len() > 1 {
            return Err("Ambiguous command".into());
        }
        if let Some(choice) = choices.pop() {
            return choice.map(Some);
        }
        if self.db.settings.mode == Mode::Stay {
            // A preset "computer unmute", said while awake, would also read as "unmute".
            let full = format!("{} {cmd}", normalize(&self.db.settings.wake));
            if !self.own(worn, &full).is_empty() {
                return Err("Ambiguous command".into());
            }
        }
        if cmd == "switch back" {
            return Err("No avatar to switch back to".into());
        }
        if actions::lookup(cmd).is_some_and(|found| self.group(&found.group)) {
            return Ok(Some(Action::Game));
        }
        if cmd.starts_with("say ") && self.group("chat") {
            let wearing = !self.avatar.is_empty();
            let page = actions::page(&worn.view, &self.db, &self.values, wearing, &worn.taken);
            let shown = page["chat"].as_array().into_iter().flatten();
            let mut rows = self.db.game.chat.iter().zip(shown);
            let row = rows.find(|(row, shown)| {
                shown["problem"] == "" && cmd == format!("say {}", normalize(say(row)))
            });
            return Ok(row.map(|(row, _)| Action::Chat(row.text.clone())));
        }
        Ok(None)
    }
    fn carry_out(&mut self, worn: &Worn, cmd: &str, action: Action) -> Result<()> {
        let id = &worn.view.id;
        match action {
            Action::Undo => self.undo()?,
            Action::Wear(id) => self.wear(&id)?,
            Action::Preset(i) => {
                let p = &worn.view.presets[i];
                self.apply(id, &p.name, &p.steps, &Extras::new(), false)?;
            }
            Action::Control(i, value) => {
                let steps = [step(&worn.view.controls[i].param, value)];
                self.apply(id, cmd, &steps, &Extras::new(), false)?;
            }
            Action::Game => {
                self.press_game(cmd)?;
            }
            Action::Chat(text) => {
                self.run("chat", &text.into(), "Chatbox")?;
            }
        }
        Ok(())
    }
    /// Everything a second, less certain transcript may turn out to be.
    fn candidates(&self, worn: &Worn) -> IndexSet<String> {
        let mut all: IndexSet<String> = [
            "undo",
            "switch back",
            "stop listening",
            "stay awake",
            "stay awake off",
            "clear chatbox",
        ]
        .map(String::from)
        .into();
        for (_, _, group, phrases) in &actions::game_data().commands {
            if self.group(group) {
                all.extend(phrases.iter().cloned());
            }
        }
        for name in worn.wear.iter().flat_map(|(_, names)| names) {
            all.insert(format!("wear {name}"));
            all.insert(format!("switch to {name}"));
        }
        for (i, _) in &worn.controls {
            let c = &worn.view.controls[*i];
            let names = [&c.name].into_iter().chain(&c.also).map(|n| normalize(n));
            for name in names.filter(|n| !n.is_empty()) {
                if c.kind == Some(Kind::Float) {
                    all.insert(format!("{name} max"));
                } else {
                    all.insert(format!("{name} on"));
                    all.insert(name.clone());
                }
                all.insert(format!("{name} off"));
            }
        }
        all.extend(worn.presets.iter().flatten().cloned());
        if self.group("chat") {
            let rows = self.db.game.chat.iter();
            all.extend(rows.map(|row| format!("say {}", normalize(say(row)))));
        }
        all
    }
    /// Whether something said at that time needs no wake word. What began before the time was up
    /// still counts.
    fn hears(&self, started: Instant) -> bool {
        match (self.awake, self.expired) {
            (Some(Awake::Forever), _) => true,
            (Some(Awake::Until(end)), _) | (None, Some(end)) => started < end,
            (None, None) => false,
        }
    }
    /// Awake from now on for as long as is set, or not at all.
    fn listen(&mut self) {
        self.sleep();
        let settings = &self.db.settings;
        if settings.mode == Mode::Stay {
            let wait = Duration::try_from_secs_f64(settings.wait).unwrap_or_default();
            self.awake = match self.osc.now().checked_add(wait) {
                Some(end) if !settings.forever => Some(Awake::Until(end)),
                _ => Some(Awake::Forever),
            };
        }
    }
    /// A command that can't be done has one sound, which is played here.
    pub fn interpret(
        &mut self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
    ) -> Result<Outcome> {
        let result = self.understand(text, retry, second, started);
        if result.is_err() {
            let found = lock(&self.osc.live).found();
            self.chime(if found { Sound::Failed } else { Sound::Error });
        }
        result
    }
    fn understand(
        &mut self,
        text: &str,
        retry: bool,
        second: bool,
        started: Instant,
    ) -> Result<Outcome> {
        let worn = self.worn();
        let mut text = text.to_owned();
        if second {
            // One that could be two things is known as well. It is refused below.
            let known = |cmd: &str| !matches!(self.resolve(&worn, cmd), Ok(None));
            let wake = &self.db.settings.wake;
            let meant = retried_command(&text, wake, &self.candidates(&worn), &known);
            let Some(rest) = meant.filter(|rest| !rest.is_empty()) else {
                self.chime(Sound::Failed);
                return Ok(Outcome::Done);
            };
            text = format!("{wake} {rest}");
        }
        let (wake, phrase) = (normalize(&self.db.settings.wake), normalize(&text));
        let after = phrase
            .strip_prefix(&wake)
            .filter(|rest| rest.is_empty() || rest.starts_with(' '));
        let woke = after.is_some();
        if !woke && (second || !self.hears(started)) {
            return Ok(Outcome::Done);
        }
        let cmd = after.unwrap_or(&phrase).trim();
        self.heard.clone_from(&text);
        if cmd.is_empty() {
            if self.db.settings.mode == Mode::Stay {
                self.listen();
                self.chime(Sound::Heard);
            }
            return Ok(Outcome::Done);
        }
        let Some(action) = self.resolve(&worn, cmd)? else {
            return self.other(cmd, retry && woke);
        };
        self.listen();
        self.said = if second {
            format!("{text} (second try)")
        } else {
            text
        };
        let result = self.carry_out(&worn, cmd, action);
        self.said.clear();
        result?;
        self.notice.clear();
        self.message = cmd.into();
        self.chime(Sound::Done);
        self.effects.push(Effect::Speak(cmd.into()));
        if !["panic", "safe mode", "clear chatbox", "undo"].contains(&cmd)
            && !cmd.starts_with("say ")
        {
            self.announce(cmd);
        }
        Ok(Outcome::Done)
    }
    /// The commands about listening itself. A preset of that name comes before them.
    fn other(&mut self, cmd: &str, retry: bool) -> Result<Outcome> {
        if cmd == "stop listening" {
            self.sleep();
            self.chime(Sound::Asleep);
            return Ok(Outcome::Done);
        }
        if self.db.settings.stay_commands && matches!(cmd, "stay awake" | "stay awake off") {
            let on = cmd == "stay awake";
            let was_awake = self.awake.is_some();
            self.db().settings.mode = if on { Mode::Stay } else { Mode::Each };
            self.listen();
            self.persist();
            self.note(cmd);
            self.chime(match (on, was_awake) {
                (true, _) => Sound::Heard,
                (false, true) => Sound::Asleep,
                (false, false) => Sound::Done,
            });
            return Ok(Outcome::Done);
        }
        if retry {
            return Ok(Outcome::Retry);
        }
        Err("No matching command".into())
    }
}
impl Engine {
    /// A command you typed.
    pub fn submit(&self, text: &str) {
        self.act(|s| {
            let now = s.osc.now();
            let wake = normalize(&s.db.settings.wake) + " ";
            let result = if normalize(text).starts_with(&wake) || s.hears(now) {
                s.interpret(text, false, false, now)
            } else {
                Err(format!("Start with {}", s.db.settings.wake))
            };
            if let Err(e) = result {
                s.error(&e);
            }
        })
    }
}
