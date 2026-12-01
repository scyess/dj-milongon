//! Tauri commands: the IPC surface the UI calls through `src/ipc/`.
//!
//! Commands stay thin. They lock state, call into the domain modules, and
//! convert errors to strings the UI can show.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize, Serializer};
use tauri::{AppHandle, Emitter, Manager};
use thiserror::Error;
use ts_rs::TS;

use crate::milonga::session::{
    DropResult, DropTarget, Edit, MilongaView, Session, SessionError, TrackPos,
};
use crate::playback::deck::DeckEvent;
use crate::playback::loader::FileLoader;
use crate::playback::order::PlayPos;
use crate::playback::output::{self, AudioDevice, Output, OutputError};
use crate::playback::player::{PlayState, PlaybackError, PlaybackView, Player};
use crate::playback::preview::{Preview, PreviewView};
use crate::settings::Settings;
use crate::tracks::read_dropped;
use crate::tracks::tags::TagMapping;

/// The event carrying a [`PlaybackView`] whenever the main output changes.
pub const PLAYBACK_EVENT: &str = "playback";
/// The event carrying an `Option<PreviewView>` whenever the preview changes.
pub const PREVIEW_EVENT: &str = "preview";

/// App-wide state, registered with Tauri in `lib.rs` and looked up by commands.
///
/// Locks are always taken in this order, so two threads can never wait on
/// each other: session, player, preview, audio.
pub struct AppState {
    /// Hard-coded defaults until the settings UI (milestone 7).
    tag_mapping: TagMapping,
    // A Mutex, like a `synchronized` block guarding the field. Unlike Java,
    // the data is *inside* the lock, so it can't be touched without locking.
    session: Mutex<Session>,
    player: Mutex<Player>,
    preview: Mutex<Preview>,
    audio: Mutex<Audio>,
}

/// The open audio devices, and the chosen ones.
struct Audio {
    settings: Settings,
    settings_path: Option<PathBuf>,
    main: Option<Output>,
    preview: Option<Output>,
    /// Where each output's decks send their events (see [`run_event_loops`]).
    main_events: Sender<DeckEvent>,
    preview_events: Sender<DeckEvent>,
}

/// The receiving ends of the decks' events, for [`run_event_loops`].
pub struct DeckEvents {
    main: Receiver<DeckEvent>,
    preview: Receiver<DeckEvent>,
}

impl AppState {
    pub fn new(tag_mapping: TagMapping) -> (Self, DeckEvents) {
        let (main_events, main) = channel();
        let (preview_events, preview) = channel();
        let state = Self {
            tag_mapping,
            session: Mutex::new(Session::new()),
            player: Mutex::new(Player::new(Box::new(FileLoader))),
            preview: Mutex::new(Preview::new(Box::new(FileLoader))),
            audio: Mutex::new(Audio {
                settings: Settings::default(),
                settings_path: None,
                main: None,
                preview: None,
                main_events,
                preview_events,
            }),
        };
        (state, DeckEvents { main, preview })
    }

    /// Reads the saved settings, and keeps them at `path` from now on.
    pub fn use_settings(&self, path: PathBuf) -> Result<(), CommandError> {
        let mut audio = self.audio()?;
        audio.settings = Settings::load(&path);
        audio.settings_path = Some(path);
        Ok(())
    }

    fn session(&self) -> Result<MutexGuard<'_, Session>, CommandError> {
        // The lock is "poisoned" only if a thread panicked while holding it.
        self.session.lock().map_err(|_| CommandError::Poisoned)
    }

    fn player(&self) -> Result<MutexGuard<'_, Player>, CommandError> {
        self.player.lock().map_err(|_| CommandError::Poisoned)
    }

    fn preview(&self) -> Result<MutexGuard<'_, Preview>, CommandError> {
        self.preview.lock().map_err(|_| CommandError::Poisoned)
    }

    fn audio(&self) -> Result<MutexGuard<'_, Audio>, CommandError> {
        self.audio.lock().map_err(|_| CommandError::Poisoned)
    }
}

#[derive(Debug, Error)]
pub enum CommandError {
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Playback(#[from] PlaybackError),
    #[error(transparent)]
    Output(#[from] OutputError),
    #[error("internal error: a lock was poisoned by an earlier crash")]
    Poisoned,
    #[error("internal error: background task failed: {0}")]
    Task(String),
}

/// Tauri sends command errors to the UI as JSON. We send the message string,
/// which the UI shows as-is; `invoke()` rejects its promise with it.
impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// Runs `work` on a blocking thread pool, so disk work never stalls Tauri's
/// async runtime (which also serves the UI).
async fn blocking<T, F>(app: AppHandle, work: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, CommandError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || work(app.state::<AppState>().inner()))
        .await
        .map_err(|err| CommandError::Task(err.to_string()))?
}

/// Returns the app version from Cargo.toml, so the UI can show it.
#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The open milonga.
#[tauri::command]
pub async fn milonga_view(app: AppHandle) -> Result<MilongaView, CommandError> {
    blocking(app, |state| Ok(state.session()?.view())).await
}

/// Replaces the open milonga with an empty one. The UI asks about unsaved changes first.
#[tauri::command]
pub async fn milonga_new(app: AppHandle) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        *session = Session::new();
        milonga_replaced(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}

/// Opens a milonga file. The UI asks about unsaved changes first.
#[tauri::command]
pub async fn milonga_open(app: AppHandle, path: String) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // Read the file and its tracks' tags before locking, so the UI stays
        // responsive and a failed open leaves the current milonga untouched.
        let opened = Session::open(Path::new(&path), &state.tag_mapping)?;
        let mut session = state.session()?;
        *session = opened;
        milonga_replaced(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}

/// Saves the milonga: to `path` if given (Save As), else where it was last saved.
#[tauri::command]
pub async fn milonga_save(
    app: AppHandle,
    path: Option<String>,
) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.save(path.as_deref().map(Path::new))?;
        Ok(session.view())
    })
    .await
}

