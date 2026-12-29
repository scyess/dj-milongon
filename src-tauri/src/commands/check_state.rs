//! Looking at the library's files again (at each start, and after the tag
//! mapping changed: every file read again) in the background, in batches
//! (milestone 21; the owner's choice, 2026-12-28, "Option C"), without
//! Tauri, with unit tests: `library_check.rs` wires them to the page. The
//! rows the page shows are looked at first; what's found is kept batch by
//! batch, and the pages told at most every few seconds (or at once for a
//! row they show). Cancel stops it between batches, keeping what's left
//! for Resume; a newer check (another tag mapping) takes over from an
//! older one. No lock is held while a file is looked at.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::library::check::{ToCheck, check};

/// How looking at the library's files is going (or went), for its pages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckProgress {
    /// Numbered, each newer than the last, across checks: the page keeps
    /// the newest.
    pub seq: u32,
    /// The files to look at (those of a check resumed too).
    pub total: u32,
    /// Those looked at so far.
    pub done: u32,
    /// Every file's tags are read again (the tag mapping changed): slower.
    pub reading: bool,
    /// It's over: every file looked at, or Cancel pressed.
    pub finished: bool,
    /// Cancel was pressed before every file was looked at: Resume goes on.
    pub cancelled: bool,
}

/// The check going on, if any, the files a cancelled one left, and how
/// it's going (or went), for a page that opens meanwhile. Its lock is
/// outside the app's order: never held while taking another.
#[derive(Default)]
pub struct Checking(Mutex<CheckRun>);

#[derive(Default)]
struct CheckRun {
    /// The running check: its number (`LibraryStore::begin_check`) and its
    /// Cancel. Only that check ends it (`check_run`, `check_abandon`): an
    /// older one, stopped by it, leaves it alone.
    running: Option<(u64, Arc<AtomicBool>)>,
    /// The files a cancelled check didn't look at: Resume looks at them.
    rest: Option<ToCheck>,
    /// The rows the page shows: looked at first.
    first: Vec<String>,
    progress: Option<CheckProgress>,
    /// The last progress's number.
    seq: u32,
}

impl CheckRun {
    /// Whether check `number` is the one running.
    fn runs(&self, number: u64) -> bool {
        self.running.as_ref().is_some_and(|(n, _)| *n == number)
    }

    /// `progress`, numbered, as it is now.
    fn publish(&mut self, progress: &mut CheckProgress) {
        self.seq = self.seq.wrapping_add(1);
        progress.seq = self.seq;
        self.progress = Some(progress.clone());
    }
}

/// A check to run: its number (a newer one stops it), its files, and its
/// Cancel.
pub(super) struct CheckJob {
    pub(super) number: u64,
    files: ToCheck,
    stop: Arc<AtomicBool>,
    progress: CheckProgress,
}

/// How often, at most, the pages hear how it's going.
pub(super) const CHECK_PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// How often, at most, the pages are told the library changed (sent
/// whole): a row they show, at once.
pub(super) const CHECK_NEWS_EVERY: Duration = Duration::from_secs(3);

/// How many files a batch looks at: a few milliseconds' work when only
/// looking (is it there, has it changed?), more when every file's tags are
/// read again. Cancel and the rows in view wait for a batch at most.
fn batch_size(reading: bool) -> usize {
    if reading { 25 } else { 200 }
}

