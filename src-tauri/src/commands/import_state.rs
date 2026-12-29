//! Adding music to the library in the background (milestone 21, items 10
//! and 11; the owner's answers, 2026-12-28), without Tauri, with unit
//! tests: `import.rs` wires them to the page. Each add (files and folders
//! dropped on the library, or chosen with Add Music) waits its turn; the
//! running one looks for the audio files in its folders, then reads them,
//! adding them to the library in batches as it goes, all of one add a
//! single step to undo. Cancel stops it within a file (or a folder's
//! entry), keeping the tracks read so far; the adds waiting then are
//! dropped, but one made after Cancel starts afresh once it has stopped.
//! No lock is held while a folder is searched or a file read.
//!
//! A worker thread owns the run it started (`Owner`): "it's over" is
//! published in the same lock hold that frees the run for the next add, so
//! a worker ending never touches a newer one's state.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::library::{Entry, read_entry};
use crate::tracks::scan::{audio_files_in, is_audio_file};
use crate::tracks::tags::TagMapping;

/// How adding music to the library is going (or went), for its pages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportProgress {
    /// Numbered, each newer than the last, across runs: the page keeps the
    /// newest (an answer and an event travel apart).
    pub seq: u32,
    /// Still looking for audio files in the folders given (`total` grows).
    pub looking: bool,
    /// The audio files found to add, those of the adds waiting too once
    /// they start.
    pub total: u32,
    /// Those read so far.
    pub done: u32,
    /// Of those, the tracks new to the library.
    pub added: u32,
    /// Of those, the tracks it had already.
    pub already: u32,
    /// Items that weren't audio files or folders, or couldn't be read.
    pub skipped: u32,
    /// It's over: everything added, or Cancel pressed.
    pub finished: bool,
    /// Cancel was pressed before everything was added (or it failed).
    pub cancelled: bool,
}

/// An add waiting its turn: files and folders, with their subfolders or not.
#[derive(Debug)]
struct Request {
    paths: Vec<String>,
    subfolders: bool,
}

/// The adds going on and waiting, and how they're going (or how the last
/// went), for a page that opens meanwhile. Its lock is outside the app's
/// order: never held while taking another.
#[derive(Default)]
pub struct Importing(Mutex<Run>);

/// The run going on: the worker that owns it, and its Cancel.
struct Current {
    worker: u64,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct Run {
    current: Option<Current>,
    waiting: VecDeque<Request>,
    /// The run's progress, or the last one's.
    progress: Option<ImportProgress>,
    /// The last progress's number.
    seq: u32,
    /// The last add's number (its step to undo, in the library's history).
    import: u64,
    /// The last worker's number.
    workers: u64,
}

impl Run {
    /// `progress`, numbered, as it is now.
    fn publish(&mut self, progress: &mut ImportProgress) {
        self.seq = self.seq.wrapping_add(1);
        progress.seq = self.seq;
        self.progress = Some(progress.clone());
    }

    /// A new run, on the worker `worker`: its Cancel, its progress published.
    fn start(&mut self, worker: u64) -> (Arc<AtomicBool>, ImportProgress) {
        let stop = Arc::new(AtomicBool::new(false));
        self.current = Some(Current {
            worker,
            stop: Arc::clone(&stop),
        });
        let mut progress = ImportProgress {
            looking: true,
            ..ImportProgress::default()
        };
        self.publish(&mut progress);
        (stop, progress)
    }

    /// Whether worker `worker` owns the run going on.
    fn owned_by(&self, worker: u64) -> bool {
        self.current.as_ref().is_some_and(|c| c.worker == worker)
    }
}

/// A worker thread's hold on the run it started (and those it goes on to:
/// an add made after Cancel), and the run's Cancel and progress now.
pub(super) struct Owner {
    worker: u64,
    stop: Arc<AtomicBool>,
    progress: ImportProgress,
}

impl Owner {
    /// Its number, for `import_abandon`.
    pub(super) fn worker(&self) -> u64 {
        self.worker
    }
}

/// The next step of a worker's run.
enum Turn {
    /// The next add, and its number.
    Add(Request, u64),
    /// Over (Cancel pressed, or nothing waits): what the pages should hear;
    /// and whether the worker goes on (an add made after Cancel).
    Over(ImportProgress, bool),
}

/// How often, at most, the pages hear how it's going (reading a file can
/// take a millisecond).
pub(super) const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// How often, at most, the tracks read are added to the library and the
/// pages told it changed (a large library is sent whole).
pub(super) const BATCH_EVERY: Duration = Duration::from_secs(3);

/// How often, at most, a long add has the library's file written (it's
/// written whole: tens of megabytes for a large one). An add's end always.
const SAVE_EVERY: Duration = Duration::from_secs(30);

/// When to tell the pages how it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Say {
    /// If it's been `PROGRESS_EVERY` since the last time.
    IfDue,
    /// Now: the library changed (tracks added).
    Changed,
    /// Now (an add's end).
    Now,
}

