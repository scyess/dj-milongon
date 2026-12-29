//! Tauri commands: the IPC surface the UI calls through `src/ipc/`.
//!
//! Commands stay thin. They lock state, call into the domain modules, and
//! convert errors to strings the UI can show.

pub mod bpm;
mod bpm_state;
mod check_state;
pub mod display;
pub mod equalizer;
pub mod error;
pub mod import;
mod import_state;
pub mod library;
pub mod library_check;
pub mod library_send;
mod library_state;
pub mod library_window;
pub mod menu;
pub mod metadata;
mod metadata_state;
pub mod milonga;
pub mod playback;
pub mod playlist;
pub mod preview;
mod repair_state;
pub mod settings;
pub mod state;
pub mod tandas;
mod tandas_state;
pub mod waveform;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize, Serializer};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use thiserror::Error;
use ts_rs::TS;

use crate::display::{
    DisplayFeed, DisplaySetup, DisplayView, Screen, look_at, screen_choice, screen_names,
};
use crate::library::store::LibraryStore;
use crate::library::{Learned, Library, LibraryView};
use crate::milonga::look::DisplayLook;
use crate::milonga::model::{DEFAULT_FADE_MS, Milonga};
use crate::playback::deck::{DeckEvent, OutputId};
use crate::playback::device::SystemDevices;
use crate::playback::loader::FileLoader;
use crate::playback::order::PlayPos;
use crate::playback::outputs::{
    AudioDevicesView, DeckEvents, DeviceError, Heard, OutputError, OutputRole, Outputs,
    look_again_after,
};
use crate::playback::player::{PlayState, PlaybackError, PlaybackView, Player};
use crate::playback::preview::{Preview, PreviewView};
use crate::playback::silence::FileSilence;
use crate::problems::{self, ProblemLog};
use crate::recovery::{self, RecoveryCopy};
use crate::session::{
    DropResult, DropTarget, Edit, MilongaView, Session, SessionError, TrackPos, milonga_name,
    read_files,
};
use crate::settings::{Appearance, Preferences, Settings, SettingsStore, Volumes};
use crate::tracks::tags::{TagError, TagMapping};
use crate::tracks::{CortinaFolder, read_cortina_folder, read_dropped};

use error::{CommandError, command_name};

/// A count as the page gets it (a library has fewer than four billion
/// tracks: the largest, if not).
pub(super) fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub use menu::install_menu;
pub use playback::run_event_loops;
pub use state::{AppState, Parts};

/// The event carrying a [`PlaybackView`] whenever the main output changes.
pub const PLAYBACK_EVENT: &str = "playback";

/// The event carrying an `Option<PreviewView>` whenever the preview changes.
pub const PREVIEW_EVENT: &str = "preview";

/// Sent to the main window when an output whose device was disconnected has
/// it back (plugged in again), with the output's role: what said it was
/// disconnected no longer applies.
pub const OUTPUT_BACK_EVENT: &str = "output-back";

/// Sent to the main window with an [`AudioDevicesView`] when an output
/// followed the system default to another device (macOS): its pickers and
/// the warning about a shared device follow.
pub const AUDIO_DEVICES_EVENT: &str = "audio-devices";

/// Sent to the main window when 🎧 or the preview bar's ▶, in either
/// window, asks before a preview the dancers would hear: its closed warning
/// about a shared device shows again.
pub const PREVIEW_ASKED_EVENT: &str = "preview-asked";

/// The event carrying a [`DisplayView`] to the display window when what it shows changes.
pub const DISPLAY_EVENT: &str = "display";

/// The event telling the main window whether the display window is open.
pub const DISPLAY_OPEN_EVENT: &str = "display-open";

/// The event carrying a [`DisplayLook`] to the display window when the milonga's look changes.
pub const DISPLAY_LOOK_EVENT: &str = "display-look";

/// The event asking the main window to show the Settings window.
const OPEN_SETTINGS_EVENT: &str = "open-settings";

/// The event telling the main window a command failed inside the app (it's
/// in the problem log): the page asks the DJ to restart.
const PROBLEM_EVENT: &str = "problem";

/// The event asking the main window to show the About window.
const OPEN_ABOUT_EVENT: &str = "open-about";

/// The main window's label.
pub const MAIN_WINDOW: &str = "main";

/// The display window's label (Tauri's name for a window).
pub const DISPLAY_WINDOW: &str = "display";

/// The library's own window's label (the library popped out of the main
/// window, milestone 11).
pub const LIBRARY_WINDOW: &str = "library";

/// The windows showing the library (the main window, and its own when
/// popped out): what each hears of it.
const PAGES: [&str; 2] = [MAIN_WINDOW, LIBRARY_WINDOW];

/// Runs `work` on a blocking thread pool, so disk work never stalls Tauri's
/// async runtime (which also serves the UI).
async fn blocking<R: Runtime, T, F>(app: AppHandle<R>, work: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, CommandError> + Send + 'static,
{
    let worker = app.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || work(worker.state::<AppState>().inner()))
            .await
            .unwrap_or_else(|err| Err(CommandError::Task(err.to_string())));
    if let Err(err) = &result
        && err.is_internal()
    {
        app.state::<AppState>()
            .problems()
            .record(&command_name::<F>(), err);
        // To the main window, whichever window asked: the DJ is there.
        let _ = app.emit_to(MAIN_WINDOW, PROBLEM_EVENT, ());
    }
    result
}

/// Sends an event to the main window only: the display window needn't (and
/// mustn't) hear about playback.
fn emit<R: Runtime, T: Serialize>(app: &AppHandle<R>, event: &str, payload: &T) {
    // Fails only if the window is gone, e.g. while the app quits. Sent by
    // reference: no copy of the view each time.
    let _ = app.emit_to(MAIN_WINDOW, event, payload);
}

/// Sends an event to the windows showing the library (the main window,
/// and the library's own if open): the library, its saved tandas, the
/// headphones' preview.
fn emit_pages<R: Runtime, T: Serialize>(app: &AppHandle<R>, event: &str, payload: &T) {
    emit_others(app, None, event, payload);
}

/// Sends an event to the windows showing the library but `from` (the
/// window whose change it was, which knows already).
fn emit_others<R: Runtime, T: Serialize>(
    app: &AppHandle<R>,
    from: Option<&str>,
    event: &str,
    payload: &T,
) {
    for page in PAGES.iter().filter(|page| Some(**page) != from) {
        if app.get_webview_window(page).is_some() {
            let _ = app.emit_to(*page, event, payload);
        }
    }
}

fn window_error(err: tauri::Error) -> CommandError {
    CommandError::Window(err.to_string())
}
