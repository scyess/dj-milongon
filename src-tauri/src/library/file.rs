//! The library's file, `library.json` in the app's data folder: the only
//! code that reads or writes it. JSON, not YAML like a milonga: it's the
//! app's own, can hold tens of thousands of tracks, and is read at every
//! start.
//!
//! ```json
//! { "version": 1, "tagMapping": { ... }, "tracks": [ { "track": { ... }, "stamp": { ... } } ] }
//! ```
//!
//! A track that can't be read is left out, keeping the others (and a copy
//! of the file); a damaged file is set aside, never written over.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use thiserror::Error;

use super::{Entry, Library};
use crate::tracks::tags::TagMapping;
use crate::tracks::write::{replace_file, sync_folder};

/// The file format's version: a change bumps it, and older files are
/// converted when read. 2: tracks have their bit rate (version 1's are
/// read again for it: their stamps are dropped). 3: and their BPM (version
/// 2's are read again for it, likewise).
pub const VERSION: u32 = 3;
/// Larger isn't a library (20,000 tracks take about 10 MB).
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum LibraryFileError {
    #[error("{0}")]
    Io(#[from] io::Error),
    /// Not the file's content: a parse error can quote it (a track's path).
    #[error("damaged")]
    Damaged,
    #[error("written by a newer version of the app (format {0})")]
    Newer(u32),
    #[error("too large")]
    TooLarge,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Written<'a> {
    version: u32,
    tag_mapping: &'a TagMapping,
    tracks: Vec<&'a Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored<'a> {
    version: u32,
    #[serde(default, borrow)]
    tag_mapping: Option<&'a RawValue>,
    /// Each track's text, read on its own: one that can't be read is left
    /// out, keeping the others.
    #[serde(default, borrow)]
    tracks: Vec<&'a RawValue>,
}

/// The library as the file's text.
pub fn to_text(library: &Library) -> Result<String, LibraryFileError> {
    serde_json::to_string(&Written {
        version: VERSION,
        tag_mapping: library.mapping(),
        tracks: library.entries().collect(),
    })
    .map_err(|_| LibraryFileError::Damaged)
}

/// The library in `text`, and how many of its tracks couldn't be read. A
/// file none of whose tracks can be read is damaged: never taken for an
/// empty library, which would then be saved over it.
pub fn from_text(text: &str) -> Result<(Library, usize), LibraryFileError> {
    let read: Stored = serde_json::from_str(text).map_err(|_| LibraryFileError::Damaged)?;
    if read.version > VERSION {
        return Err(LibraryFileError::Newer(read.version));
    }
    // A mapping that can't be read: every file is read again with the DJ's.
    let mapping = read
        .tag_mapping
        .and_then(|raw| serde_json::from_str(raw.get()).ok())
        .unwrap_or_default();
    let total = read.tracks.len();
    let mut entries: Vec<Entry> = read
        .tracks
        .into_iter()
        .filter_map(|raw| serde_json::from_str(raw.get()).ok())
        .collect();
    if read.version < 3 {
        // Read before tracks had their bit rate (2) or BPM (3): read again
        // at the next look.
        for entry in &mut entries {
            entry.stamp = None;
        }
    }
    if total > 0 && entries.is_empty() {
        return Err(LibraryFileError::Damaged);
    }
    let unreadable = total - entries.len();
    Ok((Library::new(entries, mapping), unreadable))
}

/// The text of the file at `path` (`None` if there's no file yet), if it
/// isn't larger than `max` bytes.
pub fn read_text(path: &Path, max: u64) -> Result<Option<String>, LibraryFileError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let mut text = String::new();
    file.take(max + 1)
        .read_to_string(&mut text)
        .map_err(|err| match err.kind() {
            io::ErrorKind::InvalidData => LibraryFileError::Damaged,
            _ => LibraryFileError::Io(err),
        })?;
    if text.len() as u64 > max {
        return Err(LibraryFileError::TooLarge);
    }
    Ok(Some(text))
}

/// The library at `path` (`None` if there's no file yet), and how many of
/// its tracks couldn't be read.
pub fn load(path: &Path) -> Result<Option<(Library, usize)>, LibraryFileError> {
    match read_text(path, MAX_FILE_BYTES)? {
        Some(text) => from_text(&text).map(Some),
        None => Ok(None),
    }
}

/// Writes `text` to `path` whole or not at all, as a milonga is saved: to a
/// file beside it, flushed to the disk, which then takes its place (so a
/// power cut never leaves it empty).
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    let written = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        replace_file(&temp, path)
    })();
    match written {
        Ok(()) => {
            sync_folder(path);
            Ok(())
        }
        Err(err) => {
            // Best effort: no stray copy left behind.
            let _ = std::fs::remove_file(&temp);
            Err(err)
        }
    }
}

