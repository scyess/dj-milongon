//! Commands for each output's equalizer (milestone 13): its window (one
//! for Main, one for Preview, each opened by the EQ button by its volume
//! slider), what it's set to, and setting it. Thin wiring: the sound is
//! `playback/eq.rs`, the controllers keep each output's.

use super::*;
use crate::playback::eq::EqState;
use crate::presets::{self, Preset, PresetSaved};

/// Sent when an output's equalizer changes, to the windows that show it
/// (the main window's EQ button, the output's equalizer window) but the
/// one that changed it.
pub const EQUALIZER_EVENT: &str = "equalizer";

/// Sent when an output's sound clips (`DeckEvent::Clipping`: at most four
/// times a second while it goes on), with the output's role, to the main
/// window (its EQ button) and the output's equalizer window (its clip
/// light). Each stays lit a moment after the last.
pub const CLIPPING_EVENT: &str = "clipping";

/// The equalizer windows' labels: one per output.
pub const EQUALIZER_WINDOWS: [&str; 2] = ["equalizer-main", "equalizer-preview"];

/// An output's equalizer window's label.
fn window_label(role: OutputRole) -> &'static str {
    match role {
        OutputRole::Main => EQUALIZER_WINDOWS[0],
        OutputRole::Preview => EQUALIZER_WINDOWS[1],
    }
}

/// Tells the windows an output's sound is clipping. Takes no lock: the
/// deck-event loops call it before the controllers'.
pub fn tell_clipping<R: Runtime>(app: &AppHandle<R>, role: OutputRole) {
    for label in [MAIN_WINDOW, window_label(role)] {
        // A window not open hears nothing: no harm.
        let _ = app.emit_to(label, CLIPPING_EVENT, role);
    }
}

/// What changed: an output's equalizer, now.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EqualizerChanged {
    pub role: OutputRole,
    pub state: EqState,
}

/// An output's equalizer: whether it's on, and its levels.
#[tauri::command]
pub async fn equalizer_view<R: Runtime>(
    app: AppHandle<R>,
    role: OutputRole,
) -> Result<EqState, CommandError> {
    blocking(app, move |state| {
        Ok(match role {
            OutputRole::Main => state.player()?.equalizer(),
            OutputRole::Preview => state.preview()?.equalizer(),
        })
    })
    .await
}

/// Sets an output's equalizer, heard at once (gliding, never a click),
/// its levels kept within range and remembered for the next launch (not
/// whether it's on: it starts off). The page sends one at a time per
/// output (`equalizerStore.ts`): two at once could be saved and told in
/// the other order than they were applied.
#[tauri::command]
pub async fn equalizer_set<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    role: OutputRole,
    eq: EqState,
) -> Result<EqState, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        set(&handle, state, window.label(), role, |_| Ok(eq))
    })
    .await
}

/// "Use settings on Main", in the preview's window: the main output's
/// equalizer takes the preview's levels, balance and mono (not whether
/// it's on: that stays as it was). Returns the main's, now.
#[tauri::command]
pub async fn equalizer_use_on_main<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
) -> Result<EqState, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // Under the player's lock (then the preview's, in the lock order):
        // an On/Off switched meanwhile can't be undone by a stale copy.
        set(&handle, state, window.label(), OutputRole::Main, |main| {
            Ok(EqState {
                on: main.on,
                levels: state.preview()?.equalizer().levels,
            })
        })
    })
    .await
}

/// Sets an output's equalizer to `update` of what it is (worked out under
/// the output's lock, so nothing changes it in between), remembers its
/// levels, and tells the windows showing it but `caller`. Returns it as
/// set (within range).
fn set<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    caller: &str,
    role: OutputRole,
    update: impl FnOnce(EqState) -> Result<EqState, CommandError>,
) -> Result<EqState, CommandError> {
    let now = match role {
        OutputRole::Main => {
            let mut player = state.player()?;
            let eq = update(player.equalizer())?;
            player.set_equalizer(eq);
            player.equalizer()
        }
        OutputRole::Preview => {
            let mut preview = state.preview()?;
            let eq = update(preview.equalizer())?;
            preview.set_equalizer(eq);
            preview.equalizer()
        }
    }; // The output is free again before the disk is touched.
    state.remember(
        &mut *state.settings()?,
        "saving the settings",
        |s| match role {
            OutputRole::Main => s.equalizers.main = now.levels,
            OutputRole::Preview => s.equalizers.preview = now.levels,
        },
    );
    let changed = EqualizerChanged { role, state: now };
    for label in [MAIN_WINDOW, window_label(role)] {
        if label != caller {
            let _ = app.emit_to(label, EQUALIZER_EVENT, changed);
        }
    }
    Ok(now)
}

/// Where the presets are kept unless the DJ chose a folder in Settings
/// (from startup: `lib.rs`).
pub fn use_presets_folder(state: &AppState, folder: PathBuf) {
    // Set once; a second start of the setup (never) keeps the first.
    let _ = state.presets_folder.set(folder);
}

