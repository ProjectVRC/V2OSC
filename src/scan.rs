//! The avatar files VRChat writes for OSC.

use crate::{Result, discovery, store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use v2osc_core::model::{Avatar, Kind};

#[derive(Serialize, Deserialize, Debug)]
pub struct Input {
    pub address: String,
    #[serde(rename = "type")]
    pub kind: Kind,
}
#[derive(Debug)]
pub struct RawControl {
    pub name: String,
    pub input: Input,
}
/// An avatar as its file has it.
#[derive(Debug)]
pub struct RawAvatar {
    pub id: String,
    pub name: String,
    pub controls: Vec<RawControl>,
}

pub fn parse(raw: &str) -> Option<RawAvatar> {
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
            if path.is_empty() || path.contains(['\0', '#', '*', '?', '[', '{', ',']) {
                return None;
            }
            Some(RawControl {
                name: p["name"].as_str()?.into(),
                input,
            })
        })
        .collect();
    Some(RawAvatar {
        id: id.into(),
        name: data["name"].as_str().unwrap_or("Unnamed").into(),
        controls,
    })
}

/// Every avatar VRChat has a file for, the newest file of each. Files whose colours keep their
/// toggles from working are repaired first. `fix` is asked before each file, because the permission
/// can be taken back while there are files left.
pub fn avatars(fix: &dyn Fn() -> bool) -> Result<Vec<Avatar>> {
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
        if let Some(a) = fs::read_to_string(&file).ok().and_then(|s| {
            let fixed = if fix() {
                repair(&root, &file, &s)
            } else {
                None
            };
            parse(&fixed.unwrap_or(s))
        }) && seen.insert(a.id.clone())
        {
            avatars.push(discovery::describe(&a))
        }
    }
    Ok(avatars)
}

