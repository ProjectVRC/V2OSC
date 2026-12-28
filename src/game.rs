use super::*;
use std::time::{Duration, Instant};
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

fn emit(addr: &str, args: Vec<OscType>) -> Result<()> {
    let bytes = rosc::encoder::encode(&OscPacket::Message(OscMessage {
        addr: addr.into(),
        args,
    }))
    .map_err(|e| e.to_string())?;
    UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.send_to(&bytes, osc_port(false)))
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn throttle(timer: &Mutex<Option<Instant>>, millis: u64) -> Result<()> {
    let mut last = timer.lock().unwrap();
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(millis)) {
        return Err("Wait before repeating this command".into());
    }
    *last = Some(Instant::now());
    Ok(())
}
#[tauri::command]
pub fn game(
    state: tauri::State<App>,
    addr: String,
    value: Value,
    sound: bool,
    generation: u64,
) -> Result<()> {
    let mut live = state.live.lock().unwrap();
    if live.generation != generation {
        return Err("Avatar changed".into());
    }
    live.watch = None;
    let num = || value.as_f64().ok_or("Number required");
    let camera = addr.strip_prefix("/usercamera/").unwrap_or("");
    let arg = match addr.as_str() {
        "/chatbox/input" => {
            static CHAT: Mutex<Option<Instant>> = Mutex::new(None);
            throttle(&CHAT, 1500)?;
            let msg = value
                .as_str()
                .ok_or("Expected text")?
                .lines()
                .take(9)
                .collect::<Vec<_>>()
                .join("\n")
                .chars()
                .filter(|c| !c.is_control() || *c == '\n')
                .take(144)
                .collect();
            return emit(
                &addr,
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
        _ if SWITCHES.contains(&camera) => typed("Bool", value.clone())?,
        _ if BUTTONS.contains(&addr.as_str()) || matches!(camera, "Capture" | "CaptureDelayed") => {
            if addr == "/input/Voice" {
                static MUTE: Mutex<Option<Instant>> = Mutex::new(None);
                let muted = live
                    .values
                    .get("/avatar/parameters/MuteSelf")
                    .and_then(Value::as_bool)
                    .ok_or("Mute state unknown")?;
                if Some(!muted) != value.as_bool() {
                    return Err("Mute state already changed".into());
                }
                throttle(&MUTE, 4000)?;
            }
            let (off, on) = if camera.is_empty() {
                (OscType::Int(0), OscType::Int(1))
            } else {
                (OscType::Bool(false), OscType::Bool(true))
            };
            emit(&addr, vec![off.clone()])?;
            emit(&addr, vec![on])?;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                let _ = emit(&addr, vec![off]);
            });
            return Ok(());
        }
        _ => return Err("Unknown game command".into()),
    };
    emit(&addr, vec![arg])?;
    live.values.insert(addr, value);
    Ok(())
}
