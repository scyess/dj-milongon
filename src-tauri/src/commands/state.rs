//! The app-wide state every command works on (`AppState`): its locks, in
//! one order, and the rules that don't need Tauri, with unit tests.

use super::*;
use crate::playback::eq::EqState;
use crate::playback::loader::Loader;
use crate::playback::outputs::OutputOpener;
use crate::playback::silence::SilenceMeter;

/// App-wide state, registered with Tauri in `lib.rs` and looked up by commands.
///
/// Locks are always taken in this order, so two threads can never wait on
/// each other: session, library, player, preview, outputs, settings, display.
pub struct AppState {
    // A Mutex, like a `synchronized` block guarding the field. Unlike Java,
    // the data is *inside* the lock, so it can't be touched without locking.
    session: Mutex<Session>,
    /// The Playlist Library, its lock and its file.
    library: LibraryStore,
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
    pub(super) behind: AtomicBool,
    /// The keyboard is in the library (its panel): Edit → Undo and Redo,
    /// and ⌘Z, are the library's (`library_state.rs`).
    pub(super) library_focused: AtomicBool,
    /// The latest of the page's messages about it (`set_library_focused`).
    pub(super) library_focus_seq: AtomicU64,
    /// The library's own window has the keyboard (the system says).
    pub(super) library_window_focused: AtomicBool,
    /// Where saved tandas dragged out of the library's own window are
    /// written as small files (in the app's data folder; set at startup).
    pub(super) drag_folder: std::sync::OnceLock<PathBuf>,
    /// The equalizer presets' usual folder, unless the DJ chose one
    /// (`Documents/DJ Milongón/Equalizer`;
    /// set at startup, made when first listed).
    pub(super) presets_folder: std::sync::OnceLock<PathBuf>,
    /// Each track's waveform, measured on a thread of its own (set at
    /// startup; its lock is outside the order: `waveform.rs`).
    pub(super) waveforms: std::sync::OnceLock<crate::waveform::WaveformStore>,
    /// Find BpM's run, if one goes on (its lock is outside the order:
    /// `bpm_state.rs`).
    pub(super) finding_bpm: super::bpm_state::FindingBpm,
    /// Adding music to the library, if it goes on, and the adds waiting
    /// (its lock is outside the order: `import_state.rs`).
    pub(super) importing: super::import_state::Importing,
    /// Looking at the library's files again, if it goes on, and what a
    /// cancelled check left (its lock is outside the order: `check_state.rs`).
    pub(super) checking: super::check_state::Checking,
    /// Development builds only, for checking the problem log by hand:
    /// `DJ_MILONGON_TEST_PROBLEM=1 npm run tauri dev` makes every event
    /// from the main deck fail after it's handled (the music plays on, the
    /// display follows), so the log records it and the player bar says the
    /// app fell behind.
    #[cfg(debug_assertions)]
    pub(super) test_problem: bool,
}

/// What the app plays through and reads: the real devices and files in the
/// app, fakes in tests (`playback::testing`).
pub struct Parts {
    pub outputs: Box<dyn OutputOpener>,
    pub player_files: Box<dyn Loader>,
    pub preview_files: Box<dyn Loader>,
    pub silence: Box<dyn SilenceMeter>,
}

/// What putting another milonga in place of the open one did
/// ([`AppState::swap_session`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Swap {
    /// Nothing: the tag mapping changed while its files were read (the
    /// caller reads them again).
    MappingChanged,
    /// Nothing: the music plays, and the DJ hasn't agreed to stop it.
    Playing,
    /// It's in place.
    Done,
}

impl AppState {
    /// The app's state, with real files and devices. The decks' events
    /// come back separately, for [`run_event_loops`].
    pub fn new() -> (Self, DeckEvents) {
        Self::with_parts(Parts {
            outputs: Box::new(SystemDevices),
            player_files: Box::new(FileLoader),
            preview_files: Box::new(FileLoader),
            silence: Box::new(FileSilence),
        })
    }

