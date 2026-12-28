use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

fn data() -> Result<PathBuf> {
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("No local profile")?)
        .join("V2OSC-Rust");
    fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
#[tauri::command]
pub fn profile(value: Option<Value>) -> Result<Value> {
    let path = data()?.join("profile.json");
    if let Some(v) = value {
        if !v.is_object() {
            return Err("Invalid profile".into());
        }
        replace(&path, &serde_json::to_vec(&v).unwrap()).map_err(|e| e.to_string())?;
        return Ok(Value::Null);
    }
    match fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}
/// Copies the profile, if there is one, beside itself. Returns the copy's name.
pub fn backup(prefix: &str) -> Result<Option<String>> {
    let root = data()?;
    let path = root.join("profile.json");
    if !path.exists() {
        return Ok(None);
    }
    let mut backup = tempfile::Builder::new()
        .prefix(prefix)
        .suffix(".json")
        .tempfile_in(root)
        .map_err(|e| e.to_string())?;
    let raw = fs::read(&path).map_err(|e| e.to_string())?;
    backup
        .write_all(&raw)
        .and_then(|_| backup.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    let (_, kept) = backup.keep().map_err(|e| e.to_string())?;
    Ok(kept
        .file_name()
        .map(|name| name.to_string_lossy().into_owned()))
}
#[tauri::command]
pub fn import_profile(value: Value, first: bool) -> Result<()> {
    if !value["importedFrom"].is_string() {
        return Err("Invalid import".into());
    }
    if first && data()?.join("profile.json").exists() {
        return Err("A Rust profile already exists".into());
    }
    backup("before-import-")?;
    profile(Some(value)).map(|_| ())
}
fn enabled(key: &str) -> bool {
    profile(None).is_ok_and(|p| p["settings"][key] == true)
}

pub fn repair(root: &Path, file: &Path, raw: &str) -> Option<String> {
    if !raw.contains('#')
        || !file.file_name()?.to_str()?.starts_with("avtr_")
        || !enabled("fix_files")
    {
        return None;
    }
    let real = file.canonicalize().ok()?;
    if !real.starts_with(root.canonicalize().ok()?) {
        return None;
    }
    for part in file
        .ancestors()
        .take_while(|p| p != &root.parent().unwrap())
    {
        if part.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
    }
    let avatar = parse(raw)?;
    if file.file_stem()?.to_str()? != avatar.id {
        return None;
    }
    let pattern = regex::Regex::new(r#""address"\s*:\s*"/avatar/parameters/[^"]*#[^"]*""#).ok()?;
    let fixed = pattern
        .replace_all(raw, |m: &regex::Captures| m[0].replace('#', ""))
        .into_owned();
    if fixed == raw {
        return None;
    }
    parse(&fixed)?;
    let dir = data().ok()?.join("backups");
    fs::create_dir_all(&dir).ok()?;
    let mut backup = tempfile::Builder::new()
        .prefix(&avatar.id)
        .suffix(".json")
        .tempfile_in(dir)
        .ok()?;
    backup.write_all(raw.as_bytes()).ok()?;
    backup.as_file().sync_all().ok()?;
    backup.keep().ok()?;
    if fs::read_to_string(file).ok()? != raw {
        return None;
    }
    replace(file, fixed.as_bytes()).ok()?;
    Some(fixed)
}

fn allowed(u: &reqwest::Url) -> bool {
    u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".vrchat.cloud"))
}
#[tauri::command]
pub async fn thumbnail(id: String, url: String) -> Option<String> {
    if !id.starts_with("avtr_")
        || !id[5..].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        || !enabled("use_vrcx")
    {
        return None;
    }
    let file = data().ok()?.join(format!("{id}.img"));
    let bytes = if let Ok(bytes) = fs::read(&file) {
        bytes
    } else {
        let u = reqwest::Url::parse(&url).ok()?;
        if !allowed(&u) {
            return None;
        }
        static LIMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _lock = LIMIT.lock().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !enabled("use_vrcx") {
            return None;
        }
        let mut res = reqwest::Client::builder()
            .user_agent("V2OSC/0.2")
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                if allowed(a.url()) && a.previous().len() < 4 {
                    a.follow()
                } else {
                    a.stop()
                }
            }))
            .build()
            .ok()?
            .get(u)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut b = Vec::new();
        while let Some(chunk) = res.chunk().await.ok()? {
            if b.len() + chunk.len() > 5000000 {
                return None;
            }
            b.extend_from_slice(&chunk)
        }
        if !enabled("use_vrcx") || !(b.starts_with(b"\x89PNG") || b.starts_with(&[255, 216])) {
            return None;
        }
        replace(&file, &b).ok()?;
        b
    };
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpeg"
    };
    Some(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}

