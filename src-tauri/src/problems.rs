//! The app's own record of what went wrong (`problems.log`), so a failure
//! during an event leaves a trace the DJ can find without a terminal: dated
//! plain-text lines in the app's log folder, naming the operation and a
//! short reason (never a track's path or a device's name).
//!
//! - Recording never blocks: lines go to a background thread that writes
//!   them, never the audio thread or a thread holding a lock.
//! - The file stays small: past [`MAX_BYTES`] it becomes `problems.old.log`
//!   and a new one starts. The same problem recurring within a minute is
//!   written once, then counted.
//! - Depends on nothing else in the app.

use std::collections::HashMap;
use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The log's name, in the app's log folder.
pub const LOG_NAME: &str = "problems.log";
/// The previous log, once the current one grew past [`MAX_BYTES`].
pub const OLD_LOG_NAME: &str = "problems.old.log";
/// How big the log grows before it's replaced (with one previous copy kept).
pub const MAX_BYTES: u64 = 1024 * 1024;
/// The same problem again within this time is counted, not written.
pub const REPEAT_WINDOW: Duration = Duration::from_secs(60);
/// Problems recorded before the log's folder is known (at startup), kept
/// until it is; more are dropped.
const PENDING_MAX: usize = 100;
/// How long `flush` waits for the writer (a crash mustn't hang on it).
const FLUSH_WAIT: Duration = Duration::from_secs(2);
/// The longest reason written (a crash's message can be long).
const REASON_MAX: usize = 300;

/// One problem: when, what the app was doing, and why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub at: SystemTime,
    pub operation: String,
    pub reason: String,
}

/// Writes entries to `problems.log` in a folder: one dated line each, the
/// file replaced past `max_bytes`, a problem recurring within
/// [`REPEAT_WINDOW`] counted rather than written again.
pub struct Writer {
    dir: PathBuf,
    max_bytes: u64,
    /// Each problem written lately (by operation and reason): when, and
    /// how many times it recurred since without being written.
    recent: HashMap<(String, String), Recent>,
}

struct Recent {
    written: SystemTime,
    repeats: u32,
}

impl Writer {
    pub fn new(dir: PathBuf, max_bytes: u64) -> Self {
        Self {
            dir,
            max_bytes,
            recent: HashMap::new(),
        }
    }

    pub fn write(&mut self, entry: &Entry) -> io::Result<()> {
        let key = (entry.operation.clone(), entry.reason.clone());
        if let Some(recent) = self.recent.get_mut(&key)
            && entry
                .at
                .duration_since(recent.written)
                .is_ok_and(|since| since < REPEAT_WINDOW)
        {
            recent.repeats += 1;
            return Ok(());
        }
        let repeats = self.recent.remove(&key).map_or(0, |r| r.repeats);
        let line = log_line(entry.at, &entry.operation, &entry.reason, repeats);
        self.append(&line)?;
        // Forget what can no longer be a repeat, so this stays small.
        if self.recent.len() >= 64 {
            // (A count not yet written is kept: `write_repeats` writes it.)
            self.recent.retain(|_, r| {
                r.repeats > 0
                    || entry
                        .at
                        .duration_since(r.written)
                        .is_ok_and(|since| since < REPEAT_WINDOW)
            });
        }
        self.recent.insert(
            key,
            Recent {
                written: entry.at,
                repeats: 0,
            },
        );
        Ok(())
    }

    /// Writes the counts of problems that recurred since they were last
    /// written: those whose minute is over, or `all` of them.
    pub fn write_repeats(&mut self, now: SystemTime, all: bool) -> io::Result<()> {
        let mut due: Vec<_> = self
            .recent
            .iter()
            .filter(|(_, r)| {
                r.repeats > 0
                    && (all
                        || now
                            .duration_since(r.written)
                            .is_ok_and(|since| since >= REPEAT_WINDOW))
            })
            .map(|(key, r)| (key.clone(), r.repeats))
            .collect();
        due.sort();
        for ((operation, reason), repeats) in due {
            self.append(&log_line(now, &operation, &reason, repeats))?;
            if let Some(r) = self.recent.get_mut(&(operation, reason)) {
                r.repeats = 0;
                r.written = now;
            }
        }
        Ok(())
    }

