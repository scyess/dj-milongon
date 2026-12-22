//! The library as the app keeps it: behind its lock (in the app's lock
//! order, just after the session's), saved to its file by a background
//! thread a moment after each change, and as the app exits. That thread
//! takes only the library's lock, to make the file's text.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::Library;
use super::file::{self, LibraryFileError};
use crate::problems::ProblemLog;

/// How long after the last change the file is written.
pub const QUIET: Duration = Duration::from_secs(2);
/// A stream of changes is written at least this often.
pub const MAX_WAIT: Duration = Duration::from_secs(20);
/// How long `flush` waits for the writer.
const WAIT: Duration = Duration::from_secs(5);

enum Message {
    Changed,
    /// Writes a change still waiting, then answers.
    Flush(Sender<()>),
}

/// What the writer thread writes: the library, to its file once known.
#[derive(Clone)]
struct Writer {
    library: Arc<Mutex<Library>>,
    /// Set only once the file was read (or found not to be there yet) and
    /// its folder locked: a file that couldn't be read, or that another
    /// copy of the app uses, is never written over.
    path: Arc<OnceLock<PathBuf>>,
    log: ProblemLog,
}

/// Keeps the library, from any thread; cheap to clone.
#[derive(Clone)]
pub struct LibraryStore {
    writer: Writer,
    sender: Sender<Message>,
    /// `use_file` was called (only the first call counts).
    used: Arc<OnceLock<()>>,
    /// The folder's lock, held for the life of the app.
    lock: Arc<OnceLock<std::fs::File>>,
    /// Why the library's file isn't being used as it should, for the page.
    problem: Arc<OnceLock<String>>,
    /// Numbers the checks of its files: only the latest one goes on.
    checks: Arc<AtomicU64>,
}

impl LibraryStore {
    /// An empty library, and the thread that writes it: a change waits
    /// until `quiet` passes with no newer one (or `max_wait` since the
    /// first one waiting). Its failures go to `log`.
    pub fn start(log: ProblemLog, quiet: Duration, max_wait: Duration) -> Self {
        let (sender, receiver) = mpsc::channel();
        let writer = Writer {
            library: Arc::new(Mutex::new(Library::default())),
            path: Arc::new(OnceLock::new()),
            log: log.clone(),
        };
        // The thread gets no sender: once every store is gone, its channel
        // closes and it ends (after writing what's waiting).
        let thread_writer = writer.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("library".into())
            .spawn(move || thread_writer.write_until_closed(&receiver, quiet, max_wait))
        {
            log.record("starting the library's writer", err);
        }
        Self {
            writer,
            sender,
            used: Arc::new(OnceLock::new()),
            lock: Arc::new(OnceLock::new()),
            problem: Arc::new(OnceLock::new()),
            checks: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Reads the library at `path`, and keeps it there from now on (only
    /// the first call counts). Saved only if this copy of the app holds its
    /// folder (`library.lock`) and the file could be read, or wasn't there
    /// yet:
    /// - damaged: set aside (`library-unreadable-….json`), a new one begun;
    /// - some tracks unreadable: the rest kept, and a copy of the file;
    /// - from a newer app, or not readable now (permissions, a scan holding
    ///   it): left as it is, and not saved this time.
    ///
    /// The page is told of each (`problem`); the problem log too.
    pub fn use_file(&self, path: PathBuf) {
        if self.used.set(()).is_err() {
            return;
        }
        let log = &self.writer.log;
        let mut saving = true;
        match file::lock(&path) {
            Ok(lock) => {
                let _ = self.lock.set(lock);
            }
            Err(err) => {
                log.record("using the library's folder", &err);
                self.tell(
                    "Another copy of the app is using the library, so changes to it aren't saved.",
                );
                saving = false;
            }
        }
        match file::load(&path) {
            Ok(None) => {}
            Ok(Some((library, unreadable))) => {
                if unreadable > 0 {
                    log.record(
                        "reading the library",
                        format!("{unreadable} tracks couldn't be read and were left out"),
                    );
                    if let Err(err) = file::keep_copy(&path, "partly-read") {
                        log.record("keeping a copy of the library's file", err);
                        self.tell("Some of the library's tracks couldn't be read, so changes to it aren't saved.");
                        saving = false;
                    }
                }
                match self.writer.library.lock() {
                    Ok(mut kept) => *kept = library,
                    Err(_) => return,
                }
            }
            Err(err @ (LibraryFileError::Damaged | LibraryFileError::TooLarge)) => {
                log.record("reading the library", &err);
                if !saving {
                    return;
                }
                if let Err(err) = file::set_aside(&path, "unreadable") {
                    log.record("setting the library's file aside", err);
                    self.tell("The library's file couldn't be read, so changes to the library aren't saved.");
                    return;
                }
                self.tell("The library's file couldn't be read: it was kept aside, and a new library begun.");
            }
            Err(err @ LibraryFileError::Newer(_)) => {
                log.record("reading the library", &err);
                self.tell("The library was saved by a newer version of the app, so this one doesn't show it or save changes to it.");
                return;
            }
            Err(err @ LibraryFileError::Io(_)) => {
                log.record("reading the library", &err);
                self.tell(&format!(
                    "The library's file couldn't be read ({err}), so changes to the library aren't saved until the app starts again."
                ));
                return;
            }
        }
        if saving {
            let _ = self.writer.path.set(path);
        }
    }

    /// Keeps the first thing the page should be told about the file.
    fn tell(&self, problem: &str) {
        let _ = self.problem.set(problem.to_owned());
    }

    /// What the page should be told about the library's file, if anything.
    pub fn problem(&self) -> Option<String> {
        self.problem.get().cloned()
    }

    /// The library, locked (`None` if a crash left it locked).
    pub fn lock(&self) -> Option<MutexGuard<'_, Library>> {
        self.writer.library.lock().ok()
    }

    /// It changed: the file is written a moment later.
    pub fn changed(&self) {
        let _ = self.sender.send(Message::Changed);
    }

    /// Writes a change still waiting, at once, and waits (briefly) until
    /// it's written: as the app exits.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(WAIT);
        }
    }