/// The file without the colour codes in its addresses, which it is also replaced with.
fn repair(root: &Path, file: &Path, raw: &str) -> Option<String> {
    if !raw.contains('#') || !file.file_name()?.to_str()?.starts_with("avtr_") {
        return None;
    }
    let real = file.canonicalize().ok()?;
    if !real.starts_with(root.canonicalize().ok()?) {
        return None;
    }
    for part in file.ancestors().take_while(|p| Some(*p) != root.parent()) {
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
    let account = file.parent()?.parent()?.file_name()?;
    let written = file.metadata().ok()?.modified().ok()?;
    let backups = store::folder().ok()?.join("backups").join(account);
    keep_original(&backups, &avatar.id, raw, written).ok()?;
    // VRChat may have written it again meanwhile.
    if fs::read_to_string(file).ok()? != raw {
        return None;
    }
    store::replace(file, fixed.as_bytes()).ok()?;
    // The newest file of an avatar counts, and a repair doesn't make it newer. Without the old time
    // it still works.
    let _ = set_time(file, written);
    Some(fixed)
}
/// Copies an avatar file into its account's folder, unless the same content is there already. An
/// earlier copy is never written over.
fn keep_original(folder: &Path, id: &str, raw: &str, written: SystemTime) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut copy = tempfile::NamedTempFile::new_in(folder)?;
    copy.write_all(raw.as_bytes())?;
    copy.as_file().sync_all()?;
    copy.as_file().set_modified(written)?;
    let mut number = 1;
    loop {
        let name = match number {
            1 => format!("{id}.json"),
            n => format!("{id}-{n}.json"),
        };
        let path = folder.join(name);
        copy = match copy.persist_noclobber(&path) {
            Ok(_) => return Ok(()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => e.file,
            Err(e) => return Err(e.error),
        };
        if fs::read(&path)? == raw.as_bytes() {
            return Ok(());
        }
        number += 1;
    }
}
fn set_time(file: &Path, time: SystemTime) -> std::io::Result<()> {
    fs::File::options()
        .write(true)
        .open(file)?
        .set_modified(time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_inputs() {
        let a=parse(r#"{"id":"avtr_abc","parameters":[{"name":"Hat","input":{"type":"Bool","address":"/avatar/parameters/Hat"}},{"name":"Bad","input":{"type":"Int","address":"/input/Jump"}},{"name":"Odd","input":{"type":"String","address":"/avatar/parameters/Odd"}},{"name":"Other","output":{}}]}"#).unwrap();
        assert_eq!(a.controls.len(), 1);
        assert_eq!(a.controls[0].name, "Hat");
    }
    #[test]
    fn colour_codes_are_removed_after_a_backup() {
        if store::tests::elsewhere("scan::tests::colour_codes_are_removed_after_a_backup") {
            return;
        }
        let root = store::folder().unwrap().parent().unwrap().join("OSC");
        let folder = root.join("usr_a").join("Avatars");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("avtr_abc.json");
        let raw = r#"{"id":"avtr_abc","name":"A#B","parameters":[{"name":"Hat","input":{"address":"/avatar/parameters/#Hat","type":"Bool"}}]}"#;
        fs::write(&file, raw).unwrap();
        let fixed = repair(&root, &file, raw).unwrap();
        assert!(fixed.contains("A#B") && fixed.contains("/avatar/parameters/Hat"));
        assert_eq!(fs::read_to_string(&file).unwrap(), fixed);
        let backups = store::folder().unwrap().join("backups");
        let backup = backups.join("usr_a/avtr_abc.json");
        assert_eq!(fs::read_to_string(backup).unwrap(), raw);
        assert!(repair(&root, &file, &fixed).is_none());
    }
    #[test]
    fn each_original_is_kept_once_for_its_account() {
        if store::tests::elsewhere("scan::tests::each_original_is_kept_once_for_its_account") {
            return;
        }
        let root = store::folder().unwrap().parent().unwrap().join("OSC");
        let backups = store::folder().unwrap().join("backups");
        // What an earlier version kept stays as it is.
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("avtr_abcXyZ.json"), "old").unwrap();
        let time = SystemTime::now() - std::time::Duration::from_secs(100_000);
        let mend = |user: &str, name: &str| {
            let folder = root.join(user).join("Avatars");
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join("avtr_abc.json");
            let raw = colored(name);
            fs::write(&file, &raw).unwrap();
            set_time(&file, time).unwrap();
            let time = file.metadata().unwrap().modified().unwrap();
            assert!(repair(&root, &file, &raw).is_some());
            assert_eq!(file.metadata().unwrap().modified().unwrap(), time);
        };
        mend("usr_a", "First");
        mend("usr_b", "Theirs");
        // VRChat writes the same file again, and then another one.
        mend("usr_a", "First");
        mend("usr_a", "Second");
        mend("usr_a", "First");
        let kept = |file: &str| fs::read_to_string(backups.join(file)).unwrap();
        assert_eq!(kept("usr_a/avtr_abc.json"), colored("First"));
        assert_eq!(kept("usr_a/avtr_abc-2.json"), colored("Second"));
        assert_eq!(kept("usr_b/avtr_abc.json"), colored("Theirs"));
        assert_eq!(kept("avtr_abcXyZ.json"), "old");
        let count = |folder: PathBuf| fs::read_dir(folder).unwrap().count();
        assert_eq!(count(backups.join("usr_a")), 2);
        assert_eq!(count(backups.join("usr_b")), 1);
        assert_eq!(count(backups), 3);
    }
    #[test]
    fn repairs_stop_when_the_permission_is_taken_back() {
        if store::tests::elsewhere("scan::tests::repairs_stop_when_the_permission_is_taken_back") {
            return;
        }
        let dir = PathBuf::from(std::env::var_os("USERPROFILE").unwrap())
            .join("AppData/LocalLow/VRChat/VRChat/OSC");
        let folders = ["usr_a", "usr_b"].map(|user| dir.join(user).join("Avatars"));
        for folder in &folders {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("avtr_abc.json"), colored("Demo")).unwrap();
        }
        let asked = std::cell::Cell::new(0);
        avatars(&|| {
            asked.set(asked.get() + 1);
            asked.get() == 1
        })
        .unwrap();
        assert_eq!(asked.get(), 2);
        let untouched = folders
            .iter()
            .filter(|f| fs::read_to_string(f.join("avtr_abc.json")).unwrap() == colored("Demo"));
        assert_eq!(untouched.count(), 1);
    }
    fn colored(name: &str) -> String {
        format!(
            r##"{{"id":"avtr_abc","name":"{name}","parameters":[{{"name":"Hat","input":{{"address":"/avatar/parameters/#Hat","type":"Bool"}}}}]}}"##
        )
    }
    #[test]
    fn files_are_only_repaired_when_allowed() {
        if store::tests::elsewhere("scan::tests::files_are_only_repaired_when_allowed") {
            return;
        }
        // The child's user folder is a temporary one, too.
        let dir = PathBuf::from(std::env::var_os("USERPROFILE").unwrap())
            .join("AppData/LocalLow/VRChat/VRChat/OSC");
        assert!(avatars(&|| true).unwrap_err().contains("Enable OSC"));
        let file = |user: &str, name: &str| {
            let raw = colored(name);
            let folder = dir.join(user).join("Avatars");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("avtr_abc.json"), &raw).unwrap();
            raw
        };
        let raw = file("usr_a", "Old");
        let found = avatars(&|| false).unwrap();
        assert_eq!((found.len(), found[0].params.len()), (1, 0));
        let path = dir.join("usr_a/Avatars/avtr_abc.json");
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        assert_eq!(avatars(&|| true).unwrap()[0].params.len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(50));
        file("usr_b", "New");
        let found = avatars(&|| true).unwrap();
        assert_eq!((found.len(), found[0].name.as_str()), (1, "New"));
    }
}
