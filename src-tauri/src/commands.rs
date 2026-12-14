//! Tauri commands: the IPC surface the UI calls through `src/ipc/`.
//!
//! Commands stay thin. They lock state, call into the domain modules, and
//! convert errors to strings the UI can show.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize, Serializer};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use thiserror::Error;
use ts_rs::TS;

use crate::display::{DisplayFeed, DisplaySetup, DisplayView, Screen, screen_choice, screen_names};
use crate::milonga::look::DisplayLook;
use crate::milonga::model::{DEFAULT_FADE_MS, Milonga};
use crate::playback::device::SystemDevices;
use crate::playback::loader::FileLoader;
use crate::playback::order::PlayPos;
use crate::playback::outputs::{
    AudioDevicesView, DeckEvents, DeviceError, OutputError, OutputRole, Outputs,
};
use crate::playback::player::{PlaybackError, PlaybackView, Player};
use crate::playback::preview::{Preview, PreviewView};
use crate::playback::silence::FileSilence;
use crate::problems::{self, ProblemLog};
use crate::recovery::{self, RecoveryCopy};
use crate::session::{
    DropResult, DropTarget, Edit, MilongaView, Session, SessionError, TrackPos, milonga_name,
    read_files,
};
use crate::settings::{Preferences, SettingsStore, Volumes};
use crate::tracks::tags::{FoundTag, TagError, TagMapping, list_tags};
use crate::tracks::{CortinaFolder, read_cortina_folder, read_dropped};

/// The event carrying a [`PlaybackView`] whenever the main output changes.
pub const PLAYBACK_EVENT: &str = "playback";
/// The event carrying an `Option<PreviewView>` whenever the preview changes.
pub const PREVIEW_EVENT: &str = "preview";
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

/// App-wide state, registered with Tauri in `lib.rs` and looked up by commands.
///
/// Locks are always taken in this order, so two threads can never wait on
/// each other: session, player, preview, outputs, settings, display.
pub struct AppState {
    // A Mutex, like a `synchronized` block guarding the field. Unlike Java,
    // the data is *inside* the lock, so it can't be touched without locking.
    session: Mutex<Session>,
    player: Mutex<Player>,
    preview: Mutex<Preview>,
    outputs: Mutex<Outputs>,
    settings: Mutex<SettingsStore>,
    display: Mutex<DisplayFeed>,
    /// The app's record of what went wrong (`problems.log`).
    problems: ProblemLog,
    /// The copy of unsaved changes, for after a crash (Vibe Check REL-02).
    recovery: RecoveryCopy,
    /// An event from the main deck couldn't be handled: playback views say
    /// so from then on (`PlaybackView::behind`). Not a lock: it's read
    /// while others are held, and set when a lock itself failed.
    behind: AtomicBool,
    /// Development builds only, for checking the problem log by hand:
    /// `DJ_MILONGON_TEST_PROBLEM=1 npm run tauri dev` makes every event
    /// from the main deck fail after it's handled (the music plays on, the
    /// display follows), so the log records it and the player bar says the
    /// app fell behind.
    #[cfg(debug_assertions)]
    test_problem: bool,
}

impl AppState {
    /// The app's state, with real files and devices. The decks' events
    /// come back separately, for [`run_event_loops`].
    pub fn new() -> (Self, DeckEvents) {
        let (outputs, events) = Outputs::new(Box::new(SystemDevices));
        let problems = ProblemLog::start();
        let recovery = RecoveryCopy::start(problems.clone(), recovery::QUIET, recovery::MAX_WAIT);
        let state = Self {
            // A placeholder: `use_settings` replaces it with one that has
            // the DJ's default fade time, before the window can ask for it.
            session: Mutex::new(Session::with_fade_ms(DEFAULT_FADE_MS)),
            player: Mutex::new(Player::new(Box::new(FileLoader), Box::new(FileSilence))),
            preview: Mutex::new(Preview::new(Box::new(FileLoader))),
            outputs: Mutex::new(outputs),
            settings: Mutex::new(SettingsStore::default()),
            display: Mutex::new(DisplayFeed::default()),
            problems,
            recovery,
            behind: AtomicBool::new(false),
            #[cfg(debug_assertions)]
            test_problem: std::env::var_os("DJ_MILONGON_TEST_PROBLEM").is_some(),
        };
        (state, events)
    }