/// Applies an edit made in the editor (move, remove, override...).
#[tauri::command]
pub async fn milonga_edit(app: AppHandle, edit: Edit) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.apply(edit)?;
        milonga_changed(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}

/// "Write changes back to original file": saves a track's overrides into its audio file's tags.
/// Only ever called from the DJ's explicit action; never as a side effect.
#[tauri::command]
pub async fn milonga_write_tags(app: AppHandle, at: TrackPos) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.write_tags(at, &state.tag_mapping)?;
        Ok(session.view())
    })
    .await
}

/// Adds files and folders dropped from Finder to the milonga.
#[tauri::command]
pub async fn milonga_drop(
    app: AppHandle,
    paths: Vec<String>,
    target: DropTarget,
) -> Result<DropResult, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        // Reading tags is the slow part; do it before taking the lock.
        let dropped = read_dropped(&paths, &state.tag_mapping);
        let mut session = state.session()?;
        let (added, unused) = session.add_tracks(dropped.tracks, target)?;
        milonga_changed(&handle, state, &session)?;
        Ok(DropResult {
            view: session.view(),
            added,
            skipped: dropped.skipped,
            unused,
        })
    })
    .await
}

/// The milonga changed: the player re-checks what's next, and the UI gets
/// positions that match the new layout.
fn milonga_changed(
    app: &AppHandle,
    state: &AppState,
    session: &Session,
) -> Result<(), CommandError> {
    let mut player = state.player()?;
    player.refresh(session.milonga());
    emit(app, PLAYBACK_EVENT, &player.view(session.milonga()));
    Ok(())
}

/// A different milonga replaced the open one: the playing item finishes,
/// then playback stops.
fn milonga_replaced(
    app: &AppHandle,
    state: &AppState,
    session: &Session,
) -> Result<(), CommandError> {
    state.player()?.detach();
    milonga_changed(app, state, session)
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: &T) {
    // Fails only if the window is gone, e.g. while the app quits.
    let _ = app.emit(event, payload.clone());
}

/// Receives the decks' events (position, started, finished) and keeps the
/// controllers and the UI up to date. Runs for the life of the app, on two
/// plain threads that sleep until an event arrives.
pub fn run_event_loops(app: &AppHandle, events: DeckEvents) {
    let main_app = app.clone();
    std::thread::spawn(move || {
        for event in events.main {
            let state = main_app.state::<AppState>();
            let view = (|| -> Result<Option<PlaybackView>, CommandError> {
                let session = state.session()?;
                let mut player = state.player()?;
                let changed = player.on_event(session.milonga(), event);
                Ok(changed.then(|| player.view(session.milonga())))
            })();
            if let Ok(Some(view)) = view {
                emit(&main_app, PLAYBACK_EVENT, &view);
            }
        }
    });

    let preview_app = app.clone();
    std::thread::spawn(move || {
        for event in events.preview {
            let state = preview_app.state::<AppState>();
            if let Ok(mut preview) = state.preview()
                && preview.on_event(event)
            {
                emit(&preview_app, PREVIEW_EVENT, &preview.view());
            }
        }
    });
}

/// Which output a device choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OutputRole {
    Main,
    Preview,
}

/// The output devices, and which one each output uses (`None` = the system default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioDevicesView {
    pub devices: Vec<AudioDevice>,
    pub main: Option<String>,
    pub preview: Option<String>,
}

impl Audio {
    fn devices_view(&self) -> AudioDevicesView {
        AudioDevicesView {
            devices: output::output_devices(),
            main: self.settings.main_device.clone(),
            preview: self.settings.preview_device.clone(),
        }
    }
}

/// Opens the main output on first use.
fn ensure_main_output(state: &AppState, player: &mut Player) -> Result<(), CommandError> {
    if !player.has_deck() {
        let mut audio = state.audio()?;
        let (output, deck) = output::open(
            audio.settings.main_device.as_deref(),
            audio.main_events.clone(),
        )?;
        audio.main = Some(output);
        player.attach(deck);
    }
    Ok(())
}