impl AppState {
    fn importing(&self) -> Result<MutexGuard<'_, Run>, CommandError> {
        self.importing.0.lock().map_err(|_| CommandError::Poisoned)
    }

    /// Whether music is being added (an Undo would take only part of it).
    pub(super) fn is_importing(&self) -> Result<bool, CommandError> {
        Ok(self.importing()?.current.is_some())
    }

    /// An add: the files and folders at `paths`, with their subfolders or
    /// not. It waits its turn; a new run's owner if none was going on (the
    /// caller starts its worker), else none.
    pub(super) fn import_queue(
        &self,
        paths: Vec<String>,
        subfolders: bool,
    ) -> Result<Option<Owner>, CommandError> {
        let mut run = self.importing()?;
        run.waiting.push_back(Request { paths, subfolders });
        if run.current.is_some() {
            return Ok(None);
        }
        run.workers += 1;
        let worker = run.workers;
        let (stop, progress) = run.start(worker);
        Ok(Some(Owner {
            worker,
            stop,
            progress,
        }))
    }

    /// How it's going, or how the last one went (none since the app started).
    pub(super) fn import_progress(&self) -> Result<Option<ImportProgress>, CommandError> {
        Ok(self.importing()?.progress.clone())
    }

    /// Cancel: the run stops within a file, keeping what it read; the adds
    /// waiting now are dropped (one made after starts once it has stopped).
    pub(super) fn import_cancel(&self) -> Result<(), CommandError> {
        let mut run = self.importing()?;
        run.waiting.clear();
        if let Some(current) = &run.current {
            current.stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Worker `worker` ended short (its thread couldn't start, or stopped):
    /// its run over, as far as it got, cancelled, the adds waiting dropped,
    /// so another may start. None if it had no run going on (it ended as
    /// it should, or a newer worker owns the run now).
    pub(super) fn import_abandon(&self, worker: u64) -> Option<ImportProgress> {
        let mut run = self.importing().ok()?;
        if !run.owned_by(worker) {
            return None;
        }
        run.current = None;
        run.waiting.clear();
        let mut over = ImportProgress {
            looking: false,
            finished: true,
            cancelled: true,
            ..run.progress.clone().unwrap_or_default()
        };
        run.publish(&mut over);
        Some(over)
    }

    /// The owner's next step, in one lock hold: the next add, or the run
    /// over (published, and the run freed for the next add, at once). Over
    /// by Cancel with an add made since waiting: a new run on this worker.
    fn next_turn(&self, owner: &mut Owner) -> Turn {
        let Ok(mut run) = self.importing() else {
            return Turn::Over(owner.progress.clone(), false);
        };
        if !run.owned_by(owner.worker) {
            return Turn::Over(owner.progress.clone(), false);
        }
        let cancelled = owner.stop.load(Ordering::Relaxed);
        if cancelled || run.waiting.is_empty() {
            let mut over = ImportProgress {
                looking: false,
                finished: true,
                cancelled,
                ..owner.progress.clone()
            };
            run.publish(&mut over);
            if run.waiting.is_empty() {
                run.current = None;
                return Turn::Over(over, false);
            }
            // An add made after Cancel: its own run, from nothing.
            (owner.stop, owner.progress) = run.start(owner.worker);
            return Turn::Over(over, true);
        }
        match run.waiting.pop_front() {
            Some(request) => {
                run.import += 1;
                Turn::Add(request, run.import)
            }
            None => Turn::Over(owner.progress.clone(), false),
        }
    }

    /// Runs the adds of `owner`'s run (started by
    /// [`import_queue`](Self::import_queue)) one after another until none
    /// waits, telling `tell` how it goes (at most every `progress_every`)
    /// and whether the library changed (tracks added: at most every
    /// `batch_every`, and at each add's end).
    pub(super) fn import_run(
        &self,
        mut owner: Owner,
        progress_every: Duration,
        batch_every: Duration,
        mut tell: impl FnMut(&ImportProgress, bool),
    ) {
        let mut told = Instant::now();
        loop {
            let (request, import) = match self.next_turn(&mut owner) {
                Turn::Add(request, import) => (request, import),
                Turn::Over(over, more) => {
                    tell(&over, false);
                    if more {
                        continue;
                    }
                    return;
                }
            };
            let mut say = |progress: &mut ImportProgress, when: Say| {
                if when == Say::IfDue && told.elapsed() < progress_every {
                    return;
                }
                told = Instant::now();
                if let Ok(mut run) = self.importing() {
                    run.publish(progress);
                }
                tell(progress, when == Say::Changed);
            };
            let Ok(mut mapping) = self.tag_mapping() else {
                self.problems()
                    .record("adding music to the library", CommandError::Poisoned);
                // Cancelled, the adds waiting with it (they'd fail alike).
                let _ = self.import_cancel();
                continue;
            };
            let stop = Arc::clone(&owner.stop);
            let progress = &mut owner.progress;
            progress.looking = true;
            let files = look_for(&request, &stop, progress, &mut say);
            progress.looking = false;
            let (mut batch, mut batched, mut saved) = (Vec::new(), Instant::now(), Instant::now());
            for file in files {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                match read_entry(&file, &mapping) {
                    Some(entry) => batch.push(entry),
                    None => progress.skipped += 1,
                }
                progress.done += 1;
                let mut when = Say::IfDue;
                if batched.elapsed() >= batch_every {
                    let save = saved.elapsed() >= SAVE_EVERY;
                    if self.keep_batch(&mut batch, import, &mut mapping, progress, save) {
                        when = Say::Changed;
                    }
                    batched = Instant::now();
                    if save {
                        saved = Instant::now();
                    }
                }
                say(progress, when);
            }
            let added = self.keep_batch(&mut batch, import, &mut mapping, progress, true);
            say(progress, if added { Say::Changed } else { Say::Now });
        }
    }

    /// The tracks read so far for import `import` into the library (those
    /// it hasn't), its step to undo; counted into `progress`. Read with a
    /// mapping the DJ has changed since (`mapping`, then the new one for
    /// the rest), kept without their stamps, to be read again at the next
    /// look. The library's file written (`save`), else later. Whether any
    /// were added.
    fn keep_batch(
        &self,
        batch: &mut Vec<Entry>,
        import: u64,
        mapping: &mut TagMapping,
        progress: &mut ImportProgress,
        save: bool,
    ) -> bool {
        if batch.is_empty() {
            return false;
        }
        if let Ok(now) = self.tag_mapping()
            && now != *mapping
        {
            for entry in batch.iter_mut() {
                entry.stamp = None;
            }
            *mapping = now;
        }
        let read = batch.len();
        let added = match self.library_locked() {
            Ok(mut library) => library.add_to(std::mem::take(batch), mapping, import),
            Err(err) => {
                self.problems().record("adding music to the library", err);
                batch.clear();
                progress.skipped += count(read);
                return false;
            }
        };
        if added > 0 && save {
            self.library().changed();
        }
        progress.added += count(added);
        progress.already += count(read - added);
        added > 0
    }
}

/// The audio files `request` names, and in its folders, each once,
/// sorted (a folder's in path order), counting them into `progress` as
/// they're found (an item that isn't audio is skipped). Stops at once with
/// `stop`.
fn look_for(
    request: &Request,
    stop: &AtomicBool,
    progress: &mut ImportProgress,
    say: &mut impl FnMut(&mut ImportProgress, Say),
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for path in request.paths.iter().map(Path::new) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let found: Box<dyn Iterator<Item = PathBuf>> = if path.is_dir() {
            Box::new(audio_files_in(path, request.subfolders, stop))
        } else if is_audio_file(path) {
            Box::new(std::iter::once(path.to_owned()))
        } else {
            progress.skipped += 1;
            continue;
        };
        for file in found {
            if seen.insert(file.clone()) {
                files.push(file);
                progress.total += 1;
                say(progress, Say::IfDue);
            }
        }
    }
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::history::Way;

    /// `names` copied from the tagged MP3 fixture into `dir`: their paths.
    fn tracks(dir: &Path, names: &[&str]) -> Vec<String> {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.mp3");
        names
            .iter()
            .map(|name| {
                let path = dir.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::copy(&fixture, &path).unwrap();
                path.to_string_lossy().into_owned()
            })
            .collect()
    }

    /// Runs what's queued, every progress told (and whether the library changed).
    fn run(state: &AppState, owner: Owner) -> Vec<(ImportProgress, bool)> {
        let mut told = Vec::new();
        state.import_run(
            owner,
            Duration::ZERO,
            Duration::ZERO,
            |progress, changed| {
                told.push((progress.clone(), changed));
            },
        );
        told
    }

    fn paths(state: &AppState) -> Vec<String> {
        state
            .library_locked()
            .unwrap()
            .view()
            .tracks
            .into_iter()
            .map(|t| t.path)
            .collect()
    }

    #[test]
    fn adds_a_folders_tracks_and_its_subfolders_saying_how_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        tracks(
            dir.path(),
            &["a.mp3", "b.mp3", "sub/c.mp3", ".hidden/d.mp3"],
        );
        let state = AppState::for_tests();
        let folder = dir.path().to_string_lossy().into_owned();
        let owner = state
            .import_queue(vec![folder, "/x/notes.pdf".into()], true)
            .unwrap()
            .unwrap();
        let told = run(&state, owner);
        let (last, _) = told.last().unwrap();
        assert_eq!(
            (
                last.total,
                last.done,
                last.added,
                last.already,
                last.skipped
            ),
            (3, 3, 3, 0, 1)
        );
        assert!(last.finished && !last.cancelled && !last.looking);
        // It looked first (the count growing), then read.
        assert!(
            told.iter()
                .any(|(p, _)| p.looking && p.total > 0 && p.done == 0)
        );
        assert!(told.iter().any(|(_, changed)| *changed));
        assert_eq!(paths(&state).len(), 3);
        assert_eq!(state.import_progress().unwrap().as_ref(), Some(last));
        // Each told progress newer than the last.
        assert!(told.windows(2).all(|w| w[0].0.seq < w[1].0.seq));
    }

    #[test]
    fn an_add_in_batches_is_one_step_to_undo() {
        let dir = tempfile::tempdir().unwrap();
        let files = tracks(dir.path(), &["a.mp3", "b.mp3", "c.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(files, false).unwrap().unwrap();
        // A batch after each file (`BATCH_EVERY` zero): one step all the same.
        run(&state, owner);
        assert_eq!(paths(&state).len(), 3);
        state.library_locked().unwrap().step(Way::Undo, |_| false);
        assert!(paths(&state).is_empty());
    }

    #[test]
    fn a_second_add_waits_its_turn_the_count_taking_both() {
        let dir = tempfile::tempdir().unwrap();
        let first = tracks(dir.path(), &["a.mp3", "b.mp3"]);
        let second = tracks(dir.path(), &["c.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(first, false).unwrap().unwrap();
        assert!(
            state.import_queue(second, false).unwrap().is_none(),
            "it waits"
        );
        let told = run(&state, owner);
        let (last, _) = told.last().unwrap();
        assert_eq!((last.total, last.added), (3, 3));
        // Two adds: two steps.
        state.library_locked().unwrap().step(Way::Undo, |_| false);
        assert_eq!(paths(&state).len(), 2);
        // Over: the next add starts a run of its own.
        assert!(state.import_queue(vec![], false).unwrap().is_some());
    }

    #[test]
    fn cancel_keeps_what_was_read_and_drops_the_adds_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let first = tracks(dir.path(), &["a.mp3", "b.mp3", "c.mp3"]);
        let second = tracks(dir.path(), &["d.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(first, false).unwrap().unwrap();
        state.import_queue(second, false).unwrap();
        let mut seen = 0;
        state.import_run(owner, Duration::ZERO, Duration::ZERO, |progress, _| {
            // Cancel once the first track is read.
            if progress.done == 1 && seen == 0 {
                seen = 1;
                state.import_cancel().unwrap();
            }
        });
        let last = state.import_progress().unwrap().unwrap();
        assert!(last.finished && last.cancelled);
        assert_eq!(
            paths(&state).len(),
            1,
            "the track read is kept, the rest not read"
        );
        assert_eq!(last.total, 3, "the add waiting never started");
    }

    #[test]
    fn a_run_that_ends_short_is_over_cancelled_and_another_may_start() {
        let state = AppState::for_tests();
        let owner = state.import_queue(vec![], false).unwrap().unwrap();
        let over = state.import_abandon(owner.worker()).unwrap();
        assert!(over.finished && over.cancelled);
        assert!(state.import_abandon(owner.worker()).is_none(), "once");
        assert!(state.import_queue(vec![], false).unwrap().is_some());
    }

    #[test]
    fn an_add_made_after_cancel_is_added_once_the_cancelled_one_stops() {
        let dir = tempfile::tempdir().unwrap();
        let wrong = tracks(dir.path(), &["a.mp3", "b.mp3", "c.mp3"]);
        let right = tracks(dir.path(), &["x.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(wrong, false).unwrap().unwrap();
        let mut told = Vec::new();
        let mut right = Some(right);
        state.import_run(owner, Duration::ZERO, Duration::ZERO, |progress, _| {
            told.push(progress.clone());
            // After the wrong add's first track: Cancel, then the right one.
            if progress.done == 1
                && !progress.finished
                && let Some(right) = right.take()
            {
                state.import_cancel().unwrap();
                assert!(
                    state.import_queue(right, false).unwrap().is_none(),
                    "it waits"
                );
            }
        });
        let ends: Vec<&ImportProgress> = told.iter().filter(|p| p.finished).collect();
        assert_eq!(ends.len(), 2, "the cancelled run, then the new one");
        assert!(ends[0].cancelled && !ends[1].cancelled);
        assert_eq!(
            (ends[1].total, ends[1].added),
            (1, 1),
            "counted from nothing"
        );
        let added = paths(&state);
        assert_eq!(
            added.len(),
            2,
            "the track read before Cancel, and the right one"
        );
        assert!(added.iter().any(|p| p.ends_with("x.mp3")));
        assert!(!state.is_importing().unwrap());
    }

    #[test]
    fn a_worker_ending_never_touches_a_newer_run() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::for_tests();
        let old = state.import_queue(vec![], false).unwrap().unwrap();
        // Its run over (nothing waits): the next add starts another.
        let worker = old.worker();
        run(&state, old);
        let new = state
            .import_queue(tracks(dir.path(), &["a.mp3"]), false)
            .unwrap()
            .unwrap();
        // The old thread's guard, dropped late: the new run is left alone.
        assert!(state.import_abandon(worker).is_none());
        state.import_cancel().unwrap();
        let told = run(&state, new);
        assert!(told.last().unwrap().0.cancelled, "its Cancel reached it");
    }

    #[test]
    fn a_walk_through_a_folder_without_audio_stops_at_once_on_cancel() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..50 {
            std::fs::write(dir.path().join(format!("{n}.txt")), b"not audio").unwrap();
        }
        let state = AppState::for_tests();
        let folder = dir.path().to_string_lossy().into_owned();
        let owner = state
            .import_queue(vec![folder.clone(), folder], true)
            .unwrap()
            .unwrap();
        state.import_cancel().unwrap();
        let told = run(&state, owner);
        let (last, _) = told.last().unwrap();
        assert!(last.finished && last.cancelled);
        assert_eq!(last.total, 0);
    }

    #[test]
    fn tracks_read_with_a_mapping_changed_since_are_read_again_at_the_next_look() {
        let dir = tempfile::tempdir().unwrap();
        let files = tracks(dir.path(), &["a.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(files, false).unwrap().unwrap();
        let mut changed = false;
        state.import_run(
            owner,
            Duration::ZERO,
            Duration::from_secs(3600),
            |progress, _| {
                // Read, not kept yet: the DJ changes the tag mapping.
                if progress.done == 1 && !changed {
                    changed = true;
                    let mut mapping = crate::tracks::tags::TagMapping::default();
                    mapping.title.clear();
                    state
                        .settings()
                        .unwrap()
                        .update(|s| s.tag_mapping = mapping)
                        .unwrap();
                }
            },
        );
        let library = state.library_locked().unwrap();
        assert_eq!(library.entries().next().unwrap().stamp, None);
    }

    #[test]
    fn nothing_new_tells_the_pages_nothing_changed() {
        let dir = tempfile::tempdir().unwrap();
        let files = tracks(dir.path(), &["a.mp3"]);
        let state = AppState::for_tests();
        let owner = state.import_queue(files.clone(), false).unwrap().unwrap();
        run(&state, owner);
        // The same again: all in it already.
        let owner = state.import_queue(files, false).unwrap().unwrap();
        let told = run(&state, owner);
        assert!(told.iter().all(|(_, changed)| !changed));
        assert_eq!(told.last().unwrap().0.already, 1);
    }
}
