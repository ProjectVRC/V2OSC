//! What the pages can call: one command for each method of `Backend` in
//! web/src/lib/types/backend.ts. They only pass things on. Each runs on a thread that may wait, for
//! the disk, a dialog or the network, so none of them holds up the window.

use crate::{
    Result,
    audio::Sound,
    engine::{
        Applied, Engine, Extras, Providers, PythonSettings, Renamed, Saved, Sent, VrcxStatus,
    },
    pictures,
};
use indexmap::IndexMap;
use serde_json::{Value, value::RawValue};
use std::{collections::BTreeMap, sync::Arc};
use tauri::State;
use v2osc_core::{
    library::Row,
    model::{ChatRow, Control, Editor, Preset, SaveActions, Step},
    share::{Merge, Summary},
};

type App<'a> = State<'a, Arc<Engine>>;

async fn run<T: Send + 'static>(
    app: App<'_>,
    call: impl FnOnce(&Engine) -> T + Send + 'static,
) -> Result<T> {
    let engine = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || call(&engine))
        .await
        .map_err(|_| "Something went wrong inside V2OSC".into())
}

#[tauri::command]
pub async fn providers(app: App<'_>) -> Result<Providers> {
    Ok(app.providers.clone())
}
#[tauri::command]
pub async fn adopt_aliases(app: App<'_>, aliases: IndexMap<String, String>) -> Result<()> {
    run(app, move |e| e.adopt_aliases(aliases)).await?
}

