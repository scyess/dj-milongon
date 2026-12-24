//! Each track's waveform (milestone 13, step 5): its shape, for the player
//! bar to draw in place of the position slider, the played part in the
//! accent. Only the playing track's (or, stopped, the selected one's) is
//! drawn: never a tanda's (the owner's, 2026-12-24).
//!
//! A file is decoded once, whole, on the store's own thread (never the
//! audio thread), into [`COLUMNS`] columns from its start to its end, each
//! its loudest sample and its loudness (RMS). The result is kept in memory
//! and on disk (`waveforms/` in the app's data folder, a small file per
//! track), each with its file's stamp: it's measured again only once the
//! file changed. The page asks for the tracks it shows ([`WaveformStore::look`]:
//! first in line, and it's told when ready); the open milonga's files are
//! measured ahead, behind those ([`WaveformStore::prefetch`]).
//!
//! The store's lock is outside `AppState`'s order: it's never held while
//! taking another, reading or decoding a file, or telling the page (its
//! thread waits for work on it, which lets it go).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use rodio::Source;
use serde::Serialize;
use ts_rs::TS;

use crate::files;
use crate::problems::ProblemLog;
use crate::tracks::{Stamp, decode};

/// How many columns a waveform has, whatever the track's length: enough
/// for a bar across the widest screen.
pub const COLUMNS: usize = 1000;

/// The file is read in windows this long, then grouped into columns.
const WINDOW_MS: u32 = 10;

/// A track's shape: [`COLUMNS`] columns from its start to its end, each 0
/// (silence) to 255 (full scale).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Waveform {
    /// Each column's loudest sample.
    pub peaks: Vec<u8>,
    /// Each column's loudness (RMS).
    pub levels: Vec<u8>,
}

/// What's known of a file's waveform, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WaveformLookup {
    Ready {
        waveform: Waveform,
    },
    /// Being measured: the page is told when it's ready (`WaveformReady`).
    Pending,
    /// There's no file, or it can't be decoded.
    Unavailable,
}

/// A waveform the page asked for, now measured (or found unmeasurable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WaveformReady {
    pub path: String,
    pub lookup: WaveformLookup,
}

/// Measures a file's waveform. A trait so the store is tested without
/// audio files.
pub trait WaveformMeter: Send + Sync {
    fn measure(&self, path: &Path) -> Result<Waveform, String>;
}

/// Measures files on disk, decoding them.
pub struct FileWaveforms;

impl WaveformMeter for FileWaveforms {
    fn measure(&self, path: &Path) -> Result<Waveform, String> {
        let decoder = decode::open(path)?;
        let channels = usize::from(decoder.channels().get());
        let frames = (decoder.sample_rate().get() * WINDOW_MS / 1000).max(1);
        let window = usize::try_from(frames).unwrap_or(1) * channels;
        Ok(from_windows(&windows(decoder, window)))
    }
}

/// One window's loudest sample, and the sum of its samples' squares.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Window {
    peak: f32,
    squares: f32,
    samples: usize,
}

/// `samples` in windows of `window` samples (the last may be shorter).
fn windows(samples: impl Iterator<Item = f32>, window: usize) -> Vec<Window> {
    let mut all = Vec::new();
    let mut now = Window {
        peak: 0.0,
        squares: 0.0,
        samples: 0,
    };
    for sample in samples {
        now.peak = now.peak.max(sample.abs());
        now.squares += sample * sample;
        now.samples += 1;
        if now.samples == window {
            all.push(now);
            now = Window {
                peak: 0.0,
                squares: 0.0,
                samples: 0,
            };
        }
    }
    if now.samples > 0 {
        all.push(now);
    }
    all
}

/// The windows grouped into [`COLUMNS`] columns, each as many windows as
/// fall in it (a short file's repeat). No windows: silence.
fn from_windows(windows: &[Window]) -> Waveform {
    let count = windows.len();
    let mut peaks = Vec::with_capacity(COLUMNS);
    let mut levels = Vec::with_capacity(COLUMNS);
    for column in 0..COLUMNS {
        let start = column * count / COLUMNS;
        let end = ((column + 1) * count / COLUMNS).max(start + 1).min(count);
        let group = windows.get(start..end).unwrap_or_default();
        let peak = group.iter().map(|w| w.peak).fold(0.0, f32::max);
        let squares: f32 = group.iter().map(|w| w.squares).sum();
        let samples: usize = group.iter().map(|w| w.samples).sum();
        let rms = if samples == 0 {
            0.0
        } else {
            (squares / samples as f32).sqrt()
        };
        peaks.push(scaled(peak));
        levels.push(scaled(rms));
    }
    Waveform { peaks, levels }
}

