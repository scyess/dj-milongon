//! A recovery copy of unsaved edits (Vibe Check REL-02), in the app's own
//! folder (`recovery/`). Two copies, never mixed up:
//!
//! - **This run's** (`recovery.milonga`): the open milonga, written a
//!   moment after each change while it has unsaved changes (and as the app
//!   exits), removed once it hasn't (saved, replaced by another, or its
//!   changes discarded). So it's only left if the app ended with unsaved
//!   changes: a crash, a forced quit, ⌘Q.
//! - **The earlier run's** (`earlier.milonga`): at startup, a copy the last
//!   run left becomes this one, offered to the DJ, and kept as it is until
//!   restored or discarded (another crash first: it's offered again).
//!   Nothing is restored without asking.
//!
//! Each `.milonga` is in the usual file format (one written by a newer app
//! is refused, as usual), with a `.json` beside it saying where the milonga
//! is saved, if it is. Written by a background thread, never while a lock
//! is held.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::milonga::file::{self, FileError};
use crate::milonga::model::Milonga;
use crate::problems::ProblemLog;

/// How long after the last change this run's copy is written.
pub const QUIET: Duration = Duration::from_secs(1);
/// A stream of changes (dragging a color) is written at least this often.
pub const MAX_WAIT: Duration = Duration::from_secs(10);
/// How long `clear_now` and `flush` wait for the writer.
const WAIT: Duration = Duration::from_secs(2);

/// One of the two copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// This run's.
    Current,
    /// The earlier run's, offered to the DJ.
    Earlier,
}

impl Slot {
    fn stem(self) -> &'static str {
        match self {
            Slot::Current => "recovery",
            Slot::Earlier => "earlier",
        }
    }

    fn milonga(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.milonga", self.stem()))
    }

    fn about(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.json", self.stem()))
    }
}

/// The open milonga with unsaved changes, and where it's saved, if it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub milonga: Milonga,
    pub path: Option<PathBuf>,
}

/// The `.json` beside a copy.
#[derive(Serialize, Deserialize)]
struct About {
    path: Option<PathBuf>,
}

/// Writes a copy: where it's saved first, then the milonga (each whole or
/// not at all), so a copy that's there is complete.
pub fn write(dir: &Path, slot: Slot, snapshot: &Snapshot) -> Result<(), RecoveryError> {
    std::fs::create_dir_all(dir)?;
    let about = serde_json::to_string(&About {
        path: snapshot.path.clone(),
    })
    .map_err(std::io::Error::other)?;
    let temp = dir.join(format!(".{}.json.tmp", slot.stem()));
    std::fs::write(&temp, about)?;
    std::fs::rename(&temp, slot.about(dir))?;
    file::save(&slot.milonga(dir), &snapshot.milonga)?;
    Ok(())
}

/// A copy, if it's there. A milonga written by a newer app is refused, as
/// when opening one.
pub fn read(dir: &Path, slot: Slot) -> Result<Option<Snapshot>, RecoveryError> {
    let milonga_path = slot.milonga(dir);
    if !milonga_path.is_file() {
        return Ok(None);
    }
    let milonga = file::load(&milonga_path)?;
    let path = std::fs::read_to_string(slot.about(dir))
        .ok()
        .and_then(|text| serde_json::from_str::<About>(&text).ok())
        .and_then(|about| about.path);
    Ok(Some(Snapshot { milonga, path }))
}

/// Whether a copy is there (without reading it).
pub fn exists(dir: &Path, slot: Slot) -> bool {
    slot.milonga(dir).is_file()
}