    /// The app's state, playing through `parts`.
    pub fn with_parts(parts: Parts) -> (Self, DeckEvents) {
        let (outputs, events) = Outputs::new(parts.outputs);
        let problems = ProblemLog::start();
        let recovery = RecoveryCopy::start(problems.clone(), recovery::QUIET, recovery::MAX_WAIT);
        let library = LibraryStore::start(
            problems.clone(),
            crate::library::store::QUIET,
            crate::library::store::MAX_WAIT,
        );
        let state = Self {
            // A placeholder: `use_settings` replaces it with one that has
            // the DJ's default fade time, before the window can ask for it.
            session: Mutex::new(Session::with_fade_ms(DEFAULT_FADE_MS)),
            library,
            player: Mutex::new(Player::new(parts.player_files, parts.silence)),
            preview: Mutex::new(Preview::new(parts.preview_files)),
            outputs: Mutex::new(outputs),
            settings: Mutex::new(SettingsStore::default()),
            display: Mutex::new(DisplayFeed::default()),
            problems,
            recovery,
            behind: AtomicBool::new(false),
            library_focused: AtomicBool::new(false),
            library_focus_seq: AtomicU64::new(0),
            library_window_focused: AtomicBool::new(false),
            drag_folder: std::sync::OnceLock::new(),
            presets_folder: std::sync::OnceLock::new(),
            waveforms: std::sync::OnceLock::new(),
            finding_bpm: super::bpm_state::FindingBpm::default(),
            importing: super::import_state::Importing::default(),
            checking: super::check_state::Checking::default(),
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
        // time and tracks per tanda. (Setup runs before the window can ask
        // for anything.)
        *session = Session::new(&saved.preferences.milonga_defaults());
        preview.set_volume(saved.volumes.preview);
        // Each equalizer starts off, its levels kept (the owner's, 2026-12-23).
        let off = |levels| EqState { on: false, levels };
        player.set_equalizer(off(saved.equalizers.main));
        preview.set_equalizer(off(saved.equalizers.preview));
        Ok(())
    }

    pub(super) fn session(&self) -> Result<MutexGuard<'_, Session>, CommandError> {
        // The lock is "poisoned" only if a thread panicked while holding it.
        self.session.lock().map_err(|_| CommandError::Poisoned)
    }

