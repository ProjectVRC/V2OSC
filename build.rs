use std::{env, path::Path};

const NOTICES: &str = "THIRD_PARTY_LICENSES.txt";

fn main() {
    // scripts/licenses.mjs writes this file before an installer is built, and Tauri stops when a resource is missing.
    // Plain cargo commands work without it. The Tauri CLI reads the settings itself, so leaving the file out here never
    // leaves it out of an installer.
    if !Path::new(NOTICES).exists() && env::var_os("TAURI_CONFIG").is_none() {
        let without = format!(r#"{{"bundle":{{"resources":{{"{NOTICES}":null}}}}}}"#);
        // SAFETY: nothing else runs in this build script yet.
        unsafe { env::set_var("TAURI_CONFIG", without) };
    }
    tauri_build::build()
}
