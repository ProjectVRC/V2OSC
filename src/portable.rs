//! Reading and writing portable setup files chosen by the user. web/portable.js builds and checks
//! what is in them. The text passes through unparsed so that no number changes on the way.
use crate::{Result, integration};
use serde_json::Value;
use std::{fs, io::Read, path::Path};

const LIMIT: usize = 32 << 20;

fn save(path: &Path, text: &str) -> Result<()> {
    // A file that could not be imported again would be useless as a backup.
    if text.len() > LIMIT {
        return Err("This setup is too large for one file. Export one avatar instead.".into());
    }
    integration::replace(path, text.as_bytes()).map_err(|e| format!("Couldn't write the file: {e}"))
}
fn load(path: &Path) -> Result<String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Couldn't read the file: {e}"))?;
    if bytes.len() > LIMIT {
        return Err("This file is too large to be a V2OSC setup.".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "This is not a V2OSC setup file.")?;
    Ok(text.trim_start_matches('\u{feff}').into())
}
fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("V2OSC setup", &["json"])
}
/// Returns where the file was saved, or nothing when the user cancels.
#[tauri::command]
pub fn portable_export(text: String) -> Result<Option<String>> {
    let Some(path) = dialog()
        .set_title("Export your V2OSC setup")
        .set_file_name("v2osc-setup.json")
        .save_file()
    else {
        return Ok(None);
    };
    save(&path, &text)?;
    Ok(Some(path.to_string_lossy().into()))
}
#[tauri::command]
pub fn portable_import() -> Result<Option<String>> {
    dialog()
        .set_title("Choose a V2OSC setup file")
        .pick_file()
        .map(|path| load(&path))
        .transpose()
}
/// Saves the merged profile after copying the current one. Returns the name of the copy.
#[tauri::command]
pub fn portable_apply(value: Value) -> Result<Option<String>> {
    let copy = integration::backup("before-setup-import-")?;
    integration::profile(Some(value))?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2osc-setup.json");
        fs::write(&path, "old").unwrap();
        save(&path, r#"{"value":0.30000000000000004}"#).unwrap();
        assert_eq!(load(&path).unwrap(), r#"{"value":0.30000000000000004}"#);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        fs::write(&path, "\u{feff}{}").unwrap();
        assert_eq!(load(&path).unwrap(), "{}");
        fs::write(&path, [0xff, 0xfe, 0]).unwrap();
        assert!(load(&path).unwrap_err().contains("not a V2OSC"));
        assert!(load(&dir.path().join("missing.json")).is_err());
        let full = " ".repeat(LIMIT);
        save(&path, &full).unwrap();
        assert_eq!(load(&path).unwrap().len(), LIMIT);
        assert!(save(&path, &(full.clone() + " ")).is_err());
        assert_eq!(load(&path).unwrap().len(), LIMIT);
        fs::write(&path, full + " ").unwrap();
        assert!(load(&path).unwrap_err().contains("too large"));
    }

    #[test]
    fn apply_keeps_a_copy() {
        // The profile folder comes from the environment, so this runs in a process of its own.
        if std::env::var_os("V2OSC_TEST_PORTABLE").is_none() {
            let dir = tempfile::tempdir().unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "portable::tests::apply_keeps_a_copy"])
                .env("V2OSC_TEST_PORTABLE", "1")
                .env("LOCALAPPDATA", dir.path())
                .status()
                .unwrap();
            assert!(result.success());
            return;
        }
        let root = Path::new(&std::env::var_os("LOCALAPPDATA").unwrap()).join("V2OSC-Rust");
        assert_eq!(portable_apply(json!({"menus":{}})).unwrap(), None);
        let old = integration::profile(None).unwrap();
        let name = portable_apply(json!({"menus":{"a":"b"}})).unwrap().unwrap();
        assert!(name.starts_with("before-setup-import-") && name.ends_with(".json"));
        let copy: Value = serde_json::from_slice(&fs::read(root.join(name)).unwrap()).unwrap();
        assert_eq!(copy, old);
        assert_eq!(integration::profile(None).unwrap()["menus"]["a"], "b");
        assert!(portable_apply(json!([])).is_err());
        assert_eq!(integration::profile(None).unwrap()["menus"]["a"], "b");
    }
}
