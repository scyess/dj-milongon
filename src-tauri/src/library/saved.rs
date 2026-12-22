//! The library's saved tandas (its Tandas tab, milestone 11): tandas the
//! DJ saved from a milonga ("💾→📚"), to put in other milongas. Kept in
//! `saved.tandas` beside the library's file, in the milonga file's format
//! for a tanda (the same Rust type, the same version: `milonga::file`).
//!
//! Each has an id of its own: a milonga's tanda saved as it, or put in from
//! it, is linked to it by that id (never by its name), so the milonga can
//! say whether it changed since.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::file::{LibraryFileError, MAX_FILE_BYTES, read_text};
use crate::milonga::file::{self as milonga_file, FileError};
use crate::milonga::model::Tanda;

/// A saved tanda: its id, then the tanda as a milonga holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTanda {
    pub id: String,
    #[serde(flatten)]
    pub tanda: Tanda,
}

/// Every saved tanda, in the order saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedTandas {
    #[serde(default)]
    tandas: Vec<SavedTanda>,
}

/// The first version of the milonga file's format with saved tandas.
const FIRST_VERSION: u32 = 11;

/// The file's first line.
const HEADER_COMMENT: &str = "# DJ Milongón saved tandas\n";

/// A new saved tanda's id: unique to this computer (the time, and a count
/// for several in the same instant).
pub fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    format!("{nanos:x}-{:x}", COUNT.fetch_add(1, Ordering::Relaxed))
}

/// The same name, case and surrounding spaces aside.
fn same_name(a: Option<&str>, b: &str) -> bool {
    a.is_some_and(|a| a.trim().to_lowercase() == b.trim().to_lowercase())
}

impl SavedTandas {
    pub fn all(&self) -> &[SavedTanda] {
        &self.tandas
    }

    pub fn get(&self, id: &str) -> Option<&SavedTanda> {
        self.tandas.iter().find(|saved| saved.id == id)
    }

    /// The saved tanda named `name` (case aside), other than `except`.
    pub fn named(&self, name: &str, except: Option<&str>) -> Option<&SavedTanda> {
        (self.tandas.iter())
            .find(|saved| Some(saved.id.as_str()) != except && same_name(saved.tanda.name(), name))
    }

    /// Saves `tanda` as `id`: replacing what it was, or added (an id from
    /// `new_id`). Kept without a link of its own.
    pub fn put(&mut self, id: &str, mut tanda: Tanda) {
        tanda.link(None);
        match self.tandas.iter_mut().find(|saved| saved.id == id) {
            Some(saved) => saved.tanda = tanda,
            None => self.tandas.push(SavedTanda {
                id: id.to_owned(),
                tanda,
            }),
        }
    }

    /// Every saved tanda, by id (for the open milonga to compare its own).
    pub fn by_id(&self) -> HashMap<String, Tanda> {
        (self.tandas.iter())
            .map(|saved| (saved.id.clone(), saved.tanda.clone()))
            .collect()
    }

    /// Removes the saved tanda `id`; whether it was there.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.tandas.len();
        self.tandas.retain(|saved| saved.id != id);
        self.tandas.len() != before
    }

    /// The file's text.
    pub fn to_text(&self) -> Result<String, LibraryFileError> {
        milonga_file::versioned_text(HEADER_COMMENT, self).map_err(|_| LibraryFileError::Damaged)
    }

    /// The saved tandas in `text` (none of them unreadable: the file is
    /// read whole, as a milonga is).
    pub fn from_text(text: &str) -> Result<SavedTandas, LibraryFileError> {
        match milonga_file::versioned_parse::<SavedTandas>(text, FIRST_VERSION) {
            Ok(saved) => Ok(saved),
            Err(FileError::NewerSchema { found }) => Err(LibraryFileError::Newer(found)),
            Err(_) => Err(LibraryFileError::Damaged),
        }
    }

    /// The saved tandas at `path` (`None`: no file yet).
    pub fn load(path: &Path) -> Result<Option<(SavedTandas, usize)>, LibraryFileError> {
        let Some(text) = read_text(path, MAX_FILE_BYTES)? else {
            return Ok(None);
        };
        Ok(Some((SavedTandas::from_text(&text)?, 0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{TandaOverrides, TrackRef};

    fn tanda(name: &str) -> Tanda {
        let mut tanda = Tanda::new(vec![TrackRef::new("/m/a.mp3"), TrackRef::new("/m/b.mp3")]);
        tanda.set_name(Some(name));
        tanda.overrides = TandaOverrides {
            orchestra: Some("Osvaldo Pugliese".into()),
            ..TandaOverrides::default()
        };
        tanda
    }

    #[test]
    fn a_tanda_is_saved_replaced_found_by_name_and_removed() {
        let mut saved = SavedTandas::default();
        let mut linked = tanda("Pugliese 44");
        linked.link(Some("elsewhere".into()));
        let id = new_id();
        saved.put(&id, linked.clone());
        assert_eq!(
            saved.get(&id).unwrap().tanda.library_id(),
            None,
            "kept unlinked"
        );
        assert!(saved.get(&id).unwrap().tanda.same_content(&linked));
        // Found by its name, case aside; not when it's the one asked about.
        assert_eq!(saved.named(" pugliese 44 ", None).unwrap().id, id);
        assert!(saved.named("Pugliese 44", Some(&id)).is_none());

        let mut changed = tanda("Pugliese 44");
        changed.tracks.pop();
        saved.put(&id, changed);
        assert_eq!(saved.all().len(), 1);
        assert_eq!(saved.get(&id).unwrap().tanda.tracks.len(), 1);
        let other = new_id();
        saved.put(&other, tanda("Di Sarli 41"));
        assert_ne!(other, id);
        assert_eq!(saved.by_id().len(), 2);
        assert!(saved.remove(&id));
        assert!(!saved.remove(&id));
        assert_eq!(saved.all().len(), 1);
    }

    #[test]
    fn they_round_trip_in_the_milonga_files_format_and_a_newer_one_is_refused() {
        let mut saved = SavedTandas::default();
        let id = new_id();
        saved.put(&id, tanda("Pugliese 44"));
        let text = saved.to_text().unwrap();
        assert!(
            text.starts_with("# DJ Milongón saved tandas\nschemaVersion: 11\n"),
            "{text}"
        );
        assert!(text.contains(&format!("id: {id}")), "{text}");
        assert!(text.contains("orchestra: Osvaldo Pugliese"), "{text}");
        let read = SavedTandas::from_text(&text).unwrap();
        assert!(
            read.get(&id)
                .unwrap()
                .tanda
                .same_content(&saved.get(&id).unwrap().tanda)
        );
        assert!(matches!(
            SavedTandas::from_text("schemaVersion: 99\ntandas: []\n"),
            Err(LibraryFileError::Newer(99))
        ));
        assert!(matches!(
            SavedTandas::from_text("schemaVersion: 11\ntandas: 7\n"),
            Err(LibraryFileError::Damaged)
        ));
        // From before saved tandas were: not one of these files.
        assert!(matches!(
            SavedTandas::from_text("schemaVersion: 10\ntandas: []\n"),
            Err(LibraryFileError::Damaged)
        ));
        let dir = tempfile::tempdir().unwrap();
        assert!(
            SavedTandas::load(&dir.path().join("saved.tandas"))
                .unwrap()
                .is_none()
        );
    }
}