impl AppState {
    fn checking(&self) -> Result<MutexGuard<'_, CheckRun>, CommandError> {
        self.checking.0.lock().map_err(|_| CommandError::Poisoned)
    }

    /// A new check of every file (at startup, or after the tag mapping
    /// changed: a check going on stops); none if the library is empty.
    pub(super) fn check_begin(&self) -> Result<Option<CheckJob>, CommandError> {
        let number = self.library().begin_check();
        let files = {
            let mapping = self.tag_mapping()?;
            self.library_locked()?.to_check(&mapping)
        };
        let mut run = self.checking()?;
        run.rest = None;
        if files.is_empty() {
            return Ok(None);
        }
        let stop = Arc::new(AtomicBool::new(false));
        run.running = Some((number, Arc::clone(&stop)));
        let mut progress = CheckProgress {
            total: count(files.len()),
            reading: files.reads_all(),
            ..CheckProgress::default()
        };
        run.publish(&mut progress);
        Ok(Some(CheckJob {
            number,
            files,
            stop,
            progress,
        }))
    }

    /// Resume: a cancelled check goes on with the files it left; none if
    /// there are none (or one runs, which goes on undisturbed).
    pub(super) fn check_resume(&self) -> Result<Option<CheckJob>, CommandError> {
        let mut run = self.checking()?;
        if run.running.is_some() {
            return Ok(None);
        }
        let Some(files) = run.rest.take() else {
            return Ok(None);
        };
        // Numbered only now, decided (a number stops the check before it).
        let number = self.library().begin_check();
        let stop = Arc::new(AtomicBool::new(false));
        run.running = Some((number, Arc::clone(&stop)));
        let mut progress = CheckProgress {
            finished: false,
            cancelled: false,
            ..run.progress.clone().unwrap_or_default()
        };
        run.publish(&mut progress);
        Ok(Some(CheckJob {
            number,
            files,
            stop,
            progress,
        }))
    }

    /// Cancel: the check stops after its batch, keeping the files left for
    /// Resume. Nothing, if none runs.
    pub(super) fn check_cancel(&self) -> Result<(), CommandError> {
        if let Some((_, stop)) = &self.checking()?.running {
            stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// The rows the page shows now: looked at first, if not yet.
    pub(super) fn check_first(&self, paths: Vec<String>) -> Result<(), CommandError> {
        self.checking()?.first = paths;
        Ok(())
    }

    /// How it's going, or how the last check went (none since the app started).
    pub(super) fn check_progress(&self) -> Result<Option<CheckProgress>, CommandError> {
        Ok(self.checking()?.progress.clone())
    }

    /// Check `number` ended short (its thread couldn't start, or stopped):
    /// over, so another may start. None if it isn't the one running (it
    /// ended as it should, or a newer one runs).
    pub(super) fn check_abandon(&self, number: u64) -> Option<CheckProgress> {
        let mut run = self.checking().ok()?;
        if !run.runs(number) {
            return None;
        }
        run.running = None;
        run.first.clear();
        let mut over = CheckProgress {
            finished: true,
            ..run.progress.clone().unwrap_or_default()
        };
        run.publish(&mut over);
        Some(over)
    }

    /// Runs `job`, batch after batch, telling `tell` how it goes (at most
    /// every `progress_every`) and whether what the pages show changed (at
    /// most every `news_every`, but at once for a row they show, and at the
    /// end). A newer check makes it stop at once, its findings dropped.
    pub(super) fn check_run(
        &self,
        job: CheckJob,
        progress_every: Duration,
        news_every: Duration,
        mut tell: impl FnMut(&CheckProgress, bool),
    ) {
        let CheckJob {
            number,
            mut files,
            stop,
            mut progress,
        } = job;
        let size = batch_size(files.reads_all());
        let newer = || !self.library().is_latest_check(number);
        let (mut told, mut news_told, mut news) = (Instant::now(), Instant::now(), false);
        loop {
            if newer() {
                return;
            }
            if files.is_empty() || stop.load(Ordering::Relaxed) {
                break;
            }
            // The rows in view, taken once: each is in this batch, or not
            // to look at any more (until the page sends others).
            let first = self
                .checking()
                .map(|mut run| std::mem::take(&mut run.first))
                .unwrap_or_default();
            let batch = files.take(size, &first);
            let looked = batch.len();
            let seen = first.iter().any(|path| batch.has(path));
            let Some(checked) = check(batch, newer) else {
                return;
            };
            let checked = if files.is_empty() {
                checked
            } else {
                checked.partial()
            };
            match self.keep_checked(checked) {
                Ok(shown) => news |= shown,
                Err(err) => {
                    self.problems()
                        .record("looking at the library's files", err);
                    break;
                }
            }
            progress.done += count(looked);
            let tell_news = news && (seen || news_told.elapsed() >= news_every);
            if tell_news || told.elapsed() >= progress_every {
                if let Ok(mut run) = self.checking()
                    && run.runs(number)
                {
                    run.publish(&mut progress);
                }
                tell(&progress, tell_news);
                told = Instant::now();
                if tell_news {
                    news = false;
                    news_told = Instant::now();
                }
            }
        }
        progress.finished = true;
        progress.cancelled = !files.is_empty();
        // Over: only if it's still this check's to end (a newer one may
        // have begun since its last batch).
        let Ok(mut run) = self.checking() else {
            return;
        };
        if !run.runs(number) {
            return;
        }
        run.running = None;
        run.first.clear();
        run.rest = progress.cancelled.then_some(files);
        run.publish(&mut progress);
        drop(run);
        tell(&progress, news);
    }

    /// What a batch found, kept (but for a file changed meanwhile, or with
    /// a mapping since changed); whether what the pages show changed.
    fn keep_checked(&self, checked: crate::library::check::Checked) -> Result<bool, CommandError> {
        let mapping = self.tag_mapping()?;
        let applied = self.library_locked()?.use_checked(checked, &mapping);
        if applied.saved {
            self.library().changed();
        }
        Ok(applied.shown)
    }

    /// Looks at every file at once (the tests' way): whether what the pages
    /// show changed.
    #[cfg(test)]
    pub(super) fn check_library(&self) -> Result<bool, CommandError> {
        let Some(job) = self.check_begin()? else {
            return Ok(false);
        };
        let mut shown = false;
        self.check_run(job, Duration::ZERO, Duration::ZERO, |_, news| shown |= news);
        Ok(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library of `names`, files in `dir` (as read when added).
    fn library_of(dir: &Path, names: &[&str]) -> (AppState, Vec<String>) {
        let state = AppState::for_tests();
        let paths: Vec<String> = names
            .iter()
            .map(|name| {
                let path = dir.join(name);
                std::fs::write(&path, b"audio").unwrap();
                path.to_string_lossy().into_owned()
            })
            .collect();
        state.library_add(&paths, false).unwrap();
        (state, paths)
    }

    fn missing(state: &AppState) -> Vec<bool> {
        let view = state.library_locked().unwrap().view();
        view.tracks.into_iter().map(|t| t.missing).collect()
    }

    #[test]
    fn looks_at_every_file_in_batches_saying_how_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        let (state, paths) = library_of(dir.path(), &["a.mp3", "b.mp3"]);
        std::fs::remove_file(&paths[1]).unwrap();
        let job = state.check_begin().unwrap().unwrap();
        let mut told = Vec::new();
        state.check_run(job, Duration::ZERO, Duration::ZERO, |p, news| {
            told.push((p.clone(), news));
        });
        let (last, _) = told.last().unwrap();
        assert_eq!((last.total, last.done), (2, 2));
        assert!(last.finished && !last.cancelled && !last.reading);
        assert!(told.iter().any(|(_, news)| *news), "the page told");
        assert_eq!(missing(&state), [false, true]);
        assert_eq!(state.check_progress().unwrap().as_ref(), Some(last));
    }

    #[test]
    fn cancel_keeps_the_files_left_and_resume_looks_at_them() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..450).map(|n| format!("{n:03}.mp3")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (state, paths) = library_of(dir.path(), &refs);
        for path in &paths {
            std::fs::remove_file(path).unwrap();
        }
        let job = state.check_begin().unwrap().unwrap();
        // Cancelled after the first batch.
        state.check_run(job, Duration::ZERO, Duration::ZERO, |p, _| {
            if p.done > 0 && !p.finished {
                state.check_cancel().unwrap();
            }
        });
        let cancelled = state.check_progress().unwrap().unwrap();
        assert!(cancelled.finished && cancelled.cancelled);
        assert_eq!(cancelled.done, 200, "one batch");
        assert_eq!(missing(&state).iter().filter(|m| **m).count(), 200);

        let job = state.check_resume().unwrap().unwrap();
        state.check_run(job, Duration::ZERO, Duration::ZERO, |_, _| {});
        let over = state.check_progress().unwrap().unwrap();
        assert!(over.finished && !over.cancelled);
        assert_eq!((over.done, over.total), (450, 450));
        assert!(missing(&state).iter().all(|m| *m));
        assert!(state.check_resume().unwrap().is_none(), "nothing left");
    }

    #[test]
    fn the_rows_the_page_shows_are_looked_at_first() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..300).map(|n| format!("{n:03}.mp3")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (state, paths) = library_of(dir.path(), &refs);
        let last = paths[299].clone();
        std::fs::remove_file(&last).unwrap();
        state.check_first(vec![last.clone()]).unwrap();
        let job = state.check_begin().unwrap().unwrap();
        state.check_run(job, Duration::ZERO, Duration::ZERO, |p, _| {
            if p.done > 0 && !p.finished {
                state.check_cancel().unwrap();
            }
        });
        // One batch, in which the row in view was: it's flagged already.
        assert!(missing(&state)[299]);
    }

    #[test]
    fn a_newer_check_takes_over_and_an_empty_library_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = library_of(dir.path(), &["a.mp3"]);
        let old = state.check_begin().unwrap().unwrap();
        let new = state.check_begin().unwrap().unwrap();
        let mut told = 0;
        state.check_run(old, Duration::ZERO, Duration::ZERO, |_, _| told += 1);
        assert_eq!(told, 0, "the older one stops, telling nothing");
        state.check_run(new, Duration::ZERO, Duration::ZERO, |_, _| told += 1);
        assert!(told > 0);
        assert!(AppState::for_tests().check_begin().unwrap().is_none());
    }

    #[test]
    fn a_check_that_ends_short_is_over_and_another_may_start() {
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = library_of(dir.path(), &["a.mp3"]);
        let job = state.check_begin().unwrap().unwrap();
        let number = job.number;
        drop(job);
        assert!(state.check_abandon(number).unwrap().finished);
        assert!(state.check_abandon(number).is_none(), "once");
    }

    #[test]
    fn an_older_check_ending_leaves_the_newer_one_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = library_of(dir.path(), &["a.mp3"]);
        let old = state.check_begin().unwrap().unwrap();
        let old_number = old.number;
        let new = state.check_begin().unwrap().unwrap();
        state.check_run(old, Duration::ZERO, Duration::ZERO, |_, _| {});
        assert!(
            state.check_abandon(old_number).is_none(),
            "its guard, dropped late"
        );
        // The newer one's Cancel still reaches it.
        state.check_cancel().unwrap();
        state.check_run(new, Duration::ZERO, Duration::ZERO, |_, _| {});
        let over = state.check_progress().unwrap().unwrap();
        assert!(over.finished && over.cancelled);
    }

    #[test]
    fn resume_while_a_check_runs_leaves_it_running() {
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = library_of(dir.path(), &["a.mp3"]);
        let job = state.check_begin().unwrap().unwrap();
        assert!(state.check_resume().unwrap().is_none());
        let mut told = Vec::new();
        state.check_run(job, Duration::ZERO, Duration::ZERO, |p, _| {
            told.push(p.clone())
        });
        let last = told.last().unwrap();
        assert!(
            last.finished && !last.cancelled && last.done == 1,
            "not stopped by it"
        );
    }
}
