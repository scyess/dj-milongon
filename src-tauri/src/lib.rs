//! DJ Milongón core. Tauri commands (in `commands`) stay thin; domain logic
//! lives in the other modules (tracks, milonga, metadata, library, session,
//! playback, display, settings).

pub mod commands;
pub mod display;
pub mod files;
pub mod library;
pub mod metadata;
pub mod milonga;
pub mod monitor_names;
pub mod music_picker;
pub mod playback;
pub mod playlist;
pub mod presets;
pub mod problems;
pub mod recovery;
pub mod session;
pub mod settings;
pub mod system_fonts;
pub mod tracks;
pub mod waveform;

use std::path::PathBuf;

use commands::AppState;
use playback::outputs::DeckEvents;
use tauri::{Emitter, Manager, Runtime};

/// Where the app keeps its files: the system's folders for the app (from
/// its identifier), temporary ones in tests.
pub struct Folders {
    /// The problem log.
    pub logs: PathBuf,
    /// The recovery copies of unsaved changes (in `recovery/`), and the
    /// library (`library.json`).
    pub data: PathBuf,
    /// The settings.
    pub config: PathBuf,
    /// The equalizer presets (the DJ's: in their Documents folder).
    pub presets: PathBuf,
}

impl Folders {
    /// The system's folders for the app: on macOS `~/Library/Logs/<id>`
    /// and `~/Library/Application Support/<id>`; on Windows the app's
    /// folders in AppData. One the system can't name (practically never:
    /// without a home folder) falls back to a temporary folder, so the app
    /// starts all the same; why comes back, for the problem log.
    fn of<R: Runtime>(app: &tauri::App<R>) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let mut or_temporary = |found: tauri::Result<PathBuf>, what: &str| {
            found.unwrap_or_else(|err| {
                problems.push(format!("the {what} folder: {err}"));
                std::env::temp_dir().join("com.djmilongon").join(what)
            })
        };
        let folders = Self {
            logs: or_temporary(app.path().app_log_dir(), "logs"),
            data: or_temporary(app.path().app_data_dir(), "data"),
            config: or_temporary(app.path().app_config_dir(), "config"),
            presets: or_temporary(
                app.path()
                    .document_dir()
                    .map(|dir| dir.join(presets::FOLDER.iter().collect::<PathBuf>())),
                "presets",
            ),
        };
        (folders, problems)
    }
}

