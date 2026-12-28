//! The engine's way to this PC: the files, the dialogs and the window.

use crate::{
    Result,
    engine::{Vrcx, World},
    legacy, portable, scan, store, vrcx, vrcxd,
};
use serde_json::Value;
use std::{collections::HashSet, sync::OnceLock};
use tauri::{AppHandle, Emitter, Manager};
use v2osc_core::{
    library::VrcxdAvatar,
    model::{Avatar, Settings},
};

#[derive(Default)]
pub struct Pc {
    /// Known once the window is about to open. A page asks for everything when it starts, so it
    /// misses nothing that happens before.
    pub app: OnceLock<AppHandle>,
}
impl Pc {
    /// In front of our window, which can't be used meanwhile.
    fn dialog(&self) -> rfd::FileDialog {
        let window = self
            .app
            .get()
            .and_then(|app| app.get_webview_window("main"));
        match window {
            Some(window) => rfd::FileDialog::new().set_parent(&window),
            None => rfd::FileDialog::new(),
        }
    }
}
impl World for Pc {
    fn emit(&self, event: &'static str, json: String) {
        if let Some(app) = self.app.get() {
            // It fails only while the program closes.
            let _ = app.emit_str(event, json);
        }
    }
    fn clock(&self) -> String {
        clock()
    }
    fn load(&self) -> Result<Option<Value>> {
        store::load()
    }
    fn save(&self, profile: &[u8]) -> Result<()> {
        store::save(profile)
    }
    fn backup(&self, prefix: &str) -> Result<Option<String>> {
        store::backup(prefix)
    }
    fn keep_unreadable(&self) -> Result<String> {
        store::keep_unreadable()
    }
    fn scan(&self, fix: &dyn Fn() -> bool) -> Result<Vec<Avatar>> {
        scan::avatars(fix)
    }
    fn find_python(&self) -> Result<Option<(Value, Vec<String>)>> {
        legacy::find()
    }
    fn choose_python(&self) -> Result<Option<Value>> {
        legacy::choose(self.dialog())
    }
    fn export(&self, text: &str) -> Result<Option<String>> {
        portable::export(self.dialog(), text)
    }
    fn import(&self) -> Result<Option<String>> {
        portable::import(self.dialog())
    }
    fn vrcx(&self, settings: &Settings, wanted: HashSet<String>) -> Result<Vrcx> {
        vrcx::look(settings, &wanted)
    }
    fn choose_vrcx(&self) -> Result<Option<String>> {
        vrcx::choose(self.dialog())
    }
    fn vrcxd(&self, allowed: &(dyn Fn() -> bool + Sync)) -> Result<Vec<VrcxdAvatar>> {
        tauri::async_runtime::block_on(vrcxd::avatars(allowed))
    }
}

/// The time of day in the format set in Windows.
#[cfg(windows)]
fn clock() -> String {
    use windows_sys::Win32::Globalization::GetTimeFormatEx;
    let mut text = [0u16; 80];
    // SAFETY: without a locale, a time and a format it takes the user's own, now. The buffer is as
    // long as it is said to be.
    let length = unsafe {
        GetTimeFormatEx(
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
            text.as_mut_ptr(),
            text.len() as i32,
        )
    };
    // The length includes the zero at the end.
    let end = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&text[..end])
}
#[cfg(not(windows))]
fn clock() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let s = now.map_or(0, |d| d.as_secs());
    format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_time_is_written_out() {
        let time = super::clock();
        assert!(
            time.chars().filter(char::is_ascii_digit).count() >= 5,
            "{time}"
        );
        assert!(!time.contains('\0'));
    }
}
