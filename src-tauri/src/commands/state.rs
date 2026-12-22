//! The app-wide state every command works on (`AppState`): its locks, in
//! one order, and the rules that don't need Tauri, with unit tests.

use super::*;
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

    /// The open milonga (`session`, locked by the caller) changed: the
    /// library takes its files (every one that exists must be in it). What
    /// that changed.
    pub(super) fn library_learns(&self, session: &Session) -> Result<Learned, CommandError> {
        // Settings before the library is locked: they come after it.
        let mapping = self.tag_mapping()?;
        let learned = (self.library_locked()?).add_known(session.existing_files(), &mapping);
        if learned.saved {
            self.library.changed();
        }
        Ok(learned)
    }

    /// The file at `path` had its tags written and read again by the open
    /// milonga (`session`, locked by the caller): the library takes them.
    /// Whether it had the file.
    pub(super) fn library_renews(
        &self,
        session: &Session,
        path: &str,
    ) -> Result<bool, CommandError> {
        let Some((track, stamp)) = session.existing_file(path) else {
            return Ok(false);
        };
        let mapping = self.tag_mapping()?;
        let renewed = self.library_locked()?.renew(path, track, stamp, &mapping);
        if renewed {
            self.library.changed();
        }
        Ok(renewed)
    }

    /// Looks at the library's files again: those gone are flagged, those
    /// changed (or all, for a new tag mapping) read again, with no lock
    /// held meanwhile. A newer check stops this one. Whether what the page
    /// shows changed.
    pub(super) fn check_library(&self) -> Result<bool, CommandError> {
        let mine = self.library.begin_check();
        let asked = {
            let mapping = self.tag_mapping()?;
            self.library_locked()?.to_check(&mapping)
        };
        if asked.is_empty() {
            return Ok(false);
        }
        let stop = || !self.library.is_latest_check(mine);
        let Some(checked) = crate::library::check::check(asked, stop) else {
            return Ok(false);
        };
        // Read before the library is locked: settings come after it.
        let mapping = self.tag_mapping()?;
        let applied = self.library_locked()?.use_checked(checked, &mapping);
        if applied.saved {
            self.library.changed();
        }
        Ok(applied.shown)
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
mod tests {
    use super::*;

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
    fn the_milongas_files_that_exist_join_the_library_and_gone_ones_are_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().join("there.mp3").to_string_lossy().into_owned();
        std::fs::write(&there, b"").unwrap();
        let state = state();
        state.library().use_file(dir.path().join("library.json"));
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new(there.clone()),
            TrackRef::new("/gone/Vals.mp3"),
        ]));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        assert_eq!(state.library_learns(&session).unwrap().added, 1);
        assert_eq!(
            state.library_learns(&session).unwrap(),
            Learned::default(),
            "already in it"
        );
        state.library().flush();
        assert!(dir.path().join("library.json").exists());

        // Looked at again: nothing changed, then the file is gone.
        assert!(!state.check_library().unwrap());
        std::fs::remove_file(&there).unwrap();
        assert!(state.check_library().unwrap());
        assert!(state.library_locked().unwrap().view().tracks[0].missing);
        // Back (a drive plugged in again) and opened in a milonga: there again.
        std::fs::write(&there, b"").unwrap();
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(there.clone())]));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        assert!(state.library_learns(&session).unwrap().shown);
        assert!(!state.library_locked().unwrap().view().tracks[0].missing);
        // An empty library has nothing to look at.
        let empty = self::state();
        assert!(!empty.check_library().unwrap());
    }

    #[test]
    fn tags_written_back_reach_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().join("there.mp3").to_string_lossy().into_owned();
        std::fs::write(&there, b"").unwrap();
        let state = state();
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(there.clone())]));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        // Not in the library yet: nothing to renew.
        assert!(!state.library_renews(&session, &there).unwrap());
        state.library_learns(&session).unwrap();
        assert!(state.library_renews(&session, &there).unwrap());
        assert!(
            !state
                .library_renews(&session, "/not/in/the/milonga.mp3")
                .unwrap()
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
            r#"{"preferences":{"defaultFadeMs":4500},"volumes":{"main":40,"preview":70}}"#,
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
    }
}
