//! The Playlist Library (milestone 11): every track the DJ may choose
//! from, kept by the app, not by any milonga (there's only the one).
//!
//! - Each track's tags are kept with it (in `library.json`: [`file`]), and
//!   read again only once its file has changed ([`check`]).
//! - Every file of the open milonga that exists is in it: after each change
//!   to the milonga, those it lacks are added ([`Library::add_known`]),
//!   with the tags the milonga already holds.
//! - Files and folders dropped on it, or chosen, are added, in the
//!   background and in batches (each file read by [`read_entry`], each
//!   add's batches one step: [`Library::add_to`]), and tracks removed, each
//!   a step the library's own [`history`] can undo.
//! - [`store`] keeps it for the app, saving it a moment after each change.

pub mod check;
pub mod file;
pub mod history;
pub mod notes;
pub mod saved;
pub mod store;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::tracks::Stamp;
use crate::tracks::Track;
use crate::tracks::scan::{find_audio_files_in, is_audio_file};
use crate::tracks::tags::{TagMapping, read_track};

/// One track in the library: its tags, and its file's stamp when they were
/// read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub track: Track,
    #[serde(default)]
    pub stamp: Option<Stamp>,
    /// Its file wasn't there when last looked for. Not saved: looked at
    /// anew at each start.
    #[serde(skip)]
    pub missing: bool,
}

/// The library: its tracks by path, and the tag mapping their tags were
/// read with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    entries: BTreeMap<String, Entry>,
    mapping: TagMapping,
    /// Its undo and redo: not saved.
    history: history::History,
    /// The DJ's comments and ratings, by path (saved in a file of their
    /// own: `notes`).
    notes: notes::Notes,
    /// Its saved tandas (the Tandas tab; saved in a file of their own).
    saved: saved::SavedTandas,
    /// What its Tracks tab's filter asks for, the same in the main window
    /// and the library's own: for this run only (not saved).
    filter: LibraryFilter,
}

/// What the Tracks tab's filter asks for: what's picked in each list (any
/// of them matching), and the years typed. The page applies it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LibraryFilter {
    pub orchestra: Vec<String>,
    pub singer: Vec<String>,
    pub genre: Vec<String>,
    /// "1942", "1938–1945", "1940–" or "–1945" (a hyphen works too);
    /// blank: any.
    pub years: String,
}

/// A track as the Tracks tab lists it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryTrack {
    pub path: String,
    pub title: String,
    pub orchestra: Option<String>,
    pub singer: Option<String>,
    pub album: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub duration_ms: Option<u32>,
    pub bitrate_kbps: Option<u32>,
    /// From the file's BPM tag.
    pub bpm: Option<u32>,
    /// Its file wasn't there when last looked for.
    pub missing: bool,
}

/// The library, for the page.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryView {
    /// In path order.
    pub tracks: Vec<LibraryTrack>,
    /// Why changes to it aren't being saved, if they aren't (its file
    /// couldn't be read: see [`store::LibraryStore::use_file`]).
    #[ts(optional = nullable)]
    pub problem: Option<String>,
}

/// What taking the open milonga's files changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Learned {
    /// Tracks added.
    pub added: usize,
    /// What the page shows.
    pub shown: bool,
    /// What's saved: the file is written again.
    pub saved: bool,
}

impl Library {
    /// A library of `entries` (each kept by its track's path; a repeat
    /// replaces the one before), read with `mapping`.
    pub fn new(entries: impl IntoIterator<Item = Entry>, mapping: TagMapping) -> Self {
        Self {
            entries: entries
                .into_iter()
                .map(|entry| (entry.track.path.clone(), entry))
                .collect(),
            mapping,
            history: history::History::default(),
            notes: notes::Notes::default(),
            saved: saved::SavedTandas::default(),
            filter: LibraryFilter::default(),
        }
    }

    /// What its Tracks tab's filter asks for now.
    pub fn filter(&self) -> &LibraryFilter {
        &self.filter
    }

    /// The filter changed (in either window showing the library).
    pub fn set_filter(&mut self, filter: LibraryFilter) {
        self.filter = filter;
    }

    /// Its saved tandas.
    pub fn saved(&self) -> &saved::SavedTandas {
        &self.saved
    }

    /// Its saved tandas, to change (the caller has the store save them).
    pub fn saved_mut(&mut self) -> &mut saved::SavedTandas {
        &mut self.saved
    }

