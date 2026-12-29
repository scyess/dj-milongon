//! "Find BpM"'s rules (milestone 21), without Tauri, with unit tests:
//! `bpm.rs` wires them to the page. The library's selected tracks, one
//! after another, on a thread of its own: each measured (`tracks::bpm`; a
//! vals, by its genre, on its 1-2-3), written into its file
//! (`tracks::write::write_bpm`), and read again where it's shown (the
//! library, the open milonga), with no lock held while a file is measured
//! or written (the milonga reads it again under the session's, briefly, as
//! after the metadata dialog's write). One run at a time; Cancel stops it
//! within a moment, the file being measured left as it was. Only ever
//! after the DJ's question.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::metadata_state::Rewritten;
use super::*;
use crate::tracks::bpm::{BpmError, Counting, measure, whole_bpm};
use crate::tracks::write::write_bpm;

/// How a run of Find BpM is going (or went), for the library's pages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BpmProgress {
    /// Numbered, each newer than the last, across runs: the page keeps the
    /// newest (an answer and an event travel apart, and a run's last event
    /// can come after the next run's first).
    pub seq: u32,
    /// The tracks to measure.
    pub total: u32,
    /// Those measured so far, written or not.
    pub done: u32,
    /// Of those, the ones whose BPM was written.
    pub written: u32,
    /// Of those, the ones whose BPM couldn't be found or written, and why.
    pub failed: Vec<BpmFailure>,
    /// It's over: every track done, or Cancel pressed.
    pub finished: bool,
    /// Cancel was pressed before every track was done (or the run failed).
    pub cancelled: bool,
}

/// A track whose BPM couldn't be found or written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BpmFailure {
    /// Its file's name.
    pub name: String,
    /// Why, a sentence for the DJ ("the file is missing").
    pub reason: String,
}

/// The run going on, if any, and how it's going (or how the last one
/// went), for a page that opens meanwhile. Its lock is outside the app's
/// order: never held while taking another.
#[derive(Default)]
pub struct FindingBpm(Mutex<Run>);

#[derive(Default)]
struct Run {
    /// The run's Cancel, while it runs.
    stop: Option<Arc<AtomicBool>>,
    progress: Option<BpmProgress>,
    /// The last progress's number.
    seq: u32,
}

impl Run {
    /// `progress`, numbered, as it is now.
    fn publish(&mut self, progress: &mut BpmProgress) {
        self.seq = self.seq.wrapping_add(1);
        progress.seq = self.seq;
        self.progress = Some(progress.clone());
    }
}

/// What else the pages should hear with the progress: the library or the
/// open milonga changed (files written that they have). Kept back to every
/// few seconds while it runs, so a long run doesn't reload them (a large
/// library, sent whole) after every track.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct BpmNews {
    pub library: bool,
    pub milonga: bool,
}

/// How often, at most, the pages hear of the library's and the milonga's
/// changes while it runs.
pub(super) const NEWS_EVERY: Duration = Duration::from_secs(3);

/// Why a track's BPM wasn't written.
enum Failed {
    /// Cancel was pressed while it was measured.
    Stopped,
    Why(String),
}