    fn append(&self, line: &str) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(LOG_NAME);
        let size = fs::metadata(&path).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 > self.max_bytes {
            // Replaces the previous old log (on Windows too). If it can't be
            // set aside (another program holds a file open), the log starts
            // over rather than stopping.
            if fs::rename(&path, self.dir.join(OLD_LOG_NAME)).is_err() {
                fs::write(&path, "")?;
            }
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(line.as_bytes())
    }
}

/// `reason` with the user's home folder written `~`.
fn without_home(reason: &str, home: Option<&str>) -> String {
    match home {
        Some(home) if !home.is_empty() => reason.replace(home, "~"),
        _ => reason.to_string(),
    }
}

/// Prints to the console, for development. Never fails: `eprintln!` would
/// panic if the console is gone, here possibly inside the panic hook.
fn say(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}

/// One line of the log.
fn log_line(at: SystemTime, operation: &str, reason: &str, repeats: u32) -> String {
    let mut line = format!("{}  {operation}: {reason}", timestamp(at));
    if repeats > 0 {
        let times = if repeats == 1 { "time" } else { "times" };
        line.push_str(&format!(
            " (it also happened {repeats} more {times} after the previous entry)"
        ));
    }
    line.push('\n');
    line
}

/// "2026-12-13 21:04:05 UTC" (UTC: the app has no time-zone data).
pub fn timestamp(at: SystemTime) -> String {
    let seconds = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = (seconds / 86_400) as i64;
    let (year, month, day) = civil_date(days);
    let time = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

/// The calendar date `days` after 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
fn civil_date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

enum Message {
    Entry(Entry),
    UseDir(PathBuf),
    Flush(Sender<()>),
}

/// Records problems from any thread; cheap to clone. A background thread
/// writes them, once the log's folder is known ([`ProblemLog::use_dir`]).
#[derive(Clone)]
pub struct ProblemLog {
    sender: Sender<Message>,
    dir: Arc<OnceLock<PathBuf>>,
}

impl ProblemLog {
    /// Starts the writer thread. If it can't start, problems still go to
    /// the console.
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel();
        if let Err(err) = thread::Builder::new()
            .name("problems".into())
            .spawn(move || write_until_closed(receiver))
        {
            say(&format!("could not start the problem log: {err}"));
        }
        Self {
            sender,
            dir: Arc::new(OnceLock::new()),
        }
    }

    /// Writes to `problems.log` in `dir` from now on (and what was recorded
    /// before). Only the first folder given counts.
    pub fn use_dir(&self, dir: PathBuf) {
        if self.dir.set(dir.clone()).is_ok() {
            let _ = self.sender.send(Message::UseDir(dir));
        }
    }

    /// The log file, once its folder is known.
    pub fn path(&self) -> Option<PathBuf> {
        self.dir.get().map(|dir| dir.join(LOG_NAME))
    }

    /// Records a problem: what the app was doing, and why it failed. Also
    /// printed to the console, for development.
    pub fn record(&self, operation: &str, reason: impl Display) {
        let mut reason = reason.to_string();
        if let Some((cut, _)) = reason.char_indices().nth(REASON_MAX) {
            reason.truncate(cut);
            reason.push('…');
        }
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok();
        let reason = without_home(&reason, home.as_deref());
        say(&format!("{operation}: {reason}"));
        let entry = Entry {
            at: SystemTime::now(),
            operation: operation.to_string(),
            reason,
        };
        let _ = self.sender.send(Message::Entry(entry));
    }

    /// Waits (briefly) until everything recorded so far is written: before
    /// a crash ends the app, and in tests.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH_WAIT);
        }
    }

    /// Records a crash (a panic) before the app ends: release builds abort
    /// on one, so it's written at once. The console still gets Rust's own
    /// message.
    pub fn record_crashes(&self) {
        let log = self.clone();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log.record("crash", crash_reason(info));
            log.flush();
            previous(info);
        }));
    }
}

