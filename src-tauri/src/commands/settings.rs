//! Commands for the DJ's settings: preferences, the tag mapping, the
//! cortina and equalizer preset folders, the problem log and the version.

use super::equalizer::{EQUALIZER_WINDOWS, presets_folder};
use super::milonga::milonga_changed;
use super::*;

/// Where the problem log is (`problems.log`), for the DJ to find it;
/// `None` if the app has no folder for it.
#[tauri::command]
pub fn problem_log<R: Runtime>(app: AppHandle<R>) -> Option<String> {
    let path = app.state::<AppState>().problems().path()?;
    Some(path.to_string_lossy().into_owned())
}

/// The app's version, so the UI can show it: from package.json, its one
/// source (tauri.conf.json's `version` points there).
#[tauri::command]
pub fn app_version<R: Runtime>(app: AppHandle<R>) -> String {
    app.package_info().version.to_string()
}

/// The DJ's preferences (the Settings window).
#[tauri::command]
pub async fn preferences<R: Runtime>(app: AppHandle<R>) -> Result<Preferences, CommandError> {
    blocking(app, |state| Ok(state.settings()?.get().preferences.clone())).await
}

/// Sent to the other window showing the library when the preferences
/// changed in one (its columns, the appearance...): the new preferences.
pub const PREFERENCES_EVENT: &str = "preferences";

/// Changes the DJ's preferences, and remembers them for the next launch.
#[tauri::command]
pub async fn preferences_set<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    preferences: Preferences,
) -> Result<Preferences, CommandError> {
    let preferences = preferences.tidy();
    let handle = app.clone();
    // The default fade time only decides a new milonga's (or one opened
    // from a file without its own): the open milonga keeps its own.
    let (kept, before) = blocking(app, move |state| {
        let mut settings = state.settings()?;
        let before = settings.get().preferences.appearance;
        state.remember(&mut settings, "saving the settings", |s| {
            s.preferences = preferences.replacing(&s.preferences)
        });
        Ok((settings.get().preferences.clone(), before))
    })
    .await?;
    // Only for a new appearance (not each width of the side panel), once
    // the settings are free again: on Windows, the window answers from the
    // main thread, which mustn't be waited on with a lock held.
    if kept.appearance != before {
        apply_appearance(&handle, kept.appearance);
    }
    preferences_changed(&handle, window.label(), &kept);
    Ok(kept)
}

/// The preferences changed (by the window `from`): the other window
/// showing the library keeps them too. Each window sends them whole, so
/// neither may hold ones older than the other's: every command that
/// changes them tells it so, through here. The equalizer windows hear of
/// them too, for the appearance (they never change them).
fn preferences_changed<R: Runtime>(app: &AppHandle<R>, from: &str, kept: &Preferences) {
    emit_others(app, Some(from), PREFERENCES_EVENT, kept);
    for label in EQUALIZER_WINDOWS {
        if app.get_webview_window(label).is_some() {
            let _ = app.emit_to(label, PREFERENCES_EVENT, kept);
        }
    }
}

/// At startup: the appearance the DJ chose last time.
pub fn apply_saved_appearance<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let appearance = match state.settings() {
        Ok(settings) => settings.get().preferences.appearance,
        Err(err) => {
            state
                .problems()
                .record("setting the window's appearance", err);
            return;
        }
    };
    apply_appearance(app, appearance);
}

/// Gives the system's parts of the app the DJ's appearance: on macOS the
/// whole app (title bars, menus, dialogs), on Windows each window's title
/// bar and menu. The page sets its own colors from the same choice. Best
/// effort: the page still changes.
pub fn apply_appearance<R: Runtime>(app: &AppHandle<R>, appearance: Appearance) {
    for page in PAGES.into_iter().chain(EQUALIZER_WINDOWS) {
        if let Some(window) = app.get_webview_window(page)
            && let Err(err) = window.set_theme(state::window_theme(appearance))
        {
            app.state::<AppState>()
                .problems()
                .record("setting the window's appearance", err);
        }
    }
}

/// Which tags each track field is read from (the Settings window).
#[tauri::command]
pub async fn tag_mapping<R: Runtime>(app: AppHandle<R>) -> Result<TagMapping, CommandError> {
    blocking(app, |state| state.tag_mapping()).await
}