    /// Reads the saved settings, keeps them at `path` from now on, and
    /// applies them: devices, volumes, and a fresh milonga with the default
    /// fade time. Startup only (from `setup`): later, it would throw away
    /// the open milonga.
    pub fn use_settings(&self, path: PathBuf) -> Result<(), CommandError> {
        // In the lock order: session, player, preview, outputs, settings.
        let mut session = self.session()?;
        let mut player = self.player()?;
        let mut preview = self.preview()?;
        let mut outputs = self.outputs()?;
        let mut settings = self.settings()?;
        *settings = SettingsStore::open(path);
        if let Some(problem) = settings.read_problem() {
            self.problems.record(
                "reading the settings",
                format!("{problem}; the defaults are used instead"),
            );
        }
        let saved = settings.get();
        outputs.choose(saved.main_device.clone(), saved.preview_device.clone());
        player.set_volume(saved.volumes.main);
        // The milonga the app starts with is new: it gets the default fade
        // time. (Setup runs before the window can ask for anything.)
        *session = Session::with_fade_ms(saved.preferences.default_fade_ms);
        preview.set_volume(saved.volumes.preview);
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

    fn outputs(&self) -> Result<MutexGuard<'_, Outputs>, CommandError> {
        self.outputs.lock().map_err(|_| CommandError::Poisoned)
    }

    fn settings(&self) -> Result<MutexGuard<'_, SettingsStore>, CommandError> {
        self.settings.lock().map_err(|_| CommandError::Poisoned)
    }

    fn display(&self) -> Result<MutexGuard<'_, DisplayFeed>, CommandError> {
        self.display.lock().map_err(|_| CommandError::Poisoned)
    }

    /// The app's record of what went wrong.
    pub fn problems(&self) -> &ProblemLog {
        &self.problems
    }

    /// The copy of unsaved changes, for after a crash.
    pub fn recovery(&self) -> &RecoveryCopy {
        &self.recovery
    }

    /// The player's view, saying whether the app fell behind playback.
    fn playback_view(&self, player: &Player, milonga: &Milonga) -> PlaybackView {
        player.view(milonga, self.behind.load(Ordering::Relaxed))
    }

    /// The DJ's tag mapping, as it is now (a copy: the settings aren't
    /// held while files are read).
    fn tag_mapping(&self) -> Result<TagMapping, CommandError> {
        Ok(self.settings()?.get().tag_mapping.clone())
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
    #[error(transparent)]
    Device(#[from] DeviceError),
    #[error(transparent)]
    Tags(#[from] TagError),
    #[error("that file isn't in the open milonga")]
    NotInMilonga,
    #[error("there are no unsaved changes to restore")]
    NoRecovery,
    #[error("display window: {0}")]
    Window(String),
    #[error("internal error: a lock was poisoned by an earlier crash")]
    Poisoned,
    #[error("internal error: background task failed: {0}")]
    Task(String),
}

impl CommandError {
    /// A failure of the app itself, not of what the DJ asked for: it's
    /// recorded in the problem log, and the DJ is told where that is.
    fn is_internal(&self) -> bool {
        matches!(self, Self::Poisoned | Self::Task(_))
    }
}

/// Tauri sends command errors to the UI as JSON. We send the message string,
/// which the UI shows as-is; `invoke()` rejects its promise with it. An
/// internal error also says where its details are.
impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_internal() {
            serializer.serialize_str(&format!(
                "{self}. Restarting the app should help; Settings → Problem log says where the details are."
            ))
        } else {
            serializer.serialize_str(&self.to_string())
        }
    }
}

/// Runs `work` on a blocking thread pool, so disk work never stalls Tauri's
/// async runtime (which also serves the UI).
async fn blocking<T, F>(app: AppHandle, work: F) -> Result<T, CommandError>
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
            .record(command_name::<F>(), err);
        // To the main window, whichever window asked: the DJ is there.
        let _ = app.emit_to(MAIN_WINDOW, PROBLEM_EVENT, ());
    }
    result
}

/// The command a `blocking` closure belongs to, from its type's name:
/// "dj_milongon::commands::milonga_open::{{closure}}::{{closure}}" →
/// "milonga_open".
fn command_name<F>() -> &'static str {
    std::any::type_name::<F>()
        .split("::")
        .take_while(|part| !part.starts_with('{'))
        .last()
        .unwrap_or("a command")
}

/// Where the problem log is (`problems.log`), for the DJ to find it;
/// `None` if the app has no folder for it.
#[tauri::command]
pub fn problem_log(app: AppHandle) -> Option<String> {
    let path = app.state::<AppState>().problems().path()?;
    Some(path.to_string_lossy().into_owned())
}

/// The app's version, so the UI can show it: from package.json, its one
/// source (tauri.conf.json's `version` points there).
#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// The open milonga.
#[tauri::command]
pub async fn milonga_view(app: AppHandle) -> Result<MilongaView, CommandError> {
    blocking(app, |state| Ok(state.session()?.view())).await
}