    /// The DJ's comments and ratings.
    pub fn notes(&self) -> &notes::Notes {
        &self.notes
    }

    /// Puts `notes` in place (read from their file at startup).
    pub fn use_notes(&mut self, notes: notes::Notes) {
        self.notes = notes;
    }

    /// Takes the open milonga's files (`files`: each with its tags, read
    /// with `mapping`, and its stamp from just before), which must all be
    /// in it: those it lacks are added, and one it has as missing is there
    /// again (the milonga just read it: a drive plugged back in).
    ///
    /// An empty library takes `mapping` as its own. Tags read with another
    /// mapping than its own are kept without their stamp, so they're read
    /// again at the next look ([`check`]); so are a dropped file's, whose
    /// stamp isn't known.
    pub fn add_known<'a>(
        &mut self,
        files: impl IntoIterator<Item = (&'a str, &'a Track, Option<Stamp>)>,
        mapping: &TagMapping,
    ) -> Learned {
        if self.entries.is_empty() {
            self.mapping = mapping.clone();
        }
        let own_mapping = *mapping == self.mapping;
        let mut learned = Learned::default();
        for (path, track, stamp) in files {
            let stamp = stamp.filter(|_| own_mapping);
            match self.entries.get_mut(path) {
                None => {
                    let entry = Entry {
                        track: track.clone(),
                        stamp,
                        missing: false,
                    };
                    self.entries.insert(path.to_owned(), entry);
                    learned.added += 1;
                }
                Some(entry) if entry.missing => {
                    entry.missing = false;
                    learned.shown = true;
                    // Changed while it was away (or not known): the
                    // milonga's tags are newer.
                    if stamp.is_none() || entry.stamp != stamp {
                        entry.track = track.clone();
                        entry.stamp = stamp;
                        learned.saved = true;
                    }
                }
                Some(_) => {}
            }
        }
        if learned.added > 0 {
            learned.shown = true;
            learned.saved = true;
        }
        learned
    }

    /// The tags just read again for the file at `path` (after "Write
    /// changes back to original file"), with `mapping`, and its stamp from
    /// just before, if it's in the library. Whether it is.
    pub fn renew(
        &mut self,
        path: &str,
        track: &Track,
        stamp: Option<Stamp>,
        mapping: &TagMapping,
    ) -> bool {
        let own_mapping = *mapping == self.mapping;
        let Some(entry) = self.entries.get_mut(path) else {
            return false;
        };
        entry.track = track.clone();
        entry.stamp = stamp.filter(|_| own_mapping);
        entry.missing = false;
        true
    }

    /// The paths of its tracks whose files are missing, in path order: all
    /// of them, or only `only` (if it's missing).
    pub fn missing_paths(&self, only: Option<&str>) -> Vec<String> {
        (self.entries.iter())
            .filter(|(path, entry)| entry.missing && only.is_none_or(|only| only == *path))
            .map(|(path, _)| path.clone())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, path: &str) -> bool {
        self.entries.contains_key(path)
    }

    /// What it has for the file at `path`: its tags, whether it's missing.
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.get(path)
    }

    /// Its tracks, in path order.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    /// The tag mapping its tags were read with.
    pub fn mapping(&self) -> &TagMapping {
        &self.mapping
    }

    pub fn view(&self) -> LibraryView {
        LibraryView {
            tracks: self
                .entries
                .values()
                .map(|Entry { track, missing, .. }| LibraryTrack {
                    path: track.path.clone(),
                    title: track.title.clone(),
                    orchestra: track.orchestra.clone(),
                    singer: track.singer.clone(),
                    album: track.album.clone(),
                    year: track.year,
                    genre: track.genre.clone(),
                    duration_ms: track.duration_ms,
                    bitrate_kbps: track.bitrate_kbps,
                    bpm: track.bpm,
                    missing: *missing,
                })
                .collect(),
            problem: None,
        }
    }
}

/// Files and folders read to be added to the library.
#[derive(Debug, Default)]
pub struct ReadPaths {
    /// Each audio file's tags, with its stamp from just before, in the
    /// order given (a folder's files in path order).
    pub entries: Vec<Entry>,
    /// Items given that weren't audio files or folders (a PDF, say).
    pub skipped: u32,
}

