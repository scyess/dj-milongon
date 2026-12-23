//! The library's own window (milestone 11): the library popped out of the
//! main window, to sit on another screen, say. Closing it puts the library
//! back in the main window. Its tracks and saved tandas are dragged into
//! the milonga as files, by a real system drag (`tauri-plugin-drag`), which
//! the main window takes as a drop from Finder: a saved tanda as a small
//! file naming it (`library::saved::drag_text`). Thin wiring.

use super::*;
use crate::library::saved::{drag_file_name, drag_text, plain_id};

/// Sent to the main window when the library's own window opens or closes
/// (`true`: open): the main window hides its library, or shows it again.
pub const LIBRARY_WINDOW_EVENT: &str = "library-window";

/// Sent to the main window when a change made in the library's own window
/// changed the milonga too (tracks removed from both, or put back): it
/// asks for the milonga again.
pub const MILONGA_CHANGED_EVENT: &str = "milonga-changed";

/// Whether the library's own window is open.
#[tauri::command]
pub fn library_window_is_open<R: Runtime>(app: AppHandle<R>) -> bool {
    app.get_webview_window(LIBRARY_WINDOW).is_some()
}

/// Pops the library out into its own window (or brings it forward).
#[tauri::command]
pub async fn library_window_open<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    // Windows are made on the main thread; an async command isn't on it.
    if let Some(window) = app.get_webview_window(LIBRARY_WINDOW) {
        return window.set_focus().map_err(window_error);
    }
    // In the DJ's appearance (light, dark or the system's), as the main window.
    let appearance = app
        .state::<AppState>()
        .settings()?
        .get()
        .preferences
        .appearance;
    WebviewWindowBuilder::new(&app, LIBRARY_WINDOW, WebviewUrl::App("library.html".into()))
        .title("DJ Milongón library")
        .theme(state::window_theme(appearance))
        .inner_size(760.0, 820.0)
        .min_inner_size(360.0, 300.0)
        .build()
        .map_err(window_error)?;
    let _ = app.emit_to(MAIN_WINDOW, LIBRARY_WINDOW_EVENT, true);
    Ok(())
}

/// Puts the library back in the main window: its own window closes.
#[tauri::command]
pub fn library_window_close<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    match app.get_webview_window(LIBRARY_WINDOW) {
        // Destroyed, the main window hears of it (`window_event`).
        Some(window) => window.destroy().map_err(window_error),
        None => Ok(()),
    }
}

/// The folder of saved tandas' drag files, in the app's data folder:
/// emptied at each start (a drag's file is needed only while it's dropped).
const DRAG_FOLDER: &str = "dragged tandas";

/// At startup: where saved tandas dragged out of the library's own window
/// are written (`data`, the app's data folder), emptied of an earlier run's.
pub fn use_drag_folder(state: &AppState, data: &Path) {
    let folder = data.join(DRAG_FOLDER);
    if let Err(err) = std::fs::remove_dir_all(&folder)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        state.problems().record("clearing the dragged tandas", err);
    }
    let _ = state.drag_folder.set(folder);
}

/// A saved tanda dragged out of the library's own window: the small file
/// naming it, written now (before the drag starts), in a folder of its own
/// (two of the same name never share a file).
#[tauri::command]
pub async fn saved_tanda_drag_file<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<PathBuf, CommandError> {
    blocking(app, move |state| {
        let saved = state.saved_tanda(&id)?;
        // An id from a hand-edited file could name another folder.
        if !plain_id(&id) {
            return Err(CommandError::NoSavedTanda);
        }
        let folder = state.drag_folder.get().ok_or(CommandError::NoDragFolder)?;
        let name = saved.name().unwrap_or(crate::session::UNNAMED_SAVED);
        let dir = folder.join(&id);
        let path = dir.join(drag_file_name(name));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, drag_text(&id)))
            .map_err(CommandError::DragFile)?;
        Ok(path)
    })
    .await
}

/// What the app does as the library's own window comes and goes, and
/// gains or loses the keyboard (`lib.rs` calls it for every window's
/// events): the main window shows its library again once it's closed, and
/// Edit → Undo and Redo are the library's while it has the keyboard.
pub fn window_event<R: Runtime>(window: &tauri::Window<R>, event: &tauri::WindowEvent) {
    if window.label() != LIBRARY_WINDOW {
        return;
    }
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let focused = match event {
        tauri::WindowEvent::Focused(focused) => *focused,
        tauri::WindowEvent::Destroyed => {
            let _ = app.emit_to(MAIN_WINDOW, LIBRARY_WINDOW_EVENT, false);
            false
        }
        _ => return,
    };
    if state.set_library_window_focused(focused) {
        // Not on the main thread (this is): the session's lock could wait
        // there on a save, and freeze both windows.
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<AppState>();
            match state.session() {
                Ok(session) => menu::show_undo_redo(&app, state.undo_labels(&session)),
                Err(err) => state
                    .problems()
                    .record("showing the library's undo in the Edit menu", err),
            }
        });
    }
}

/// Tells the main window the milonga changed, if the change came from the
/// library's own window (`from`): the main window asked for it itself
/// otherwise.
pub(super) fn tell_main<R: Runtime>(app: &AppHandle<R>, from: &str) {
    if from != MAIN_WINDOW {
        let _ = app.emit_to(MAIN_WINDOW, MILONGA_CHANGED_EVENT, ());
    }
}
