#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod commands;
mod controls;
mod discovery;
mod engine;
mod game;
mod legacy;
mod offline;
mod osc;
mod oscquery;
mod pictures;
mod portable;
mod ports;
mod rivals;
mod scan;
mod speech;
mod store;
mod vrcx;
mod vrcxd;
mod whisper;
mod world;

use std::sync::Arc;
use tauri::webview::PageLoadEvent;

/// Errors are shown to the user as they are.
type Result<T> = std::result::Result<T, String>;

fn main() {
    // Before anything reads the profile or opens a port.
    if !rivals::only_copy() {
        rfd::MessageDialog::new()
            .set_title("V2OSC")
            .set_description("V2OSC is already open.")
            .show();
        return;
    }
    let osc = Arc::new(osc::Osc::vrchat());
    osc::listen(osc.clone());
    if osc::port(false).1 == 9000 {
        oscquery::poll(osc.clone());
    }
    let pc = Arc::new(world::Pc::default());
    let providers = serde_json::from_value(speech::settings()).unwrap_or_default();
    let engine = engine::Engine::new(pc.clone(), osc, providers, |engine| {
        Box::new(audio::Audio::new(engine))
    });
    engine.run();
    let (page, last) = (engine.clone(), engine.clone());
    tauri::Builder::default()
        .manage(engine)
        .setup(move |app| {
            let _ = pc.app.set(app.handle().clone());
            Ok(())
        })
        .on_page_load(move |_, load| {
            if load.event() == PageLoadEvent::Started {
                page.page_left();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::providers,
            commands::adopt_aliases,
            commands::state,
            commands::set_setting,
            commands::listen_anyway,
            commands::clear_log,
            commands::submit,
            commands::record,
            commands::undo,
            commands::avatars,
            commands::picture,
            commands::wear,
            commands::set_voice_name,
            commands::editor,
            commands::defaults,
            commands::save,
            commands::rename_menu,
            commands::watch_readings,
            commands::current_values,
            commands::press,
            commands::try_param,
            commands::apply_preset,
            commands::pick_start,
            commands::pick_stop,
            commands::game_page,
            commands::game_press,
            commands::set_zoom,
            commands::save_height,
            commands::set_group,
            commands::set_announce,
            commands::send_chat,
            commands::save_chat,
            commands::set_auto,
            commands::microphones,
            commands::speakers,
            commands::play_sound,
            commands::vrcx_status,
            commands::choose_vrcx,
            commands::vrcxd_note,
            commands::vrcxd_refresh,
            commands::choose_python,
            commands::import_python,
            commands::export_setup,
            commands::read_setup,
            commands::apply_setup,
        ])
        .build(tauri::generate_context!())
        .expect("Failed to run V2OSC")
        .run(move |_, event| {
            if let tauri::RunEvent::Exit = event {
                pictures::close();
                last.finish();
            }
        });
}
