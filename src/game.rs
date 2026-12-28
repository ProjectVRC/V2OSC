//! VRChat's own controls: camera, chatbox, size, mute and the buttons.

use crate::{
    Result, controls,
    osc::{self, MUTE, Osc},
};
use rosc::OscType;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use v2osc_core::model::Kind;

const BUTTONS: [&str; 6] = [
    "/input/PanicButton",
    "/input/Jump",
    "/input/ComfortLeft",
    "/input/ComfortRight",
    "/input/QuickMenuToggleLeft",
    "/input/Voice",
];
const SWITCHES: [&str; 5] = [
    "LookAtMe",
    "GreenScreen",
    "RemotePlayer",
    "SmoothMovement",
    "Lock",
];

fn emit(osc: &Osc, addr: &str, args: Vec<OscType>) -> Result<()> {
    osc.transmit(&osc::encode(addr, args)?)
}
fn throttle(timer: &Mutex<Option<Instant>>, now: Instant, millis: u64) -> Result<()> {
    let mut last = osc::lock(timer);
    if last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(millis)) {
        return Err("Wait before repeating this command".into());
    }
    *last = Some(now);
    Ok(())
}
/// The button only toggles. Pressed again before VRChat answers, it would toggle straight back.
pub fn mute_answered(osc: &Osc) -> Result<()> {
    if osc::lock(&osc.live).awaiting.contains_key(MUTE) {
        return Err("Still waiting for VRChat to answer the last one".into());
    }
    Ok(())
}
pub fn game(osc: &Arc<Osc>, addr: &str, value: Value, sound: bool, generation: u64) -> Result<()> {
    let mut live = osc::lock(&osc.live);
    if live.generation != generation {
        return Err("Avatar changed".into());
    }
    live.watch = None;
    let num = || value.as_f64().ok_or("Number required");
    let camera = addr.strip_prefix("/usercamera/").unwrap_or("");
    let arg = match addr {
        "/chatbox/input" => {
            let text = value.as_str().ok_or("Expected text")?;
            throttle(&osc.last_chat, osc.now(), 1500)?;
            let msg = text
                .lines()
                .take(9)
                .collect::<Vec<_>>()
                .join("\n")
                .chars()
                .filter(|c| !c.is_control() || *c == '\n')
                .take(144)
                .collect();
            return emit(
                osc,
                addr,
                vec![
                    OscType::String(msg),
                    OscType::Bool(true),
                    OscType::Bool(sound),
                ],
            );
        }
        "/avatar/eyeheight" => {
            if live.values.get("/avatar/eyeheightscalingallowed") == Some(&Value::Bool(false)) {
                return Err("Scaling is disabled here".into());
            }
            OscType::Float(num()?.clamp(0.1, 100.) as f32)
        }
        "/usercamera/Zoom" => OscType::Float(num()?.clamp(20., 150.) as f32),
        "/usercamera/Mode" => OscType::Int(0),
        _ if SWITCHES.contains(&camera) => controls::typed(Kind::Bool, &value)?,
        _ if BUTTONS.contains(&addr) || matches!(camera, "Capture" | "CaptureDelayed") => {
            if addr == "/input/Voice" {
                let muted = live.values.get(MUTE).and_then(Value::as_bool).ok_or(
                    "Can't tell if you're muted yet. Use your mute key once, then try again",
                )?;
                if Some(!muted) != value.as_bool() {
                    return Err("Mute state already changed".into());
                }
                live.mute_heard = false;
                live.awaiting
                    .insert(MUTE.into(), (value.clone(), osc.now()));
            }
            let (off, on) = if camera.is_empty() {
                (OscType::Int(0), OscType::Int(1))
            } else {
                (OscType::Bool(false), OscType::Bool(true))
            };
            emit(osc, addr, vec![off.clone()])?;
            emit(osc, addr, vec![on])?;
            let (osc, addr) = (osc.clone(), addr.to_owned());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                let _ = emit(&osc, &addr, vec![off]);
            });
            return Ok(());
        }
        _ => return Err("Unknown game command".into()),
    };
    emit(osc, addr, vec![arg])?;
    live.values.insert(addr.into(), value);
    Ok(())
}
