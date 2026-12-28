#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod controls;
mod discovery;
mod game;
mod integration;
mod legacy;
mod offline;
mod portable;
mod ports;
mod rivals;
mod speech;
mod vrcx;
mod vrcxd;
mod whisper;
use rosc::{OscMessage, OscPacket, OscType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    net::UdpSocket,
    path::PathBuf,
    sync::{Arc, Mutex},
};
type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize, Debug)]
struct Input {
    address: String,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Serialize, Debug)]
struct Control {
    name: String,
    input: Input,
}
#[derive(Serialize, Debug)]
struct Avatar {
    id: String,
    name: String,
    controls: Vec<Control>,
}

fn parse(raw: &str) -> Option<Avatar> {
    let data: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let id = data["id"].as_str()?;
    let suffix = id.strip_prefix("avtr_")?;
    if suffix.is_empty() || !suffix.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    let controls = data["parameters"]
        .as_array()?
        .iter()
        .filter_map(|p| {
            let input: Input = serde_json::from_value(p["input"].clone()).ok()?;
            let path = input.address.strip_prefix("/avatar/parameters/")?;
            if path.is_empty()
                || path.contains(['\0', '#', '*', '?', '[', '{', ','])
                || !matches!(input.kind.as_str(), "Bool" | "Float" | "Int")
            {
                return None;
            }
            Some(Control {
                name: p["name"].as_str()?.into(),
                input,
            })
        })
        .collect();
    Some(Avatar {
        id: id.into(),
        name: data["name"].as_str().unwrap_or("Unnamed").into(),
        controls,
    })
}