/// Opens the preview output on first use.
fn ensure_preview_output(state: &AppState, preview: &mut Preview) -> Result<(), CommandError> {
    if !preview.has_deck() {
        let mut audio = state.audio()?;
        let (output, deck) = output::open(
            audio.settings.preview_device.as_deref(),
            audio.preview_events.clone(),
        )?;
        audio.preview = Some(output);
        preview.attach(deck);
    }
    Ok(())
}

/// The main output's state.
#[tauri::command]
pub async fn playback_view(app: AppHandle) -> Result<PlaybackView, CommandError> {
    blocking(app, |state| {
        let session = state.session()?;
        Ok(state.player()?.view(session.milonga()))
    })
    .await
}

/// Plays the milonga from a track or cortina, replacing whatever is playing.
#[tauri::command]
pub async fn playback_play_from(app: AppHandle, at: PlayPos) -> Result<PlaybackView, CommandError> {
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        ensure_main_output(state, &mut player)?;
        player.play_from(session.milonga(), at)?;
        Ok(player.view(session.milonga()))
    })
    .await
}

/// Moves within the playing track or cortina.
#[tauri::command]
pub async fn playback_seek(app: AppHandle, ms: u32) -> Result<PlaybackView, CommandError> {
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        player.seek(ms);
        Ok(player.view(session.milonga()))
    })
    .await
}

/// What the transport buttons do. There is no Stop (the owner's call): Pause
/// keeps the place, so a mis-click never loses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Transport {
    Pause,
    Resume,
    FadeCortina,
}

#[tauri::command]
pub async fn playback_transport(
    app: AppHandle,
    action: Transport,
) -> Result<PlaybackView, CommandError> {
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        match action {
            Transport::Pause => player.pause(),
            Transport::Resume => player.resume(),
            Transport::FadeCortina => player.fade(session.milonga())?,
        }
        Ok(player.view(session.milonga()))
    })
    .await
}

/// The preview output's state.
#[tauri::command]
pub async fn preview_view(app: AppHandle) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, |state| Ok(state.preview()?.view())).await
}

/// Previews a file on the preview output.
#[tauri::command]
pub async fn preview_play(
    app: AppHandle,
    path: String,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, move |state| {
        let mut preview = state.preview()?;
        ensure_preview_output(state, &mut preview)?;
        preview.play(&path)?;
        Ok(preview.view())
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewAction {
    Pause,
    Resume,
    Stop,
    Seek { ms: u32 },
}

#[tauri::command]
pub async fn preview_control(
    app: AppHandle,
    action: PreviewAction,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, move |state| {
        let mut preview = state.preview()?;
        match action {
            PreviewAction::Pause => preview.pause(),
            PreviewAction::Resume => preview.resume(),
            PreviewAction::Stop => preview.stop(),
            PreviewAction::Seek { ms } => preview.seek(ms),
        }
        Ok(preview.view())
    })
    .await
}

/// The output devices and the current choices.
#[tauri::command]
pub async fn audio_devices(app: AppHandle) -> Result<AudioDevicesView, CommandError> {
    blocking(app, |state| Ok(state.audio()?.devices_view())).await
}

/// Chooses an output's device (`None` = the system default) and remembers
/// it. An output that's already open switches right away; the main output
/// not while music plays, since switching would cut it (paused is fine).
#[tauri::command]
pub async fn audio_set_device(
    app: AppHandle,
    role: OutputRole,
    device: Option<String>,
) -> Result<AudioDevicesView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        let mut preview = state.preview()?;
        let mut audio = state.audio()?;
        match role {
            OutputRole::Main => {
                if player.state() == PlayState::Playing {
                    return Err(PlaybackError::Playing.into());
                }
                if audio.main.is_some() {
                    let (output, deck) =
                        output::open(device.as_deref(), audio.main_events.clone())?;
                    player.switch_deck(session.milonga(), deck)?;
                    // Replacing the old output closes its device.
                    audio.main = Some(output);
                }
                audio.settings.main_device = device;
            }
            OutputRole::Preview => {
                if audio.preview.is_some() {
                    let (output, deck) =
                        output::open(device.as_deref(), audio.preview_events.clone())?;
                    audio.preview = Some(output);
                    preview.attach(deck);
                    emit(&handle, PREVIEW_EVENT, &preview.view());
                }
                audio.settings.preview_device = device;
            }
        }
        if let Some(path) = &audio.settings_path {
            // Not worth failing the switch over: the choice just isn't remembered.
            if let Err(err) = audio.settings.save(path) {
                eprintln!("could not save the settings to {}: {err}", path.display());
            }
        }
        emit(&handle, PLAYBACK_EVENT, &player.view(session.milonga()));
        Ok(audio.devices_view())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::EditError;

    #[test]
    fn app_version_matches_cargo_manifest() {
        assert_eq!(app_version(), "0.1.0");
    }

    #[test]
    fn errors_serialize_as_their_message() {
        let err = CommandError::Session(SessionError::Edit(EditError::NoSuchTanda(2)));
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#""there is no tanda 3""#
        );
    }
}
