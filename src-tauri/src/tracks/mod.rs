//! Audio tracks: reading the files and folders the DJ drops on the milonga.
//!
//! - [`scan`] finds audio files inside a dropped folder.
//! - [`tags`] reads one file's tags through a configurable [`tags::TagMapping`].
//! - [`decode`] opens a file to decode it (playing, silences, waveforms).
//! - [`write`] saves the DJ's edits into a file's tags ("Write changes back to original file").
//!
//! Also the cortina folder's list ([`read_cortina_folder`]).

pub mod bpm;
pub mod decode;
pub mod find;
pub mod metadata;
pub mod scan;
pub mod tags;
pub mod write;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use scan::{find_audio_files, is_audio_file};
use tags::{TagMapping, TagSources, read_track};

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
    /// The audio's bit rate, in kbps, from the file (never stored in a
    /// milonga, nor overridden).
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    /// Its beats per minute, from the file's BPM tag (`TBPM`, Vorbis'
    /// `BPM`, MP4's `tmpo`), rounded to a whole number; never stored in a
    /// milonga, nor overridden (milestone 21, the owner's, 2026-12-28).
    #[serde(default)]
    pub bpm: Option<u32>,
    /// Set when the file could not be parsed. The track is still listed so the
    /// DJ can see it, but it is probably not playable.
    pub tag_error: Option<String>,
    /// The tag each field was read from.
    pub sources: TagSources,
}

/// A file's size and when it was last changed, taken just *before* its tags
/// are read: if either differs later, the file changed since, and its tags
/// are read again (the library keeps it with each track).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    /// Milliseconds since 1970 (0 if the system doesn't say).
    pub modified_ms: u64,
    pub size: u64,
}

impl Stamp {
    /// The file's stamp, or `None` if there's no file at `path`.
    pub fn of(path: &Path) -> Option<Stamp> {
        let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        Some(Stamp {
            modified_ms,
            size: meta.len(),
        })
    }
}

impl Track {
    /// What's known of a file whose tags can't be read (it's missing, say):
    /// its path, and its name for a title.
    pub fn placeholder(path: &Path) -> Track {
        Track {
            path: path.to_string_lossy().into_owned(),
            title: path.file_stem().map_or_else(
                || path.to_string_lossy().into_owned(),
                |s| s.to_string_lossy().into_owned(),
            ),
            orchestra: None,
            singer: None,
            album: None,
            year: None,
            genre: None,
            duration_ms: None,
            bitrate_kbps: None,
            bpm: None,
            tag_error: None,
            sources: TagSources::default(),
        }
    }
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

/// The cortinas the DJ can pick from: the audio files in the cortina folder
/// (Settings) and its subfolders, with their tags, in path order.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CortinaFolder {
    /// The folder, or `None` if the DJ hasn't chosen one.
    pub folder: Option<String>,
    /// The folder is set but isn't there (a disconnected drive, say).
    pub missing: bool,
    /// Why the folder couldn't be read (macOS privacy, permissions, a file
    /// rather than a folder), so it doesn't look empty.
    pub error: Option<String>,
    pub tracks: Vec<Track>,
}

/// Lists the cortina folder's audio files with their tags. Read anew each
/// time, so files added in Finder show up. Hidden files are skipped, as in
/// a dropped folder.
pub fn read_cortina_folder(folder: Option<&str>, mapping: &TagMapping) -> CortinaFolder {
    let mut listed = CortinaFolder {
        folder: folder.map(str::to_owned),
        missing: false,
        error: None,
        tracks: Vec::new(),
    };
    let Some(folder) = folder else {
        return listed;
    };
    let path = PathBuf::from(folder);
    // Tried first: the walk below skips what it can't read, which would
    // make an unreadable folder look empty.
    match std::fs::read_dir(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => listed.missing = true,
        Err(err) => listed.error = Some(err.to_string()),
        Ok(_) => listed.tracks = read_dropped(&[path], mapping).tracks,
    }
    listed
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

    #[test]
    fn a_files_stamp_is_its_size_and_time_and_none_without_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        fs::write(&path, b"not really audio").unwrap();
        let stamp = Stamp::of(&path).unwrap();
        assert_eq!(stamp.size, 16);
        assert!(stamp.modified_ms > 0);
        assert_eq!(Stamp::of(&dir.path().join("gone.mp3")), None);
        assert_eq!(Stamp::of(dir.path()), None, "a folder isn't a file");
    }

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

    #[test]
    fn lists_the_cortina_folder_with_its_subfolders_in_path_order() {
        let dir = folder(&[
            ("untagged.wav", "waltzes/b.wav"),
            ("tagged.mp3", "a.mp3"),
            ("tagged.mp3", ".hidden.mp3"),
        ]);
        let folder = dir.path().to_str().unwrap();
        let listed = read_cortina_folder(Some(folder), &TagMapping::default());
        assert_eq!(listed.folder.as_deref(), Some(folder));
        assert!(!listed.missing);
        let names: Vec<_> = listed
            .tracks
            .iter()
            .map(|t| Path::new(&t.path).file_name().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["a.mp3", "b.wav"]);
        assert!(listed.tracks[0].duration_ms.is_some(), "tags are read");
    }

    #[test]
    fn a_cortina_folder_not_set_not_there_or_not_a_folder_lists_nothing() {
        let unset = read_cortina_folder(None, &TagMapping::default());
        assert_eq!(
            (unset.folder, unset.missing, unset.error, unset.tracks.len()),
            (None, false, None, 0)
        );
        let gone = read_cortina_folder(Some("/no/such/folder"), &TagMapping::default());
        assert!(gone.missing);
        assert!(gone.tracks.is_empty());

        // A file where the folder should be: said so, not "empty".
        let dir = folder(&[("tagged.mp3", "a.mp3")]);
        let file = dir.path().join("a.mp3");
        let listed = read_cortina_folder(file.to_str(), &TagMapping::default());
        assert!(!listed.missing);
        assert!(listed.error.is_some());
        assert!(listed.tracks.is_empty());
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