/// What New or Open did.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Replaced {
    /// The other milonga is open. (Boxed: a `MilongaView` is large, and an
    /// enum is as big as its largest variant.)
    Done { view: Box<MilongaView> },
    /// Nothing changed: the milonga is playing and the DJ hasn't agreed to
    /// stop it. The UI asks, then calls again with `stop`.
    Playing,
}

/// Replaces the open milonga with an empty one. The UI asks about unsaved
/// changes first, and whether to stop the music (`stop`: see [`replace_milonga`]).
#[tauri::command]
pub async fn milonga_new(app: AppHandle, stop: bool) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // The new milonga's fade time is the app's default now.
        let fade_ms = state.settings()?.get().preferences.default_fade_ms;
        let new = Session::with_fade_ms(fade_ms);
        // No files, so no tags read: it can't come back `None`.
        replace_milonga(&handle, state, new, stop, None)
            .map(|replaced| replaced.unwrap_or(Replaced::Playing))
    })
    .await
}

/// Opens a milonga file. The UI asks about unsaved changes first, and
/// whether to stop the music (`stop`: see [`replace_milonga`]).
#[tauri::command]
pub async fn milonga_open(
    app: AppHandle,
    path: String,
    stop: bool,
) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // Read the file and its tracks' tags before locking, so the UI stays
        // responsive and a failed open leaves the current milonga (and the
        // music) untouched.
        let fade_ms = state.settings()?.get().preferences.default_fade_ms;
        loop {
            let mapping = state.tag_mapping()?;
            let opened = Session::open(Path::new(&path), &mapping, fade_ms)?;
            // None: the tag mapping changed while the files were read.
            if let Some(replaced) = replace_milonga(&handle, state, opened, stop, Some(&mapping))? {
                return Ok(replaced);
            }
        }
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
        if let Some(err) = session
            .save(path.as_deref().map(Path::new))?
            .previous_not_kept
        {
            state
                .problems()
                .record("keeping the milonga's previous version", err);
        }
        // Saved: no unsaved changes to keep.
        state.recovery.changed(session.unsaved());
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
    let handle = app.clone();
    blocking(app, move |state| {
        // In the lock order: the mapping (settings) is copied after the session.
        let mut session = state.session()?;
        session.write_tags(at, &state.tag_mapping()?)?;
        // What the file now says can differ from the edit (a field cleared
        // may come from a later tag), and the display shows it too.
        milonga_changed(&handle, state, &session)?;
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
        let mapping = state.tag_mapping()?;
        let mut dropped = read_dropped(&paths, &mapping);
        let mut session = state.session()?;
        // The DJ changed the tag mapping meanwhile, and its re-read may
        // already be done: read them again with it (rare, so under the lock).
        let now = state.tag_mapping()?;
        if now != mapping {
            dropped = read_dropped(&paths, &now);
        }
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
    // Unsaved changes are kept for after a crash (written later, off the lock).
    state.recovery.changed(session.unsaved());
    let mut player = state.player()?;
    player.refresh(session.milonga());
    let view = state.playback_view(&player, session.milonga());
    emit(app, PLAYBACK_EVENT, &view);
    follow_display(app, state, session, &view, true)
}

/// Moves the display along with playback. Building the milonga view is
/// skipped while the same item plays, unless the milonga itself changed.
fn follow_display(
    app: &AppHandle,
    state: &AppState,
    session: &Session,
    playback: &PlaybackView,
    milonga_changed: bool,
) -> Result<(), CommandError> {
    let mut feed = state.display()?;
    if (milonga_changed || feed.moves(playback))
        && let Some(view) = feed.update(&session.view(), playback)
    {
        let _ = app.emit_to(DISPLAY_WINDOW, DISPLAY_EVENT, view);
    }
    if milonga_changed && let Some(look) = feed.update_look(session.milonga().display()) {
        allow_image(app, &look);
        let _ = app.emit_to(DISPLAY_WINDOW, DISPLAY_LOOK_EVENT, look);
    }
    Ok(())
}

/// Puts `milonga` in place of the open one, unless the music plays and the
/// DJ hasn't agreed to stop it (`stop`): Rust decides, since the UI's idea
/// of "playing" can be a moment behind. Anything else that plays (or is
/// paused) stops; with `stop`, the display window closes too.
///
/// `read_with` is the tag mapping `milonga`'s files were read with. `None`
/// back (nothing changed) if the DJ has changed the mapping since: the
/// caller reads them again. (Checked under the session's lock, so a change
/// saved later re-reads this milonga's files.)
fn replace_milonga(
    app: &AppHandle,
    state: &AppState,
    milonga: Session,
    stop: bool,
    read_with: Option<&TagMapping>,
) -> Result<Option<Replaced>, CommandError> {
    let view = {
        let mut session = state.session()?;
        // Settings is only looked at, and let go before the player is locked.
        if let Some(mapping) = read_with
            && *mapping != state.tag_mapping()?
        {
            return Ok(None);
        }
        if !state.player()?.replaced(stop) {
            return Ok(Some(Replaced::Playing));
        }
        *session = milonga;
        milonga_changed(app, state, &session)?;
        session.view()
    };
    if stop {
        close_display(app);
    }
    Ok(Some(Replaced::Done {
        view: Box::new(view),
    }))
}

/// Unsaved changes an earlier run left (it ended without saving them: a
/// crash, a forced quit), offered back at startup.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecoveryOffer {
    /// The milonga's name, as the window shows it.
    pub name: String,
}