    /// A check of its files begins: its number. Any older one stops.
    pub fn begin_check(&self) -> u64 {
        self.checks.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Whether the check numbered `check` is the latest (else it stops).
    pub fn is_latest_check(&self, check: u64) -> bool {
        self.checks.load(Ordering::SeqCst) == check
    }
}

impl Writer {
    /// Writes the file: the text made under the lock, written after.
    fn write(&self) {
        let Some(path) = self.path.get() else {
            return;
        };
        let text = match self.library.lock() {
            Ok(library) => file::to_text(&library),
            Err(_) => return,
        };
        if let Err(err) = text.and_then(|text| file::write(path, &text).map_err(Into::into)) {
            self.log.record("saving the library", err);
        }
    }

    /// The writer thread, until every store is gone.
    fn write_until_closed(
        &self,
        messages: &Receiver<Message>,
        quiet: Duration,
        max_wait: Duration,
    ) {
        // Since when a change has been waiting.
        let mut waiting: Option<Instant> = None;
        loop {
            let message = match waiting {
                Some(since) => {
                    let left = max_wait.saturating_sub(since.elapsed());
                    match messages.recv_timeout(quiet.min(left)) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => {
                            waiting = None;
                            self.write();
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => {
                            self.write();
                            return;
                        }
                    }
                }
                None => match messages.recv() {
                    Ok(message) => message,
                    Err(_) => return,
                },
            };
            match message {
                Message::Changed => {
                    waiting.get_or_insert_with(Instant::now);
                }
                Message::Flush(done) => {
                    if waiting.take().is_some() {
                        self.write();
                    }
                    let _ = done.send(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::track;
    use super::*;
    use crate::tracks::tags::TagMapping;

    /// Long enough never to pass during a test: writes happen on `flush`.
    const NEVER: Duration = Duration::from_secs(3600);

    fn store(dir: &tempfile::TempDir) -> LibraryStore {
        let log = ProblemLog::start();
        log.use_dir(dir.path().join("logs"));
        LibraryStore::start(log, NEVER, NEVER)
    }

    fn log(dir: &tempfile::TempDir, store: &LibraryStore) -> String {
        store.writer.log.flush();
        std::fs::read_to_string(dir.path().join("logs/problems.log")).unwrap_or_default()
    }

    /// The names of the files in `dir`.
    fn names(dir: &tempfile::TempDir) -> Vec<String> {
        std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    /// Adds a track to the library, as the open milonga does.
    fn add(store: &LibraryStore, path: &str) {
        let track = track(path, "A");
        let learned = store
            .lock()
            .unwrap()
            .add_known([(path, &track, None)], &TagMapping::default());
        assert_eq!(learned.added, 1);
        store.changed();
    }

    #[test]
    fn a_change_is_written_once_flushed_and_read_back_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let store = store(&dir);
        store.use_file(path.clone());
        assert!(store.lock().unwrap().is_empty(), "no file yet");
        store.flush();
        assert!(!path.exists(), "nothing changed, nothing written");

        add(&store, "/m/a.mp3");
        store.flush();
        assert!(path.exists());
        // Only the first file given counts.
        store.use_file(dir.path().join("other.json"));
        add(&store, "/m/b.mp3");
        store.flush();
        assert!(!dir.path().join("other.json").exists());
        drop(store);

        let next = self::store(&dir);
        next.use_file(path);
        assert_eq!(next.lock().unwrap().len(), 2);
        assert_eq!(next.problem(), None);
        assert_eq!(log(&dir, &next), "");
    }

    #[test]
    fn changes_are_written_after_a_quiet_moment_or_at_most_a_while() {
        for (quiet, max_wait) in [(10, 5000), (5000, 10)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("library.json");
            let store = LibraryStore::start(
                ProblemLog::start(),
                Duration::from_millis(quiet),
                Duration::from_millis(max_wait),
            );
            store.use_file(path.clone());
            add(&store, "/m/a.mp3");
            let deadline = Instant::now() + Duration::from_secs(4);
            while !path.exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(path.exists(), "quiet {quiet} ms, at most {max_wait} ms");
        }
    }

    #[test]
    fn a_change_waiting_is_written_when_the_last_store_goes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let store = store(&dir);
        store.use_file(path.clone());
        add(&store, "/m/a.mp3");
        drop(store);
        let deadline = Instant::now() + Duration::from_secs(4);
        while !path.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(path.exists());
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_a_new_library_begun() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "{ not json").unwrap();
        let store = store(&dir);
        store.use_file(path.clone());
        assert!(store.lock().unwrap().is_empty());
        assert!(!path.exists());
        let aside = names(&dir);
        assert_eq!(
            aside
                .iter()
                .filter(|n| n.starts_with("library-unreadable-"))
                .count(),
            1
        );
        assert!(store.problem().unwrap().contains("kept aside"));
        assert!(log(&dir, &store).contains("reading the library: damaged"));
        // A new one, saved.
        add(&store, "/m/a.mp3");
        store.flush();
        assert!(path.exists());
    }

    #[test]
    fn a_newer_apps_file_is_left_as_it_is_and_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"version":99}"#).unwrap();
        let store = store(&dir);
        store.use_file(path.clone());
        add(&store, "/m/a.mp3");
        store.flush();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"version":99}"#);
        assert!(!names(&dir).iter().any(|n| n.starts_with("library-")));
        assert!(store.problem().unwrap().contains("newer version"));
    }

