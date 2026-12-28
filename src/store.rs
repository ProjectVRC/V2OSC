//! profile.json and the copies made of it.

use crate::Result;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn folder() -> Result<PathBuf> {
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("No local profile")?)
        .join("V2OSC-Rust");
    fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
/// Either the old or the new content is there afterwards, also when the power goes out.
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let folder = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
/// None when there is no profile yet.
pub fn load() -> Result<Option<Value>> {
    match fs::read(folder()?.join("profile.json")) {
        Ok(b) => match serde_json::from_slice(&b) {
            Ok(value @ Value::Object(_)) => Ok(Some(value)),
            Ok(_) => Err("Invalid profile".into()),
            Err(e) => Err(e.to_string()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
pub fn save(bytes: &[u8]) -> Result<()> {
    replace(&folder()?.join("profile.json"), bytes).map_err(|e| e.to_string())
}
/// Copies the profile, if there is one, beside itself. Returns the copy's name.
pub fn backup(prefix: &str) -> Result<Option<String>> {
    let root = folder()?;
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
/// Copies a profile that can't be used, unless it was done at an earlier start.
pub fn keep_unreadable() -> Result<String> {
    const PREFIX: &str = "unreadable-";
    let root = folder()?;
    let raw = fs::read(root.join("profile.json")).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && fs::read(entry.path()).is_ok_and(|old| old == raw) {
            return Ok(name);
        }
    }
    backup(PREFIX)?.ok_or("The file is gone".into())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The folders come from the environment, so a test that uses them runs in a process of its
    /// own with temporary ones. True in the first process, which has nothing left to do.
    pub fn elsewhere(test: &str) -> bool {
        if std::env::var_os("V2OSC_TEST_PROFILE").is_some() {
            return false;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", test]).env("V2OSC_TEST_PROFILE", "1");
        for key in ["APPDATA", "LOCALAPPDATA", "USERPROFILE"] {
            child.env(key, dir.path());
        }
        let result = child.output().unwrap();
        assert!(
            result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        true
    }

    #[test]
    fn saving_and_copying() {
        if elsewhere("store::tests::saving_and_copying") {
            return;
        }
        assert_eq!(load(), Ok(None));
        assert_eq!(backup("before-setup-import-"), Ok(None));
        save(br#"{"menus":{}}"#).unwrap();
        let name = backup("before-setup-import-").unwrap().unwrap();
        assert!(name.starts_with("before-setup-import-") && name.ends_with(".json"));
        save(br#"{"menus":{"a":"b"}}"#).unwrap();
        assert_eq!(load().unwrap().unwrap()["menus"]["a"], "b");
        let copy = fs::read(folder().unwrap().join(name)).unwrap();
        assert_eq!(copy, br#"{"menus":{}}"#);
        for broken in ["{", "[]", ""] {
            save(broken.as_bytes()).unwrap();
            assert!(load().is_err());
            let name = keep_unreadable().unwrap();
            assert_eq!(keep_unreadable().unwrap(), name, "one copy is enough");
            let copy = fs::read_to_string(folder().unwrap().join(name)).unwrap();
            assert_eq!(copy, broken);
        }
        assert_eq!(fs::read_dir(folder().unwrap()).unwrap().count(), 5);
    }
}