impl AppState {
    fn finding_bpm(&self) -> Result<MutexGuard<'_, Run>, CommandError> {
        self.finding_bpm
            .0
            .lock()
            .map_err(|_| CommandError::Poisoned)
    }

    /// Starts a run over `total` tracks: its Cancel, or why not (one runs
    /// already).
    pub(super) fn bpm_start(&self, total: usize) -> Result<Arc<AtomicBool>, CommandError> {
        let mut run = self.finding_bpm()?;
        if run.stop.is_some() {
            return Err(CommandError::FindingBpm);
        }
        let stop = Arc::new(AtomicBool::new(false));
        run.stop = Some(Arc::clone(&stop));
        run.publish(&mut BpmProgress {
            total: count(total),
            ..BpmProgress::default()
        });
        Ok(stop)
    }

    /// The run's progress, or the last one's (none since the app started).
    pub(super) fn bpm_progress(&self) -> Result<Option<BpmProgress>, CommandError> {
        Ok(self.finding_bpm()?.progress.clone())
    }

    /// Cancel: the run stops within a moment (the file being measured left
    /// as it was). Nothing, if none runs.
    pub(super) fn bpm_cancel(&self) -> Result<(), CommandError> {
        if let Some(stop) = &self.finding_bpm()?.stop {
            stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// The run whose Cancel is `mine` ended without finishing (its thread
    /// couldn't start, or stopped short): over, as far as it got,
    /// cancelled, so another may start. None if it isn't the run going on
    /// (it finished, and perhaps another started since).
    pub(super) fn bpm_abandon(&self, mine: &Arc<AtomicBool>) -> Option<BpmProgress> {
        let mut run = self.finding_bpm().ok()?;
        // The same run: Java's `==` on references (identity, not equals).
        if !run
            .stop
            .as_ref()
            .is_some_and(|stop| Arc::ptr_eq(stop, mine))
        {
            return None;
        }
        run.stop = None;
        let mut over = BpmProgress {
            finished: true,
            cancelled: true,
            ..run.progress.clone().unwrap_or_default()
        };
        run.publish(&mut over);
        Some(over)
    }

    /// Runs Find BpM over `paths` (started by [`bpm_start`](Self::bpm_start),
    /// `stop` its Cancel), telling `tell` how it's going after each track
    /// and once it's over, with what else the pages should hear (kept back
    /// to `news_every`, but for the last).
    pub(super) fn bpm_run(
        &self,
        paths: &[String],
        stop: &AtomicBool,
        news_every: Duration,
        mut tell: impl FnMut(&BpmProgress, BpmNews),
    ) {
        let mut progress = BpmProgress {
            total: count(paths.len()),
            ..BpmProgress::default()
        };
        let mut news = BpmNews::default();
        let mut told = Instant::now();
        for path in paths {
            if stop.load(Ordering::Relaxed) {
                progress.cancelled = true;
                break;
            }
            match self.find_bpm_of(path, stop) {
                Ok(Rewritten {
                    in_milonga,
                    in_library,
                }) => {
                    progress.written += 1;
                    news.library |= in_library;
                    news.milonga |= in_milonga;
                }
                Err(Failed::Stopped) => {
                    progress.cancelled = true;
                    break;
                }
                Err(Failed::Why(reason)) => progress.failed.push(BpmFailure {
                    name: file_name(path),
                    reason,
                }),
            }
            progress.done += 1;
            if let Ok(mut run) = self.finding_bpm() {
                run.publish(&mut progress);
            }
            if told.elapsed() >= news_every {
                tell(&progress, std::mem::take(&mut news));
                told = Instant::now();
            } else {
                tell(&progress, BpmNews::default());
            }
        }
        progress.finished = true;
        if let Ok(mut run) = self.finding_bpm() {
            run.stop = None;
            run.publish(&mut progress);
        }
        tell(&progress, news);
    }

    /// One track's BPM: measured (a vals, by the library's genre for it,
    /// on its 1-2-3), written into its file, and the file read again where
    /// it's shown. Only a track the library has.
    fn find_bpm_of(&self, path: &str, stop: &AtomicBool) -> Result<Rewritten, Failed> {
        let genre = {
            let library = self.library_locked().map_err(|err| self.failed(&err))?;
            let entry = library
                .entry(path)
                .ok_or_else(|| Failed::Why("it isn't in the library any more".into()))?;
            entry.track.genre.clone()
        };
        let counting = Counting::for_genre(genre.as_deref());
        let bpm = measure(Path::new(path), counting, stop).map_err(|err| match err {
            BpmError::Stopped => Failed::Stopped,
            other => Failed::Why(other.to_string()),
        })?;
        write_bpm(Path::new(path), whole_bpm(bpm)).map_err(|err| Failed::Why(err.to_string()))?;
        // Written, whatever happens next: a failure to show it is the app's.
        Ok(self.reread_written(path, true).unwrap_or_else(|err| {
            self.problems().record("find_bpm", &err);
            Rewritten {
                in_milonga: false,
                in_library: true,
            }
        }))
    }

    /// A failure of the app itself (a lock), recorded, and said.
    fn failed(&self, err: &CommandError) -> Failed {
        if err.is_internal() {
            self.problems().record("find_bpm", err);
        }
        Failed::Why(err.to_string())
    }
}

/// The name of the file at `path`, for the DJ.
fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};
    use crate::milonga::sizes::MilongaDefaults;
    use crate::tracks::bpm::tests::{clicks, write_wav};
    use crate::tracks::metadata::{MetadataKey, key_name};
    use crate::tracks::write::{TagChange, write_metadata};
    use lofty::tag::ItemKey;

    /// A WAV of clicks at `bpm` in `dir`, named `name` (each `accent`-th
    /// louder), its genre `genre`: its path.
    fn track(dir: &tempfile::TempDir, name: &str, bpm: f32, accent: usize, genre: &str) -> String {
        let path = dir.path().join(name);
        write_wav(&path, &clicks(bpm, 15.0, accent, 0.4));
        let genre = TagChange {
            key: MetadataKey::Standard(key_name(ItemKey::Genre)),
            values: vec![genre.to_owned()],
        };
        write_metadata(&path, &[genre]).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn with_library(paths: &[String]) -> AppState {
        let state = AppState::for_tests();
        state.library_add(paths, true).unwrap();
        state
    }

    /// Runs Find BpM over `paths`, its news told at once: each progress
    /// told, with its news.
    fn run(state: &AppState, paths: &[String]) -> Vec<(BpmProgress, BpmNews)> {
        run_every(state, paths, Duration::ZERO)
    }

    fn run_every(
        state: &AppState,
        paths: &[String],
        news_every: Duration,
    ) -> Vec<(BpmProgress, BpmNews)> {
        let stop = state.bpm_start(paths.len()).unwrap();
        let mut told = Vec::new();
        state.bpm_run(paths, &stop, news_every, |progress, news| {
            told.push((progress.clone(), news));
        });
        told
    }

    const NOTHING: BpmNews = BpmNews {
        library: false,
        milonga: false,
    };
    const LIBRARY: BpmNews = BpmNews {
        library: true,
        milonga: false,
    };

    fn library_bpm(state: &AppState, path: &str) -> Option<u32> {
        state
            .library_locked()
            .unwrap()
            .entry(path)
            .unwrap()
            .track
            .bpm
    }

    #[test]
    fn each_tracks_bpm_is_found_written_and_shown_a_vals_on_its_1_2_3() {
        let dir = tempfile::tempdir().unwrap();
        let tango = track(&dir, "tango.wav", 126.0, 1, "Tango");
        let vals = track(&dir, "vals.wav", 190.0, 3, "Vals");
        let paths = [tango.clone(), vals.clone()];
        let state = with_library(&paths);

        let told = run(&state, &paths);
        let (last, _) = told.last().unwrap();
        assert_eq!(
            *last,
            BpmProgress {
                seq: last.seq,
                total: 2,
                done: 2,
                written: 2,
                failed: vec![],
                finished: true,
                cancelled: false,
            }
        );
        let news: Vec<BpmNews> = told.iter().map(|(_, news)| *news).collect();
        assert_eq!(
            news,
            [LIBRARY, LIBRARY, NOTHING],
            "after each track, and at the end"
        );
        let seqs: Vec<u32> = told.iter().map(|(progress, _)| progress.seq).collect();
        assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]), "{seqs:?}");
        assert_eq!(library_bpm(&state, &tango), Some(126));
        let counted = library_bpm(&state, &vals).unwrap();
        assert!((189..=191).contains(&counted), "the 1-2-3: {counted}");
        assert_eq!(state.bpm_progress().unwrap().as_ref(), Some(last));
    }

    #[test]
    fn a_track_that_cant_be_measured_says_why_and_the_rest_go_on() {
        let dir = tempfile::tempdir().unwrap();
        let gone = track(&dir, "gone.wav", 126.0, 1, "Tango");
        let stranger = track(&dir, "stranger.wav", 126.0, 1, "Tango");
        let tango = track(&dir, "tango.wav", 126.0, 1, "Tango");
        let state = with_library(&[gone.clone(), tango.clone()]);
        std::fs::remove_file(&gone).unwrap();

        let told = run(&state, &[gone, stranger.clone(), tango.clone()]);
        let (last, _) = told.last().unwrap();
        assert_eq!((last.done, last.written), (3, 1));
        assert_eq!(
            last.failed,
            [
                BpmFailure {
                    name: "gone.wav".into(),
                    reason: "the file is missing".into(),
                },
                BpmFailure {
                    name: "stranger.wav".into(),
                    reason: "it isn't in the library any more".into(),
                },
            ]
        );
        assert_eq!(library_bpm(&state, &tango), Some(126));
        let untouched =
            crate::tracks::tags::read_track(Path::new(&stranger), &TagMapping::default());
        assert_eq!(untouched.bpm, None, "only the library's files are written");
    }

    #[test]
    fn one_run_at_a_time_and_cancel_stops_it_leaving_the_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let tango = track(&dir, "tango.wav", 126.0, 1, "Tango");
        let paths = [tango.clone()];
        let state = with_library(&paths);
        assert_eq!(state.bpm_progress().unwrap(), None);

        let stop = state.bpm_start(1).unwrap();
        assert!(matches!(state.bpm_start(1), Err(CommandError::FindingBpm)));
        assert_eq!(state.bpm_progress().unwrap().unwrap().total, 1);
        state.bpm_cancel().unwrap();
        let mut told = Vec::new();
        state.bpm_run(&paths, &stop, Duration::ZERO, |progress, _| {
            told.push(progress.clone());
        });
        assert_eq!(
            told,
            [BpmProgress {
                seq: 2,
                total: 1,
                finished: true,
                cancelled: true,
                ..BpmProgress::default()
            }]
        );
        assert_eq!(library_bpm(&state, &tango), None);
        // Over: another may start.
        assert!(state.bpm_start(1).is_ok());
    }

    #[test]
    fn a_file_the_open_milonga_has_is_shown_there_too() {
        let dir = tempfile::tempdir().unwrap();
        let tango = track(&dir, "tango.wav", 126.0, 1, "Tango");
        let state = with_library(std::slice::from_ref(&tango));
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(&tango)]));
        let file = dir.path().join("Saved.milonga");
        crate::milonga::file::save(&file, &milonga).unwrap();
        *state.session().unwrap() = Session::open(
            &file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(3000),
        )
        .unwrap();

        let told = run(&state, std::slice::from_ref(&tango));
        assert!(told.iter().any(|(_, news)| news.milonga));
        let session = state.session().unwrap();
        assert_eq!(session.view().tandas[0].tracks[0].track.bpm, Some(126));
        assert!(session.unsaved().is_none(), "reading a file isn't a change");
    }

    #[test]
    fn cancel_between_tracks_stops_before_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let one = track(&dir, "one.wav", 126.0, 1, "Tango");
        let two = track(&dir, "two.wav", 126.0, 1, "Tango");
        let paths = [one.clone(), two.clone()];
        let state = with_library(&paths);
        let stop = state.bpm_start(2).unwrap();
        let mut told = Vec::new();
        state.bpm_run(&paths, &stop, Duration::ZERO, |progress, _| {
            told.push(progress.clone());
            // Cancel, pressed as the first is done.
            stop.store(true, Ordering::Relaxed);
        });
        let last = told.last().unwrap();
        assert_eq!((last.done, last.written, last.cancelled), (1, 1, true));
        assert_eq!(library_bpm(&state, &one), Some(126));
        assert_eq!(library_bpm(&state, &two), None);
    }

    #[test]
    fn the_library_and_milonga_hear_of_changes_held_back_but_at_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            track(&dir, "one.wav", 126.0, 1, "Tango"),
            track(&dir, "two.wav", 126.0, 1, "Tango"),
        ];
        let state = with_library(&paths);
        let told = run_every(&state, &paths, Duration::MAX);
        let news: Vec<BpmNews> = told.iter().map(|(_, news)| *news).collect();
        assert_eq!(news, [NOTHING, NOTHING, LIBRARY]);
    }

    #[test]
    fn a_run_whose_thread_ended_short_is_over_as_far_as_it_got() {
        let state = AppState::for_tests();
        let stranger = Arc::new(AtomicBool::new(false));
        assert_eq!(state.bpm_abandon(&stranger), None, "none going on");
        let stop = state.bpm_start(5).unwrap();
        assert_eq!(state.bpm_abandon(&stranger), None, "not its run");
        let over = state.bpm_abandon(&stop).unwrap();
        assert_eq!(
            over,
            BpmProgress {
                seq: 2,
                total: 5,
                finished: true,
                cancelled: true,
                ..BpmProgress::default()
            }
        );
        assert_eq!(state.bpm_progress().unwrap(), Some(over));
        assert!(state.bpm_start(1).is_ok(), "another may start");
    }
}