/// Removes a copy (nothing there is fine). The milonga goes first: without
/// it, what's left isn't a copy.
pub fn remove(dir: &Path, slot: Slot) -> std::io::Result<()> {
    for path in [slot.milonga(dir), slot.about(dir)] {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    Ok(())
}

/// Moves a copy aside, as `<what>-<seconds since 1970>.milonga` (never
/// over another), so it isn't lost and doesn't block anything.
fn set_aside(dir: &Path, slot: Slot, what: &str) -> std::io::Result<PathBuf> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut aside = dir.join(format!("{what}-{seconds}.milonga"));
    let mut n = 1;
    while aside.exists() {
        aside = dir.join(format!("{what}-{seconds}-{n}.milonga"));
        n += 1;
    }
    std::fs::rename(slot.milonga(dir), &aside)?;
    match std::fs::remove_file(slot.about(dir)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    Ok(aside)
}

/// Locks the recovery folder for this copy of the app (`recovery/lock`),
/// or says why it can't.
fn lock_folder(dir: &Path) -> std::io::Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "another copy of the app is using it",
        )),
        Err(std::fs::TryLockError::Error(err)) => Err(err),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl RecoveryError {
    /// What went wrong, without the copy's content (a parse error can
    /// quote it: a title, a track's path): for the problem log.
    pub fn kind(&self) -> String {
        match self {
            RecoveryError::File(FileError::NewerSchema { .. }) => {
                "written by a newer version of the app".into()
            }
            RecoveryError::File(FileError::Parse(_) | FileError::Invalid(_)) => "damaged".into(),
            RecoveryError::File(FileError::Io { source, .. }) | RecoveryError::Io(source) => {
                source.kind().to_string()
            }
            RecoveryError::File(FileError::TooLarge) => "too large".into(),
            RecoveryError::File(_) => "could not be read".into(),
        }
    }
}

enum Message {
    UseDir(PathBuf),
    /// The milonga now, if it has unsaved changes; `None` if it hasn't.
    /// Boxed: a milonga is large beside the other messages (like holding
    /// it by reference in Java), and every message is the largest's size.
    Changed(Option<Box<Snapshot>>),
    /// Removes this run's copy, then answers.
    Clear(Sender<()>),
    /// Writes a change still waiting, then answers.
    Flush(Sender<()>),
}

/// Keeps the recovery copies, from any thread; cheap to clone.
#[derive(Clone)]
pub struct RecoveryCopy {
    sender: Sender<Message>,
    /// Set only once this copy of the app holds the folder's lock.
    dir: Arc<OnceLock<PathBuf>>,
    /// The folder's lock, held for the life of the app (the system lets it
    /// go when the app ends, a crash included).
    lock: Arc<OnceLock<std::fs::File>>,
    log: ProblemLog,
}

impl RecoveryCopy {
    /// Starts the writer thread: a change waits until `quiet` passes with
    /// no newer one (or `max_wait` since the first one waiting), then is
    /// written. Its failures go to `log`.
    pub fn start(log: ProblemLog, quiet: Duration, max_wait: Duration) -> Self {
        let (sender, receiver) = mpsc::channel();
        let thread_log = log.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("recovery".into())
            .spawn(move || write_until_closed(receiver, &thread_log, quiet, max_wait))
        {
            log.record("starting the recovery copy", err);
        }
        Self {
            sender,
            dir: Arc::new(OnceLock::new()),
            lock: Arc::new(OnceLock::new()),
            log,
        }
    }

    /// Keeps the copies in `dir` from now on (only the first folder given
    /// counts). A copy the last run left becomes the one offered. If one
    /// was still offered (the run before never answered), it's set aside:
    /// the newer one is offered.
    ///
    /// The folder is locked first: if another copy of the app has it (one
    /// the single-instance plugin missed: another user account on the
    /// Mac, a copy run as administrator on Windows), this one keeps no
    /// copy of unsaved changes at all, rather than touch the other's.
    pub fn use_dir(&self, dir: PathBuf) {
        if self.dir.get().is_some() {
            return;
        }
        match lock_folder(&dir) {
            Ok(lock) => {
                let _ = self.lock.set(lock);
            }
            Err(err) => {
                self.log.record(
                    "using the recovery folder",
                    format!("{err}: this copy of the app keeps no copy of unsaved changes"),
                );
                return;
            }
        }
        if self.dir.set(dir.clone()).is_err() {
            return;
        }
        if exists(&dir, Slot::Current) {
            if exists(&dir, Slot::Earlier)
                && let Err(err) = set_aside(&dir, Slot::Earlier, "older")
            {
                self.log.record("setting an older recovery copy aside", err);
            }
            if let Err(err) =
                std::fs::rename(Slot::Current.milonga(&dir), Slot::Earlier.milonga(&dir)).and_then(
                    |()| {
                        std::fs::rename(Slot::Current.about(&dir), Slot::Earlier.about(&dir))
                            .or_else(|err| match err.kind() {
                                std::io::ErrorKind::NotFound => Ok(()),
                                _ => Err(err),
                            })
                    },
                )
            {
                self.log.record("keeping the last run's recovery copy", err);
            }
        }
        let _ = self.sender.send(Message::UseDir(dir));
    }