/// The writer thread: writes what it's sent until every sender is gone.
/// Wakes at least once a minute to write the counts of problems that
/// stopped recurring; a flush, and the end, write all of them.
fn write_until_closed(messages: Receiver<Message>) {
    let mut writer: Option<Writer> = None;
    let mut pending = Vec::new();
    loop {
        let message = messages.recv_timeout(REPEAT_WINDOW);
        let (all, done, ended) = match message {
            Ok(Message::Entry(entry)) => {
                match &mut writer {
                    Some(writer) => write_or_say(writer, &entry),
                    None if pending.len() < PENDING_MAX => pending.push(entry),
                    None => {}
                }
                continue;
            }
            Ok(Message::UseDir(dir)) => {
                let mut new = Writer::new(dir, MAX_BYTES);
                for entry in pending.drain(..) {
                    write_or_say(&mut new, &entry);
                }
                writer = Some(new);
                continue;
            }
            Ok(Message::Flush(done)) => (true, Some(done), false),
            Err(mpsc::RecvTimeoutError::Timeout) => (false, None, false),
            Err(mpsc::RecvTimeoutError::Disconnected) => (true, None, true),
        };
        if let Some(writer) = &mut writer
            && let Err(err) = writer.write_repeats(SystemTime::now(), all)
        {
            say(&format!("could not write to the problem log: {err}"));
        }
        if let Some(done) = done {
            let _ = done.send(());
        }
        if ended {
            return;
        }
    }
}

fn write_or_say(writer: &mut Writer, entry: &Entry) {
    if let Err(err) = writer.write(entry) {
        say(&format!("could not write to the problem log: {err}"));
    }
}

/// A crash's message and where it happened, as "file.rs:12" (the file's
/// name only: a full path would name the user's folders).
fn crash_reason(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    match info.location() {
        Some(at) => format!("{message} (at {})", short_location(at.file(), at.line())),
        None => message,
    }
}

/// "player.rs:12" from "/Users/…/src/playback/player.rs" and line 12.
fn short_location(file: &str, line: u32) -> String {
    let name = Path::new(file)
        .file_name()
        .map_or(file.into(), |name| name.to_string_lossy());
    format!("{name}:{line}")
}