/// What the last run left unsaved, if anything (see `recovery.rs`).
#[tauri::command]
pub async fn recovery_offer(app: AppHandle) -> Result<Option<RecoveryOffer>, CommandError> {
    blocking(app, |state| {
        Ok(state.recovery().offer().map(|snapshot| {
            // Named as it will be once restored: without its file if that's gone.
            let path = snapshot.path.filter(|path| path.is_file());
            RecoveryOffer {
                name: milonga_name(&snapshot.milonga, path.as_deref()),
            }
        }))
    })
    .await
}

/// Opens the unsaved changes the last run left, as unsaved changes to the
/// milonga they belong to (see `Session::recovered`); the DJ agreed
/// (`recovery_offer`). `stop` as for Open. The copy offered goes only once
/// they're open.
#[tauri::command]
pub async fn recovery_restore(app: AppHandle, stop: bool) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        loop {
            let mapping = state.tag_mapping()?;
            let snapshot = state.recovery().offer().ok_or(CommandError::NoRecovery)?;
            let session = Session::recovered(snapshot.milonga, snapshot.path, &mapping);
            // None: the tag mapping changed while the files were read.
            match replace_milonga(&handle, state, session, stop, Some(&mapping))? {
                Some(Replaced::Playing) => return Ok(Replaced::Playing),
                Some(done) => {
                    state.recovery().discard_offer();
                    return Ok(done);
                }
                None => {}
            }
        }
    })
    .await
}

/// Removes the unsaved changes the last run left: the DJ discarded them.
#[tauri::command]
pub async fn recovery_discard(app: AppHandle) -> Result<(), CommandError> {
    blocking(app, |state| {
        state.recovery().discard_offer();
        Ok(())
    })
    .await
}

/// Removes this run's copy of unsaved changes: the window is closing, and
/// the DJ discarded them (or there were none).
#[tauri::command]
pub async fn recovery_clear(app: AppHandle) -> Result<(), CommandError> {
    blocking(app, |state| {
        state.recovery().clear_now();
        Ok(())
    })
    .await
}

/// Closes the display window if it's open. Best effort: the milonga has
/// already changed, so a failure here mustn't fail the command.
fn close_display(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(DISPLAY_WINDOW)
        && let Err(err) = window.destroy()
    {
        app.state::<AppState>()
            .problems()
            .record("closing the display", err);
    }
}

/// Sends an event to the main window only: the display window needn't (and
/// mustn't) hear about playback.
fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: &T) {
    // Fails only if the window is gone, e.g. while the app quits.
    let _ = app.emit_to(MAIN_WINDOW, event, payload.clone());
}

/// Receives the decks' events (position, started, finished) and keeps the
/// controllers and the UI up to date. Runs for the life of the app, on two
/// plain threads that sleep until an event arrives. An event that can't be
/// handled is recorded in the problem log; for the main deck, the DJ is
/// also told playback may no longer be followed (`PlaybackView::behind`).
pub fn run_event_loops(app: &AppHandle, events: DeckEvents) {
    let main_app = app.clone();
    std::thread::spawn(move || {
        let state = main_app.state::<AppState>();
        problems::follow(
            events.main,
            "playback events",
            state.problems(),
            |event| {
                let session = state.session()?;
                let mut player = state.player()?;
                if player.on_event(session.milonga(), event) {
                    let view = state.playback_view(&player, session.milonga());
                    emit(&main_app, PLAYBACK_EVENT, &view);
                    follow_display(&main_app, state.inner(), &session, &view, false)?;
                }
                #[cfg(debug_assertions)]
                if state.test_problem {
                    return Err(CommandError::Task(
                        "DJ_MILONGON_TEST_PROBLEM: this event failed on purpose".into(),
                    ));
                }
                Ok::<_, CommandError>(())
            },
            || fell_behind(&main_app, state.inner()),
        );
    });

    let preview_app = app.clone();
    std::thread::spawn(move || {
        let state = preview_app.state::<AppState>();
        problems::follow(
            events.preview,
            "preview events",
            state.problems(),
            |event| {
                let mut preview = state.preview()?;
                if preview.on_event(event) {
                    emit(&preview_app, PREVIEW_EVENT, &preview.view());
                }
                Ok::<_, CommandError>(())
            },
            || {},
        );
    });
}