/// Changes the tag mapping (`None`: back to the defaults), remembers it for
/// the next launch, and reads the open milonga's files again with it. The
/// DJ's overrides stay and still apply on top. Returns the mapping as kept;
/// the UI then asks for the milonga again.
#[tauri::command]
pub async fn tag_mapping_set<R: Runtime>(
    app: AppHandle<R>,
    mapping: Option<TagMapping>,
) -> Result<TagMapping, CommandError> {
    let mapping = mapping.unwrap_or_default().tidy();
    let handle = app.clone();
    blocking(app, move |state| {
        {
            state.remember(&mut *state.settings()?, "saving the settings", |s| {
                s.tag_mapping = mapping.clone()
            });
        }
        // Reading every file is the slow part: done without the lock, so
        // playback and the display carry on meanwhile.
        let asked = state.session()?.files_to_read();
        let read = read_files(asked.paths.iter().map(String::as_str), &mapping);
        let mut session = state.session()?;
        // Files read again meanwhile (a write-back, a drop) keep that newer read.
        session.use_files(&asked, read);
        // The display shows tags too.
        milonga_changed(&handle, state, &session)?;
        drop(session);
        // And the library's: every file read again, in the background.
        super::library::check_library(&handle);
        Ok(mapping)
    })
    .await
}

/// Every tag in a file of the open milonga that the mapping can read, so
/// the Settings window can show where the DJ's files keep things. Only for
/// the milonga's files: the page can't read just any file's tags.
#[tauri::command]
pub async fn track_tags<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<Vec<FoundTag>, CommandError> {
    blocking(app, move |state| {
        if !state.session()?.has_file(&path) {
            return Err(CommandError::NotInMilonga);
        }
        Ok(list_tags(Path::new(&path))?)
    })
    .await
}

/// The audio files in `folder` (the cortina folder the UI shows), with their
/// tags (see `tracks::read_cortina_folder`). The UI names the folder rather
/// than Rust reading its own setting: right after the DJ chooses another
/// one, the UI shows it before Rust has saved it, and the list must match.
#[tauri::command]
pub async fn cortina_folder<R: Runtime>(
    app: AppHandle<R>,
    folder: Option<String>,
) -> Result<CortinaFolder, CommandError> {
    blocking(app, move |state| {
        Ok(read_cortina_folder(
            folder.as_deref(),
            &state.tag_mapping()?,
        ))
    })
    .await
}

/// Asks for the cortina folder with the system's folder dialog, and saves
/// the choice; returns the preferences as kept. Rust shows the dialog
/// (not the page): the page's dialog would also open the asset protocol to
/// everything under the chosen folder, and the windows may load only the
/// files Rust allows one by one. Cancelled: nothing changes.
#[tauri::command]
pub async fn cortina_folder_choose<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
) -> Result<Preferences, CommandError> {
    choose_folder(
        app,
        window,
        "Choose the cortina folder",
        |state| {
            let current = state.settings()?.get().preferences.cortina_folder.clone();
            Ok(current.map(PathBuf::from))
        },
        |preferences, folder| preferences.with_cortina_folder(folder),
    )
    .await
}

/// Asks for the equalizer presets' folder with the system's folder dialog
/// (opened in the one used now), and saves the choice; returns the
/// preferences as kept. Cancelled: nothing changes. ("Use default" is a
/// change of the preferences: `preset_folder` none.)
#[tauri::command]
pub async fn preset_folder_choose<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
) -> Result<Preferences, CommandError> {
    choose_folder(
        app,
        window,
        "Choose the equalizer preset folder",
        |state| presets_folder(state).map(Some),
        |preferences, folder| preferences.with_preset_folder(folder),
    )
    .await
}

/// A folder for a preference, chosen with the system's folder dialog
/// (titled `title`, on the Settings window, opened in `current`'s folder
/// if it's there), kept with `keep`; the preferences as kept, told to the
/// other windows.
async fn choose_folder<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    title: &'static str,
    current: impl FnOnce(&AppState) -> Result<Option<PathBuf>, CommandError> + Send + 'static,
    keep: impl FnOnce(&Preferences, String) -> Preferences + Send + 'static,
) -> Result<Preferences, CommandError> {
    let handle = app.clone();
    let told = app.clone();
    let parent = window.clone();
    let kept = blocking(app, move |state| {
        // No lock is held while the dialog waits for the DJ.
        let current = current(state)?;
        let mut dialog = handle.dialog().file().set_title(title).set_parent(&parent);
        if let Some(folder) = current.filter(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        let chosen = dialog
            .blocking_pick_folder()
            .and_then(|picked| picked.as_path().and_then(Path::to_str).map(str::to_owned));
        let mut settings = state.settings()?;
        if let Some(folder) = chosen {
            state.remember(&mut settings, "saving the settings", |s| {
                s.preferences = keep(&s.preferences, folder)
            });
        }
        Ok(settings.get().preferences.clone())
    })
    .await?;
    preferences_changed(&told, window.label(), &kept);
    Ok(kept)
}