/// The app as both the real one and the integration tests run it: its
/// state, startup, commands and windows' events, on any Tauri runtime.
/// `folders`: `None` for the system's. `more_setup`: what only the real app
/// does at startup (its menus).
pub fn app<R: Runtime>(
    builder: tauri::Builder<R>,
    state: AppState,
    events: DeckEvents,
    folders: Option<Folders>,
    more_setup: impl FnOnce(&tauri::AppHandle<R>) -> tauri::Result<()> + Send + 'static,
) -> tauri::Builder<R> {
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        // "Copy File Path" (the library's right-click menu).
        .plugin(tauri_plugin_clipboard_manager::init())
        // Managed before the app starts, for `setup` and every command. Tauri
        // creates the windows, then runs `setup` at once on the main thread,
        // before a page can call anything (its calls arrive on that thread):
        // so every command sees the saved settings (devices, volumes,
        // preferences, tag mapping).
        .manage(state)
        .setup(move |app| {
            let (folders, problems) = match folders {
                Some(folders) => (folders, Vec::new()),
                None => Folders::of(app),
            };
            let state = app.state::<AppState>();
            state.problems().use_dir(folders.logs);
            for problem in problems {
                state.problems().record(
                    "finding the app's folders (a temporary one is used)",
                    problem,
                );
            }
            // The copy of unsaved changes, in the app's own folder: one an
            // earlier run left is offered when the page asks.
            state.recovery().use_dir(folders.data.join("recovery"));
            // Once, after the identifier changed (1.0.1 → 1.1.0): the
            // settings move to the new folder.
            if let Err(err) = settings::adopt_earlier_settings(&folders.config) {
                state
                    .problems()
                    .record("copying the settings from the earlier folder", err);
            }
            state.use_settings(settings::settings_path(&folders.config))?;
            // The library, then its files looked at again (in the background).
            state.library().use_file(folders.data.join("library.json"));
            commands::library_window::use_drag_folder(&state, &folders.data);
            commands::equalizer::use_presets_folder(&state, folders.presets);
            commands::waveform::use_waveforms(app.handle(), &folders.data);
            // The open milonga's tandas are compared with the saved ones.
            state.sync_saved_tandas()?;
            commands::library_check::check_library(app.handle());
            commands::settings::apply_saved_appearance(app.handle());
            commands::run_event_loops(app.handle(), events);
            more_setup(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::app_version,
            commands::settings::problem_log,
            commands::milonga::milonga_view,
            commands::settings::preferences,
            commands::playback::audio_volumes,
            commands::equalizer::equalizer_view,
            commands::equalizer::equalizer_set,
            commands::equalizer::equalizer_window_open,
            commands::equalizer::equalizer_use_on_main,
            commands::equalizer::equalizer_presets,
            commands::equalizer::equalizer_preset_save,
            commands::playback::audio_set_volume,
            commands::settings::preferences_set,
            commands::settings::cortina_folder,
            commands::settings::cortina_folder_choose,
            commands::settings::preset_folder_choose,
            commands::equalizer::preset_folder_usual,
            commands::waveform::waveform,
            commands::settings::tag_mapping,
            commands::settings::tag_mapping_set,
            commands::milonga::milonga_new,
            commands::milonga::milonga_open,
            commands::milonga::milonga_save,
            commands::milonga::recovery_offer,
            commands::milonga::recovery_restore,
            commands::milonga::recovery_discard,
            commands::milonga::recovery_clear,
            commands::milonga::milonga_drop,
            commands::milonga::milonga_edit,
            commands::milonga::milonga_undo,
            commands::milonga::milonga_redo,
            commands::milonga::milonga_write_tags,
            commands::milonga::milonga_repair,
            commands::milonga::repair_folder,
            commands::library::library_view,
            commands::library::library_has,
            commands::library::library_reveal,
            commands::library_send::library_send,
            commands::library_send::milonga_select,
            commands::metadata::track_metadata,
            commands::metadata::track_metadata_write,
            commands::metadata::track_write_cell,
            commands::metadata::track_metadata_custom,
            commands::bpm::library_find_bpm,
            commands::bpm::library_find_bpm_cancel,
            commands::bpm::library_find_bpm_progress,
            commands::import::library_add,
            commands::import::library_add_cancel,
            commands::import::library_add_progress,
            commands::library_check::library_check_cancel,
            commands::library_check::library_check_resume,
            commands::library_check::library_check_first,
            commands::library_check::library_check_progress,
            commands::library::library_choose_music,
            commands::library::library_nested_folders,
            commands::library::library_remove,
            commands::library::library_undo,
            commands::library::library_redo,
            commands::library::library_repair,
            commands::library::library_milonga_files,
            commands::playlist::milonga_export,
            commands::playlist::milonga_import,
            commands::library::library_focus,
            commands::library::library_notes,
            commands::library::library_set_comment,
            commands::library::library_set_rating,
            commands::library::library_filter,
            commands::library::library_filter_set,
            commands::tandas::saved_tandas,
            commands::tandas::tanda_to_library,
            commands::tandas::saved_tanda_remove,
            commands::tandas::milonga_insert_saved,
            commands::library_window::library_window_is_open,
            commands::library_window::library_window_open,
            commands::library_window::library_window_close,
            commands::library_window::saved_tanda_drag_file,
            commands::playback::playback_view,
            commands::playback::playback_play_from,
            commands::playback::playback_transport,
            commands::playback::playback_seek,
            commands::preview::preview_view,
            commands::preview::preview_play,
            commands::preview::preview_control,
            commands::preview::preview_resume,
            commands::playback::audio_devices,
            commands::playback::audio_set_device,
            commands::display::display_view,
            commands::display::display_preview,
            commands::display::system_fonts,
            commands::display::display_setup,
            commands::display::display_open,
            commands::display::display_close,
            commands::display::display_fullscreen,
            commands::display::display_is_fullscreen,
            commands::display::display_leave_fullscreen,
            commands::display::display_look,
        ])
        .on_window_event(|window, event| {
            commands::library_window::window_event(window, event);
            if let tauri::WindowEvent::Destroyed = event {
                let app = window.app_handle();
                if window.label() == commands::DISPLAY_WINDOW {
                    let _ = app.emit_to(commands::MAIN_WINDOW, commands::DISPLAY_OPEN_EVENT, false);
                } else if window.label() == commands::MAIN_WINDOW {
                    // The main window closed: the display, the library's own
                    // window and the equalizers go with it, so the app quits.
                    let [main_eq, preview_eq] = commands::equalizer::EQUALIZER_WINDOWS;
                    for other in [
                        commands::DISPLAY_WINDOW,
                        commands::LIBRARY_WINDOW,
                        main_eq,
                        preview_eq,
                    ] {
                        if let Some(other) = app.get_webview_window(other) {
                            let _ = other.destroy();
                        }
                    }
                }
            }
        })
}

/// The app's configuration, capabilities and pages, built into it (once:
/// the integration tests use it too).
pub fn context<R: Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (state, events) = AppState::new();
    // A crash is recorded in the problem log (once its folder is known, at
    // startup; one before that waits for it, unless the app ends first).
    state.problems().record_crashes();
    let builder = tauri::Builder::default()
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
        }));
    app(builder, state, events, None, commands::install_menu)
        .build(context())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Quitting (⌘Q closes the main window first, which asks about
            // unsaved changes; the Dock's Quit, or logging out, doesn't): a
            // tag write going on (Find BpM's) finishes, and none starts; a
            // change still waiting to be copied is written now, and the
            // library's.
            if let tauri::RunEvent::Exit = event {
                tracks::write::close_writes();
                let state = app.state::<AppState>();
                state.recovery().flush();
                state.library().flush();
            }
        });
}