/// The app couldn't handle an event from the main deck: from now on its
/// playback views say so, starting with one sent now (if the locks allow).
fn fell_behind(app: &AppHandle, state: &AppState) {
    state.behind.store(true, Ordering::Relaxed);
    if let Ok(session) = state.session()
        && let Ok(player) = state.player()
    {
        emit(
            app,
            PLAYBACK_EVENT,
            &state.playback_view(&player, session.milonga()),
        );
    }
}

/// The main output's state.
#[tauri::command]
pub async fn playback_view(app: AppHandle) -> Result<PlaybackView, CommandError> {
    blocking(app, |state| {
        let session = state.session()?;
        Ok(state.playback_view(&*state.player()?, session.milonga()))
    })
    .await
}

/// Plays the milonga from a track or cortina, replacing whatever is playing.
#[tauri::command]
pub async fn playback_play_from(app: AppHandle, at: PlayPos) -> Result<PlaybackView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        state.outputs()?.ensure_main(&mut player)?;
        player.play_from(session.milonga(), at)?;
        let view = state.playback_view(&player, session.milonga());
        follow_display(&handle, state, &session, &view, false)?;
        Ok(view)
    })
    .await
}

/// Each output's volume (0 to 100).
#[tauri::command]
pub async fn audio_volumes(app: AppHandle) -> Result<Volumes, CommandError> {
    blocking(app, |state| {
        let player = state.player()?;
        let preview = state.preview()?;
        Ok(Volumes {
            main: player.volume(),
            preview: preview.volume(),
        })
    })
    .await
}

/// Sets an output's volume (0 to 100; more counts as 100), at once, and
/// remembers it for the next launch.
#[tauri::command]
pub async fn audio_set_volume(
    app: AppHandle,
    role: OutputRole,
    volume: u8,
) -> Result<Volumes, CommandError> {
    blocking(app, move |state| {
        let volumes = {
            let mut player = state.player()?;
            let mut preview = state.preview()?;
            match role {
                OutputRole::Main => player.set_volume(volume),
                OutputRole::Preview => preview.set_volume(volume),
            }
            Volumes {
                main: player.volume(),
                preview: preview.volume(),
            }
        }; // The player and preview are free again before the disk is touched.
        // Not worth failing over: the volume just isn't remembered.
        if let Err(err) = state.settings()?.update(|s| s.volumes = volumes) {
            state.problems().record("saving the settings", err);
        }
        Ok(volumes)
    })
    .await
}

/// The DJ's preferences (the Settings window).
#[tauri::command]
pub async fn preferences(app: AppHandle) -> Result<Preferences, CommandError> {
    blocking(app, |state| Ok(state.settings()?.get().preferences.clone())).await
}

/// Changes the DJ's preferences, and remembers them for the next launch.
#[tauri::command]
pub async fn preferences_set(
    app: AppHandle,
    preferences: Preferences,
) -> Result<Preferences, CommandError> {
    let preferences = preferences.tidy();
    // The default fade time only decides a new milonga's (or one opened
    // from a file without its own): the open milonga keeps its own.
    blocking(app, move |state| {
        let mut settings = state.settings()?;
        // Not worth failing over: the change holds until the app quits.
        if let Err(err) = settings.update(|s| s.preferences = preferences) {
            state.problems().record("saving the settings", err);
        }
        Ok(settings.get().preferences.clone())
    })
    .await
}

/// Which tags each track field is read from (the Settings window).
#[tauri::command]
pub async fn tag_mapping(app: AppHandle) -> Result<TagMapping, CommandError> {
    blocking(app, |state| state.tag_mapping()).await
}

