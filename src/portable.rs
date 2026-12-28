//! Reading and writing portable setup files chosen by the user. `v2osc_core::share` builds and checks
//! what is in them.
use crate::{Result, store};
use std::{fs, io::Read, path::Path};

const LIMIT: usize = 32 << 20;

fn save(path: &Path, text: &str) -> Result<()> {
    // A file that could not be imported again would be useless as a backup.
    if text.len() > LIMIT {
        return Err("This setup is too large for one file. Export one avatar instead.".into());
    }
    store::replace(path, text.as_bytes()).map_err(|e| format!("Couldn't write the file: {e}"))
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
/// Returns where the file was saved, or nothing when the user cancels.
pub fn export(dialog: rfd::FileDialog, text: &str) -> Result<Option<String>> {
    let Some(path) = dialog
        .add_filter("V2OSC setup", &["json"])
        .set_title("Export your V2OSC setup")
        .set_file_name("v2osc-setup.json")
        .save_file()
    else {
        return Ok(None);
    };
    save(&path, text)?;
    Ok(Some(path.to_string_lossy().into()))
}
pub fn import(dialog: rfd::FileDialog) -> Result<Option<String>> {
    dialog
        .add_filter("V2OSC setup", &["json"])
        .set_title("Choose a V2OSC setup file")
        .pick_file()
        .map(|path| load(&path))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