/// The presets' usual folder (`Documents/DJ Milongón/Equalizer`).
fn usual_presets_folder(state: &AppState) -> Result<&PathBuf, CommandError> {
    state
        .presets_folder
        .get()
        .ok_or_else(|| CommandError::Task("the presets' folder isn't known yet".into()))
}

/// The folder chosen in Settings, if any. Takes the settings' lock for a
/// moment.
fn chosen_presets_folder(state: &AppState) -> Result<Option<String>, CommandError> {
    Ok(state.settings()?.get().preferences.preset_folder.clone())
}

/// Where the presets are: the folder chosen in Settings, or the usual one
/// (not made here: see `list_presets`).
pub(super) fn presets_folder(state: &AppState) -> Result<PathBuf, CommandError> {
    let chosen = chosen_presets_folder(state)?;
    Ok(presets::folder(
        chosen.as_deref(),
        usual_presets_folder(state)?,
    ))
}

/// The presets, by name. A file that isn't one is left out, and why
/// recorded (not its name).
fn list_presets(state: &AppState) -> Result<Vec<Preset>, CommandError> {
    let chosen = chosen_presets_folder(state)?;
    let (presets, problems) = presets::list_from(chosen.as_deref(), usual_presets_folder(state)?)
        .map_err(CommandError::Presets)?;
    for problem in problems {
        state
            .problems()
            .record("reading an equalizer preset", problem);
    }
    Ok(presets)
}

/// The equalizer presets in their folder (`Documents/DJ Milongón/
/// Equalizer`, or the one chosen in Settings), by name: read each time, so
/// a file put there in the Finder shows the next time the list is looked at.
#[tauri::command]
pub async fn equalizer_presets<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Preset>, CommandError> {
    blocking(app, list_presets).await
}

/// Where the presets are kept unless the DJ chose a folder, for Settings
/// to show.
#[tauri::command]
pub fn preset_folder_usual<R: Runtime>(app: AppHandle<R>) -> Result<String, CommandError> {
    let state = app.state::<AppState>();
    Ok(usual_presets_folder(&state)?.to_string_lossy().into_owned())
}

/// Save Preset: an output's pre-amp and bands as a `.sde` file, where and
/// as what the DJ says in the system's Save dialog (on the equalizer
/// window, opened in the presets' folder if it's there; it asks before
/// replacing a file). Its name and the presets afterwards, or nothing if
/// the DJ called it off.
#[tauri::command]
pub async fn equalizer_preset_save<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    role: OutputRole,
) -> Result<Option<PresetSaved>, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let folder = presets_folder(state)?;
        // No lock is held while it waits for the DJ. The name starts with
        // the extension, so the dialog's question about replacing a file
        // is about the file written.
        let mut dialog = handle
            .dialog()
            .file()
            .set_title("Save Preset")
            .set_parent(&window)
            .set_file_name(format!("Preset.{}", presets::EXTENSION))
            .add_filter("Equalizer preset", &[presets::EXTENSION]);
        if folder.is_dir() {
            dialog = dialog.set_directory(&folder);
        }
        let chosen = dialog
            .blocking_save_file()
            .and_then(|picked| picked.into_path().ok());
        let Some(path) = chosen else {
            return Ok(None);
        };
        let levels = match role {
            OutputRole::Main => state.player()?.equalizer().levels,
            OutputRole::Preview => state.preview()?.equalizer().levels,
        };
        let name = presets::save(&path, &levels).map_err(CommandError::PresetSave)?;
        let presets = list_presets(state)?;
        Ok(Some(PresetSaved { name, presets }))
    })
    .await
}

/// Opens an output's equalizer window (or brings it forward).
#[tauri::command]
pub async fn equalizer_window_open<R: Runtime>(
    app: AppHandle<R>,
    role: OutputRole,
) -> Result<(), CommandError> {
    let label = window_label(role);
    if let Some(window) = app.get_webview_window(label) {
        return window.set_focus().map_err(window_error);
    }
    // In the DJ's appearance (light, dark or the system's), as the main window.
    let appearance = app
        .state::<AppState>()
        .settings()?
        .get()
        .preferences
        .appearance;
    let title = match role {
        OutputRole::Main => "Main equalizer",
        OutputRole::Preview => "Preview equalizer",
    };
    // The page knows which output it's for by its window's label.
    let built = WebviewWindowBuilder::new(&app, label, WebviewUrl::App("equalizer.html".into()))
        .title(title)
        .theme(state::window_theme(appearance))
        .inner_size(620.0, 480.0)
        .min_inner_size(560.0, 440.0)
        .build();
    match built {
        Ok(_) => Ok(()),
        // Two quick clicks: the other made it meanwhile. Brought forward.
        Err(err) => match app.get_webview_window(label) {
            Some(window) => window.set_focus().map_err(window_error),
            None => Err(window_error(err)),
        },
    }
}