/// Handles each event until the channel closes (a deck-event thread). A
/// failure is recorded under `operation`, and `on_failure` runs (to tell
/// the DJ); so it is when the events stop, which shouldn't happen while
/// the app runs.
pub fn follow<T, E: Display>(
    events: impl IntoIterator<Item = T>,
    operation: &str,
    log: &ProblemLog,
    mut handle: impl FnMut(T) -> Result<(), E>,
    mut on_failure: impl FnMut(),
) {
    for event in events {
        if let Err(err) = handle(event) {
            log.record(operation, err);
            on_failure();
        }
    }
    log.record(operation, "stopped: no more events will be handled");
    on_failure();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn log_in(dir: &tempfile::TempDir) -> ProblemLog {
        let log = ProblemLog::start();
        log.use_dir(dir.path().to_path_buf());
        log
    }

    fn read_log(dir: &Path) -> String {
        fs::read_to_string(dir.join(LOG_NAME)).unwrap()
    }

    /// 2026-12-13 21:04:05 UTC, plus `seconds`.
    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_797_195_845 + seconds)
    }

    fn entry(seconds: u64, operation: &str, reason: &str) -> Entry {
        Entry {
            at: at(seconds),
            operation: operation.into(),
            reason: reason.into(),
        }
    }

    #[test]
    fn a_recorded_problem_is_a_dated_line_naming_the_operation() {
        let dir = tempfile::tempdir().unwrap();
        let log = log_in(&dir);
        log.record("playback events", "a lock was poisoned");
        log.flush();
        let text = read_log(dir.path());
        let line = text.lines().next().unwrap();
        // "2026-12-13 21:04:05 UTC  playback events: a lock was poisoned"
        assert!(
            line.ends_with(" UTC  playback events: a lock was poisoned"),
            "{line}"
        );
        assert_eq!(
            line.len(),
            "2026-12-13 21:04:05 UTC  playback events: a lock was poisoned".len()
        );
        assert_eq!(log.path(), Some(dir.path().join(LOG_NAME)));
    }

    #[test]
    fn a_failing_event_handler_is_recorded_and_reported_and_the_rest_handled() {
        let dir = tempfile::tempdir().unwrap();
        let log = log_in(&dir);
        let mut handled = Vec::new();
        let mut failures = 0;
        follow(
            [1, 2, 3],
            "playback events",
            &log,
            |event| {
                handled.push(event);
                if event == 2 {
                    Err("internal error: a lock was poisoned by an earlier crash")
                } else {
                    Ok(())
                }
            },
            || failures += 1,
        );
        log.flush();
        assert_eq!(handled, [1, 2, 3], "a failure doesn't stop the others");
        // Once for the failure, once more when the events stopped.
        assert_eq!(failures, 2);
        let text = read_log(dir.path());
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].ends_with(
                "playback events: internal error: a lock was poisoned by an earlier crash"
            )
        );
        assert!(lines[1].ends_with("playback events: stopped: no more events will be handled"));
    }

    #[test]
    fn dates_are_utc_calendar_dates() {
        assert_eq!(timestamp(at(0)), "2026-12-13 21:04:05 UTC");
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01 00:00:00 UTC");
        // A leap day, and the turn of a year.
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(951_782_400)),
            "2000-02-29 00:00:00 UTC"
        );
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(1_798_761_599)),
            "2026-12-31 23:59:59 UTC"
        );
        // Before 1970 (a wrong clock): shown as 1970, not a failure.
        assert_eq!(
            timestamp(UNIX_EPOCH - Duration::from_secs(5)),
            "1970-01-01 00:00:00 UTC"
        );
    }

    #[test]
    fn a_problem_recurring_within_a_minute_is_counted_not_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), MAX_BYTES);
        for second in 0..30 {
            writer
                .write(&entry(second, "playback events", "poisoned"))
                .unwrap();
        }
        // Another problem in between is written as usual.
        writer.write(&entry(31, "settings", "disk full")).unwrap();
        // A minute after it was last written: written again, with the count.
        writer
            .write(&entry(61, "playback events", "poisoned"))
            .unwrap();
        writer
            .write(&entry(62, "playback events", "poisoned"))
            .unwrap();
        writer
            .write(&entry(122, "playback events", "poisoned"))
            .unwrap();
        let text = read_log(dir.path());
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].ends_with("playback events: poisoned"));
        assert!(lines[1].ends_with("settings: disk full"));
        assert!(lines[2].ends_with(
            "playback events: poisoned (it also happened 29 more times after the previous entry)"
        ));
        assert!(lines[3].ends_with(
            "playback events: poisoned (it also happened 1 more time after the previous entry)"
        ));
    }

    #[test]
    fn a_burst_that_stops_has_its_count_written_when_flushed() {
        let dir = tempfile::tempdir().unwrap();
        let log = log_in(&dir);
        for _ in 0..5 {
            log.record("playback events", "poisoned");
        }
        // The app is about to end (a crash, or the last flush): the count
        // mustn't be lost.
        log.flush();
        let text = read_log(dir.path());
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[1].ends_with(
            "playback events: poisoned (it also happened 4 more times after the previous entry)"
        ));
    }

    #[test]
    fn a_count_is_written_once_its_minute_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), MAX_BYTES);
        for second in 0..10 {
            writer
                .write(&entry(second, "playback events", "poisoned"))
                .unwrap();
        }
        // Within the minute: nothing more yet.
        writer.write_repeats(at(30), false).unwrap();
        assert_eq!(read_log(dir.path()).lines().count(), 1);
        writer.write_repeats(at(61), false).unwrap();
        let text = read_log(dir.path());
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.contains("poisoned (it also happened 9 more times after the previous entry)"));
        // Written once: nothing left to write.
        writer.write_repeats(at(200), true).unwrap();
        assert_eq!(read_log(dir.path()).lines().count(), 2);
    }

    #[test]
    fn the_log_goes_on_when_it_cant_be_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        // Something in the old log's place (on Windows: a file another
        // program holds open) makes setting the log aside fail.
        fs::create_dir_all(dir.path().join(OLD_LOG_NAME).join("busy")).unwrap();
        let mut writer = Writer::new(dir.path().into(), 300);
        for n in 0..50u64 {
            writer
                .write(&entry(n * 60, "playback events", &format!("problem {n}")))
                .unwrap();
        }
        let size = fs::metadata(dir.path().join(LOG_NAME)).unwrap().len();
        assert!(size <= 300, "{size}");
        assert!(read_log(dir.path()).ends_with("playback events: problem 49\n"));
    }

    #[test]
    fn the_home_folder_is_not_named() {
        assert_eq!(
            without_home(
                "could not read /Users/someone/Music/a.mp3",
                Some("/Users/someone")
            ),
            "could not read ~/Music/a.mp3"
        );
        assert_eq!(
            without_home(r"C:\Users\someone\Music\a.mp3", Some(r"C:\Users\someone")),
            r"~\Music\a.mp3"
        );
        assert_eq!(without_home("no path", None), "no path");
        assert_eq!(without_home("a /b", Some("")), "a /b");
    }

    #[test]
    fn a_long_session_keeps_the_log_small() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), 2_000);
        // A thousand different problems, a minute apart: nothing repeats.
        for n in 0..1_000u64 {
            writer
                .write(&entry(n * 60, "playback events", &format!("problem {n}")))
                .unwrap();
        }
        let current = fs::metadata(dir.path().join(LOG_NAME)).unwrap().len();
        let old = fs::metadata(dir.path().join(OLD_LOG_NAME)).unwrap().len();
        assert!(current <= 2_000 && old <= 2_000, "{current} {old}");
        // The newest is in the current log, the one before it in the old.
        assert!(read_log(dir.path()).ends_with("playback events: problem 999\n"));
        assert!(
            !fs::read_to_string(dir.path().join(OLD_LOG_NAME))
                .unwrap()
                .contains("problem 999")
        );
        // What it remembers to spot repeats stays small too.
        assert!(writer.recent.len() <= 64);
    }

    #[test]
    fn problems_before_the_folder_is_known_are_written_once_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let log = ProblemLog::start();
        assert_eq!(log.path(), None);
        log.record("startup", "first");
        log.use_dir(dir.path().to_path_buf());
        // A second folder is ignored.
        log.use_dir(dir.path().join("elsewhere"));
        log.record("startup", "second");
        log.flush();
        let text = read_log(dir.path());
        assert!(text.contains("startup: first\n") && text.contains("startup: second\n"));
        assert!(!dir.path().join("elsewhere").exists());
    }

    #[test]
    fn too_many_problems_before_the_folder_is_known_are_dropped_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let log = ProblemLog::start();
        for n in 0..PENDING_MAX + 10 {
            log.record("startup", format!("problem {n}"));
        }
        log.use_dir(dir.path().to_path_buf());
        log.flush();
        assert_eq!(read_log(dir.path()).lines().count(), PENDING_MAX);
    }

    #[test]
    fn a_long_reason_is_cut_short() {
        let dir = tempfile::tempdir().unwrap();
        let log = log_in(&dir);
        log.record("crash", "é".repeat(500));
        log.flush();
        let text = read_log(dir.path());
        assert!(
            text.trim_end()
                .ends_with(&format!("crash: {}…", "é".repeat(REASON_MAX)))
        );
    }

    #[test]
    fn a_log_that_cant_be_written_doesnt_fail_the_app() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the log's folder should be.
        let blocked = dir.path().join("logs");
        fs::write(&blocked, "").unwrap();
        let log = ProblemLog::start();
        log.use_dir(blocked.clone());
        log.record("settings", "disk full");
        log.flush();
        assert!(blocked.is_file());
    }

    #[test]
    fn a_crash_location_names_the_file_not_its_folders() {
        assert_eq!(
            short_location(
                "/Users/someone/.cargo/registry/src/x/lofty-0.26.0/src/mp4/ilst.rs",
                42
            ),
            "ilst.rs:42"
        );
        assert_eq!(short_location("player.rs", 7), "player.rs:7");
    }

    #[test]
    fn a_crash_is_recorded_with_its_message_and_place() {
        let dir = tempfile::tempdir().unwrap();
        let log = log_in(&dir);
        // (The hook is the whole program's: other tests' panics, if any
        // happen meanwhile, land in this log too. Checked with `contains`.)
        log.record_crashes();
        let formatted = std::panic::catch_unwind(|| {
            let detail = String::from("the deck went away");
            panic!("{detail}");
        });
        let plain = std::panic::catch_unwind(|| panic!("plain message"));
        let no_message = std::panic::catch_unwind(|| std::panic::panic_any(42));
        drop(std::panic::take_hook());
        assert!(formatted.is_err() && plain.is_err() && no_message.is_err());
        let text = read_log(dir.path());
        for expected in [
            "crash: the deck went away (at problems.rs:",
            "crash: plain message (at problems.rs:",
            "crash: (no message) (at problems.rs:",
        ] {
            assert!(text.contains(expected), "{expected} in {text}");
        }
    }
}