#[derive(Default, Serialize, Clone)]
struct Live {
    avatar: String,
    values: HashMap<String, Value>,
    error: String,
    generation: u64,
    #[serde(skip)]
    last_packet: Option<std::time::Instant>,
    #[serde(skip)]
    changed_at: Option<std::time::Instant>,
    #[serde(skip)]
    watch: Option<controls::Watch>,
    #[serde(skip)]
    reactions: std::collections::VecDeque<(u64, Vec<controls::Change>)>,
    #[serde(skip)]
    awaiting: HashMap<String, (Value, std::time::Instant)>,
    notice: String,
}
impl Live {
    fn observed(&mut self, addr: String, value: Value) {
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
        self.values.insert(addr, value);
    }
    fn receive(&mut self, packet: OscPacket) {
        self.last_packet = Some(std::time::Instant::now());
        match packet {
            OscPacket::Bundle(b) => {
                for p in b.content {
                    self.receive(p)
                }
            }
            OscPacket::Message(m) => match (m.addr.as_str(), m.args.first()) {
                ("/avatar/change", Some(OscType::String(id))) => {
                    self.changed_at = Some(std::time::Instant::now());
                    self.watch = None;
                    self.reactions.clear();
                    self.avatar = id.clone();
                    self.values.clear();
                    self.awaiting.clear();
                    self.notice.clear();
                    self.generation += 1;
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
}
#[derive(Default)]
struct App {
    live: Arc<Mutex<Live>>,
    catalog: Mutex<Vec<Avatar>>,
}
fn osc_port(listen: bool) -> (std::net::Ipv4Addr, u16) {
    let base = std::env::var("V2OSC_OSC_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| *p > 0 && *p < 65535)
        .unwrap_or(9000);
    (std::net::Ipv4Addr::LOCALHOST, base + u16::from(listen))
}
fn listen(live: Arc<Mutex<Live>>) {
    let Ok(socket) = UdpSocket::bind(osc_port(true)) else {
        let port = osc_port(true).1;
        let owner = rivals::udp_owner(port)
            .map(|name| format!(", {name} is using it"))
            .unwrap_or_default();
        live.lock().unwrap().error =
            format!("Cannot listen on UDP {port}{owner}. Using OSCQuery when available.");
        return;
    };
    std::thread::spawn(move || {
        let mut buf = [0; 65535];
        while let Ok(n) = socket.recv(&mut buf) {
            if let Ok((_, p)) = rosc::decoder::decode_udp(&buf[..n]) {
                live.lock().unwrap().receive(p)
            }
        }
        live.lock().unwrap().error = "OSC listener stopped. Restart V2OSC.".into();
    });
}
#[tauri::command]
fn status(state: tauri::State<App>) -> Value {
    let mut live = state.live.lock().unwrap();
    let mut missed = vec![];
    live.awaiting.retain(|address, (_, sent)| {
        if sent.elapsed().as_secs() < 4 {
            return true;
        }
        missed.push(address.clone());
        false
    });
    if !missed.is_empty() {
        live.notice = format!("No OSC confirmation for {}", missed.join(", "));
    }
    let status = serde_json::to_value(&*live).unwrap();
    live.notice.clear();
    status
}
#[tauri::command]
fn scan(state: tauri::State<App>) -> Result<Value> {
    let root = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("Missing user profile")?)
        .join("AppData/LocalLow/VRChat/VRChat/OSC");
    let mut files = Vec::new();
    for user in fs::read_dir(&root)
        .map_err(|_| "No VRChat OSC folder. Enable OSC in VRChat first.")?
        .flatten()
    {
        if let Ok(entries) = fs::read_dir(user.path().join("Avatars")) {
            for file in entries.flatten() {
                if file.path().extension().is_some_and(|e| e == "json") {
                    files.push((file.metadata().and_then(|m| m.modified()).ok(), file.path()))
                }
            }
        }
    }
    files.sort_by(|a, b| b.cmp(a));
    let mut avatars = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (_, file) in files {
        if let Some(a) = fs::read_to_string(&file)
            .ok()
            .and_then(|s| parse(&integration::repair(&root, &file, &s).unwrap_or(s)))
            && seen.insert(a.id.clone())
        {
            avatars.push(a)
        }
    }
    let mut list = state.catalog.lock().unwrap();
    *list = avatars;
    Ok(Value::Array(list.iter().map(discovery::describe).collect()))
}
fn typed(kind: &str, value: Value) -> Result<OscType> {
    match kind {
        "Bool" => value.as_bool().map(OscType::Bool),
        "Int" => value
            .as_u64()
            .filter(|n| *n <= 255)
            .map(|v| OscType::Int(v as i32)),
        "Float" => value
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
            .map(|v| OscType::Float(v as f32)),
        _ => None,
    }
    .ok_or("Invalid control value".into())
}
fn main() {
    let app = App::default();
    listen(app.live.clone());
    if osc_port(false).1 == 9000 {
        integration::poll(app.live.clone());
    }
    tauri::Builder::default()
        .manage(app)
        .invoke_handler(tauri::generate_handler![
            integration::profile,
            legacy::python_profile,
            integration::import_profile,
            integration::thumbnail,
            vrcx::database,
            game::game,
            offline::offline,
            whisper::local_whisper,
            scan,
            status,
            controls::send,
            speech::settings,
            speech::transcribe,
            speech::speak,
            vrcxd::vrcxd_avatars,
            portable::portable_export,
            portable::portable_import,
            portable::portable_apply,
            rivals::rivals
        ])
        .run(tauri::generate_context!())
        .expect("Failed to run V2OSC");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avatar_inputs() {
        let a=parse(r#"{"id":"avtr_abc","parameters":[{"name":"Hat","input":{"type":"Bool","address":"/avatar/parameters/Hat"}},{"name":"Bad","input":{"type":"Int","address":"/input/Jump"}},{"name":"Other","output":{}}]}"#).unwrap();
        assert_eq!(a.controls.len(), 1);
        assert_eq!(a.controls[0].name, "Hat");
    }
    #[test]
    fn check_types() {
        assert_eq!(typed("Bool", true.into()).unwrap(), OscType::Bool(true));
        assert!(typed("Float", 2.into()).is_err());
        assert!(typed("Int", 0.5.into()).is_err());
    }
    #[test]
    fn change_resets_values() {
        let mut live = Live::default();
        for (addr, arg) in [
            ("/avatar/parameters/Hat", OscType::Bool(true)),
            ("/avatar/change", OscType::String("avtr_a".into())),
        ] {
            live.receive(OscPacket::Message(OscMessage {
                addr: addr.into(),
                args: vec![arg],
            }));
        }
        assert_eq!(live.avatar, "avtr_a");
        assert!(live.values.is_empty());
        assert_eq!(live.generation, 1);
    }
}
