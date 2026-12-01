//! Audio tracks: reading the files and folders the DJ drops on the milonga.
//!
//! - [`scan`] finds audio files inside a dropped folder.
//! - [`tags`] reads one file's tags through a configurable [`tags::TagMapping`].
//! - [`write`] saves the DJ's edits into a file's tags ("Write changes back to original file").

pub mod scan;
pub mod tags;
pub mod write;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use scan::{find_audio_files, is_audio_file};
use tags::{TagMapping, read_track};

/// One audio file, with the tag values the UI shows.
///
/// These are the values read from the file. Per-milonga overrides (milestone 3)
/// are layered on top in `metadata/derive.rs` and never change this struct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Track {
    /// Absolute path. This is the track's identity (see `TrackRef` in the plan).
    pub path: String,
    /// The title tag, or the file name without extension if there is none.
    pub title: String,
    pub orchestra: Option<String>,
    pub singer: Option<String>,
    pub album: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub duration_ms: Option<u32>,
    /// Set when the file could not be parsed. The track is still listed so the
    /// DJ can see it, but it is probably not playable.
    pub tag_error: Option<String>,
}

/// The result of reading dropped files and folders.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DroppedTracks {
    /// The tracks, in drop order; each folder's files in path order.
    pub tracks: Vec<Track>,
    /// Dropped items that aren't audio files or folders (such as a PDF), plus
    /// paths that can't be represented as UTF-8. Non-audio files *inside* a
    /// dropped folder (cover art, notes) are ignored without counting.
    pub skipped: u32,
}

/// Reads the tags of everything dropped on the milonga.
///
/// Each path may be a file or a folder. Folders are searched recursively (see
/// [`find_audio_files`]). Order is kept: the items in the order they were
/// dropped, and each folder's files sorted by path.
pub fn read_dropped(paths: &[PathBuf], mapping: &TagMapping) -> DroppedTracks {
    let mut result = DroppedTracks::default();
    for path in paths {
        if path.is_dir() {
            for file in find_audio_files(path) {
                add_file(&mut result, &file, mapping);
            }
        } else if path.is_file() && is_audio_file(path) {
            add_file(&mut result, path, mapping);
        } else {
            result.skipped += 1;
        }
    }
    result
}

fn add_file(result: &mut DroppedTracks, file: &Path, mapping: &TagMapping) {
    // Paths travel to the UI as JSON strings, which must be valid UTF-8.
    // macOS paths always are; this only skips exotic names on other systems.
    if file.to_str().is_some() {
        result.tracks.push(read_track(file, mapping));
    } else {
        result.skipped += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    /// Copies fixtures into a temp folder: `(fixture, destination)` pairs.
    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (from, to) in files {
            let dest = dir.path().join(to);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(fixture(from), dest).unwrap();
        }
        dir
    }

    fn file_names(dropped: &DroppedTracks) -> Vec<String> {
        dropped
            .tracks
            .iter()
            .map(|t| {
                Path::new(&t.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    #[test]
    fn a_dropped_folder_adds_its_audio_files_in_path_order() {
        let dir = folder(&[
            ("tagged.mp3", "Pugliese/2 Recuerdo.mp3"),
            ("tagged.flac", "Pugliese/1 La yumba.flac"),
            ("untagged.wav", "Pugliese/cd2/3 Negracha.wav"),
        ]);
        fs::write(dir.path().join("Pugliese/cover.jpg"), b"").unwrap();

        let dropped = read_dropped(&[dir.path().join("Pugliese")], &TagMapping::default());

        assert_eq!(
            file_names(&dropped),
            ["1 La yumba.flac", "2 Recuerdo.mp3", "3 Negracha.wav"]
        );
        assert_eq!(dropped.skipped, 0, "files inside folders are not counted");
        assert_eq!(
            dropped.tracks[1].orchestra.as_deref(),
            Some("Osvaldo Pugliese")
        );
    }

    #[test]
    fn dropped_items_keep_their_drop_order() {
        let dir = folder(&[
            ("tagged.mp3", "b.mp3"),
            ("tagged.flac", "a.flac"),
            ("tagged.ogg", "folder/c.ogg"),
        ]);
        let p = dir.path();

        let dropped = read_dropped(
            &[p.join("b.mp3"), p.join("folder"), p.join("a.flac")],
            &TagMapping::default(),
        );

        assert_eq!(file_names(&dropped), ["b.mp3", "c.ogg", "a.flac"]);
    }

    #[test]
    fn non_audio_and_missing_items_are_skipped() {
        let dir = folder(&[("tagged.mp3", "a.mp3")]);
        fs::write(dir.path().join("notes.pdf"), b"").unwrap();

        let dropped = read_dropped(
            &[
                dir.path().join("notes.pdf"),
                dir.path().join("a.mp3"),
                dir.path().join("gone.mp3"),
            ],
            &TagMapping::default(),
        );

        assert_eq!(file_names(&dropped), ["a.mp3"]);
        assert_eq!(dropped.skipped, 2);
    }

    #[test]
    fn unreadable_audio_files_are_still_added() {
        let dir = folder(&[("corrupt.mp3", "broken.mp3")]);
        let dropped = read_dropped(&[dir.path().join("broken.mp3")], &TagMapping::default());
        assert_eq!(dropped.tracks.len(), 1);
        assert!(dropped.tracks[0].tag_error.is_some());
    }
}
