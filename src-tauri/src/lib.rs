//! DJ Milongón core. Tauri commands (in `commands`) stay thin; domain logic
//! lives in modules (tracks, milonga, metadata, playback, display) added per
//! milestone.

pub mod commands;
pub mod tracks;

use commands::AppState;
use tracks::tags::TagMapping;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            tag_mapping: TagMapping::default(),
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::read_tracks,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