    /// The earlier run's unsaved changes, if any, to offer. One that can't
    /// be read is set aside (`unreadable-….milonga`) and recorded.
    pub fn offer(&self) -> Option<Snapshot> {
        let dir = self.dir.get()?;
        match read(dir, Slot::Earlier) {
            Ok(snapshot) => snapshot,
            Err(err) => {
                self.log
                    .record("reading the last run's recovery copy", err.kind());
                if let Err(err) = set_aside(dir, Slot::Earlier, "unreadable") {
                    self.log.record("setting the recovery copy aside", err);
                }
                None
            }
        }
    }

    /// The earlier run's copy was restored or discarded: it goes.
    pub fn discard_offer(&self) {
        if let Some(dir) = self.dir.get()
            && let Err(err) = remove(dir, Slot::Earlier)
        {
            self.log
                .record("removing the last run's recovery copy", err);
        }
    }

    /// The open milonga changed: `Some` while it has unsaved changes,
    /// `None` once it hasn't (this run's copy then goes).
    pub fn changed(&self, snapshot: Option<Snapshot>) {
        let _ = self.sender.send(Message::Changed(snapshot.map(Box::new)));
    }

    /// Removes this run's copy, and waits (briefly) until it's gone: the
    /// DJ discarded the changes, and the app may be about to quit.
    pub fn clear_now(&self) {
        let (done, wait) = mpsc::channel();
        if self.sender.send(Message::Clear(done)).is_ok() {
            let _ = wait.recv_timeout(WAIT);
        }
    }

    /// Writes a change still waiting, at once, and waits (briefly) until
    /// it's written: as the app exits (⌘Q doesn't wait for anything).
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(WAIT);
        }
    }
}