/// Beside `path`: `<its name>-<what>-<seconds since 1970>.json`
/// (`library-unreadable-…`), a name no file has yet.
fn aside(path: &Path, what: &str) -> PathBuf {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let named = |n: u32| {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        path.with_file_name(format!("{stem}-{what}-{seconds}{suffix}.json"))
    };
    let mut n = 0;
    while named(n).exists() {
        n += 1;
    }
    named(n)
}

/// Moves the file at `path` aside (`library-<what>-….json`), so it isn't
/// lost.
pub fn set_aside(path: &Path, what: &str) -> io::Result<PathBuf> {
    let aside = aside(path, what);
    std::fs::rename(path, &aside)?;
    Ok(aside)
}

/// Keeps a copy of the file at `path` aside (`library-<what>-….json`).
pub fn keep_copy(path: &Path, what: &str) -> io::Result<PathBuf> {
    let aside = aside(path, what);
    std::fs::copy(path, &aside)?;
    Ok(aside)
}

/// Locks the library's folder (`library.lock` beside `path`) for this copy
/// of the app, held while the file lives (the system lets go when the app
/// ends, a crash included), or says why it can't: another copy of the app
/// the single-instance plugin missed (another user account on the Mac, a
/// copy run as administrator on Windows) has it.
pub fn lock(path: &Path) -> io::Result<File> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("library.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "another copy of the app is using it",
        )),
        Err(std::fs::TryLockError::Error(err)) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Stamp;
    use super::super::tests::track;
    use super::*;

    fn library() -> Library {
        let mut mapping = TagMapping::default();
        mapping.title.clear();
        Library::new(
            [
                Entry {
                    track: track("/Music/b.mp3", "B"),
                    stamp: Some(Stamp {
                        modified_ms: 1_700_000_000_000,
                        size: 4_000_000,
                    }),
                    missing: true,
                },
                Entry {
                    track: track("/Music/a.mp3", "A"),
                    stamp: None,
                    missing: false,
                },
            ],
            mapping,
        )
    }

    #[test]
    fn it_round_trips_but_for_whats_looked_at_anew() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/library.json");
        let library = library();
        write(&path, &to_text(&library).unwrap()).unwrap();
        assert!(!path.with_extension("json.tmp").exists());
        let (read, unreadable) = load(&path).unwrap().unwrap();
        assert_eq!(unreadable, 0);
        assert_eq!(read.mapping(), library.mapping());
        let entries: Vec<&Entry> = read.entries().collect();
        assert_eq!(entries[0].track, track("/Music/a.mp3", "A"));
        assert_eq!(entries[1].stamp, library.entries().nth(1).unwrap().stamp);
        // Whether a file is missing isn't kept: it's looked at at each start.
        assert!(!entries[1].missing);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(r#"{"version":3,"tagMapping":"#), "{text}");
    }

    /// A library file as version 1 writes it, every field set: it must
    /// always read back whole (a change to `Track` or its parts that would
    /// lose it bumps `VERSION`, and converts).
    const VERSION_1: &str = r#"{"version":1,
        "tagMapping":{"title":[{"kind":"title"}],"orchestra":[{"kind":"artist"},{"kind":"albumArtist"}],
            "singer":[{"kind":"custom","name":"SINGER"}],"album":[{"kind":"album"}],
            "year":[{"kind":"date"}],"genre":[{"kind":"genre"}]},
        "tracks":[{"track":{"path":"/Music/Pugliese/Recuerdo.flac","title":"Recuerdo",
            "orchestra":"Osvaldo Pugliese","singer":"Alberto Morán","album":"Ausencia",
            "year":1944,"genre":"Tango","durationMs":181000,"tagError":"odd tags",
            "sources":{"title":{"kind":"title"},"orchestra":{"kind":"artist"},
                "singer":{"kind":"custom","name":"SINGER"},"album":{"kind":"album"},
                "year":{"kind":"date"},"genre":{"kind":"genre"}}},
            "stamp":{"modifiedMs":1700000000000,"size":4000000}}]}"#;

    #[test]
    fn a_version_1_file_reads_back_whole() {
        use crate::tracks::Track;
        use crate::tracks::tags::{TagField, TagSources};
        let (library, unreadable) = from_text(VERSION_1).unwrap();
        assert_eq!(unreadable, 0);
        let mapping = TagMapping {
            singer: vec![TagField::Custom("SINGER".into())],
            ..TagMapping::default()
        };
        assert_eq!(library.mapping(), &mapping);
        let entry = library.entries().next().unwrap();
        assert_eq!(
            entry.track,
            Track {
                path: "/Music/Pugliese/Recuerdo.flac".into(),
                title: "Recuerdo".into(),
                orchestra: Some("Osvaldo Pugliese".into()),
                singer: Some("Alberto Morán".into()),
                album: Some("Ausencia".into()),
                year: Some(1944),
                genre: Some("Tango".into()),
                duration_ms: Some(181_000),
                bitrate_kbps: None,
                bpm: None,
                tag_error: Some("odd tags".into()),
                sources: TagSources {
                    title: Some(TagField::Title),
                    orchestra: Some(TagField::Artist),
                    singer: Some(TagField::Custom("SINGER".into())),
                    album: Some(TagField::Album),
                    year: Some(TagField::Date),
                    genre: Some(TagField::Genre),
                },
            }
        );
        // Read again at the next look, for its bit rate (version 2's).
        assert_eq!(entry.stamp, None);
        assert_eq!(entry.track.bitrate_kbps, None);
    }

    #[test]
    fn a_version_2_files_tracks_are_read_again_for_their_bpm() {
        let library = library();
        let text = to_text(&library)
            .unwrap()
            .replacen(r#"{"version":3"#, r#"{"version":2"#, 1);
        let (read, _) = from_text(&text).unwrap();
        assert!(read.entries().all(|entry| entry.stamp.is_none()));
    }

    #[test]
    fn a_file_none_of_whose_tracks_can_be_read_is_damaged_not_empty() {
        let text = r#"{"version":1,"tracks":[{"track":{"title":"no path"}}, 7]}"#;
        assert!(matches!(from_text(text), Err(LibraryFileError::Damaged)));
        // No tracks at all is an empty library, though.
        assert_eq!(
            from_text(r#"{"version":1,"tracks":[]}"#).unwrap().0.len(),
            0
        );
    }

    #[test]
    fn a_copy_kept_aside_never_replaces_another_and_the_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "one").unwrap();
        let first = keep_copy(&path, "partly-read").unwrap();
        std::fs::write(&path, "two").unwrap();
        let second = keep_copy(&path, "partly-read").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
    }

    #[test]
    fn only_one_copy_of_the_app_holds_the_librarys_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/library.json");
        let held = lock(&path).unwrap();
        let err = lock(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        drop(held);
        assert!(lock(&path).is_ok(), "free once let go");
    }

    #[test]
    fn a_write_that_cant_finish_leaves_the_file_as_it_was_and_no_copy() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file goes: the rename fails.
        let path = dir.path().join("library.json");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside"), "kept").unwrap();
        assert!(write(&path, "new").is_err());
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(
            std::fs::read_to_string(path.join("inside")).unwrap(),
            "kept"
        );
    }

    #[test]
    fn no_file_yet_is_no_library() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&dir.path().join("library.json")).unwrap().is_none());
    }

    #[test]
    fn an_unreadable_track_is_left_out_keeping_the_rest() {
        let text = r#"{"version":1,"tracks":[{"track":{"title":"no path"}},
            {"track":{"path":"/a.mp3","title":"A","sources":{}}}],"tagMapping":7}"#;
        let (library, unreadable) = from_text(text).unwrap();
        assert_eq!(unreadable, 1);
        assert_eq!(library.len(), 1);
        assert!(library.contains("/a.mp3"));
        // Its mapping unreadable: the default, so the DJ's reads them again.
        assert_eq!(library.mapping(), &TagMapping::default());
    }

    #[test]
    fn a_damaged_newer_or_huge_file_is_refused_without_quoting_it() {
        let err = from_text(r#"{"version":1,"tracks":["/secret/path.mp3""#).unwrap_err();
        assert_eq!(err.to_string(), "damaged");
        assert!(matches!(
            from_text(r#"{"version":4}"#),
            Err(LibraryFileError::Newer(4))
        ));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        assert!(matches!(load(&path), Err(LibraryFileError::TooLarge)));
    }

    #[test]
    fn a_file_set_aside_is_kept_under_a_new_name_never_over_another() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "one").unwrap();
        let first = set_aside(&path, "unreadable").unwrap();
        std::fs::write(&path, "two").unwrap();
        let second = set_aside(&path, "unreadable").unwrap();
        assert_ne!(first, second);
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "two");
    }
}
