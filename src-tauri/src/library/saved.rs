//! The library's saved tandas (its Tandas tab, milestone 11): tandas the
//! DJ saved from a milonga (a tanda's menu, or one dropped into the
//! library), to put in other milongas. Kept in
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
use crate::milonga::model::{PathMove, Tanda};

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

    /// Files found moved by "Repair" (`moves`): every saved tanda's track
    /// at a move's `from` points at its `to`, keeping its edits. Whether
    /// any did.
    pub fn repair_paths(&mut self, moves: &[PathMove]) -> bool {
        let to: HashMap<&str, &str> = (moves.iter())
            .map(|m| (m.from.as_str(), m.to.as_str()))
            .collect();
        let mut changed = false;
        let tracks = self
            .tandas
            .iter_mut()
            .flat_map(|saved| &mut saved.tanda.tracks);
        for track in tracks {
            if let Some(&new) = to.get(track.path.as_str()) {
                new.clone_into(&mut track.path);
                changed = true;
            }
        }
        changed
    }

    /// The file's text.
    pub fn to_text(&self) -> Result<String, LibraryFileError> {
        milonga_file::versioned_text(HEADER_COMMENT, self).map_err(|_| LibraryFileError::Damaged)
    }

    /// The saved tandas in `text` (none of them unreadable: the file is
    /// read whole, as a milonga is). An own look that fails its checks (a
    /// hand-edited file) is dropped, as a milonga's is, so it never comes
    /// into a milonga with its tanda.
    pub fn from_text(text: &str) -> Result<SavedTandas, LibraryFileError> {
        match milonga_file::versioned_parse::<SavedTandas>(text, FIRST_VERSION) {
            Ok(mut saved) => {
                for each in &mut saved.tandas {
                    each.tanda.display.drop_invalid();
                }
                Ok(saved)
            }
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

/// A saved tanda dragged out of the library's own window: the system's
/// drag carries files only, so it's a small file naming it (`<name>.savedtanda`,
/// its id inside), which the milonga takes as the saved tanda.
pub const DRAG_EXTENSION: &str = "savedtanda";

/// A dragged saved tanda's file's first line.
const DRAG_HEADER: &str = "DJ Milongón saved tanda";

/// The text of a dragged saved tanda's file.
pub fn drag_text(id: &str) -> String {
    format!("{DRAG_HEADER}\n{id}\n")
}

/// A dragged saved tanda's file's name: its name, without what a file
/// name can't hold (nor a name Windows keeps for itself, "Con" or "Aux").
pub fn drag_file_name(name: &str) -> String {
    let kept: String = (name.chars())
        .filter(|c| c.is_alphanumeric() || " -_.,'()".contains(*c))
        .take(60)
        .collect();
    let kept = kept.trim().trim_matches('.');
    let reserved = |stem: &str| {
        let stem = stem.to_ascii_uppercase();
        ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit())
    };
    let stem = if kept.is_empty() || reserved(kept) {
        "Saved tanda"
    } else {
        kept
    };
    format!("{stem}.{DRAG_EXTENSION}")
}

/// Whether `id` is one this app makes (`new_id`: hex digits and a dash),
/// and so safe as a folder's name: one from a hand-edited file may not be.
pub fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The saved tanda dropped files name: one file, a dragged saved tanda's.
pub fn dropped_id(paths: &[impl AsRef<Path>]) -> Option<String> {
    match paths {
        [path] => dragged_id(path.as_ref()),
        _ => None,
    }
}

/// The saved tanda a dropped file names, if it's one (by its extension and
/// first line; only its first kilobyte is read).
pub fn dragged_id(path: &Path) -> Option<String> {
    use std::io::Read;
    if path.extension().is_none_or(|e| e != DRAG_EXTENSION) {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(1024)
        .read_to_string(&mut text)
        .ok()?;
    let mut lines = text.lines();
    (lines.next()? == DRAG_HEADER)
        .then(|| lines.next().map(str::trim).filter(|id| !id.is_empty()))?
        .map(str::to_owned)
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
    fn a_saved_tandas_own_look_that_fails_its_checks_is_dropped() {
        let text = "schemaVersion: 12
tandas:
- id: s1
  display:
    useMilonga: false
    look:
      mainTextSize: 300
  tracks:
  - path: /m/a.mp3
";
        let saved = SavedTandas::from_text(text).unwrap();
        let tanda = &saved.get("s1").unwrap().tanda;
        assert!(tanda.display.look.is_none(), "{:?}", tanda.display);
    }

    #[test]
    fn files_found_moved_are_followed_by_every_saved_tanda_keeping_its_edits() {
        let mut saved = SavedTandas::default();
        let mut first = tanda("Pugliese 44");
        first.tracks[0].overrides.title = Some("Recuerdo (1944)".into());
        saved.put("one", first);
        saved.put("two", tanda("Pugliese 45"));
        let moves = [PathMove {
            from: "/m/a.mp3".into(),
            to: "/new/a.mp3".into(),
        }];
        assert!(saved.repair_paths(&moves));
        for one in saved.all() {
            let paths: Vec<_> = one.tanda.tracks.iter().map(|t| t.path.as_str()).collect();
            assert_eq!(paths, ["/new/a.mp3", "/m/b.mp3"]);
        }
        let first = &saved.get("one").unwrap().tanda.tracks[0];
        assert_eq!(first.overrides.title.as_deref(), Some("Recuerdo (1944)"));
        assert!(!saved.repair_paths(&moves), "none left at the old path");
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
    fn a_dragged_saved_tanda_is_a_small_file_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let name = drag_file_name("Pugliese 44: Morán/Chanel?");
        assert_eq!(name, "Pugliese 44 MoránChanel.savedtanda");
        assert_eq!(drag_file_name(" ../ "), "Saved tanda.savedtanda");
        assert_eq!(drag_file_name("Con"), "Saved tanda.savedtanda");
        assert_eq!(drag_file_name("com1"), "Saved tanda.savedtanda");
        assert_eq!(drag_file_name("Comet"), "Comet.savedtanda");
        assert!(plain_id(&new_id()));
        assert!(!plain_id("../x") && !plain_id("/Users/x") && !plain_id(""));
        let path = dir.path().join(&name);
        std::fs::write(&path, drag_text("19a2b-0")).unwrap();
        assert_eq!(dragged_id(&path).as_deref(), Some("19a2b-0"));
        // Dropped alone: it; with other files, they're files.
        assert_eq!(dropped_id(&[&path]).as_deref(), Some("19a2b-0"));
        assert_eq!(dropped_id(&[&path, &path]), None);
        // Another file of that extension, or one of another: not one.
        let other = dir.path().join("x.savedtanda");
        std::fs::write(&other, "something else\n19a2b-0\n").unwrap();
        assert_eq!(dragged_id(&other), None);
        let audio = dir.path().join("x.mp3");
        std::fs::write(&audio, drag_text("19a2b-0")).unwrap();
        assert_eq!(dragged_id(&audio), None);
        assert_eq!(dragged_id(&dir.path().join("gone.savedtanda")), None);
    }

    #[test]
    fn they_round_trip_in_the_milonga_files_format_and_a_newer_one_is_refused() {
        let mut saved = SavedTandas::default();
        let id = new_id();
        saved.put(&id, tanda("Pugliese 44"));
        let text = saved.to_text().unwrap();
        assert!(
            text.starts_with("# DJ Milongón saved tandas\nschemaVersion: 13\n"),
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