/// 0 to 1 (full scale) as 0 to 255; louder (a decoder's overshoot) is 255.
fn scaled(amplitude: f32) -> u8 {
    (amplitude.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A waveform's file on disk begins so (then its format's version).
const MAGIC: &[u8; 4] = b"DJMW";
const VERSION: u8 = 1;

/// A waveform's file name in the folder: its track's path, hashed (FNV-1a:
/// the same in every version of the app, unlike Rust's own hasher). The
/// file names its path too, so two paths with one hash are told apart.
fn file_name(path: &str) -> String {
    let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}.wave")
}

/// A waveform as its file holds it: the format, its track's stamp and
/// path, then its columns.
fn encode(path: &str, stamp: Stamp, waveform: &Waveform) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(32 + path.len() + 2 * COLUMNS);
    bytes.extend_from_slice(MAGIC);
    bytes.push(VERSION);
    bytes.extend_from_slice(&stamp.modified_ms.to_le_bytes());
    bytes.extend_from_slice(&stamp.size.to_le_bytes());
    let length = u32::try_from(path.len()).unwrap_or(u32::MAX);
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(path.as_bytes());
    let columns = u32::try_from(waveform.peaks.len()).unwrap_or(0);
    bytes.extend_from_slice(&columns.to_le_bytes());
    bytes.extend_from_slice(&waveform.peaks);
    bytes.extend_from_slice(&waveform.levels);
    bytes
}

/// A waveform's file read back: its track's path and stamp, and the
/// waveform. `None` for anything else (another version's, a damaged one).
fn decode(bytes: &[u8]) -> Option<(String, Stamp, Waveform)> {
    let mut rest = bytes.strip_prefix(MAGIC)?.strip_prefix(&[VERSION])?;
    let mut take = |count: usize| -> Option<&[u8]> {
        let (taken, after) = rest.split_at_checked(count)?;
        rest = after;
        Some(taken)
    };
    let modified_ms = u64::from_le_bytes(take(8)?.try_into().ok()?);
    let size = u64::from_le_bytes(take(8)?.try_into().ok()?);
    let length = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let path = String::from_utf8(take(usize::try_from(length).ok()?)?.to_vec()).ok()?;
    let columns = usize::try_from(u32::from_le_bytes(take(4)?.try_into().ok()?)).ok()?;
    if columns != COLUMNS {
        return None;
    }
    let peaks = take(columns)?.to_vec();
    let levels = take(columns)?.to_vec();
    if !rest.is_empty() {
        return None;
    }
    Some((
        path,
        Stamp { modified_ms, size },
        Waveform { peaks, levels },
    ))
}

/// What the store knows of a file: as it was (its stamp) when measured,
/// its waveform, or `None` if it couldn't be decoded.
struct Known {
    stamp: Stamp,
    waveform: Option<Waveform>,
}

/// The store's state, under its lock.
#[derive(Default)]
struct Inner {
    known: HashMap<String, Known>,
    /// Files to measure, the next first.
    queue: VecDeque<String>,
    /// The same files, to find one quickly (as a Java `LinkedHashSet`).
    queued: HashSet<String>,
    /// Files the page asked for: it's told when they're measured.
    wanted: HashSet<String>,
    /// The store is gone: the thread ends.
    stopped: bool,
}

/// What the store's thread shares with it.
struct Shared {
    folder: PathBuf,
    inner: Mutex<Inner>,
    work: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Plain data, never left half-changed by a panic elsewhere.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What's known of `path` as it is now (`stamp`), in memory or on disk
    /// (then kept in memory too). Reads the disk with no lock held.
    fn known(&self, path: &str, stamp: Stamp) -> Option<WaveformLookup> {
        if let Some(known) = self.lock().known.get(path).filter(|k| k.stamp == stamp) {
            return Some(lookup(known.waveform.clone()));
        }
        let bytes = std::fs::read(self.folder.join(file_name(path))).ok()?;
        let (kept_path, kept_stamp, waveform) = decode(&bytes)?;
        if kept_path != path || kept_stamp != stamp {
            return None;
        }
        self.lock().known.insert(
            path.to_owned(),
            Known {
                stamp,
                waveform: Some(waveform.clone()),
            },
        );
        Some(WaveformLookup::Ready { waveform })
    }
}