    /// The library, locked.
    pub(super) fn library_locked(&self) -> Result<MutexGuard<'_, Library>, CommandError> {
        self.library.lock().ok_or(CommandError::Poisoned)
    }

    pub(super) fn player(&self) -> Result<MutexGuard<'_, Player>, CommandError> {
        self.player.lock().map_err(|_| CommandError::Poisoned)
    }

    pub(super) fn preview(&self) -> Result<MutexGuard<'_, Preview>, CommandError> {
        self.preview.lock().map_err(|_| CommandError::Poisoned)
    }

    pub(super) fn outputs(&self) -> Result<MutexGuard<'_, Outputs>, CommandError> {
        self.outputs.lock().map_err(|_| CommandError::Poisoned)
    }

    pub(super) fn settings(&self) -> Result<MutexGuard<'_, SettingsStore>, CommandError> {
        self.settings.lock().map_err(|_| CommandError::Poisoned)
    }

    pub(super) fn display(&self) -> Result<MutexGuard<'_, DisplayFeed>, CommandError> {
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

    /// The Playlist Library, and its file.
    pub fn library(&self) -> &LibraryStore {
        &self.library
    }

    /// Puts `milonga` in place of the open one (`session`, locked by the
    /// caller), unless its files were read with a tag mapping since changed
    /// (`read_with`), or the music plays and the DJ hasn't agreed to stop
    /// it (`stop`): Rust decides, since the page's idea of "playing" can be
    /// a moment behind. Anything else that plays (or is paused) stops.
    pub(super) fn swap_session(
        &self,
        session: &mut Session,
        milonga: Session,
        stop: bool,
        read_with: Option<&TagMapping>,
    ) -> Result<Swap, CommandError> {
        // Settings is only looked at, and let go before the player is locked.
        if let Some(mapping) = read_with
            && *mapping != self.tag_mapping()?
        {
            return Ok(Swap::MappingChanged);
        }
        if !self.player()?.replaced(stop) {
            return Ok(Swap::Playing);
        }
        *session = milonga;
        // The milonga's linked tandas are compared with the saved ones.
        self.sync_saved(session)?;
        Ok(Swap::Done)
    }

    /// Changes the settings (locked by the caller) and saves them. If saving
    /// fails, the change still holds until the app quits, and the problem
    /// log says why (`what`): not worth failing a command over.
    pub(super) fn remember(
        &self,
        settings: &mut SettingsStore,
        what: &str,
        change: impl FnOnce(&mut Settings),
    ) {
        if let Err(err) = settings.update(change) {
            self.problems.record(what, err);
        }
    }

    /// The player's view, saying whether the app fell behind playback.
    pub(super) fn playback_view(&self, player: &Player, milonga: &Milonga) -> PlaybackView {
        player.view(milonga, self.behind.load(Ordering::Relaxed))
    }

    /// The DJ's tag mapping, as it is now (a copy: the settings aren't
    /// held while files are read).
    pub(super) fn tag_mapping(&self) -> Result<TagMapping, CommandError> {
        Ok(self.settings()?.get().tag_mapping.clone())
    }

    /// Reads files' tags (`read`, the slow part) with no lock held, then
    /// takes the open milonga's lock: what was read, and the milonga. If
    /// the DJ changed the tag mapping meanwhile, its re-read of the milonga
    /// may already be done, so they're read again with it (rare, so under
    /// the lock).
    pub(super) fn read_then_lock<T>(
        &self,
        read: impl Fn(&TagMapping) -> T,
    ) -> Result<(T, MutexGuard<'_, Session>), CommandError> {
        let mapping = self.tag_mapping()?;
        let mut read_now = read(&mapping);
        let session = self.session()?;
        let now = self.tag_mapping()?;
        if now != mapping {
            read_now = read(&now);
        }
        Ok((read_now, session))
    }
}

/// The system theme for the DJ's appearance (`None`: the system's own).
pub(super) fn window_theme(appearance: Appearance) -> Option<tauri::Theme> {
    match appearance {
        Appearance::System => None,
        Appearance::Light => Some(tauri::Theme::Light),
        Appearance::Dark => Some(tauri::Theme::Dark),
    }
}

