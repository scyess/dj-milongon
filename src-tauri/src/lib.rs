//! DJ Milongón core. Tauri commands (in `commands`) stay thin; domain logic
//! lives in modules (tracks, milonga, metadata, playback, display) added per
//! milestone.

pub mod commands;
pub mod metadata;
pub mod milonga;
pub mod playback;
pub mod settings;
pub mod tracks;

use commands::AppState;
use tauri::Manager;
use tracks::tags::TagMapping;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Managed before the app starts: the window can call commands as soon as
    // it loads, which may be before `setup` has run.
    let (state, events) = AppState::new(TagMapping::default());
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .setup(move |app| {
            if let Ok(dir) = app.path().app_config_dir() {
                app.state::<AppState>()
                    .use_settings(settings::settings_path(&dir))?;
            }
            commands::run_event_loops(app.handle(), events);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::milonga_view,
            commands::milonga_new,
            commands::milonga_open,
            commands::milonga_save,
            commands::milonga_drop,
            commands::milonga_edit,
            commands::milonga_write_tags,
            commands::playback_view,
            commands::playback_play_from,
            commands::playback_transport,
            commands::playback_seek,
            commands::preview_view,
            commands::preview_play,
            commands::preview_control,
            commands::audio_devices,
            commands::audio_set_device,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
