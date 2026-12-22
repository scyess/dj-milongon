//! The DJ's comments and ratings on tracks (milestone 11): the app's, by
//! file path, not any milonga's, so every milonga with a track shows the
//! same ones; kept in `notes.json` beside the library's file, apart from
//! it (a track removed from the library keeps them, for when it's back).
//!
//! When "Repair" finds a moved file, its notes are copied to the new path
//! and kept at the old one too (it may be there again: another drive).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::file::{self, LibraryFileError, MAX_FILE_BYTES};

/// The notes file's format version.
pub const VERSION: u32 = 1;
/// The lowest and highest rating.
pub const STARS: std::ops::RangeInclusive<u8> = 1..=5;

/// One track's notes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub comment: Option<String>,
    /// 1 to 5 stars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub rating: Option<u8>,
}

impl Note {
    fn is_empty(&self) -> bool {
        self.comment.is_none() && self.rating.is_none()
    }
}

/// Every track's notes, by path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    by_path: BTreeMap<String, Note>,
}

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    notes: &'a BTreeMap<String, Note>,
}

#[derive(Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    notes: BTreeMap<String, serde_json::Value>,
}

impl Notes {
    pub fn get(&self, path: &str) -> Option<&Note> {
        self.by_path.get(path)
    }

    /// Every track's notes, for the page.
    pub fn all(&self) -> &BTreeMap<String, Note> {
        &self.by_path
    }

    /// Changes `path`'s note with `change`; a note left empty goes.
    fn change(&mut self, path: &str, change: impl FnOnce(&mut Note)) {
        let note = self.by_path.entry(path.to_owned()).or_default();
        change(note);
        if note.is_empty() {
            self.by_path.remove(path);
        }
    }

    /// Sets `path`'s comment (blank: none); the one it had.
    pub fn set_comment(&mut self, path: &str, comment: Option<String>) -> Option<String> {
        let comment = comment.filter(|text| !text.trim().is_empty());
        let mut before = None;
        self.change(path, |note| {
            before = std::mem::replace(&mut note.comment, comment)
        });
        before
    }

    /// Sets `path`'s rating (none, or 1 to 5: others are none).
    pub fn set_rating(&mut self, path: &str, rating: Option<u8>) {
        let rating = rating.filter(|stars| STARS.contains(stars));
        self.change(path, |note| note.rating = rating);
    }

    /// A file found moved ("Repair"): `from`'s notes are copied to `to`
    /// (kept at `from` too), unless `to` has notes of its own. Whether
    /// any were.
    pub fn copy(&mut self, from: &str, to: &str) -> bool {
        if from == to || self.by_path.contains_key(to) {
            return false;
        }
        let Some(note) = self.by_path.get(from).cloned() else {
            return false;
        };
        self.by_path.insert(to.to_owned(), note);
        true
    }

    /// The file's text.
    pub fn to_text(&self) -> Result<String, LibraryFileError> {
        serde_json::to_string(&Written {
            version: VERSION,
            notes: &self.by_path,
        })
        .map_err(|_| LibraryFileError::Damaged)
    }

    /// The notes in `text`, and how many couldn't be read (each left out).
    /// None of many readable: damaged, never taken for none.
    pub fn from_text(text: &str) -> Result<(Notes, usize), LibraryFileError> {
        let read: Stored = serde_json::from_str(text).map_err(|_| LibraryFileError::Damaged)?;
        if read.version > VERSION {
            return Err(LibraryFileError::Newer(read.version));
        }
        let total = read.notes.len();
        let by_path: BTreeMap<String, Note> = (read.notes.into_iter())
            .filter_map(|(path, value)| Some((path, serde_json::from_value(value).ok()?)))
            .collect();
        if total > 0 && by_path.is_empty() {
            return Err(LibraryFileError::Damaged);
        }
        let unreadable = total - by_path.len();
        Ok((Notes { by_path }, unreadable))
    }

    /// The notes at `path` (`None`: no file yet).
    pub fn load(path: &Path) -> Result<Option<(Notes, usize)>, LibraryFileError> {
        let Some(text) = file::read_text(path, MAX_FILE_BYTES)? else {
            return Ok(None);
        };
        Notes::from_text(&text).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_and_a_rating_are_kept_by_path_and_a_blank_one_goes() {
        let mut notes = Notes::default();
        assert_eq!(
            notes.set_comment("/a.mp3", Some("Great intro".into())),
            None
        );
        notes.set_rating("/a.mp3", Some(4));
        assert_eq!(
            notes.get("/a.mp3"),
            Some(&Note {
                comment: Some("Great intro".into()),
                rating: Some(4)
            })
        );
        // A rating out of range is none; a blank comment is none.
        notes.set_rating("/a.mp3", Some(9));
        assert_eq!(
            notes.set_comment("/a.mp3", Some("  ".into())),
            Some("Great intro".into())
        );
        assert_eq!(notes.get("/a.mp3"), None, "an empty note goes");
        assert!(notes.all().is_empty());
    }

    #[test]
    fn a_moved_files_notes_are_copied_kept_at_the_old_path_too() {
        let mut notes = Notes::default();
        notes.set_rating("/old/a.mp3", Some(5));
        assert!(notes.copy("/old/a.mp3", "/new/a.mp3"));
        assert_eq!(notes.get("/new/a.mp3"), notes.get("/old/a.mp3"));
        assert!(notes.get("/old/a.mp3").is_some());
        // The new path's own notes win; nothing to copy, nothing done.
        notes.set_rating("/elsewhere.mp3", Some(1));
        assert!(!notes.copy("/old/a.mp3", "/elsewhere.mp3"));
        assert_eq!(notes.get("/elsewhere.mp3").unwrap().rating, Some(1));
        assert!(!notes.copy("/none.mp3", "/x.mp3"));
    }

    #[test]
    fn they_round_trip_unreadable_ones_left_out_and_a_newer_file_refused() {
        let mut notes = Notes::default();
        notes.set_comment("/a.mp3", Some("Ends abruptly".into()));
        notes.set_rating("/b.mp3", Some(3));
        let text = notes.to_text().unwrap();
        assert_eq!(
            text,
            r#"{"version":1,"notes":{"/a.mp3":{"comment":"Ends abruptly"},"/b.mp3":{"rating":3}}}"#
        );
        assert_eq!(Notes::from_text(&text).unwrap(), (notes, 0));
        let partly = r#"{"version":1,"notes":{"/a.mp3":{"rating":2},"/b.mp3":{"rating":"x"}}}"#;
        assert_eq!(Notes::from_text(partly).unwrap().1, 1);
        let none = r#"{"version":1,"notes":{"/b.mp3":{"rating":"x"}}}"#;
        assert!(matches!(
            Notes::from_text(none),
            Err(LibraryFileError::Damaged)
        ));
        assert!(matches!(
            Notes::from_text(r#"{"version":2}"#),
            Err(LibraryFileError::Newer(2))
        ));
        let dir = tempfile::tempdir().unwrap();
        assert!(
            Notes::load(&dir.path().join("notes.json"))
                .unwrap()
                .is_none()
        );
    }
}
