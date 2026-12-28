//! What VRChat last reported, from its OSC messages and from OSCQuery, and the way back to it.

use crate::{Result, controls, rivals};
use rosc::{OscMessage, OscPacket, OscType};
use serde_json::Value;
use std::{
    collections::HashMap,
    net::UdpSocket,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use v2osc_core::{actions, model::Values};

/// Taking a lock never fails here: a panic elsewhere must not take voice control down with it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
/// Whether VRChat sees one value. It stores sliders as f32, and JSON has several kinds of number.
pub fn equal(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x as f32 == y as f32,
        _ => a == b,
    }
}
/// JavaScript's `!!value`, which is how the Automatic rules read a parameter.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty(),
        Value::Null => false,
        _ => true,
    }
}

/// Where VRChat reports whether you are muted. It can't be set, only toggled with a button.
pub const MUTE: &str = "/avatar/parameters/MuteSelf";

/// The Automatic rule that starts and ends with this address.
pub fn trigger(address: &str) -> Option<&'static str> {
    let name = address.strip_prefix("/avatar/parameters/")?;
    let mut rules = actions::game_data().triggers.iter();
    rules.find(|r| r.1 == name).map(|r| r.0.as_str())
}

#[derive(Default, Clone)]
pub struct Live {
    pub avatar: String,
    pub values: Values,
    /// Why nothing can be heard on VRChat's port, or "".
    pub error: String,
    /// Goes up when the avatar changes, so that nothing meant for one reaches another.
    pub generation: u64,
    pub last_packet: Option<Instant>,
    pub changed_at: Option<Instant>,
    pub watch: Option<controls::Watch>,
    pub reactions: std::collections::VecDeque<(u64, Vec<controls::Change>)>,
    pub awaiting: HashMap<String, (Value, Instant)>,
    /// Whether VRChat said anything about your mute since the button was last pressed.
    pub mute_heard: bool,
    /// Addresses VRChat changed since the engine last looked, the latest one last.
    pub changed: indexmap::IndexSet<String>,
    /// Automatic rules that VRChat started or ended since then, in order.
    pub flips: Vec<(&'static str, bool)>,
    /// What each parameter changed from and to since then, in order, for picking in game.
    pub moves: Vec<(String, Option<Value>, Value)>,
}
impl Live {
    /// VRChat has been heard, so what is sent now has someone to reach.
    pub fn found(&self) -> bool {
        !self.avatar.is_empty()
            || self
                .last_packet
                .is_some_and(|t| t.elapsed().as_secs() <= 10)
    }
    pub fn observed(&mut self, addr: String, value: Value) {
        self.mute_heard |= addr == MUTE;
        if let Some((want, _)) = self.awaiting.get(&addr)
            && *want == value
        {
            self.awaiting.remove(&addr);
        }
        if let Some(watch) = &mut self.watch
            && let Some(previous) = self.values.get(&addr)
            && previous != &value
            && let Some(change) = watch.take(&addr, previous)
            && let Some((_, changes)) = self.reactions.back_mut()
        {
            changes.push(change);
        }
        let previous = self.values.get(&addr);
        if previous.is_none_or(|p| !equal(p, &value)) {
            if let Some(previous) = previous
                && truthy(previous) != truthy(&value)
                && let Some(key) = trigger(&addr)
            {
                self.flips.push((key, truthy(&value)));
            }
            if addr.starts_with("/avatar/parameters/") {
                let previous = previous.cloned();
                self.moves.push((addr.clone(), previous, value.clone()));
            }
            self.changed.shift_remove(&addr);
            self.changed.insert(addr.clone());
        }
        self.values.insert(addr, value);
    }
    /// Forgets everything that was about the previous avatar.
    pub fn wear(&mut self, id: String) {
        self.watch = None;
        self.reactions.clear();
        self.avatar = id;
        self.values.clear();
        // The button isn't the avatar's, and a second press before the answer would undo the first.
        self.awaiting.retain(|address, _| address == MUTE);
        self.changed.clear();
        self.flips.clear();
        self.moves.clear();
        self.generation += 1;
    }
    pub fn receive(&mut self, packet: OscPacket) {
        self.last_packet = Some(Instant::now());
        match packet {
            OscPacket::Bundle(b) => {
                for p in b.content {
                    self.receive(p)
                }
            }
            OscPacket::Message(m) => match (m.addr.as_str(), m.args.first()) {
                ("/avatar/change", Some(OscType::String(id))) => {
                    self.changed_at = Some(Instant::now());
                    self.wear(id.clone());
                }
                (addr, Some(v))
                    if addr.starts_with("/avatar/") || addr.starts_with("/usercamera/") =>
                {
                    let value = match v {
                        OscType::Bool(v) => Value::from(*v),
                        OscType::Int(v) => Value::from(*v),
                        OscType::Float(v) => Value::from(*v),
                        _ => return,
                    };
                    self.observed(m.addr, value);
                }
                _ => {}
            },
        }
    }
    /// Switches VRChat didn't confirm within four seconds. Each is reported once.
    pub fn missed(&mut self, now: Instant) -> Vec<String> {
        let mut missed = vec![];
        self.awaiting.retain(|address, (_, sent)| {
            if now.saturating_duration_since(*sent) < CONFIRM {
                return true;
            }
            missed.push(address.clone());
            false
        });
        if !self.mute_heard && missed.iter().any(|address| address == MUTE) {
            // Not a word about it, so whether you are muted is no longer known.
            self.values.remove(MUTE);
        }
        missed.sort_unstable();
        missed
    }
    /// When `missed` has to be asked next.
    pub fn deadline(&self) -> Option<Instant> {
        self.awaiting.values().map(|(_, at)| *at + CONFIRM).min()
    }
}
const CONFIRM: Duration = Duration::from_secs(4);

/// Wakes the engine. A value on the avatar can wait for others to come with it, as VRChat reports
/// some of them many times a second. Anything that has to be answered can't.
#[derive(Default)]
pub struct Bell {
    rung: Mutex<(bool, bool)>,
    sound: Condvar,
}
impl Bell {
    pub fn now(&self) {
        lock(&self.rung).0 = true;
        self.sound.notify_all();
    }
    pub fn soon(&self) {
        let mut rung = lock(&self.rung);
        if !rung.1 {
            rung.1 = true;
            self.sound.notify_all();
        }
    }
    /// Sleeps until it is rung or `until`. Being told "soon" counts from `batch` on.
    pub fn wait(&self, until: Option<Instant>, batch: Instant) {
        let mut rung = lock(&self.rung);
        loop {
            let end = match (until, rung.1.then_some(batch)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let now = Instant::now();
            if rung.0 || end.is_some_and(|end| end <= now) {
                *rung = (false, false);
                return;
            }
            rung = match end {
                Some(end) => {
                    self.sound
                        .wait_timeout(rung, end - now)
                        .unwrap_or_else(|e| e.into_inner())
                        .0
                }
                None => self.sound.wait(rung).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }
}

pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;
type Out = Box<dyn Fn(&[u8]) -> Result<()> + Send + Sync>;

/// VRChat, as seen from here. The clock and the way out can be replaced, so that tests send nothing.
pub struct Osc {
    pub live: Mutex<Live>,
    pub bell: Bell,
    clock: Clock,
    out: Out,
}
impl Osc {
    pub fn new(clock: Clock, out: Out) -> Self {
        Osc {
            live: Mutex::default(),
            bell: Bell::default(),
            clock,
            out,
        }
    }
    pub fn vrchat() -> Self {
        Self::new(
            Arc::new(Instant::now),
            Box::new(|bytes| {
                UdpSocket::bind("127.0.0.1:0")
                    .and_then(|s| s.send_to(bytes, port(false)))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }),
        )
    }
    pub fn now(&self) -> Instant {
        (self.clock)()
    }
    pub fn transmit(&self, bytes: &[u8]) -> Result<()> {
        (self.out)(bytes)
    }
    /// Changes what is known about VRChat and wakes the engine when that matters to it.
    pub fn update<T>(&self, change: impl FnOnce(&mut Live) -> T) -> T {
        let mut live = lock(&self.live);
        let before = (live.generation, live.flips.len(), live.error.len());
        let result = change(&mut live);
        let urgent = before != (live.generation, live.flips.len(), live.error.len());
        let changed = !live.changed.is_empty();
        drop(live);
        if urgent {
            self.bell.now();
        } else if changed {
            self.bell.soon();
        }
        result
    }
}

pub fn encode(addr: &str, args: Vec<OscType>) -> Result<Vec<u8>> {
    rosc::encoder::encode(&OscPacket::Message(OscMessage {
        addr: addr.to_owned(),
        args,
    }))
    .map_err(|e| e.to_string())
}
/// VRChat listens on 9000 and talks to 9001. Tests use another pair.
pub fn port(listen: bool) -> (std::net::Ipv4Addr, u16) {
    let base = std::env::var("V2OSC_OSC_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| *p > 0 && *p < 65535)
        .unwrap_or(9000);
    (std::net::Ipv4Addr::LOCALHOST, base + u16::from(listen))
}
pub fn listen(osc: Arc<Osc>) {
    let Ok(socket) = UdpSocket::bind(port(true)) else {
        let port = port(true).1;
        let owner = rivals::udp_owner(port)
            .map(|name| format!(", {name} is using it"))
            .unwrap_or_default();
        osc.update(|live| {
            live.error =
                format!("Cannot listen on UDP {port}{owner}. Using OSCQuery when available.")
        });
        return;
    };
    std::thread::spawn(move || {
        let mut buf = [0; 65535];
        while let Ok(n) = socket.recv(&mut buf) {
            if let Ok((_, p)) = rosc::decoder::decode_udp(&buf[..n]) {
                osc.update(|live| live.receive(p))
            }
        }
        osc.update(|live| live.error = "OSC listener stopped. Restart V2OSC.".into());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(addr: &str, arg: OscType) -> OscPacket {
        OscPacket::Message(OscMessage {
            addr: addr.into(),
            args: vec![arg],
        })
    }
    #[test]
    fn change_resets_values() {
        let mut live = Live::default();
        live.receive(message("/avatar/parameters/Hat", OscType::Bool(true)));
        live.receive(message("/avatar/change", OscType::String("avtr_a".into())));
        assert_eq!(live.avatar, "avtr_a");
        assert!(live.values.is_empty() && live.changed.is_empty());
        assert_eq!(live.generation, 1);
    }
    #[test]
    fn only_real_changes_are_told() {
        let mut live = Live::default();
        let afk = "/avatar/parameters/AFK";
        live.receive(message(afk, OscType::Bool(false)));
        assert!(live.flips.is_empty(), "the first value is no change");
        assert_eq!(live.changed.len(), 1);
        live.changed.clear();
        live.receive(message(afk, OscType::Bool(false)));
        assert!(live.changed.is_empty());
        live.receive(message(afk, OscType::Bool(true)));
        live.receive(message(afk, OscType::Bool(false)));
        assert_eq!(live.flips, [("afk", true), ("afk", false)]);
        // What we sent comes back as the nearest f32.
        live.values
            .insert("/avatar/parameters/Tint".into(), 0.3.into());
        live.changed.clear();
        live.receive(message("/avatar/parameters/Tint", OscType::Float(0.3)));
        assert!(live.changed.is_empty());
    }
    #[test]
    fn the_bell_wakes_at_once_or_in_batches_and_never_by_itself() {
        let bell = Arc::new(Bell::default());
        let start = Instant::now();
        let far = start + Duration::from_secs(20);
        bell.now();
        bell.wait(Some(far), far);
        bell.soon();
        bell.wait(Some(far), start + Duration::from_millis(30));
        assert!(start.elapsed() >= Duration::from_millis(30));
        bell.wait(Some(start + Duration::from_millis(60)), start);
        assert!(start.elapsed() >= Duration::from_millis(60));
        let other = bell.clone();
        let thread = std::thread::spawn(move || other.wait(None, start));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!thread.is_finished());
        bell.now();
        thread.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
    }
    #[test]
    fn a_missing_confirmation_is_told_once() {
        let mut live = Live::default();
        let now = Instant::now();
        live.awaiting.insert("b".into(), (true.into(), now));
        live.awaiting.insert("a".into(), (true.into(), now));
        assert_eq!(live.deadline(), Some(now + CONFIRM));
        assert!(live.missed(now + Duration::from_secs(3)).is_empty());
        assert_eq!(live.missed(now + CONFIRM), ["a", "b"]);
        assert!(live.missed(now + CONFIRM).is_empty());
        assert_eq!(live.deadline(), None);
    }
}