fn collect(node: &Value, map: &mut HashMap<String, Value>) {
    if let Some(addr) = node["FULL_PATH"].as_str()
        && (addr.starts_with("/avatar/") || addr.starts_with("/usercamera/"))
        && let Some(v) = node["VALUE"].get(0)
    {
        map.insert(addr.into(), v.clone());
    }
    if let Some(children) = node["CONTENTS"].as_object() {
        for child in children.values() {
            collect(child, map)
        }
    }
}
pub fn poll(live: Arc<Mutex<Live>>) {
    std::thread::spawn(move || {
        let Ok(client) = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(1))
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        let mut misses = 0;
        loop {
            let before = live.lock().unwrap().clone();
            misses += 1;
            for port in ports::vrchat() {
                let Ok(resp) = client.get(format!("http://127.0.0.1:{port}/")).send() else {
                    continue;
                };
                let Ok(tree) = serde_json::from_reader::<_, Value>(resp.take(8000000)) else {
                    continue;
                };
                let mut map = HashMap::new();
                collect(&tree, &mut map);
                let Some(Value::String(id)) = map.remove("/avatar/change") else {
                    continue;
                };
                misses = 0;
                let mut now = live.lock().unwrap();
                if now.generation != before.generation {
                    break;
                }
                if now.avatar != id {
                    if now.changed_at.is_some_and(|t| t.elapsed().as_secs() < 10) {
                        break;
                    }
                    now.watch = None;
                    now.reactions.clear();
                    now.avatar = id;
                    now.values.clear();
                    now.awaiting.clear();
                    now.generation += 1;
                }
                for (k, v) in map {
                    if now.generation != before.generation
                        || now.values.get(&k) == before.values.get(&k)
                    {
                        now.observed(k, v);
                    }
                }
                break;
            }
            if misses >= 3 {
                let mut now = live.lock().unwrap();
                if !now.avatar.is_empty()
                    && now.last_packet.is_none_or(|t| t.elapsed().as_secs() > 10)
                {
                    *now = Live {
                        generation: now.generation + 1,
                        error: now.error.clone(),
                        ..Default::default()
                    };
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opt_in_integrations() {
        // Environment overrides are isolated from other tests and the user's profile.
        if std::env::var_os("V2OSC_TEST_PROFILE").is_none() {
            let dir = tempfile::tempdir().unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "integration::tests::opt_in_integrations"])
                .env("V2OSC_TEST_PROFILE", dir.path())
                .env("APPDATA", dir.path())
                .env("LOCALAPPDATA", dir.path())
                .status()
                .unwrap();
            assert!(result.success());
            return;
        }
        let root = PathBuf::from(std::env::var_os("V2OSC_TEST_PROFILE").unwrap());
        assert_eq!(data().unwrap(), root.join("V2OSC-Rust"));
        let file = root.join("avtr_abc.json");
        let raw = r#"{"id":"avtr_abc","name":"A#B","parameters":[{"name":"Hat","input":{"address":"/avatar/parameters/#Hat","type":"Bool"}}]}"#;
        fs::write(&file, raw).unwrap();
        assert!(repair(&root, &file, raw).is_none());
        profile(Some(json!({"settings":{"fix_files":true}}))).unwrap();
        let fixed = repair(&root, &file, raw).unwrap();
        assert!(fixed.contains("A#B") && fixed.contains("/avatar/parameters/Hat"));
        let backup = fs::read_dir(data().unwrap().join("backups"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_to_string(backup.path()).unwrap(), raw);
        assert!(repair(&root, &file, &fixed).is_none());
        let prior = profile(None).unwrap();
        let imported = json!({"importedFrom":"fixture","settings":{"wake":"test"}});
        assert!(import_profile(imported.clone(), true).is_err());
        import_profile(imported.clone(), false).unwrap();
        assert_eq!(profile(None).unwrap(), imported);
        let backup = fs::read_dir(data().unwrap())
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("before-import-")
            })
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(backup.path()).unwrap()).unwrap(),
            prior
        );
    }

    #[test]
    fn oscquery_tree() {
        let tree = json!({"CONTENTS":{"avatar":{"CONTENTS":{"change":{"FULL_PATH":"/avatar/change","VALUE":["avtr_abc"]}}},"other":{"FULL_PATH":"/input/Jump","VALUE":[1]}}});
        let mut map = HashMap::new();
        collect(&tree, &mut map);
        assert_eq!(map.len(), 1);
        assert_eq!(map["/avatar/change"], "avtr_abc");
    }
}
