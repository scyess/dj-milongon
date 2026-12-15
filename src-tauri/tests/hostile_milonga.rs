//! The milonga reader against deliberately hostile files (Vibe Check
//! INV-04): structures crafted to make a YAML reader blow up, each fed to
//! the app's own loader (`milonga::file::from_text`) under a wall-clock
//! guard (a thread, given 10 s) and a memory guard (this test binary counts
//! every allocation, and refuses any past 1 GB in use, which aborts the run
//! at once rather than exhausting the machine). Each must be refused by the
//! limit named, quickly and in little memory.
//!
//! The reader (serde-saphyr) has a budget on by default: nesting depth,
//! node, alias and anchor counts, text size, documents. These cases check
//! the app really gets that protection. The budget applies once the text
//! is in memory, so `load` refuses a file over `MAX_FILE_BYTES` before
//! reading it (the last test).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use dj_milongon_lib::milonga::file::{self, FileError, MAX_FILE_BYTES, from_text};

const MB: usize = 1024 * 1024;

/// The system allocator, counting the bytes in use and their peak, and
/// refusing past `CAP` (a case expanding without limit fails at once, with
/// "memory allocation failed", instead of swapping the machine to a halt).
struct Counting;

const CAP: usize = 1024 * MB;
static IN_USE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if IN_USE.load(Ordering::Relaxed) + layout.size() > CAP {
            return std::ptr::null_mut();
        }
        // SAFETY: passed on unchanged to the system allocator.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let now = IN_USE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: passed on unchanged to the system allocator.
        unsafe { System.dealloc(ptr, layout) };
        IN_USE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The tests here take turns: the counters are shared, and the test runner
/// would otherwise run them side by side.
static MEASURING: Mutex<()> = Mutex::new(());

fn measuring() -> std::sync::MutexGuard<'static, ()> {
    // A test that failed holding it poisons it; the next may still measure.
    MEASURING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What happened to one hostile file.
struct Outcome {
    refused: Option<String>,
    took: Duration,
    /// The most memory in use at once while loading, beyond the text itself.
    peak_bytes: usize,
}

/// Loads `text` on a thread, given 10 s; `None` if it didn't finish. Waits
/// for the thread to end, its text freed, before the next case is measured.
fn load(text: String) -> Option<Outcome> {
    let (done, finished) = channel();
    let base = IN_USE.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let started = Instant::now();
    let thread = std::thread::spawn(move || {
        let refused = from_text(&text).err().map(|err| err.to_string());
        drop(text);
        let _ = done.send(refused);
    });
    let refused = finished.recv_timeout(Duration::from_secs(10)).ok()?;
    let took = started.elapsed();
    let peak_bytes = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    let _ = thread.join();
    Some(Outcome {
        refused,
        took,
        peak_bytes,
    })
}

/// "Billion laughs": ten values, then each level repeats the one before ten
/// times through aliases, so a reader that expands them builds ten times
/// 10^levels values; the last level is the value of `field` (an unknown
/// one is still read through).
fn alias_bomb(levels: usize, field: &str) -> String {
    let mut text = String::from(
        "schemaVersion: 8\nlaugh0: &l0 [\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\"]\n",
    );
    for level in 1..=levels {
        let previous = format!("*l{}", level - 1);
        let repeated = [previous.as_str(); 10].join(",");
        text.push_str(&format!("laugh{level}: &l{level} [{repeated}]\n"));
    }
    text.push_str(&format!("{field}: *l{levels}\n"));
    text
}

/// One value nested `depth` deep, in flow style: `[[[…]]]`.
fn deep_flow(depth: usize) -> String {
    format!(
        "schemaVersion: 8\nitems: {}{}\n",
        "[".repeat(depth),
        "]".repeat(depth)
    )
}

