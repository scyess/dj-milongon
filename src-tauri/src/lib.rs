//! DJ Milongón core. Tauri commands (in `commands`) stay thin; domain logic
//! lives in the other modules (tracks, milonga, metadata, session, playback,
//! display, settings).

pub mod commands;
pub mod display;
pub mod metadata;
pub mod milonga;
pub mod playback;
pub mod problems;
pub mod recovery;
pub mod session;
pub mod settings;
pub mod tracks;

use commands::AppState;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Managed before the app starts, for `setup` and every command. Tauri
    // creates the windows, then runs `setup` at once on the main thread,
    // before a page can call anything (its calls arrive on that thread): so
    // every command sees the saved settings (devices, volumes, preferences,
    // tag mapping).
    let (state, events) = AppState::new();
    // A crash is recorded in the problem log (once its folder is known,
    // below; one before that waits for it, unless the app ends first).
    state.problems().record_crashes();
    tauri::Builder::default()
        // Opening the app again brings this copy's window forward instead.
        // Plugins start in `build()`, before the windows and before `setup`:
        // a second copy exits there, before any folder is used (the recovery
        // copy) or device opened. (If the plugin can't tell, e.g. another
        // user account on the Mac, the recovery folder's own lock keeps the
        // copies apart.)
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(main) = app.get_webview_window(commands::MAIN_WINDOW)
                && let Err(err) = main
                    .unminimize()
                    .and_then(|()| main.show())
                    .and_then(|()| main.set_focus())
            {
                app.state::<AppState>()
                    .problems()
                    .record("bringing the window forward", err);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .setup(move |app| {
            // The system's place for app logs: ~/Library/Logs/<identifier>
            // on macOS, the app's folder in AppData\Local on Windows.
            match app.path().app_log_dir() {
                Ok(dir) => app.state::<AppState>().problems().use_dir(dir),
                Err(err) => eprintln!("no folder for the problem log: {err}"),
            }
            // The copy of unsaved changes, in the app's own folder: one an
            // earlier run left is offered when the page asks.
            match app.path().app_data_dir() {
                Ok(dir) => {
                    app.state::<AppState>()
                        .recovery()
                        .use_dir(dir.join("recovery"));
                }
                Err(err) => app
                    .state::<AppState>()
                    .problems()
                    .record("finding the recovery folder", err),
            }
            if let Ok(dir) = app.path().app_config_dir() {
                // Once, after the identifier changed (1.0.1 → 1.1.0): the
                // settings move to the new folder.
                if let Err(err) = settings::adopt_earlier_settings(&dir) {
                    app.state::<AppState>()
                        .problems()
                        .record("copying the settings from the earlier folder", err);
                }
                app.state::<AppState>()
                    .use_settings(settings::settings_path(&dir))?;
            }
            commands::run_event_loops(app.handle(), events);
            commands::install_menu(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::problem_log,
            commands::milonga_view,
            commands::preferences,
            commands::audio_volumes,
            commands::audio_set_volume,
            commands::preferences_set,
            commands::cortina_folder,
            commands::cortina_folder_choose,
            commands::tag_mapping,
            commands::tag_mapping_set,
            commands::track_tags,
            commands::milonga_new,
            commands::milonga_open,
            commands::milonga_save,
            commands::recovery_offer,
            commands::recovery_restore,
            commands::recovery_discard,
            commands::recovery_clear,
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
            commands::display_view,
            commands::display_setup,
            commands::display_open,
            commands::display_close,
            commands::display_fullscreen,
            commands::display_is_fullscreen,
            commands::display_leave_fullscreen,
            commands::display_look,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let app = window.app_handle();
                if window.label() == commands::DISPLAY_WINDOW {
                    let _ = app.emit_to(commands::MAIN_WINDOW, commands::DISPLAY_OPEN_EVENT, false);
                } else if let Some(display) = app.get_webview_window(commands::DISPLAY_WINDOW) {
                    // The main window closed: the display goes with it, so the app quits.
                    let _ = display.destroy();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Quitting (⌘Q too, which doesn't ask the window first): a
            // change still waiting to be copied is written now.
            if let tauri::RunEvent::Exit = event {
                app.state::<AppState>().recovery().flush();
            }
        });
}