/// Removes the temporary copies a run that ended while writing one left
/// in `folder` (best effort: the next write of each replaces it anyway).
fn remove_leftovers(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn lookup(waveform: Option<Waveform>) -> WaveformLookup {
    waveform.map_or(WaveformLookup::Unavailable, |waveform| {
        WaveformLookup::Ready { waveform }
    })
}

/// Tells the page a waveform it asked for is ready.
pub type Told = Box<dyn Fn(WaveformReady) + Send>;

/// The waveforms: see the module's notes.
pub struct WaveformStore {
    shared: Arc<Shared>,
}

impl WaveformStore {
    /// Keeps the waveforms in `folder` (made if it isn't there), measuring
    /// with `meter` on a thread of its own; `told` is called on that thread
    /// for each one the page asked for; a file that can't be measured is
    /// recorded in `problems`.
    pub fn start(
        folder: PathBuf,
        meter: Arc<dyn WaveformMeter>,
        problems: ProblemLog,
        told: Told,
    ) -> Self {
        if let Err(err) = std::fs::create_dir_all(&folder) {
            problems.record("making the waveforms' folder", err);
        }
        remove_leftovers(&folder);
        let shared = Arc::new(Shared {
            folder,
            inner: Mutex::new(Inner::default()),
            work: Condvar::new(),
        });
        let worker = Arc::clone(&shared);
        let log = problems.clone();
        let started = std::thread::Builder::new()
            .name("waveforms".into())
            .spawn(move || run(&worker, meter.as_ref(), &log, &told));
        if let Err(err) = started {
            // Without it, every waveform stays pending: a plain bar is drawn.
            shared.lock().stopped = true;
            problems.record("starting the waveforms' thread", err);
        }
        Self { shared }
    }

    /// The waveform of the file at `path`, if known (as the file is now);
    /// if not, it's measured next and the page told when it's ready.
    pub fn look(&self, path: &str) -> WaveformLookup {
        let Some(stamp) = Stamp::of(Path::new(path)) else {
            return WaveformLookup::Unavailable;
        };
        if let Some(known) = self.shared.known(path, stamp) {
            return known;
        }
        let mut inner = self.shared.lock();
        if !inner.queued.insert(path.to_owned()) {
            inner.queue.retain(|queued| queued != path);
        }
        inner.queue.push_front(path.to_owned());
        inner.wanted.insert(path.to_owned());
        drop(inner);
        self.shared.work.notify_one();
        WaveformLookup::Pending
    }

    /// Measures these files ahead, after any the page asked for (those not
    /// known or in line already).
    pub fn prefetch<'a>(&self, paths: impl IntoIterator<Item = &'a str>) {
        let mut inner = self.shared.lock();
        for path in paths {
            if !inner.known.contains_key(path) && inner.queued.insert(path.to_owned()) {
                inner.queue.push_back(path.to_owned());
            }
        }
        drop(inner);
        self.shared.work.notify_one();
    }
}

impl Drop for WaveformStore {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.work.notify_one();
    }
}

