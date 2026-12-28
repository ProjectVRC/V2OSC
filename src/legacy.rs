//! Read the Python data directory without executing Python or modifying its files.
use crate::Result;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use v2osc_core::actions;

fn read(dir: &Path, name: &str) -> Result<Value> {
    let file = dir.join(name);
    match fs::read_to_string(&file) {
        Ok(raw) => serde_json::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{name}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(format!("{name}: {e}")),
    }
}
fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn strings(v: &Value) -> Vec<&str> {
    rows(v).filter_map(Value::as_str).collect()
}
fn controls(v: &Value, shared: bool) -> Vec<Value> {
    let mut controls = Vec::new();
    for c in rows(v) {
        let (Some(param), Some(name)) = (c["param"].as_str(), c["name"].as_str()) else {
            continue;
        };
        let mut item = json!({
            "param":param, "name":name, "also":strings(&c["also"]),
            "extra":strings(&c["extra"]), "shared":shared, "use":c["use"]!=false
        });
        for k in ["auto", "chosen", "removed", "custom"] {
            if let Some(b) = c[k].as_bool() {
                item[k] = json!(b)
            }
        }
        for k in ["menu", "type"] {
            if let Some(s) = c[k].as_str() {
                item[k] = json!(s)
            }
        }
        controls.push(item);
    }
    controls
}
fn presets(v: &Value, global: bool) -> Vec<Value> {
    let mut presets = Vec::new();
    for p in rows(v) {
        let Some(name) = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) else {
            continue;
        };
        let mut steps = Vec::new();
        for step in rows(&p["steps"]) {
            let Some(param) = step["param"].as_str() else {
                continue;
            };
            let whole = step["int"] == true && !step["value"].is_boolean();
            let value = match &step["value"] {
                Value::Bool(b) => json!(b),
                n if n.is_number() => {
                    let number = n.as_f64().unwrap();
                    if whole {
                        json!(number.round().clamp(0., 255.) as u8)
                    } else {
                        json!(number.clamp(0., 1.))
                    }
                }
                _ => continue,
            };
            steps.push(
                json!({"param":param,"name":step["name"].as_str(),"int":whole,"value":value}),
            );
        }
        if !steps.is_empty() {
            presets.push(
                json!({"name":name,"also":strings(&p["also"]),"steps":steps,"global":global}),
            );
        }
    }
    presets
}
fn convert(dir: &Path) -> Result<Option<Value>> {
    let old = read(dir, "settings.json")?;
    let recognizable = [
        "wake",
        "listening",
        "stay_commands",
        "sound_done",
        "fix_files",
        "use_vrcx",
        "mic",
    ]
    .iter()
    .any(|k| old.get(k).is_some());
    let mut settings = json!({});
    for k in [
        "wake",
        "theme",
        "mode",
        "size",
        "sort",
        "mic",
        "speaker",
        "vrcx_path",
    ] {
        if let Some(s) = old[k].as_str()
            && (k != "wake" || !s.trim().is_empty())
        {
            settings[k] = json!(s)
        }
    }
    for k in [
        "forever",
        "stay_commands",
        "whisper",
        "skip_welcome",
        "sound_heard",
        "sound_done",
        "sound_asleep",
        "sound_failed",
        "sound_error",
    ] {
        if let Some(b) = old[k].as_bool() {
            settings[k] = json!(b)
        }
    }
    for (k, min, max) in [("wait", 1, 30), ("volume", 0, 100)] {
        if let Some(n) = old[k].as_i64() {
            settings[k] = json!(n.clamp(min, max))
        }
    }
    if let Some(widths) = old["widths"].as_object() {
        settings["widths"] = json!({});
        for (k, v) in widths {
            if matches!(v.as_u64(), Some(100..=600)) {
                settings["widths"][k] = v.clone()
            }
        }
    }
    let mut result = json!({"settings":settings,"aliases":{},"menus":{},"renames":{},"setups":{},"previous":old["previous"].as_str()});
    for (file, key) in [
        ("menus.json", "menus"),
        ("renames.json", "renames"),
        ("voice_names.json", "aliases"),
    ] {
        if let Some(map) = read(dir, file)?.as_object() {
            for (k, v) in map {
                if key == "aliases" && v.is_array() {
                    result[key][k] = json!(strings(v).join(", "))
                } else if v.is_string() {
                    result[key][k] = v.clone()
                }
            }
        }
    }
    result["shared"] = json!(controls(&read(dir, "global_controls.json")?, true));
    result["presets"] = json!(presets(&read(dir, "global_presets.json")?, true));
    let folder = dir.join("avatars");
    if folder.is_dir() {
        for entry in fs::read_dir(&folder).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|s| s != "json") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| s.starts_with("avtr_"))
            else {
                continue;
            };
            let a = read(&folder, &format!("{id}.json"))?;
            if !a.is_object() {
                continue;
            }
            let slots: Vec<_> = rows(&a["slots"]).filter_map(Value::as_bool).collect();
            result["setups"][id] = json!({"controls":controls(&a["controls"],false),"presets":presets(&a["presets"],false),"order":strings(&a["order"]),"slots":slots});
        }
    }
    // Older builds keyed carried names by the final label. Only transfer one
    // when the saved avatar rows identify a single unambiguous parameter.
    if !dir.join("renames.json").exists()
        && let Some(labels) = read(dir, "labels.json")?.as_object()
    {
        let prefix = regex::Regex::new(r"^(?:VF[0-9]*_|VF_[A-Za-z0-9]{8}_)+").unwrap();
        let mut matches: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
        for setup in result["setups"].as_object().unwrap().values() {
            for c in rows(&setup["controls"]) {
                let key = prefix.replace(c["param"].as_str().unwrap(), "");
                let label = key.rsplit('/').next().unwrap();
                if labels.get(label) == Some(&c["name"]) {
                    matches
                        .entry(label.to_owned())
                        .or_default()
                        .insert(key.into_owned());
                }
            }
        }
        for (label, keys) in matches {
            if keys.len() == 1 {
                result["renames"][keys.into_iter().next().unwrap()] = labels[&label].clone()
            }
        }
    }
    let extras = read(dir, "extras.json")?;
    if !recognizable
        && !extras.is_object()
        && ["aliases", "menus", "renames", "setups"]
            .iter()
            .all(|k| result[*k].as_object().unwrap().is_empty())
        && ["shared", "presets"]
            .iter()
            .all(|k| rows(&result[*k]).next().is_none())
    {
        return Ok(None);
    }
    let mut game = actions::data()["defaults"].clone();
    fn merge(default: &mut Value, input: &Value) {
        if let Some(map) = default.as_object_mut() {
            for (k, v) in map {
                merge(v, &input[k])
            }
        } else if (default.is_boolean() && input.is_boolean())
            || (default.is_string() && input.is_string())
        {
            *default = input.clone()
        }
    }
    merge(&mut game, &extras);
    game["chat"] = Value::Array(
        rows(&extras["chat"])
            .filter(|r| r["say"].is_string() && r["text"].is_string())
            .cloned()
            .collect(),
    );
    if let Some(h) = extras["height"].as_f64() {
        game["height"] = json!(h.clamp(0.1, 100.))
    }
    result["game"] = game;
    result["importedFrom"] = json!(dir);
    Ok(Some(result))
}
/// The settings in a folder the user chooses, or nothing when they cancel.
pub fn choose(dialog: rfd::FileDialog) -> Result<Option<Value>> {
    let dialog = dialog.set_title("Select the Python V2OSC data folder");
    let Some(dir) = dialog.pick_folder() else {
        return Ok(None);
    };
    convert(&dir)?
        .map(Some)
        .ok_or("No Python V2OSC settings in this folder".into())
}
/// The settings of an installed Python app, or of one run from source.
pub fn find() -> Result<Option<Value>> {
    let mut dirs = vec![];
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(root).join("V2OSC"))
    }
    if cfg!(debug_assertions) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        dirs.push(root.join("data"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(root) = exe.parent()
    {
        dirs.push(root.join("data"));
        if let Some(target) = root.parent()
            && target.ends_with("target")
            && let Some(repo) = target.parent()
        {
            dirs.push(repo.join("data"));
        }
    }
    for dir in dirs {
        if dir.is_dir()
            && let Some(profile) = convert(&dir)?
        {
            return Ok(Some(profile));
        }
    }
    Ok(None)
}
#[test]
fn python_format() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(convert(root).unwrap().is_none());
    fs::create_dir(root.join("avatars")).unwrap();
    for (file, content) in [
        (
            "settings.json",
            json!({"wake":"robot","volume":101,"whisper":true,"fix_files":true,"listening":true}),
        ),
        ("voice_names.json", json!({"avtr_a":["fox","blue"]})),
        (
            "avatars/avtr_a.json",
            json!({"controls":[{"name":"Top","param":"VF9_Hat","extra":["Coat"]}],"slots":[true,false]}),
        ),
        (
            "global_presets.json",
            json!([{"name":"Dress","steps":[{"param":"Style","int":true,"value":2}]}]),
        ),
        (
            "extras.json",
            json!({"auto":{"afk":{"start":"Dress"}},"chat":[{"say":"hi","text":"Hello"}]}),
        ),
    ] {
        fs::write(root.join(file), content.to_string()).unwrap()
    }
    let v = convert(root).unwrap().unwrap();
    assert_eq!(
        v["settings"],
        json!({"wake":"robot","volume":100,"whisper":true})
    );
    assert_eq!(v["aliases"]["avtr_a"], "fox, blue");
    assert_eq!(v["setups"]["avtr_a"]["controls"][0]["extra"][0], "Coat");
    assert_eq!(v["presets"][0]["steps"][0]["value"], 2);
    assert_eq!(v["game"]["auto"]["afk"]["start"], "Dress");
    assert_eq!(v["game"]["chat"][0]["text"], "Hello");
    assert_eq!(v, convert(root).unwrap().unwrap());
    fs::write(root.join("menus.json"), "{").unwrap();
    assert!(convert(root).is_err());
}