/// Changes the tag mapping (`None`: back to the defaults), remembers it for
/// the next launch, and reads the open milonga's files again with it. The
/// DJ's overrides stay and still apply on top. Returns the mapping as kept;
/// the UI then asks for the milonga again.
#[tauri::command]
pub async fn tag_mapping_set(
    app: AppHandle,
    mapping: Option<TagMapping>,
) -> Result<TagMapping, CommandError> {
    let mapping = mapping.unwrap_or_default().tidy();
    let handle = app.clone();
    blocking(app, move |state| {
        {
            let mut settings = state.settings()?;
            // Not worth failing over: the change holds until the app quits.
            if let Err(err) = settings.update(|s| s.tag_mapping = mapping.clone()) {
                state.problems().record("saving the settings", err);
            }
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
        Ok(mapping)
    })
    .await
}

/// Every tag in a file of the open milonga that the mapping can read, so
/// the Settings window can show where the DJ's files keep things. Only for
/// the milonga's files: the page can't read just any file's tags.
#[tauri::command]
pub async fn track_tags(app: AppHandle, path: String) -> Result<Vec<FoundTag>, CommandError> {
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
pub async fn cortina_folder(
    app: AppHandle,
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
pub async fn cortina_folder_choose(app: AppHandle) -> Result<Preferences, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // No lock is held while the dialog waits for the DJ.
        let current = state.settings()?.get().preferences.cortina_folder.clone();
        let mut dialog = handle
            .dialog()
            .file()
            .set_title("Choose the cortina folder");
        if let Some(folder) = &current {
            dialog = dialog.set_directory(folder);
        }
        let chosen = dialog
            .blocking_pick_folder()
            .and_then(|picked| picked.as_path().and_then(Path::to_str).map(str::to_owned));
        let mut settings = state.settings()?;
        if let Some(folder) = chosen {
            // Not worth failing over: the change holds until the app quits.
            if let Err(err) = settings.update(|s| s.preferences.cortina_folder = Some(folder)) {
                state.problems().record("saving the settings", err);
            }
        }
        Ok(settings.get().preferences.clone())
    })
    .await
}

const SETTINGS_MENU_ID: &str = "settings";
const ABOUT_MENU_ID: &str = "about";
#[cfg(not(target_os = "macos"))]
const EXIT_MENU_ID: &str = "exit";

/// The app's menus, with "About DJ Milongón" and "Settings…" (Ctrl+, or
/// ⌘,). Each brings the main window forward and asks it to show that window
/// (About shows the license in full, which the system's About box can't).
///
/// - macOS: the default menus, with Settings… after About, as macOS apps do
///   (⌘, also works from the display window). Its items name the app
///   explicitly: the defaults take the running program's name, which is
///   "dj-milongon" in `tauri dev` (the installed app's is "DJ Milongón").
/// - Windows: a menu bar on the main window only (an app-wide one would put
///   it on the dancers' display window too): File (Settings…, Exit) and
///   Help (About DJ Milongón).
pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    attach_menu(app)?;
    app.on_menu_event(|app, event| {
        let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
            return;
        };
        let ask = |request: &str| {
            let _ = main.set_focus();
            let _ = app.emit_to(MAIN_WINDOW, request, ());
        };
        match event.id().as_ref() {
            SETTINGS_MENU_ID => ask(OPEN_SETTINGS_EVENT),
            ABOUT_MENU_ID => ask(OPEN_ABOUT_EVENT),
            // Exit closes the main window as its × does: the page first asks
            // about unsaved changes, and the display window goes with it.
            #[cfg(not(target_os = "macos"))]
            EXIT_MENU_ID => {
                let _ = main.close();
            }
            _ => {}
        }
    });
    Ok(())
}

/// The product's name, "DJ Milongón": Tauri takes it from `productName` in
/// tauri.conf.json.
fn product_name(app: &AppHandle) -> &str {
    &app.package_info().name
}

#[cfg(target_os = "macos")]
fn attach_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let name = product_name(app);
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("About {name}"),
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(
        app,
        SETTINGS_MENU_ID,
        "Settings…",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let app_menu = Submenu::with_items(
        app,
        name,
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some(&format!("Hide {name}")))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some(&format!("Quit {name}")))?,
        ],
    )?;
    // The default menus (File, Edit, View, Window, Help), with this one first
    // in place of the default's. In this order: removing the default's also
    // removes the system's Services menu, which this one's registers again
    // when it's added.
    let menu = Menu::default(app)?;
    menu.remove_at(0)?;
    menu.prepend(&app_menu)?;
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn attach_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
        return Ok(());
    };
    // "&": the letter Alt underlines (Alt+F opens File).
    let settings = MenuItem::with_id(
        app,
        SETTINGS_MENU_ID,
        "&Settings…",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let exit = MenuItem::with_id(app, EXIT_MENU_ID, "E&xit", true, None::<&str>)?;
    let file = Submenu::with_items(
        app,
        "&File",
        true,
        &[&settings, &PredefinedMenuItem::separator(app)?, &exit],
    )?;
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("&About {}", product_name(app)),
        true,
        None::<&str>,
    )?;
    let help = Submenu::with_items(app, "&Help", true, &[&about])?;
    main.set_menu(Menu::with_items(app, &[&file, &help])?)?;
    Ok(())
}