/// The store's thread: measures what's in line, one file at a time, until
/// the store is gone.
fn run(shared: &Shared, meter: &dyn WaveformMeter, problems: &ProblemLog, told: &Told) {
    loop {
        let (path, wanted) = {
            let mut inner = shared.lock();
            loop {
                if inner.stopped {
                    return;
                }
                if let Some(path) = inner.queue.pop_front() {
                    inner.queued.remove(&path);
                    let wanted = inner.wanted.remove(&path);
                    break (path, wanted);
                }
                inner = shared
                    .work
                    .wait(inner)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let found = measured(shared, meter, problems, &path);
        if wanted {
            told(WaveformReady {
                path,
                lookup: found,
            });
        }
    }
}

/// The file at `path` measured (or found known meanwhile), kept in memory
/// and on disk. Taken its stamp first: a file changed while it's read is
/// measured again at the next look.
fn measured(
    shared: &Shared,
    meter: &dyn WaveformMeter,
    problems: &ProblemLog,
    path: &str,
) -> WaveformLookup {
    let Some(stamp) = Stamp::of(Path::new(path)) else {
        return WaveformLookup::Unavailable;
    };
    if let Some(known) = shared.known(path, stamp) {
        return known;
    }
    let waveform = match meter.measure(Path::new(path)) {
        Ok(waveform) => {
            let file = shared.folder.join(file_name(path));
            if let Err(err) = files::replace_file(&file, &encode(path, stamp, &waveform)) {
                problems.record("keeping a waveform", err);
            }
            Some(waveform)
        }
        Err(err) => {
            problems.record("measuring a waveform", err);
            None
        }
    };
    shared.lock().known.insert(
        path.to_owned(),
        Known {
            stamp,
            waveform: waveform.clone(),
        },
    );
    lookup(waveform)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    fn window(peak: f32, squares: f32, samples: usize) -> Window {
        Window {
            peak,
            squares,
            samples,
        }
    }

    #[test]
    fn reads_the_samples_in_windows_of_their_loudest_and_squares() {
        let samples = [0.5, -1.0, 0.25, 0.5, -0.5];
        assert_eq!(
            windows(samples.into_iter(), 2),
            [
                window(1.0, 1.25, 2),
                window(0.5, 0.3125, 2),
                window(0.5, 0.25, 1)
            ]
        );
    }

    #[test]
    fn groups_the_windows_into_columns_from_start_to_end() {
        // Twice as many windows as columns: two to a column.
        let loud = window(1.0, 0.25, 4); // RMS 0.25
        let quiet = window(0.0, 0.0, 4);
        let all: Vec<Window> = (0..2 * COLUMNS)
            .map(|i| if i < COLUMNS { loud } else { quiet })
            .collect();
        let waveform = from_windows(&all);
        assert_eq!(waveform.peaks.len(), COLUMNS);
        assert_eq!(waveform.levels.len(), COLUMNS);
        assert_eq!(waveform.peaks[0], 255);
        assert_eq!(waveform.levels[0], 64);
        assert_eq!(waveform.peaks[COLUMNS / 2 - 1], 255);
        assert_eq!(waveform.peaks[COLUMNS / 2], 0);
        assert_eq!(waveform.peaks[COLUMNS - 1], 0);
    }

    #[test]
    fn a_short_file_repeats_its_windows_and_nothing_is_silence() {
        let waveform = from_windows(&[window(0.5, 0.0, 1), window(1.5, 0.0, 1)]);
        assert_eq!(waveform.peaks[0], 128);
        assert_eq!(waveform.peaks[COLUMNS / 2 - 1], 128);
        // Past full scale (a decoder's overshoot): full.
        assert_eq!(waveform.peaks[COLUMNS - 1], 255);
        assert_eq!(from_windows(&[]).peaks, vec![0; COLUMNS]);
    }

    fn sample_waveform() -> Waveform {
        Waveform {
            peaks: (0..COLUMNS).map(|i| (i % 256) as u8).collect(),
            levels: (0..COLUMNS).map(|i| (i % 7) as u8).collect(),
        }
    }

    const STAMP: Stamp = Stamp {
        modified_ms: 1_700_000_000_000,
        size: 4_321_000,
    };

    #[test]
    fn a_kept_waveform_reads_back_the_same_and_anything_else_doesnt() {
        let bytes = encode("/Música/Pugliese/Recuerdo.flac", STAMP, &sample_waveform());
        assert_eq!(
            decode(&bytes),
            Some((
                "/Música/Pugliese/Recuerdo.flac".to_owned(),
                STAMP,
                sample_waveform()
            ))
        );
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None, "cut short");
        assert_eq!(decode(&[bytes.as_slice(), &[0]].concat()), None, "too long");
        let mut later = bytes.clone();
        later[4] = VERSION + 1;
        assert_eq!(decode(&later), None, "another version's");
        assert_eq!(decode(b"nothing"), None);
    }

    #[test]
    fn file_names_are_the_same_every_time_and_differ_by_path() {
        assert_eq!(file_name("/a.flac"), file_name("/a.flac"));
        assert_ne!(file_name("/a.flac"), file_name("/b.flac"));
        assert!(file_name("/a.flac").ends_with(".wave"));
        assert_eq!(file_name("").len(), 16 + ".wave".len());
    }

    /// Measures by a file's contents: "bad" can't be; anything else is
    /// the sample waveform. Counts what it measured.
    struct FakeMeter {
        measured: Mutex<Vec<String>>,
    }

    impl WaveformMeter for FakeMeter {
        fn measure(&self, path: &Path) -> Result<Waveform, String> {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            self.measured.lock().unwrap().push(name.unwrap_or_default());
            match std::fs::read_to_string(path) {
                Ok(text) if text == "bad" => Err("not audio".into()),
                Ok(_) => Ok(sample_waveform()),
                Err(err) => Err(err.to_string()),
            }
        }
    }

    struct Rig {
        dir: tempfile::TempDir,
        meter: Arc<FakeMeter>,
        told: Receiver<WaveformReady>,
        store: WaveformStore,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let meter = Arc::new(FakeMeter {
            measured: Mutex::new(Vec::new()),
        });
        let (tell, told) = channel();
        let store = WaveformStore::start(
            dir.path().join("waveforms"),
            Arc::clone(&meter) as Arc<dyn WaveformMeter>,
            ProblemLog::start(),
            Box::new(move |ready| {
                let _ = tell.send(ready);
            }),
        );
        Rig {
            dir,
            meter,
            told,
            store,
        }
    }

    impl Rig {
        fn track(&self, name: &str, contents: &str) -> String {
            let path = self.dir.path().join(name);
            std::fs::write(&path, contents).unwrap();
            path.to_string_lossy().into_owned()
        }

        fn next_told(&self) -> WaveformReady {
            self.told.recv_timeout(Duration::from_secs(5)).unwrap()
        }

        fn measured(&self) -> Vec<String> {
            self.meter.measured.lock().unwrap().clone()
        }
    }

    #[test]
    fn a_waveform_asked_for_is_measured_once_and_the_page_told() {
        let rig = rig();
        let path = rig.track("a.flac", "music");
        assert_eq!(rig.store.look(&path), WaveformLookup::Pending);
        let ready = WaveformLookup::Ready {
            waveform: sample_waveform(),
        };
        assert_eq!(
            rig.next_told(),
            WaveformReady {
                path: path.clone(),
                lookup: ready.clone()
            }
        );
        assert_eq!(rig.store.look(&path), ready);
        assert_eq!(rig.measured(), ["a.flac"]);
    }

    #[test]
    fn a_missing_or_undecodable_file_is_unavailable_until_it_changes() {
        let rig = rig();
        let missing = rig.dir.path().join("gone.flac");
        assert_eq!(
            rig.store.look(&missing.to_string_lossy()),
            WaveformLookup::Unavailable
        );
        let bad = rig.track("bad.flac", "bad");
        assert_eq!(rig.store.look(&bad), WaveformLookup::Pending);
        assert_eq!(rig.next_told().lookup, WaveformLookup::Unavailable);
        assert_eq!(rig.store.look(&bad), WaveformLookup::Unavailable);
        assert_eq!(rig.measured(), ["bad.flac"]);
        // Changed (another size): measured again.
        std::fs::write(&bad, "now music").unwrap();
        assert_eq!(rig.store.look(&bad), WaveformLookup::Pending);
        assert!(matches!(
            rig.next_told().lookup,
            WaveformLookup::Ready { .. }
        ));
    }

    #[test]
    fn a_waveform_kept_on_disk_isnt_measured_again_by_the_next_run() {
        let rig = rig();
        let path = rig.track("a.flac", "music");
        rig.store.look(&path);
        rig.next_told();
        // The next run: a store of its own, the same folder.
        let (tell, told) = channel();
        let next = WaveformStore::start(
            rig.dir.path().join("waveforms"),
            Arc::clone(&rig.meter) as Arc<dyn WaveformMeter>,
            ProblemLog::start(),
            Box::new(move |ready| {
                let _ = tell.send(ready);
            }),
        );
        assert!(matches!(next.look(&path), WaveformLookup::Ready { .. }));
        assert_eq!(rig.measured(), ["a.flac"]);
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn files_measured_ahead_are_ready_when_asked_for_and_not_told() {
        let rig = rig();
        let a = rig.track("a.flac", "music");
        let b = rig.track("b.flac", "music");
        rig.store.prefetch([a.as_str(), b.as_str(), a.as_str()]);
        // Asked for meanwhile: told, whether measured ahead or not.
        rig.store.look(&b);
        let told = rig.next_told();
        assert_eq!(told.path, b);
        // Measured ahead: known, without being asked for.
        for _ in 0..500 {
            if rig.store.shared.lock().known.contains_key(&a) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(rig.store.look(&a), WaveformLookup::Ready { .. }));
        let mut measured = rig.measured();
        measured.sort();
        assert_eq!(measured, ["a.flac", "b.flac"]);
        assert!(rig.told.try_recv().is_err(), "a wasn't asked for");
    }

    #[test]
    fn measures_a_real_file() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.flac");
        let waveform = FileWaveforms.measure(&fixture).unwrap();
        assert_eq!(waveform.peaks.len(), COLUMNS);
        assert!(waveform.peaks.iter().any(|&p| p > 0), "it has sound");
        assert!(FileWaveforms.measure(Path::new("/no/such.flac")).is_err());
    }

    #[test]
    fn a_temporary_copy_left_by_an_earlier_run_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("waveforms");
        std::fs::create_dir_all(&folder).unwrap();
        let leftover = folder.join(".0123456789abcdef.wave.tmp");
        let kept = folder.join("0123456789abcdef.wave");
        std::fs::write(&leftover, b"half").unwrap();
        std::fs::write(&kept, b"whole").unwrap();
        let _store = WaveformStore::start(
            folder,
            Arc::new(FileWaveforms),
            ProblemLog::start(),
            Box::new(|_| {}),
        );
        assert!(!leftover.exists());
        assert!(kept.exists());
    }
}
