//! DJ Milongón core. Tauri commands (in `commands`) stay thin; domain logic
//! lives in modules (tracks, milonga, metadata, playback, display) added per
//! milestone.

pub mod commands;
pub mod metadata;
pub mod milonga;
pub mod tracks;

use commands::AppState;
use tracks::tags::TagMapping;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new(TagMapping::default()))
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::milonga_view,
            commands::milonga_new,
            commands::milonga_open,
            commands::milonga_save,
            commands::milonga_drop,
            commands::milonga_edit,
            commands::milonga_write_tags,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
