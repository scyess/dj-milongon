//! "Try to find missing files" (milestone 10, item 4), for the open milonga
//! and for the library (milestone 11, step 9): the search, with no lock
//! held, and a file found moved followed everywhere the app knows it: its
//! comments and ratings, the saved tandas, the library (the found file's
//! entry in place of the missing one: the owner's, 2026-12-22, keeping
//! both was confusing), and, for the library's, the open milonga's rows.
//! The rules without Tauri, with unit tests: `milonga.rs` and `library.rs`
//! wire them to the page.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::library::Entry;
use crate::milonga::model::{ItemId, PathMove};
use crate::session::{ReadFiles, Repair, ToRepair};
use crate::tracks::find::{Found, find_missing, written_name};

/// What the milonga's "Try to find missing files" did, for the page's
/// notice. Counted in files (one used in several rows counts once); named
/// by file name.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Repaired {
    pub view: MilongaView,
    /// The missing files looked for.
    pub missing: u32,
    /// Those found, now in the milonga.
    pub found: u32,
    /// Those with no file of their name in the folder.
    pub not_found: Vec<String>,
    /// Those with several files of their name, none a better match: left alone.
    pub unclear: Vec<String>,
}

/// What the library's "Try to find missing files" did, for its notice,
/// counted and named as [`Repaired`] is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryRepaired {
    /// Its missing files looked for.
    pub missing: u32,
    /// Those found, now in the library in place of the missing ones.
    pub found: u32,
    /// Those with no file of their name in the folder.
    pub not_found: Vec<String>,
    /// Those with several files of their name, none a better match: left alone.
    pub unclear: Vec<String>,
    /// Of those found, the files the open milonga had missing, repaired
    /// there too.
    pub in_milonga: u32,
    /// The open milonga changed (its rows repaired, or its tandas linked to
    /// saved tandas compared anew): the main window asks for it again.
    pub milonga_changed: bool,
}

/// What else changed as files found moved were followed, for the caller
/// to tell the windows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Followed {
    /// Comments or ratings copied to the new paths.
    pub notes: bool,
    /// Saved tandas' tracks pointed at them.
    pub saved: bool,
    /// The library's missing entries replaced by them.
    pub library: bool,
}

/// A folder searched for missing files: what was found, and the found
/// files' tags.
#[derive(Debug)]
pub(super) struct Search {
    found: Found,
    read: ReadFiles,
}

impl Search {
    /// The files found, as moves: from the missing path to the file found.
    fn moves(&self) -> Vec<PathMove> {
        (self.found.moves.iter())
            .map(|(from, to)| PathMove {
                from: from.clone(),
                to: to.clone(),
            })
            .collect()
    }

    /// For the library: each missing path whose file was found, and the
    /// found file's entry (its tags as read).
    fn found_entries(&self) -> Vec<(String, Entry)> {
        let read: HashMap<&str, Entry> = (self.read.existing())
            .map(|(path, track, stamp)| {
                let entry = Entry {
                    track: track.clone(),
                    stamp,
                    missing: false,
                };
                (path, entry)
            })
            .collect();
        (self.found.moves.iter())
            .filter_map(|(from, to)| Some((from.clone(), read.get(to.as_str())?.clone())))
            .collect()
    }
}