#[tauri::command]
pub async fn state(app: App<'_>) -> Result<Box<RawValue>> {
    let json = run(app, Engine::state).await?;
    RawValue::from_string(json).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn set_setting(app: App<'_>, key: String, value: Value) -> Result<bool> {
    run(app, move |e| e.set_setting(&key, value)).await?
}
#[tauri::command]
pub async fn listen_anyway(app: App<'_>) -> Result<bool> {
    run(app, Engine::listen_anyway).await?
}
#[tauri::command]
pub async fn clear_log(app: App<'_>) -> Result<()> {
    run(app, Engine::clear_log).await
}

#[tauri::command]
pub async fn submit(app: App<'_>, text: String) -> Result<()> {
    run(app, move |e| e.submit(&text)).await
}
#[tauri::command]
pub async fn record(app: App<'_>) -> Result<()> {
    run(app, Engine::record).await
}
#[tauri::command]
pub async fn undo(app: App<'_>) -> Result<()> {
    run(app, Engine::undo).await
}

#[tauri::command]
pub async fn avatars(app: App<'_>) -> Result<Vec<Row>> {
    run(app, Engine::avatars).await
}
#[tauri::command]
pub async fn picture(app: App<'_>, id: String) -> Result<Option<String>> {
    let Some(url) = app.picture_url(&id) else {
        return Ok(None);
    };
    let engine = app.inner().clone();
    Ok(pictures::picture(id, url, move || engine.may_show_pictures()).await)
}
#[tauri::command]
pub async fn wear(app: App<'_>, id: String) -> Result<String> {
    run(app, move |e| e.wear(&id)).await
}
#[tauri::command]
pub async fn set_voice_name(app: App<'_>, id: String, text: String) -> Result<String> {
    run(app, move |e| e.set_voice_name(&id, &text)).await?
}

#[tauri::command]
pub async fn editor(app: App<'_>, id: String) -> Result<Option<Editor>> {
    run(app, move |e| e.editor(&id)).await
}
#[tauri::command]
pub async fn defaults(
    app: App<'_>,
    id: String,
    controls: Vec<Control>,
) -> Result<Option<Vec<Control>>> {
    run(app, move |e| e.defaults(&id, controls)).await
}
#[tauri::command]
pub async fn save(
    app: App<'_>,
    id: String,
    controls: Vec<Control>,
    presets: Vec<Preset>,
    actions: SaveActions,
) -> Result<Saved> {
    run(app, move |e| e.save(&id, controls, presets, &actions)).await?
}
#[tauri::command]
pub async fn rename_menu(app: App<'_>, id: String, menu: String, name: String) -> Result<Renamed> {
    run(app, move |e| e.rename_menu(&id, &menu, &name)).await?
}
#[tauri::command]
pub async fn watch_readings(app: App<'_>, id: Option<String>) -> Result<()> {
    run(app, move |e| e.watch_readings(id)).await
}
#[tauri::command]
pub async fn current_values(app: App<'_>, id: String) -> Result<Option<BTreeMap<String, Value>>> {
    run(app, move |e| e.current_values(&id)).await
}
#[tauri::command]
pub async fn press(app: App<'_>, id: String, param: String, value: Value) -> Result<()> {
    run(app, move |e| e.press(&id, &param, value)).await
}
#[tauri::command]
pub async fn try_param(
    app: App<'_>,
    id: String,
    param: String,
    extra: Vec<String>,
) -> Result<String> {
    run(app, move |e| e.try_param(&id, &param, &extra)).await
}
#[tauri::command]
pub async fn apply_preset(
    app: App<'_>,
    id: String,
    name: String,
    steps: Vec<Step>,
    extras: Option<Extras>,
) -> Result<Sent> {
    let extras = extras.unwrap_or_default();
    run(app, move |e| e.apply_preset(&id, &name, &steps, &extras)).await
}

#[tauri::command]
pub async fn pick_start(app: App<'_>, id: String, known: Vec<String>) -> Result<String> {
    run(app, move |e| e.pick_start(&id, &known)).await
}
#[tauri::command]
pub async fn pick_stop(app: App<'_>) -> Result<()> {
    run(app, Engine::pick_stop).await
}

#[tauri::command]
pub async fn game_page(app: App<'_>) -> Result<Value> {
    run(app, Engine::game_page).await
}
#[tauri::command]
pub async fn game_press(app: App<'_>, phrase: String) -> Result<String> {
    run(app, move |e| e.game_press(&phrase)).await
}
#[tauri::command]
pub async fn set_zoom(app: App<'_>, value: f64) -> Result<String> {
    run(app, move |e| e.set_zoom(value)).await
}
#[tauri::command]
pub async fn save_height(app: App<'_>, value: Option<f64>) -> Result<String> {
    run(app, move |e| e.save_height(value)).await?
}
#[tauri::command]
pub async fn set_group(app: App<'_>, key: String, on: bool) -> Result<()> {
    run(app, move |e| e.set_group(&key, on)).await?
}
#[tauri::command]
pub async fn set_announce(app: App<'_>, on: bool, nickname: String, hide: bool) -> Result<()> {
    run(app, move |e| e.set_announce(on, nickname, hide)).await?
}
#[tauri::command]
pub async fn send_chat(app: App<'_>, text: String) -> Result<String> {
    run(app, move |e| e.send_chat(&text)).await
}
#[tauri::command]
pub async fn save_chat(app: App<'_>, rows: Vec<ChatRow>, sound: bool) -> Result<Value> {
    run(app, move |e| e.save_chat(rows, sound)).await?
}
#[tauri::command]
pub async fn set_auto(
    app: App<'_>,
    key: String,
    start: String,
    end: String,
    restore: bool,
) -> Result<()> {
    run(app, move |e| e.set_auto(&key, start, end, restore)).await?
}

#[tauri::command]
pub async fn microphones(app: App<'_>) -> Result<Vec<String>> {
    run(app, Engine::microphones).await
}
#[tauri::command]
pub async fn speakers(app: App<'_>) -> Result<Vec<String>> {
    run(app, Engine::speakers).await
}
#[tauri::command]
pub async fn play_sound(app: App<'_>, name: Sound) -> Result<()> {
    run(app, move |e| e.play_sound(name)).await
}

#[tauri::command]
pub async fn vrcx_status(app: App<'_>) -> Result<VrcxStatus> {
    run(app, Engine::vrcx_status).await
}
#[tauri::command]
pub async fn choose_vrcx(app: App<'_>, forget: bool) -> Result<Option<String>> {
    run(app, move |e| e.choose_vrcx(forget)).await
}
#[tauri::command]
pub async fn vrcxd_note(app: App<'_>) -> Result<String> {
    run(app, Engine::vrcxd_note).await
}
#[tauri::command]
pub async fn vrcxd_refresh(app: App<'_>) -> Result<Option<Vec<Row>>> {
    run(app, Engine::vrcxd_refresh).await
}

#[tauri::command]
pub async fn choose_python(app: App<'_>) -> Result<Option<PythonSettings>> {
    run(app, Engine::choose_python).await?
}
#[tauri::command]
pub async fn import_python(app: App<'_>) -> Result<()> {
    run(app, Engine::import_python).await?
}
#[tauri::command]
pub async fn export_setup(app: App<'_>, id: String) -> Result<String> {
    run(app, move |e| e.export_setup(&id)).await?
}
#[tauri::command]
pub async fn read_setup(app: App<'_>) -> Result<Option<Summary>> {
    run(app, Engine::read_setup).await?
}
#[tauri::command]
pub async fn apply_setup(app: App<'_>, mode: Merge) -> Result<Applied> {
    run(app, move |e| e.apply_setup(mode)).await?
}

#[cfg(test)]
mod tests {
    /// The names and arguments in web/src/lib/api/index.ts, against the functions above and the
    /// list in main.rs.
    #[test]
    fn every_method_of_the_pages_has_its_command() {
        let (ours, main) = (include_str!("commands.rs"), include_str!("main.rs"));
        let web = include_str!("../web/src/lib/api/index.ts");
        let start = web.find("const ARGUMENTS = {").unwrap();
        let list = &web[start..start + web[start..].find('}').unwrap()];
        let snake = |name: &str| {
            let mut out = String::new();
            for c in name.chars() {
                if c.is_uppercase() {
                    out.push('_');
                }
                out.extend(c.to_lowercase());
            }
            out
        };
        let mut count = 0;
        for line in list.lines().skip(1).filter(|l| l.contains(": [")) {
            let (name, args) = line.trim().split_once(": [").unwrap();
            let name = snake(name);
            let start = ours.find(&format!("pub async fn {name}("));
            let start = start.unwrap_or_else(|| panic!("no command {name}"));
            let head = &ours[start..start + ours[start..].find("->").unwrap()];
            let args: Vec<_> = args.split('\'').skip(1).step_by(2).collect();
            assert_eq!(head.matches(": ").count(), 1 + args.len(), "{name}");
            for arg in args {
                assert!(head.contains(&format!("{}: ", snake(arg))), "{name} {arg}");
            }
            assert!(
                main.contains(&format!("commands::{name},")),
                "{name} isn't listed"
            );
            count += 1;
        }
        assert_eq!(count, ours.matches("#[tauri::command]\npub").count());
        assert!(count > 40);
    }
}
