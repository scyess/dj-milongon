//! Measures the file work the player does as each track starts (Vibe Check
//! INV-02, MAINT-02), the way the player does it: when an item starts, the
//! next one is loaded (opened, its decoder started: in every mode), and in
//! "Minimum gap" mode, after a track (every track gets the gap, never a
//! cortina), the silence at the ends of the playing file and the next is
//! measured (each file once per run: two as a track starts whose file wasn't
//! measured yet, such as the first after a cortina, or the very first). The player holds the locks the
//! controls wait for meanwhile, and the player bar and the dancers' display
//! switch after it; the audio never waits. Nothing is played or written.
//!
//! cargo run --release --manifest-path src-tauri/Cargo.toml --example measure -- <a .milonga file>
//!
//! A release build, like the installed app (`tauri dev` decodes several
//! times slower). For a cold run, unplug the drive and plug it back in
//! first: the measurement then reads from the disk. The report names files,
//! never their folders.

use std::collections::HashSet;
use std::num::NonZero;
use std::path::Path;
use std::time::{Duration, Instant};

use dj_milongon_lib::milonga::file;
use dj_milongon_lib::milonga::model::TrackGap;
use dj_milongon_lib::playback::deck::Format;
use dj_milongon_lib::playback::loader::{FileLoader, Loader};
use dj_milongon_lib::playback::order::{Entry, Gap, gap_after, play_order};
use dj_milongon_lib::playback::silence;

/// The device's usual format; the loader converts to it as it reads.
const FORMAT: Format = Format {
    channels: NonZero::new(2).unwrap(),
    rate: NonZero::new(44_100).unwrap(),
};

/// The gap's length doesn't change the work, only whether it's done.
const MINIMUM_GAP: TrackGap = TrackGap::Minimum { ms: 2000 };

/// The work done as one item starts, to have the next one ready.
struct Transition {
    /// The next item's file name.
    next: String,
    /// Loading it: in every mode.
    load: Duration,
    /// Measuring the silence of the files not measured yet (Minimum gap).
    silence: Duration,
    /// How many files that was: 0 (a cortina starting), 1, or 2 (a track
    /// starting that wasn't measured yet, such as the first after a cortina).
    measured: usize,
    failed: Option<String>,
}

fn main() {
    let Some(source) = std::env::args().nth(1) else {
        eprintln!("Usage: measure <a .milonga file>");
        std::process::exit(2);
    };
    let order = match file::load(Path::new(&source)) {
        Ok(milonga) => play_order(&milonga),
        Err(err) => {
            eprintln!("Can't read {}: {err}", name(&source));
            std::process::exit(1);
        }
    };
    println!("Measuring {} items of {}", order.len(), name(&source));

    let started = Instant::now();
    let mut measured = HashSet::new();
    let transitions: Vec<Transition> = order
        .windows(2)
        .map(|pair| transition(&pair[0], &pair[1], &mut measured))
        .collect();
    report(&transitions, started.elapsed());

    // The same files again, now in the system's file cache (a second run of
    // the app, or a drive that was just read).
    let mut warm: Vec<Duration> = measured
        .iter()
        .map(|path: &String| {
            let begun = Instant::now();
            let _ = silence::measure(path);
            begun.elapsed()
        })
        .collect();
    warm.sort();
    println!(
        "\nOne file's silence again, cache warm (ms): median {:.1}, slowest {:.1}",
        ms(percentile(&warm, 50)),
        ms(warm.last().copied().unwrap_or_default())
    );
}

/// What the player does as `playing` starts, with `measured` its cache.
fn transition(playing: &Entry, next: &Entry, measured: &mut HashSet<String>) -> Transition {
    let begun = Instant::now();
    let loaded = FileLoader.load(&next.path, FORMAT);
    let load = begun.elapsed();
    // The loaded audio is dropped at once: only the time counts.
    let mut failed = loaded.err();

    let begun = Instant::now();
    let mut count = 0;
    if let Gap::AtLeast(_) = gap_after(playing, MINIMUM_GAP) {
        for path in [&playing.path, &next.path] {
            if measured.insert(path.clone()) {
                count += 1;
                if let Err(err) = silence::measure(path) {
                    failed.get_or_insert(err);
                }
            }
        }
    }
    Transition {
        next: name(&next.path),
        load,
        silence: begun.elapsed(),
        measured: count,
        failed,
    }
}

fn report(transitions: &[Transition], took: Duration) {
    println!("First pass took {:.1} s in all.", took.as_secs_f64());
    println!(
        "\nThe wait as an item starts (ms)   median    95th %   slowest   (of {})",
        transitions.len()
    );
    let line = |label: &str, mut values: Vec<Duration>| {
        values.sort();
        println!(
            "{label:<33} {:>7.1} {:>9.1} {:>9.1}   ({})",
            ms(percentile(&values, 50)),
            ms(percentile(&values, 95)),
            ms(values.last().copied().unwrap_or_default()),
            values.len()
        );
    };
    line(
        "Any mode: loading the next",
        transitions.iter().map(|t| t.load).collect(),
    );
    line(
        "Minimum gap: load + silence",
        transitions.iter().map(|t| t.load + t.silence).collect(),
    );
    for files in [1, 2] {
        line(
            &format!("  where {files} file(s) measured"),
            transitions
                .iter()
                .filter(|t| t.measured == files)
                .map(|t| t.load + t.silence)
                .collect(),
        );
    }

    let mut slowest: Vec<&Transition> = transitions.iter().collect();
    slowest.sort_by_key(|t| std::cmp::Reverse(t.load + t.silence));
    println!("\nSlowest, Minimum gap (ms: in all, load, silence; files measured; next item):");
    for t in slowest.iter().take(10) {
        println!(
            "{:>8.1} {:>7.1} {:>8.1}   {}   {}",
            ms(t.load + t.silence),
            ms(t.load),
            ms(t.silence),
            t.measured,
            t.next
        );
    }
    let failed: Vec<_> = transitions.iter().filter(|t| t.failed.is_some()).collect();
    if !failed.is_empty() {
        println!("\n{} items couldn't be loaded or measured:", failed.len());
        for t in failed {
            println!("  {}: {}", t.next, t.failed.as_deref().unwrap_or(""));
        }
    }
}

/// The nearest-rank percentile of `sorted`.
fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let rank = (sorted.len() * percent).div_ceil(100).saturating_sub(1);
    sorted.get(rank).copied().unwrap_or_default()
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Just the file's name: the report goes into the project's notes, which
/// never name the DJ's folders.
fn name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}