#[cfg(test)]
impl AppState {
    /// With fake devices and files, for the unit tests.
    pub(super) fn for_tests() -> Self {
        use crate::playback::testing::{FakeDevices, FakeLoader, FakeSilence};
        AppState::with_parts(Parts {
            outputs: Box::new(FakeDevices::default()),
            player_files: Box::new(FakeLoader),
            preview_files: Box::new(FakeLoader),
            silence: Box::new(FakeSilence),
        })
        .0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_read_while_the_tag_mapping_changed_are_read_again_with_the_new_one() {
        let state = AppState::for_tests();
        let reads = std::cell::RefCell::new(Vec::new());
        // Unchanged: read once.
        let (read, _session) = state
            .read_then_lock(|mapping| reads.borrow_mut().push(mapping.clone()))
            .unwrap();
        assert_eq!((read, reads.borrow().len()), ((), 1));
        drop(_session);

        // Changed by the DJ during the first read: read again with it.
        reads.borrow_mut().clear();
        let (_, _session) = state
            .read_then_lock(|mapping| {
                if reads.borrow().is_empty() {
                    let mut settings = state.settings().unwrap();
                    let _ = settings.update(|s| s.tag_mapping.genre.clear());
                }
                reads.borrow_mut().push(mapping.clone());
            })
            .unwrap();
        let reads = reads.borrow();
        assert_eq!(reads.len(), 2);
        assert!(reads[1].genre.is_empty() && !reads[0].genre.is_empty());
    }

    #[test]
    fn the_appearance_sets_the_systems_theme_or_leaves_it_to_the_system() {
        assert_eq!(window_theme(Appearance::System), None);
        assert_eq!(window_theme(Appearance::Light), Some(tauri::Theme::Light));
        assert_eq!(window_theme(Appearance::Dark), Some(tauri::Theme::Dark));
    }
    use crate::milonga::model::{Tanda, TrackRef};
    use crate::playback::player::PlayState;
    use crate::playback::testing::{FakeDevices, FakeLoader, FakeSilence};

    fn state() -> AppState {
        AppState::with_parts(Parts {
            outputs: Box::new(FakeDevices::default()),
            player_files: Box::new(FakeLoader),
            preview_files: Box::new(FakeLoader),
            silence: Box::new(FakeSilence),
        })
        .0
    }

    fn one_track() -> Session {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/a.flac")]));
        Session::recovered(milonga, None, &TagMapping::default())
    }

    /// The state, playing the first track of `one_track()`.
    fn playing() -> AppState {
        let state = state();
        *state.session().unwrap() = one_track();
        let session = state.session().unwrap();
        let mut player = state.player().unwrap();
        state.outputs().unwrap().ensure_main(&mut player).unwrap();
        player
            .play_from(session.milonga(), PlayPos::Track { tanda: 0, index: 0 })
            .unwrap();
        assert_eq!(player.state(), PlayState::Playing);
        drop((player, session));
        state
    }

    #[test]
    fn another_milonga_takes_the_open_ones_place() {
        let state = state();
        let mut session = state.session().unwrap();
        let swap = state.swap_session(&mut session, one_track(), false, None);
        assert_eq!(swap.unwrap(), Swap::Done);
        assert_eq!(session.milonga().paths().count(), 1);
    }

    #[test]
    fn a_milonga_read_with_a_mapping_since_changed_is_left_for_the_caller_to_read_again() {
        let state = state();
        let mut changed = TagMapping::default();
        changed.title.clear();
        let mut session = state.session().unwrap();
        let swap = state.swap_session(&mut session, one_track(), false, Some(&changed));
        assert_eq!(swap.unwrap(), Swap::MappingChanged);
        assert_eq!(session.milonga().paths().count(), 0, "unchanged");
        let same = TagMapping::default();
        let swap = state.swap_session(&mut session, one_track(), false, Some(&same));
        assert_eq!(swap.unwrap(), Swap::Done);
    }

    #[test]
    fn the_playing_milonga_is_replaced_only_once_the_dj_agreed_to_stop() {
        let state = playing();
        let mut session = state.session().unwrap();
        let swap = state.swap_session(&mut session, Session::with_fade_ms(3000), false, None);
        assert_eq!(swap.unwrap(), Swap::Playing);
        assert_eq!(
            session.milonga().paths().count(),
            1,
            "still the playing one"
        );
        let swap = state.swap_session(&mut session, Session::with_fade_ms(3000), true, None);
        assert_eq!(swap.unwrap(), Swap::Done);
        assert_eq!(state.player().unwrap().state(), PlayState::Stopped);
    }

    #[test]
    fn a_changed_mapping_is_noticed_before_the_music_is_stopped() {
        let state = playing();
        let mut changed = TagMapping::default();
        changed.title.clear();
        let mut session = state.session().unwrap();
        let swap = state.swap_session(
            &mut session,
            Session::with_fade_ms(3000),
            true,
            Some(&changed),
        );
        assert_eq!(swap.unwrap(), Swap::MappingChanged);
        assert_eq!(
            state.player().unwrap().state(),
            PlayState::Playing,
            "not stopped for a milonga that's read again"
        );
    }

    #[test]
    fn playback_views_say_once_the_app_fell_behind() {
        let state = state();
        let session = state.session().unwrap();
        let player = state.player().unwrap();
        assert!(!state.playback_view(&player, session.milonga()).behind);
        state.behind.store(true, Ordering::Relaxed);
        assert!(state.playback_view(&player, session.milonga()).behind);
    }

    #[test]
    fn the_real_state_starts_with_nothing_recorded() {
        // Built at startup, before the window. (Whether it opens a device
        // can't be seen here: `Outputs` opens one only on first use.)
        let (state, _events) = AppState::new();
        assert!(state.problems().path().is_none());
        assert!(state.recovery().offer().is_none());
        assert!(!state.behind.load(Ordering::Relaxed));
    }

    #[test]
    fn a_lock_a_crash_left_behind_is_an_internal_error() {
        let state = state();
        // A thread panics while holding each lock: Rust "poisons" it.
        std::thread::scope(|scope| {
            let _ = scope
                .spawn(|| {
                    let _session = state.session.lock();
                    let _library = state.library.lock();
                    let _player = state.player.lock();
                    let _preview = state.preview.lock();
                    let _outputs = state.outputs.lock();
                    let _settings = state.settings.lock();
                    let _display = state.display.lock();
                    panic!("a crash while holding them");
                })
                .join();
        });
        assert!(matches!(state.session(), Err(CommandError::Poisoned)));
        assert!(matches!(
            state.library_locked(),
            Err(CommandError::Poisoned)
        ));
        assert!(matches!(state.player(), Err(CommandError::Poisoned)));
        assert!(matches!(state.preview(), Err(CommandError::Poisoned)));
        assert!(matches!(state.outputs(), Err(CommandError::Poisoned)));
        assert!(matches!(state.settings(), Err(CommandError::Poisoned)));
        assert!(matches!(state.display(), Err(CommandError::Poisoned)));
        assert!(matches!(state.tag_mapping(), Err(CommandError::Poisoned)));
    }

    #[test]
    fn a_setting_that_cant_be_saved_holds_until_the_app_quits_and_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let state = state();
        state.problems().use_dir(dir.path().join("logs"));
        // The settings file can't be written: a folder is where it goes.
        let path = crate::settings::settings_path(dir.path());
        std::fs::create_dir(&path).unwrap();
        state.use_settings(path).unwrap();
        let mut settings = state.settings().unwrap();
        state.remember(&mut settings, "saving the settings", |s| {
            s.volumes.main = 33
        });
        assert_eq!(settings.get().volumes.main, 33);
        drop(settings);
        state.problems().flush();
        let log = std::fs::read_to_string(dir.path().join("logs/problems.log")).unwrap();
        assert!(log.contains("saving the settings: "), "{log}");
    }

    #[test]
    fn startup_applies_the_saved_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::settings::settings_path(dir.path());
        std::fs::write(
            &path,
            r#"{"preferences":{"defaultFadeMs":4500},"volumes":{"main":40,"preview":70},
                "equalizers":{"preview":{"preamp":-3,"bands":[1,2,3,4,5,6,7,8,9,10]}}}"#,
        )
        .unwrap();
        let state = state();
        state.use_settings(path).unwrap();
        assert_eq!(state.session().unwrap().milonga().fade_ms(), 4500);
        assert_eq!(state.tag_mapping().unwrap(), TagMapping::default());
        assert_eq!(state.settings().unwrap().get().volumes.main, 40);
        // Applied, not just read: the outputs start at the DJ's volumes.
        assert_eq!(state.player().unwrap().volume(), 40);
        assert_eq!(state.preview().unwrap().volume(), 70);
        // Each equalizer off, its levels kept.
        let eq = state.preview().unwrap().equalizer();
        assert!(!eq.on);
        assert_eq!((eq.levels.preamp, eq.levels.bands[9]), (-3.0, 10.0));
        assert!(state.player().unwrap().equalizer().levels.is_flat());
    }
}