/// One value nested `depth` deep, in block style: a list in a list in…
fn deep_block(depth: usize) -> String {
    let mut text = String::from("schemaVersion: 8\nitems:\n");
    for level in 0..depth {
        text.push_str(&" ".repeat(level));
        text.push_str("-\n");
    }
    text
}

/// A valid milonga of one tanda of `tracks` tracks: a large document by
/// node count, small in bytes; only the node limit can refuse it.
fn huge_tanda(tracks: usize) -> String {
    let mut text = String::from("schemaVersion: 8\nitems:\n- type: tanda\n  tracks:\n");
    for _ in 0..tracks {
        text.push_str("  - path: /a.mp3\n");
    }
    text
}

/// A title `bytes` long: one huge text value.
fn huge_title(bytes: usize) -> String {
    format!(
        "schemaVersion: 8\ntitle: {}\nitems: []\n",
        "a".repeat(bytes)
    )
}

/// `count` documents, one after another.
fn document_storm(count: usize) -> String {
    "---\nschemaVersion: 8\nitems: []\n".repeat(count)
}

#[test]
fn hostile_files_are_refused_quickly_and_in_little_memory() {
    let _turn = measuring();
    // (what, the file, what refuses it, the most memory it may take
    // beyond its text)
    let cases: Vec<(&str, String, &str, usize)> = vec![
        (
            "an alias bomb, 10^9 values, under an unknown field",
            alias_bomb(8, "extra"),
            "budget breached: Nodes",
            96 * MB,
        ),
        (
            "an alias bomb, 10^6 values, as the items",
            alias_bomb(5, "items"),
            "budget breached: Nodes",
            96 * MB,
        ),
        (
            "flow nesting 100,000 deep",
            deep_flow(100_000),
            "recursion limit exceeded",
            64 * MB,
        ),
        (
            "block nesting 5,000 deep",
            deep_block(5_000),
            "budget breached: Depth",
            64 * MB,
        ),
        (
            "a tanda of 300,000 tracks",
            huge_tanda(300_000),
            "budget breached: Nodes",
            256 * MB,
        ),
        (
            "a 70 MB title",
            huge_title(70 * MB),
            "budget breached: ScalarBytes",
            256 * MB,
        ),
        (
            "2,000 documents",
            document_storm(2_000),
            "multiple YAML documents",
            64 * MB,
        ),
    ];
    let mut report = Vec::new();
    for (what, text, by, budget) in cases {
        let size = text.len();
        let outcome = load(text).unwrap_or_else(|| panic!("{what}: still loading after 10 s"));
        let refused = outcome.refused.as_deref().unwrap_or("ACCEPTED");
        report.push(format!(
            "{what} ({} KB): {} ms, {} MB at most: {}",
            size / 1024,
            outcome.took.as_millis(),
            outcome.peak_bytes / MB,
            refused.lines().next().unwrap_or(""),
        ));
        assert!(refused.contains(by), "{what}: {refused}");
        // Generous: a coverage build runs several times slower.
        assert!(
            outcome.took < Duration::from_secs(8),
            "{what}: {:?}",
            outcome.took
        );
        assert!(
            outcome.peak_bytes < budget,
            "{what}: {} MB",
            outcome.peak_bytes / MB
        );
    }
    // `cargo test -- --nocapture` shows what each file did.
    println!("{}", report.join("\n"));
}

#[test]
fn a_file_over_the_limit_is_refused_before_it_is_read() {
    let _turn = measuring();
    // Just over the limit (sparse on macOS: it takes no disk space). Without
    // the size check, reading it would take 32 MB.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Enormous.milonga");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_FILE_BYTES + 1)
        .unwrap();
    let base = IN_USE.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let refused = file::load(&path).err();
    let peak = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    assert!(matches!(refused, Some(FileError::TooLarge)), "{refused:?}");
    assert!(peak < MB, "{peak} bytes: it wasn't read");
    assert_eq!(MAX_FILE_BYTES, 32 * 1024 * 1024, "the owner's limit");
}