/// Moves within the playing track or cortina.
#[tauri::command]
pub async fn playback_seek(app: AppHandle, ms: u32) -> Result<PlaybackView, CommandError> {
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        player.seek(ms);
        Ok(state.playback_view(&player, session.milonga()))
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
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        match action {
            Transport::Pause => player.pause(),
            Transport::Resume => player.resume(),
            Transport::FadeCortina => player.fade(session.milonga())?,
        }
        let view = state.playback_view(&player, session.milonga());
        follow_display(&handle, state, &session, &view, false)?;
        Ok(view)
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
        state.outputs()?.ensure_preview(&mut preview)?;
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
    blocking(app, |state| Ok(state.outputs()?.view())).await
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
        let mut outputs = state.outputs()?;
        match role {
            OutputRole::Main => outputs.set_main(device.clone(), session.milonga(), &mut player)?,
            OutputRole::Preview => outputs.set_preview(device.clone(), &mut preview)?,
        }
        let saved = state.settings()?.update(|settings| match role {
            OutputRole::Main => settings.main_device = device,
            OutputRole::Preview => settings.preview_device = device,
        });
        // Not worth failing the switch over: the choice just isn't remembered.
        if let Err(err) = saved {
            state.problems().record("saving the settings", err);
        }
        emit(
            &handle,
            PLAYBACK_EVENT,
            &state.playback_view(&player, session.milonga()),
        );
        emit(&handle, PREVIEW_EVENT, &preview.view());
        Ok(outputs.view())
    })
    .await
}

/// What the display window shows now (it asks once when it opens, then
/// follows the `display` event).
#[tauri::command]
pub async fn display_view(app: AppHandle) -> Result<DisplayView, CommandError> {
    blocking(app, |state| Ok(state.display()?.shown())).await
}

/// The connected monitors, which one to offer, and whether the display is open.
#[tauri::command]
pub async fn display_setup(app: AppHandle) -> Result<DisplaySetup, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| display_setup_of(&handle, state)).await
}

fn display_setup_of(app: &AppHandle, state: &AppState) -> Result<DisplaySetup, CommandError> {
    let screens = screens(app)?;
    let remembered = state.settings()?.get().display_screen.clone();
    Ok(DisplaySetup {
        choice: screen_choice(&screens, remembered.as_deref()),
        screens,
        open: app.get_webview_window(DISPLAY_WINDOW).is_some(),
    })
}

fn window_error(err: tauri::Error) -> CommandError {
    CommandError::Window(err.to_string())
}

/// The connected monitors, each with a name that picks it out alone.
fn named_monitors(app: &AppHandle) -> Result<Vec<(String, tauri::Monitor)>, CommandError> {
    let monitors = app.available_monitors().map_err(window_error)?;
    let names: Vec<Option<String>> = monitors.iter().map(|m| m.name().cloned()).collect();
    Ok(screen_names(&names).into_iter().zip(monitors).collect())
}

fn screens(app: &AppHandle) -> Result<Vec<Screen>, CommandError> {
    // Monitors are told apart by position: names can be shared or missing.
    let main = app
        .get_webview_window("main")
        .and_then(|window| window.current_monitor().ok().flatten())
        .map(|monitor| *monitor.position());
    Ok(named_monitors(app)?
        .into_iter()
        .map(|(name, monitor)| {
            let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
            Screen {
                main: main == Some(*monitor.position()),
                name,
                width: size.width.round() as u32,
                height: size.height.round() as u32,
            }
        })
        .collect())
}

/// Opens the display window: full screen on the monitor named `screen`, or
/// in an ordinary window if `None`. It doesn't take the keyboard focus, so
/// the DJ's shortcuts keep working. If it's already open, nothing changes.
#[tauri::command]
pub async fn display_open(
    app: AppHandle,
    screen: Option<String>,
) -> Result<DisplaySetup, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if handle.get_webview_window(DISPLAY_WINDOW).is_none() {
            open_display_window(&handle, screen.as_deref())?;
            let saved = state
                .settings()?
                .update(|settings| settings.display_screen = screen);
            if let Err(err) = saved {
                state.problems().record("saving the display monitor", err);
            }
            let _ = handle.emit_to(MAIN_WINDOW, DISPLAY_OPEN_EVENT, true);
        }
        display_setup_of(&handle, state)
    })
    .await
}

fn open_display_window(app: &AppHandle, screen: Option<&str>) -> Result<(), CommandError> {
    let monitor = screen
        .map(|name| {
            named_monitors(app)?
                .into_iter()
                .find(|(other, _)| other == name)
                .map(|(_, monitor)| monitor)
                .ok_or_else(|| CommandError::Window(format!("{name} is not connected")))
        })
        .transpose()?;
    let mut builder =
        WebviewWindowBuilder::new(app, DISPLAY_WINDOW, WebviewUrl::App("display.html".into()))
            .title("DJ Milongón display")
            .focused(false);
    builder = match &monitor {
        Some(monitor) => {
            let scale = monitor.scale_factor();
            let position = monitor.position().to_logical::<f64>(scale);
            let size = monitor.size().to_logical::<f64>(scale);
            builder
                .position(position.x, position.y)
                .inner_size(size.width, size.height)
        }
        None => builder.inner_size(960.0, 540.0),
    };
    let window = builder.build().map_err(window_error)?;
    if monitor.is_some()
        && let Err(err) = window.set_fullscreen(true)
    {
        // The window is open all the same: the DJ can still make it full screen.
        app.state::<AppState>()
            .problems()
            .record("making the display full screen", err);
    }
    Ok(())
}