/// Reads the audio files at `paths`, and in the folders there, and their
/// subfolders too with `subfolders` (as a drop on the milonga does), with
/// `mapping`: the slow part, with no lock held. Each file's stamp is taken
/// before its tags are read.
pub fn read_paths(paths: &[impl AsRef<Path>], subfolders: bool, mapping: &TagMapping) -> ReadPaths {
    let mut read = ReadPaths::default();
    // A file given twice (a folder and a file in it) is read once.
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for path in paths.iter().map(AsRef::as_ref) {
        if path.is_dir() {
            for file in find_audio_files_in(path, subfolders) {
                if seen.insert(file.clone()) {
                    read.add(&file, mapping);
                }
            }
        } else if is_audio_file(path) {
            if seen.insert(path.to_owned()) {
                read.add(path, mapping);
            }
        } else {
            read.skipped += 1;
        }
    }
    read
}

impl ReadPaths {
    /// Reads one audio file, its stamp first; skipped if it isn't there.
    fn add(&mut self, file: &Path, mapping: &TagMapping) {
        match read_entry(file, mapping) {
            Some(entry) => self.entries.push(entry),
            None => self.skipped += 1,
        }
    }
}

/// One audio file read for the library, its stamp taken first, then its
/// tags with `mapping`; none if it isn't there (or its path can't travel
/// to the page: JSON strings must be UTF-8).
pub fn read_entry(file: &Path, mapping: &TagMapping) -> Option<Entry> {
    let stamp = Stamp::of(file).filter(|_| file.to_str().is_some())?;
    Some(Entry {
        track: read_track(file, mapping),
        stamp: Some(stamp),
        missing: false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tracks::tags::TagSources;

    #[test]
    fn its_filter_is_kept_for_the_run_and_starts_empty() {
        let mut library = Library::default();
        assert_eq!(library.filter(), &LibraryFilter::default());
        let filter = LibraryFilter {
            orchestra: vec!["Osvaldo Pugliese".into()],
            years: "1943–1945".into(),
            ..LibraryFilter::default()
        };
        library.set_filter(filter.clone());
        assert_eq!(library.filter(), &filter);
    }

    /// A track at `path`, titled `title`.
    pub fn track(path: &str, title: &str) -> Track {
        Track {
            path: path.to_owned(),
            title: title.to_owned(),
            orchestra: Some("Osvaldo Pugliese".into()),
            singer: None,
            album: None,
            year: Some(1944),
            genre: Some("Tango".into()),
            duration_ms: Some(180_000),
            bitrate_kbps: None,
            bpm: None,
            tag_error: None,
            sources: TagSources::default(),
        }
    }

    /// A file that exists in `dir`: its path.
    pub fn file(dir: &tempfile::TempDir, name: &str) -> String {
        let path = dir.path().join(name);
        std::fs::write(&path, b"not really audio").unwrap();
        path.to_string_lossy().into_owned()
    }

    const STAMP: Stamp = Stamp {
        modified_ms: 1_700_000_000_000,
        size: 4_000_000,
    };

    /// Another mapping than the default.
    pub fn custom_mapping() -> TagMapping {
        let mut mapping = TagMapping::default();
        mapping.title.clear();
        mapping
    }

    fn titles(library: &Library) -> Vec<(String, Option<Stamp>, bool)> {
        (library.entries())
            .map(|e| (e.track.title.clone(), e.stamp, e.missing))
            .collect()
    }

    #[test]
    fn the_milongas_files_it_lacks_are_added_once_with_their_stamps() {
        let tracks = [track("/m/a.mp3", "A"), track("/m/b.mp3", "B")];
        let mut library = Library::default();
        let known = || tracks.iter().map(|t| (t.path.as_str(), t, Some(STAMP)));
        let mapping = TagMapping::default();

        let learned = library.add_known(known(), &mapping);
        assert_eq!(
            learned,
            Learned {
                added: 2,
                shown: true,
                saved: true
            }
        );
        // Again (the same milonga, changed): nothing new.
        assert_eq!(library.add_known(known(), &mapping), Learned::default());

        let view = library.view();
        let shown: Vec<&str> = view.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(shown, ["A", "B"], "in path order");
        assert!(!view.tracks[0].missing);
        assert_eq!(view.tracks[0].year, Some(1944));
        assert_eq!(view.problem, None);
        assert_eq!(library.entries().next().unwrap().stamp, Some(STAMP));
    }

    #[test]
    fn tags_read_with_another_mapping_are_read_again_at_the_next_look() {
        let a = track("/m/a.mp3", "A");
        let b = track("/m/b.mp3", "B");
        // Empty: it takes the milonga's mapping, whatever it is.
        let mut library = Library::default();
        library.add_known([(a.path.as_str(), &a, Some(STAMP))], &custom_mapping());
        assert_eq!(library.mapping(), &custom_mapping());
        assert_eq!(library.entries().next().unwrap().stamp, Some(STAMP));
        // The DJ goes back to the usual mapping: every file is read again.
        assert!(library.to_check(&TagMapping::default()).reads_all());

        // Read with another one than its own: kept without their stamp.
        library.add_known([(b.path.as_str(), &b, Some(STAMP))], &TagMapping::default());
        assert_eq!(library.mapping(), &custom_mapping());
        assert_eq!(library.entries().nth(1).unwrap().stamp, None);
    }

    #[test]
    fn a_missing_file_the_milonga_finds_is_there_again_with_its_newer_tags() {
        let mut library = Library::new(
            ["/m/a.mp3", "/m/b.mp3"].map(|path| Entry {
                track: track(path, "As read"),
                stamp: Some(STAMP),
                missing: true,
            }),
            TagMapping::default(),
        );
        assert_eq!(library.missing_paths(None), ["/m/a.mp3", "/m/b.mp3"]);
        assert_eq!(library.missing_paths(Some("/m/b.mp3")), ["/m/b.mp3"]);
        assert!(library.missing_paths(Some("/elsewhere.mp3")).is_empty());
        let (a, b) = (track("/m/a.mp3", "A"), track("/m/b.mp3", "B"));
        let changed = Stamp { size: 1, ..STAMP };

        // The same file: its own tags kept, only shown as there.
        let mapping = TagMapping::default();
        let learned = library.add_known([("/m/a.mp3", &a, Some(STAMP))], &mapping);
        assert_eq!(
            learned,
            Learned {
                added: 0,
                shown: true,
                saved: false
            }
        );
        // Changed while away: the milonga's tags, newer, are taken.
        let learned = library.add_known([("/m/b.mp3", &b, Some(changed))], &mapping);
        assert!(learned.shown && learned.saved);
        assert!(library.missing_paths(None).is_empty(), "both there again");
        assert_eq!(
            titles(&library),
            [
                ("As read".into(), Some(STAMP), false),
                ("B".into(), Some(changed), false)
            ]
        );
    }

    #[test]
    fn files_and_folders_are_read_with_their_stamps_and_the_rest_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Pugliese");
        std::fs::create_dir_all(folder.join("1944")).unwrap();
        for name in [
            "Pugliese/1944/b.mp3",
            "Pugliese/a.flac",
            "Pugliese/cover.jpg",
            "c.ogg",
        ] {
            std::fs::write(dir.path().join(name), b"not really audio").unwrap();
        }
        let given = [
            dir.path().join("c.ogg"),
            folder.clone(),
            // Also in the folder: read once.
            folder.join("a.flac"),
            dir.path().join("notes.pdf"),
            dir.path().join("gone.mp3"),
        ];
        let read = read_paths(&given, true, &TagMapping::default());
        let titles: Vec<&str> = read
            .entries
            .iter()
            .map(|e| e.track.title.as_str())
            .collect();
        assert_eq!(
            titles,
            ["c", "b", "a"],
            "as given, each folder in path order"
        );
        assert!(read.entries.iter().all(|e| e.stamp.is_some()));
        // The PDF, and the file that isn't there.
        assert_eq!(read.skipped, 2);
    }

    #[test]
    fn tags_read_again_after_a_write_back_replace_its_own() {
        let mut library = Library::new(
            [Entry {
                track: track("/m/a.mp3", "Old"),
                stamp: None,
                missing: true,
            }],
            TagMapping::default(),
        );
        let mapping = TagMapping::default();
        assert!(library.renew("/m/a.mp3", &track("/m/a.mp3", "New"), Some(STAMP), &mapping));
        assert_eq!(titles(&library), [("New".into(), Some(STAMP), false)]);
        // Read with another mapping: read again at the next look.
        library.renew(
            "/m/a.mp3",
            &track("/m/a.mp3", "New"),
            Some(STAMP),
            &custom_mapping(),
        );
        assert_eq!(library.entries().next().unwrap().stamp, None);
        // One it hasn't: not added.
        let other = track("/elsewhere.mp3", "X");
        assert!(!library.renew("/elsewhere.mp3", &other, Some(STAMP), &mapping));
        assert_eq!(library.len(), 1);
    }
}