/// The folder chosen to search, refused if it isn't there (any more).
pub(super) fn folder_there(folder: &str) -> Result<&Path, CommandError> {
    let root = Path::new(folder);
    if root.is_dir() {
        Ok(root)
    } else {
        Err(CommandError::NoFolder)
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn names(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| written_name(path)).collect()
}

impl AppState {
    /// Looks for `missing` (not empty) in `folder` and its subfolders, and
    /// reads the tags of the files found, all with no lock held; the folder
    /// is remembered for next time. Then takes the open milonga's lock (as
    /// [`AppState::read_then_lock`]: tags read again if the tag mapping
    /// changed meanwhile).
    pub(super) fn search_then_lock(
        &self,
        folder: &str,
        missing: &[String],
    ) -> Result<(Search, MutexGuard<'_, Session>), CommandError> {
        let root = folder_there(folder)?;
        {
            let mut settings = self.settings()?;
            self.remember(&mut settings, "remembering the repair folder", |s| {
                s.repair_folder = Some(folder.to_owned());
            });
        }
        let found = find_missing(missing, root);
        let (read, session) = self.read_then_lock(|mapping| {
            read_files(found.moves.iter().map(|(_, to)| to.as_str()), mapping)
        })?;
        Ok((Search { found, read }, session))
    }

    /// The milonga's repair (`asked`: its missing files, or only the row
    /// `only`'s), once searched: the files found put in place in the open
    /// milonga (`session`, locked by the caller), one step to undo, and
    /// followed elsewhere: in the library too (not a step of its undo, and
    /// not undone with the milonga's: the missing entry's file is gone).
    /// The caller tells the windows.
    pub(super) fn milonga_repaired(
        &self,
        session: &mut Session,
        asked: &ToRepair,
        search: Search,
        only: Option<ItemId>,
    ) -> Result<(Repaired, Followed), CommandError> {
        let moves = search.moves();
        let entries = search.found_entries();
        // First, so a milonga opened during the search (refused) leaves
        // everything else as it was.
        let done = session.repair(asked, moves.clone(), only, search.read)?;
        let mut followed = self.follow_moves(session, &moves)?;
        if done.files > 0 {
            // Settings before the library is locked: they come after it.
            let mapping = self.tag_mapping()?;
            followed.library = self.library_locked()?.follow_repair(entries, &mapping);
            if followed.library {
                self.library().changed();
            }
        }
        let repaired = Repaired {
            view: session.view(),
            missing: count(asked.missing.len()),
            found: count(done.files),
            not_found: names(&search.found.not_found),
            unclear: names(&search.found.unclear),
        };
        Ok((repaired, followed))
    }

    /// The library's missing files: all of them, or only the track at
    /// `only`'s (if it's missing).
    pub(super) fn library_missing(&self, only: Option<&str>) -> Result<Vec<String>, CommandError> {
        Ok(self.library_locked()?.missing_paths(only))
    }

    /// The library's repair, once searched: the files found take the missing
    /// entries' place, one step of its own to undo; the open milonga's
    /// rows with those missing files (`session`, locked by the caller)
    /// follow, as a step of the milonga's that the library's undo also
    /// takes back while it's the milonga's last (as for a removal); and
    /// they're followed elsewhere. The caller tells the windows.
    pub(super) fn library_repaired(
        &self,
        session: &mut Session,
        missing: &[String],
        search: Search,
    ) -> Result<(LibraryRepaired, Followed), CommandError> {
        let moves = search.moves();
        let entries = search.found_entries();
        // The milonga's rows: only those it has missing (the library may
        // have found a file gone that the milonga hasn't looked for since).
        let froms: HashSet<&str> = moves.iter().map(|m| m.from.as_str()).collect();
        let asked = session.to_repair_files(&froms);
        let wanted: HashSet<&str> = asked.missing.iter().map(String::as_str).collect();
        let theirs: Vec<PathMove> = (moves.iter())
            .filter(|m| wanted.contains(m.from.as_str()))
            .cloned()
            .collect();
        let done = if theirs.is_empty() {
            Repair::default()
        } else {
            session.repair(&asked, theirs, None, search.read)?
        };
        let mut followed = self.follow_moves(session, &moves)?;
        // Settings before the library is locked: they come after it.
        let mapping = self.tag_mapping()?;
        let replaced = self.library_locked()?.repair(entries, &mapping, done.step);
        followed.library = replaced > 0;
        if followed.library {
            self.library().changed();
        }
        let repaired = LibraryRepaired {
            missing: count(missing.len()),
            found: count(replaced),
            not_found: names(&search.found.not_found),
            unclear: names(&search.found.unclear),
            in_milonga: count(done.files),
            milonga_changed: done.files > 0 || followed.saved,
        };
        Ok((repaired, followed))
    }

    /// Files found moved (`moves`), wherever they're from: their comments
    /// and ratings are copied to the new paths (kept at the old ones too:
    /// the file may come back), and the saved tandas' tracks point at
    /// them, unless those can't be saved (then they're left as in their
    /// file). Not undone, as saving a tanda isn't. The open milonga
    /// (`session`) compares its linked tandas with them again.
    fn follow_moves(
        &self,
        session: &mut Session,
        moves: &[PathMove],
    ) -> Result<Followed, CommandError> {
        if moves.is_empty() {
            return Ok(Followed::default());
        }
        let saves_tandas = self.library().saves_tandas();
        let mut library = self.library_locked()?;
        let mut followed = Followed::default();
        for PathMove { from, to } in moves {
            followed.notes |= library.copy_notes(from, to);
        }
        followed.saved = saves_tandas && library.saved_mut().repair_paths(moves);
        drop(library);
        if followed.notes {
            self.library().notes_changed();
        }
        if followed.saved {
            self.library().tandas_changed();
            self.sync_saved(session)?;
        }
        Ok(followed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::library::history::Way;
    use crate::milonga::model::{Tanda, TrackRef};

    /// Moved here: the missing file's new place.
    struct Moved {
        _dir: tempfile::TempDir,
        folder: String,
        found: String,
    }

    /// `name`, which went missing from `/gone/a/`, now in a folder's
    /// subfolder `a`.
    fn moved(name: &str) -> Moved {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("a")).unwrap();
        let found = dir.path().join("a").join(name);
        std::fs::write(&found, b"not really audio").unwrap();
        Moved {
            folder: dir.path().to_string_lossy().into_owned(),
            found: found.to_string_lossy().into_owned(),
            _dir: dir,
        }
    }

    const GONE: &str = "/gone/a/Tango.mp3";

    /// The app with a library (its files in `dir`) holding `GONE`, missing,
    /// with a comment and in a saved tanda, and an open milonga of `GONE`
    /// twice and another missing file.
    fn setup(dir: &tempfile::TempDir) -> AppState {
        let state = AppState::for_tests();
        state.library().use_file(dir.path().join("library.json"));
        {
            let mut library = state.library_locked().unwrap();
            let entry = Entry {
                track: crate::library::tests::track(GONE, "Tango"),
                stamp: None,
                missing: true,
            };
            *library = Library::new([entry], TagMapping::default());
            library.set_comment(GONE, Some("Great intro".into()));
            library
                .saved_mut()
                .put("one", Tanda::new(vec![TrackRef::new(GONE)]));
        }
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new(GONE),
            TrackRef::new(GONE),
            TrackRef::new("/gone/Vals.mp3"),
        ]));
        *state.session().unwrap() = Session::recovered(milonga, None, &TagMapping::default());
        state
    }

    fn library_paths(state: &AppState) -> Vec<(String, bool)> {
        (state.library_locked().unwrap().entries())
            .map(|e| (e.track.path.clone(), e.missing))
            .collect()
    }

    fn saved_path(state: &AppState) -> String {
        let library = state.library_locked().unwrap();
        library.saved().get("one").unwrap().tanda.tracks[0]
            .path
            .clone()
    }

    #[test]
    fn the_librarys_repair_replaces_the_missing_entry_repairs_the_milonga_and_follows_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let state = setup(&dir);
        let moved = moved("Tango.mp3");
        let missing = state.library_missing(None).unwrap();
        assert_eq!(missing, [GONE]);
        assert!(
            state
                .library_missing(Some("/elsewhere.mp3"))
                .unwrap()
                .is_empty()
        );

        let (search, mut session) = state.search_then_lock(&moved.folder, &missing).unwrap();
        let (repaired, followed) = state
            .library_repaired(&mut session, &missing, search)
            .unwrap();
        assert_eq!(
            repaired,
            LibraryRepaired {
                missing: 1,
                found: 1,
                not_found: Vec::new(),
                unclear: Vec::new(),
                in_milonga: 1,
                milonga_changed: true,
            }
        );
        assert_eq!(
            followed,
            Followed {
                notes: true,
                saved: true,
                library: true,
            }
        );
        // In the missing one's place.
        assert_eq!(library_paths(&state), [(moved.found.clone(), false)]);
        // Both rows of the milonga, not the other missing one.
        let view = session.view();
        let tracks = &view.tandas[0].tracks;
        assert_eq!(tracks[0].track.path, moved.found);
        assert_eq!(tracks[1].track.path, moved.found);
        assert!(tracks[2].missing);
        {
            let library = state.library_locked().unwrap();
            let note = library.notes().get(&moved.found).unwrap();
            assert_eq!(note.comment.as_deref(), Some("Great intro"));
            assert!(library.notes().get(GONE).is_some(), "kept at the old path");
        }
        assert_eq!(saved_path(&state), moved.found);
        let remembered = state.settings().unwrap().get().repair_folder.clone();
        assert_eq!(remembered, Some(moved.folder.clone()));

        // The library's undo takes back the milonga's rows too (its last
        // change), and the missing entry; the saved tanda stays repaired.
        let undone = state.library_step(&mut session, Way::Undo).unwrap();
        assert_eq!(undone.action.as_deref(), Some("Repair Missing Files"));
        assert!(undone.milonga_changed);
        assert_eq!(library_paths(&state), [(GONE.to_owned(), true)]);
        assert!(session.view().tandas[0].tracks[0].missing);
        assert_eq!(saved_path(&state), moved.found);
    }

    #[test]
    fn the_milongas_repair_follows_the_saved_tandas_and_comments_too() {
        let dir = tempfile::tempdir().unwrap();
        let state = setup(&dir);
        let moved = moved("Tango.mp3");
        let (asked, only) = {
            let session = state.session().unwrap();
            let only = session.view().tandas[0].tracks[1].id;
            (session.to_repair(Some(only)), only)
        };
        assert_eq!(asked.missing, [GONE]);
        let (search, mut session) = state
            .search_then_lock(&moved.folder, &asked.missing)
            .unwrap();
        let (repaired, followed) = state
            .milonga_repaired(&mut session, &asked, search, Some(only))
            .unwrap();
        assert_eq!((repaired.missing, repaired.found), (1, 1));
        assert_eq!(
            followed,
            Followed {
                notes: true,
                saved: true,
                library: true,
            }
        );
        let tracks = &repaired.view.tandas[0].tracks;
        assert!(tracks[0].missing, "only the row asked for");
        assert_eq!(tracks[1].track.path, moved.found);
        assert_eq!(saved_path(&state), moved.found);
        // The library's missing entry replaced, not as a step of its own.
        assert_eq!(library_paths(&state), [(moved.found.clone(), false)]);
        assert_eq!(
            state.library_locked().unwrap().undo_redo().0,
            Some("Edit Comment")
        );
    }

    #[test]
    fn a_folder_that_isnt_there_is_refused_and_nothing_found_follows_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        let state = setup(&dir);
        let missing = vec![GONE.to_owned()];
        assert!(matches!(
            state.search_then_lock("/no/such/folder", &missing),
            Err(CommandError::NoFolder)
        ));
        let empty = tempfile::tempdir().unwrap();
        let folder = empty.path().to_string_lossy().into_owned();
        let (search, mut session) = state.search_then_lock(&folder, &missing).unwrap();
        let (repaired, followed) = state
            .library_repaired(&mut session, &missing, search)
            .unwrap();
        assert_eq!(repaired.not_found, ["Tango.mp3"]);
        assert_eq!((repaired.found, repaired.in_milonga), (0, 0));
        assert_eq!(followed, Followed::default());
        assert_eq!(
            state.library_locked().unwrap().undo_redo().0,
            Some("Edit Comment")
        );
    }

    #[test]
    fn a_milonga_opened_during_the_search_is_refused_with_nothing_else_changed() {
        let dir = tempfile::tempdir().unwrap();
        let state = setup(&dir);
        let moved = moved("Tango.mp3");
        let asked = state.session().unwrap().to_repair(None);
        let (search, mut session) = state
            .search_then_lock(&moved.folder, &asked.missing)
            .unwrap();
        // Another milonga, opened meanwhile (a Finder double-click).
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(GONE)]));
        *session = Session::recovered(milonga, None, &TagMapping::default());
        assert!(matches!(
            state.milonga_repaired(&mut session, &asked, search, None),
            Err(CommandError::Session(SessionError::Replaced))
        ));
        assert_eq!(saved_path(&state), GONE);
        assert!(
            state
                .library_locked()
                .unwrap()
                .notes()
                .get(&moved.found)
                .is_none()
        );
        assert_eq!(library_paths(&state), [(GONE.to_owned(), true)]);
    }

    #[test]
    fn saved_tandas_that_cant_be_saved_are_left_alone_the_comments_still_follow() {
        let dir = tempfile::tempdir().unwrap();
        let state = setup(&dir);
        // As when they're from a newer app: not saved this run.
        let other = AppState::for_tests();
        *other.library_locked().unwrap() = state.library_locked().unwrap().clone();
        *other.session().unwrap() = std::mem::replace(
            &mut *state.session().unwrap(),
            Session::recovered(Milonga::default(), None, &TagMapping::default()),
        );
        assert!(!other.library().saves_tandas());
        let moved = moved("Tango.mp3");
        let missing = other.library_missing(None).unwrap();
        let (search, mut session) = other.search_then_lock(&moved.folder, &missing).unwrap();
        let (repaired, followed) = other
            .library_repaired(&mut session, &missing, search)
            .unwrap();
        assert!(followed.notes && !followed.saved);
        assert!(repaired.milonga_changed, "its rows repaired");
        assert_eq!(saved_path(&other), GONE);
    }
}
