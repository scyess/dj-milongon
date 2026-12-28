//! "Find BpM"'s measuring (milestone 21, `tracks/bpm.rs`) on files and
//! folders, beside the BPM their tags have (Mixxx's, say), to compare.
//! Nothing is written. A vals (by its genre tag) is counted on its 1-2-3,
//! as Find BpM counts it.
//!
//! cargo run --release --manifest-path src-tauri/Cargo.toml --example bpm -- <files or folders>

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use dj_milongon_lib::tracks::bpm::{Counting, measure};
use dj_milongon_lib::tracks::tags::{TagMapping, read_track};

fn main() {
    let mut files: Vec<PathBuf> = Vec::new();
    for arg in std::env::args().skip(1) {
        let path = PathBuf::from(arg);
        if path.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(&path)
                .map(|dir| dir.filter_map(|e| e.ok().map(|e| e.path())).collect())
                .unwrap_or_default();
            inside.sort();
            files.extend(inside.into_iter().filter(|p| is_audio(p)));
        } else {
            files.push(path);
        }
    }
    println!(
        "{:<40} {:>6} {:>7} {:>6}  genre",
        "file", "tag", "found", "ms"
    );
    let stop = AtomicBool::new(false);
    for file in files {
        let track = read_track(&file, &TagMapping::default());
        let counting = Counting::for_genre(track.genre.as_deref());
        let started = Instant::now();
        let found = match measure(&file, counting, &stop) {
            Ok(bpm) => format!("{bpm:.1}"),
            Err(err) => err.to_string(),
        };
        let name: String = file
            .file_name()
            .map(|n| n.to_string_lossy().chars().take(40).collect())
            .unwrap_or_default();
        let tag = track.bpm.map_or_else(|| "-".into(), |b| b.to_string());
        println!(
            "{name:<40} {tag:>6} {found:>7} {:>6}  {}",
            started.elapsed().as_millis(),
            track.genre.unwrap_or_default()
        );
    }
}

fn is_audio(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .as_deref(),
        Some("mp3" | "flac" | "m4a" | "ogg" | "wav" | "aac" | "aiff")
    )
}