/// Makes the display window full screen on the monitor it's on now (the DJ
/// may have left full screen and moved it), and remembers that monitor.
#[tauri::command]
pub async fn display_fullscreen(app: AppHandle) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let Some(window) = handle.get_webview_window(DISPLAY_WINDOW) else {
            return Ok(());
        };
        let on = window.current_monitor().map_err(window_error)?;
        window.set_fullscreen(true).map_err(window_error)?;
        let name = on.and_then(|on| {
            named_monitors(&handle)
                .ok()?
                .into_iter()
                .find(|(_, monitor)| monitor.position() == on.position())
                .map(|(name, _)| name)
        });
        if let Some(name) = name {
            let saved = state
                .settings()?
                .update(|settings| settings.display_screen = Some(name));
            if let Err(err) = saved {
                state.problems().record("saving the display monitor", err);
            }
        }
        Ok(())
    })
    .await
}

/// Takes the display window out of full screen: Esc on the display page.
/// (Windows has no key for it; the page handles Esc on macOS too, so both
/// behave alike.)
#[tauri::command]
pub async fn display_leave_fullscreen(app: AppHandle) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |_| {
        if let Some(window) = handle.get_webview_window(DISPLAY_WINDOW)
            && window.is_fullscreen().map_err(window_error)?
        {
            window.set_fullscreen(false).map_err(window_error)?;
        }
        Ok(())
    })
    .await
}

/// Whether the display window is full screen (it shows a Full screen button
/// when it isn't).
#[tauri::command]
pub async fn display_is_fullscreen(app: AppHandle) -> Result<bool, CommandError> {
    let handle = app.clone();
    // The window answers on the main thread: wait for it off the async runtime.
    blocking(app, move |_| {
        match handle.get_webview_window(DISPLAY_WINDOW) {
            Some(window) => window.is_fullscreen().map_err(window_error),
            None => Ok(false),
        }
    })
    .await
}

/// How the display looks: the open milonga's look. (Asking for it also lets
/// the display window read the image, through the asset protocol.)
#[tauri::command]
pub async fn display_look(app: AppHandle) -> Result<DisplayLook, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut feed = state.display()?;
        feed.update_look(session.milonga().display());
        let look = feed.look();
        allow_image(&handle, &look);
        Ok(look)
    })
    .await
}

/// Lets the display window (and the main window's preview) load the look's
/// image through the asset protocol: that one file, not its folder.
fn allow_image(app: &AppHandle, look: &DisplayLook) {
    if let Some(path) = &look.image
        && let Err(err) = app.asset_protocol_scope().allow_file(path)
    {
        // Not its path: the log never names the DJ's files.
        let reason = err.to_string().replace(path.as_str(), "(the image)");
        app.state::<AppState>()
            .problems()
            .record("letting the display read its background image", reason);
    }
}

/// Closes the display window, if it's open.
#[tauri::command]
pub async fn display_close(app: AppHandle) -> Result<(), CommandError> {
    if let Some(window) = app.get_webview_window(DISPLAY_WINDOW) {
        window.destroy().map_err(window_error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::EditError;

    #[test]
    fn errors_serialize_as_their_message() {
        let err = CommandError::Session(SessionError::Edit(EditError::NoSuchTanda(2)));
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#""there is no tanda 3""#
        );
    }

    #[test]
    fn an_internal_error_says_where_its_details_are() {
        let message = serde_json::to_string(&CommandError::Poisoned).unwrap();
        assert!(message.starts_with(r#""internal error: a lock was poisoned"#));
        assert!(message.ends_with(r#"Settings → Problem log says where the details are.""#));
        let task = serde_json::to_string(&CommandError::Task("cancelled".into())).unwrap();
        assert!(task.contains("cancelled. Restarting the app"));
        // What the DJ asked for that couldn't be done isn't the app's own failure.
        assert!(!CommandError::NotInMilonga.is_internal());
    }

    #[test]
    fn a_blocking_closure_is_named_after_its_command() {
        fn name_of<F>(_: F) -> &'static str {
            command_name::<F>()
        }
        assert_eq!(
            name_of(|| ()),
            "a_blocking_closure_is_named_after_its_command"
        );
        assert_eq!(command_name::<u8>(), "u8");
    }
}