/// The writer thread: keeps this run's copy, writing the latest change
/// once `quiet` passes with no newer one (or `max_wait` since the first
/// waiting), removing the copy at once when nothing's unsaved.
fn write_until_closed(
    messages: Receiver<Message>,
    log: &ProblemLog,
    quiet: Duration,
    max_wait: Duration,
) {
    let mut dir: Option<PathBuf> = None;
    // The latest change waiting, and since when changes have been waiting.
    let mut waiting: Option<(Snapshot, Instant)> = None;
    let write_waiting = |dir: &Option<PathBuf>, waiting: &mut Option<(Snapshot, Instant)>| {
        if let Some(dir) = dir
            && let Some((snapshot, _)) = waiting.take()
            && let Err(err) = write(dir, Slot::Current, &snapshot)
        {
            log.record("keeping a recovery copy of unsaved changes", err.kind());
        }
    };
    let remove_copy = |dir: &Option<PathBuf>| {
        if let Some(dir) = dir
            && let Err(err) = remove(dir, Slot::Current)
        {
            log.record("removing the recovery copy", err);
        }
    };
    loop {
        let message = match &waiting {
            Some((_, since)) => {
                let left = max_wait.saturating_sub(since.elapsed());
                match messages.recv_timeout(quiet.min(left)) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => {
                        write_waiting(&dir, &mut waiting);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        write_waiting(&dir, &mut waiting);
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
            Message::UseDir(new) => dir = Some(new),
            Message::Changed(Some(snapshot)) => {
                let since = waiting.take().map_or_else(Instant::now, |(_, since)| since);
                waiting = Some((*snapshot, since));
            }
            Message::Changed(None) => {
                waiting = None;
                remove_copy(&dir);
            }
            Message::Clear(done) => {
                waiting = None;
                remove_copy(&dir);
                let _ = done.send(());
            }
            Message::Flush(done) => {
                write_waiting(&dir, &mut waiting);
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Long enough never to pass during a test: writes happen on `flush`.
    const NEVER: Duration = Duration::from_secs(3600);

    fn saturday() -> Snapshot {
        let mut milonga = Milonga::default();
        milonga.set_fade_ms(4500);
        Snapshot {
            milonga,
            path: Some(PathBuf::from("/music/Saturday.milonga")),
        }
    }

    fn copy_in(dir: &tempfile::TempDir, quiet: Duration, max_wait: Duration) -> RecoveryCopy {
        let copy = RecoveryCopy::start(ProblemLog::start(), quiet, max_wait);
        copy.use_dir(dir.path().to_path_buf());
        copy
    }

    /// Waits (up to 2 s) until `done` holds.
    fn eventually(done: impl Fn() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done()
    }

    #[test]
    fn a_copy_written_is_read_back_with_where_it_was_saved() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), Slot::Current, &saturday()).unwrap();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), Some(saturday()));
        assert_eq!(read(dir.path(), Slot::Earlier).unwrap(), None);
        // Never saved: no path.
        let untitled = Snapshot {
            path: None,
            ..saturday()
        };
        write(dir.path(), Slot::Current, &untitled).unwrap();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), Some(untitled));
    }

    #[test]
    fn a_removed_copy_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), Slot::Current, &saturday()).unwrap();
        remove(dir.path(), Slot::Current).unwrap();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), None);
        // Removing nothing is fine.
        remove(dir.path(), Slot::Current).unwrap();
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn the_latest_change_is_written_once_its_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let copy = copy_in(&dir, NEVER, NEVER);
        let mut later = saturday();
        later.milonga.set_fade_ms(6000);
        copy.changed(Some(saturday()));
        copy.changed(Some(later.clone()));
        copy.flush();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), Some(later));
        // And with a short quiet time, by itself.
        let dir = tempfile::tempdir().unwrap();
        let copy = copy_in(&dir, Duration::from_millis(20), NEVER);
        copy.changed(Some(saturday()));
        assert!(eventually(|| exists(dir.path(), Slot::Current)));
    }

    #[test]
    fn a_stream_of_changes_is_still_written_now_and_then() {
        let dir = tempfile::tempdir().unwrap();
        let copy = copy_in(&dir, NEVER, Duration::from_millis(50));
        let path = dir.path().to_path_buf();
        let streaming = std::thread::spawn(move || {
            for _ in 0..100 {
                copy.changed(Some(saturday()));
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        assert!(eventually(|| exists(&path, Slot::Current)));
        streaming.join().unwrap();
    }

    #[test]
    fn saved_or_discarded_changes_remove_this_runs_copy_only() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), Slot::Earlier, &saturday()).unwrap();
        let copy = copy_in(&dir, NEVER, NEVER);
        copy.changed(Some(saturday()));
        copy.flush();
        assert!(exists(dir.path(), Slot::Current));
        // Saved (no unsaved changes): gone.
        copy.changed(None);
        copy.flush();
        assert!(!exists(dir.path(), Slot::Current));
        // A change, then discarded before it was written: never written.
        copy.changed(Some(saturday()));
        copy.clear_now();
        copy.flush();
        assert!(!exists(dir.path(), Slot::Current));
        // The earlier run's copy is untouched by all that.
        assert_eq!(read(dir.path(), Slot::Earlier).unwrap(), Some(saturday()));
    }

    #[test]
    fn the_last_runs_copy_is_offered_until_restored_or_discarded() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), Slot::Current, &saturday()).unwrap();
        let copy = copy_in(&dir, NEVER, NEVER);
        assert!(!exists(dir.path(), Slot::Current), "moved, to be offered");
        assert_eq!(copy.offer(), Some(saturday()));
        // This run's changes are kept meanwhile, apart from it.
        let mut today = saturday();
        today.milonga.set_fade_ms(9000);
        copy.changed(Some(today.clone()));
        copy.flush();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), Some(today));
        assert_eq!(copy.offer(), Some(saturday()));
        copy.discard_offer();
        assert_eq!(copy.offer(), None);
        // A second folder is ignored.
        copy.use_dir(dir.path().join("elsewhere"));
        assert!(!dir.path().join("elsewhere").exists());
    }

    #[test]
    fn a_copy_never_answered_is_set_aside_for_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut newer = saturday();
        newer.milonga.set_fade_ms(9000);
        write(dir.path(), Slot::Earlier, &saturday()).unwrap();
        write(dir.path(), Slot::Current, &newer).unwrap();
        let copy = copy_in(&dir, NEVER, NEVER);
        assert_eq!(copy.offer(), Some(newer));
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("older-"))
            .collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(
            file::load(&dir.path().join(&aside[0])).unwrap().fade_ms(),
            4500
        );
    }

    #[test]
    fn a_second_copy_of_the_app_leaves_the_first_ones_copies_alone() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), Slot::Current, &saturday()).unwrap();
        let first = copy_in(&dir, NEVER, NEVER);
        assert_eq!(first.offer(), Some(saturday()));
        let mut tonight = saturday();
        tonight.milonga.set_fade_ms(9000);
        first.changed(Some(tonight.clone()));
        first.flush();

        // A second copy (the single-instance plugin missed it): it offers
        // nothing, writes nothing, removes nothing.
        let second = copy_in(&dir, NEVER, NEVER);
        assert_eq!(second.offer(), None);
        second.changed(None);
        second.clear_now();
        second.discard_offer();
        second.flush();
        assert_eq!(read(dir.path(), Slot::Current).unwrap(), Some(tonight));
        assert_eq!(first.offer(), Some(saturday()));

        // Once the first is gone, the folder can be used again.
        drop(first);
        let third = copy_in(&dir, NEVER, NEVER);
        assert!(third.offer().is_some());
    }

    #[test]
    fn an_unreadable_copy_is_set_aside_and_recorded_without_its_content() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            Slot::Earlier.milonga(dir.path()),
            "schemaVersion: 999\ntitle: Secret Sunday\n",
        )
        .unwrap();
        std::fs::write(Slot::Earlier.about(dir.path()), "{}").unwrap();
        let log = ProblemLog::start();
        log.use_dir(dir.path().join("logs"));
        let copy = RecoveryCopy::start(log.clone(), NEVER, NEVER);
        copy.use_dir(dir.path().to_path_buf());
        assert_eq!(copy.offer(), None);
        assert!(!exists(dir.path(), Slot::Earlier));
        assert!(!Slot::Earlier.about(dir.path()).exists());
        let aside = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("unreadable-"))
            .count();
        assert_eq!(aside, 1);
        log.flush();
        let text = std::fs::read_to_string(dir.path().join("logs/problems.log")).unwrap();
        assert!(
            text.contains("reading the last run's recovery copy: written by a newer version"),
            "{text}"
        );
        assert!(!text.contains("Secret"), "no content in the log");
    }

    #[test]
    fn a_copy_that_cant_be_written_is_recorded_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("recovery");
        std::fs::write(&blocked, "").unwrap();
        let log = ProblemLog::start();
        log.use_dir(dir.path().join("logs"));
        let copy = RecoveryCopy::start(log.clone(), NEVER, NEVER);
        copy.use_dir(blocked.clone());
        copy.changed(Some(saturday()));
        copy.flush();
        log.flush();
        let text = std::fs::read_to_string(dir.path().join("logs/problems.log")).unwrap();
        assert!(text.contains("using the recovery folder"), "{text}");
        assert!(blocked.is_file());
    }

    #[test]
    fn errors_are_named_by_their_kind() {
        let parse = RecoveryError::File(FileError::Parse("title: Secret".into()));
        assert_eq!(parse.kind(), "damaged");
        let io = RecoveryError::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert_eq!(io.kind(), "permission denied");
        let write = RecoveryError::File(FileError::Write("x".into()));
        assert_eq!(write.kind(), "could not be read");
    }
}