    #[test]
    fn a_file_with_unreadable_tracks_keeps_the_rest_and_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let text =
            r#"{"version":1,"tracks":[7,{"track":{"path":"/a.mp3","title":"A","sources":{}}}]}"#;
        std::fs::write(&path, text).unwrap();
        let store = store(&dir);
        store.use_file(path.clone());
        assert!(store.lock().unwrap().contains("/a.mp3"));
        let copy = names(&dir)
            .into_iter()
            .find(|n| n.starts_with("library-partly-read-"))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(copy)).unwrap(),
            text
        );
        assert!(log(&dir, &store).contains("1 tracks couldn't be read"));
        assert_eq!(
            store.problem(),
            None,
            "saved as usual: the copy keeps the rest"
        );
    }

    #[test]
    fn a_second_copy_of_the_app_reads_the_library_but_never_saves_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let first = store(&dir);
        first.use_file(path.clone());
        add(&first, "/m/a.mp3");
        first.flush();

        let second = store(&dir);
        second.use_file(path.clone());
        assert!(second.lock().unwrap().contains("/m/a.mp3"));
        add(&second, "/m/b.mp3");
        second.flush();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("/m/b.mp3"));
        assert!(second.problem().unwrap().contains("Another copy"));
    }

    /// Unix only: there a folder's permissions keep its files from being
    /// read and renamed.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cant_be_read_now_is_left_as_it_is_and_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"version":1,"tracks":[]}"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();

        let store = store(&dir);
        store.use_file(path.clone());
        add(&store, "/m/a.mp3");
        store.flush();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        // Unless the system let it be read anyway (as root).
        if let Some(problem) = store.problem() {
            assert!(problem.contains("until the app starts again"), "{problem}");
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text, r#"{"version":1,"tracks":[]}"#);
            assert!(!names(&dir).iter().any(|n| n.starts_with("library-")));
        }
    }

    #[test]
    fn only_the_latest_check_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(&dir);
        let first = store.begin_check();
        assert!(store.is_latest_check(first));
        let second = store.begin_check();
        assert!(!store.is_latest_check(first));
        assert!(store.is_latest_check(second));
    }
}
