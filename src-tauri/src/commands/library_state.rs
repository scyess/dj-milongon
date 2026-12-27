//! The app's rules for the Playlist Library that need its other parts (the
//! open milonga, the settings), without Tauri, with unit tests:
//! `library.rs` wires them to the page. Locks in the app's order: the
//! session (locked by the caller, where it's needed), then the library;
//! the settings only while neither is waited on (they come after both).

use std::collections::HashSet;

use super::*;
use crate::library::history::Way;
use crate::library::read_paths;

/// What adding files and folders to the library did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryAdded {
    /// Tracks added.
    pub added: u32,
    /// Audio files it had already.
    pub already: u32,
    /// Items that weren't audio files or folders.
    pub skipped: u32,
}

/// How to remove library tracks, should the open milonga have some.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RemoveMode {
    /// Ask first (nothing removed) if the milonga has any.
    Ask,
    /// Every one, from the milonga too ("Remove All").
    All,
    /// Only those the milonga hasn't; it stays as it is ("Remove Unused":
    /// the owner's, 2026-12-26).
    Unused,
}

/// What removing tracks from the library did, or would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LibraryRemoval {
    /// Nothing yet: `in_milonga` of them are in the open milonga, and would
    /// leave it too. The page asks, then calls again with `All` or `Unused`.
    #[serde(rename_all = "camelCase")]
    Ask { in_milonga: u32 },
    /// Removed: `removed` tracks, `from_milonga` of them from the open
    /// milonga too (every row with their files); `kept` left in the
    /// library because the milonga has them (`Unused`).
    #[serde(rename_all = "camelCase")]
    Done {
        removed: u32,
        from_milonga: u32,
        kept: u32,
    },
}

/// What the library's Undo or Redo did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryUndone {
    /// The change taken back or made again ("Remove from Library"); none
    /// if there was nothing to undo or redo.
    #[ts(optional = nullable)]
    pub action: Option<String>,
    /// Tracks that stayed, against the change: the open milonga has them.
    pub kept: u32,
    /// The milonga changed too (its rows put back, or taken out again).
    pub milonga_changed: bool,
    /// A comment changed (the step was a comment's): the other window
    /// showing the library asks for the comments again.
    pub notes_changed: bool,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl AppState {
    /// The open milonga (`session`, locked by the caller) changed: the
    /// library takes its files (every one that exists must be in it). What
    /// that changed.
    pub(super) fn library_learns(&self, session: &Session) -> Result<Learned, CommandError> {
        // Settings before the library is locked: they come after it.
        let mapping = self.tag_mapping()?;
        let learned = (self.library_locked()?).add_known(session.existing_files(), &mapping);
        if learned.saved {
            self.library().changed();
        }
        Ok(learned)
    }

    /// The file at `path` had its tags written and read again by the open
    /// milonga (`session`, locked by the caller): the library takes them.
    /// Whether it had the file.
    pub(super) fn library_renews(
        &self,
        session: &Session,
        path: &str,
    ) -> Result<bool, CommandError> {
        let Some((track, stamp)) = session.existing_file(path) else {
            return Ok(false);
        };
        let mapping = self.tag_mapping()?;
        let renewed = self.library_locked()?.renew(path, track, stamp, &mapping);
        if renewed {
            self.library().changed();
        }
        Ok(renewed)
    }

    /// Looks at the library's files again: those gone are flagged, those
    /// changed (or all, for a new tag mapping) read again, with no lock
    /// held meanwhile. A newer check stops this one. Whether what the page
    /// shows changed.
    pub(super) fn check_library(&self) -> Result<bool, CommandError> {
        let mine = self.library().begin_check();
        let asked = {
            let mapping = self.tag_mapping()?;
            self.library_locked()?.to_check(&mapping)
        };
        if asked.is_empty() {
            return Ok(false);
        }
        let stop = || !self.library().is_latest_check(mine);
        let Some(checked) = crate::library::check::check(asked, stop) else {
            return Ok(false);
        };
        let mapping = self.tag_mapping()?;
        let applied = self.library_locked()?.use_checked(checked, &mapping);
        if applied.saved {
            self.library().changed();
        }
        Ok(applied.shown)
    }

    /// Adds the audio files at `paths`, and in the folders there, to the
    /// library: one step of its own to undo. Their tags are read with no
    /// lock held.
    pub(super) fn library_add(
        &self,
        paths: &[String],
        subfolders: bool,
    ) -> Result<LibraryAdded, CommandError> {
        let mapping = self.tag_mapping()?;
        let read = read_paths(paths, subfolders, &mapping);
        let found = read.entries.len();
        let added = self.library_locked()?.add(read.entries, &mapping);
        if added > 0 {
            self.library().changed();
        }
        Ok(LibraryAdded {
            added: count(added),
            already: count(found - added),
            skipped: read.skipped,
        })
    }

    /// Removes the tracks at `paths` from the library, one step of its own
    /// to undo. Those in the open milonga (`session`, locked by the caller)
    /// leave it too, every row with their files, as one step of the
    /// milonga's, undone with the library's while it's the milonga's last;
    /// only once the DJ agreed (`mode`: `All`), else it asks (`Ask`), or
    /// keeps them, leaving the milonga as it is (`Unused`). The caller tells
    /// the milonga's windows if `from_milonga` isn't 0.
    pub(super) fn library_remove(
        &self,
        session: &mut Session,
        paths: &[String],
        mode: RemoveMode,
    ) -> Result<LibraryRemoval, CommandError> {
        let wanted: HashSet<&str> = paths.iter().map(String::as_str).collect();
        let milonga: HashSet<&str> = session.milonga().paths().collect();
        let in_milonga = count(wanted.iter().filter(|p| milonga.contains(*p)).count());
        let (paths, kept): (HashSet<&str>, u32) = match mode {
            RemoveMode::Ask if in_milonga > 0 => {
                return Ok(LibraryRemoval::Ask { in_milonga });
            }
            // Decided here, under the session's lock: what the milonga has now.
            RemoveMode::Unused => (
                wanted
                    .into_iter()
                    .filter(|p| !milonga.contains(p))
                    .collect(),
                in_milonga,
            ),
            RemoveMode::Ask | RemoveMode::All => (wanted, 0),
        };
        drop(milonga);
        let in_milonga = in_milonga - kept;
        let milonga_step = session.remove_files(&paths)?;
        let removed = self
            .library_locked()?
            .remove(paths.iter().copied(), milonga_step);
        if removed > 0 {
            self.library().changed();
        }
        Ok(LibraryRemoval::Done {
            removed: count(removed),
            from_milonga: if milonga_step.is_some() {
                in_milonga
            } else {
                0
            },
            kept,
        })
    }

    /// The library's Undo or Redo (`way`): a removal that took rows out of
    /// the open milonga (`session`, locked by the caller) puts them back (or
    /// takes them out again) too, while that's the milonga's last change.
    /// Never takes out a track the milonga has. The caller tells the
    /// milonga's windows if `milonga_changed`.
    pub(super) fn library_step(
        &self,
        session: &mut Session,
        way: Way,
    ) -> Result<LibraryUndone, CommandError> {
        let mut library = self.library_locked()?;
        let milonga_changed = (library.milonga_step(way))
            .and_then(|id| match way {
                Way::Undo => session.undo_if_last(id),
                Way::Redo => session.redo_if_last(id),
            })
            .is_some();
        let in_milonga: HashSet<&str> = session.milonga().paths().collect();
        let done = library.step(way, |path| in_milonga.contains(path));
        drop(library);
        // The file the step changed is saved: the tracks', or the comments'.
        match &done {
            Some(done) if done.notes => self.library().notes_changed(),
            Some(_) => self.library().changed(),
            None => {}
        }
        Ok(LibraryUndone {
            action: done.as_ref().map(|done| done.action.to_owned()),
            notes_changed: done.as_ref().is_some_and(|done| done.notes),
            kept: done.map_or(0, |done| count(done.kept)),
            milonga_changed,
        })
    }

    /// The DJ's comment on the file at `path` (blank: none): a step of the
    /// library's own undo. Whether it changed.
    pub(super) fn set_comment(
        &self,
        path: &str,
        comment: Option<String>,
    ) -> Result<bool, CommandError> {
        let changed = self.library_locked()?.set_comment(path, comment);
        if changed {
            self.library().notes_changed();
        }
        Ok(changed)
    }

    /// The DJ's rating of the file at `path` (none, or 1 to 5): not undone.
    pub(super) fn set_rating(&self, path: &str, rating: Option<u8>) -> Result<(), CommandError> {
        self.library_locked()?.set_rating(path, rating);
        self.library().notes_changed();
        Ok(())
    }

    /// The keyboard went into the library (or out of it): Edit → Undo and
    /// Redo are its own (or the milonga's) from now. `seq` counts the
    /// page's messages: one arriving after a later one (each runs on a
    /// thread of its own) is ignored. Whether it was taken.
    pub(super) fn set_library_focused(&self, focused: bool, seq: u64) -> bool {
        let before = self.library_focus_seq.fetch_max(seq, Ordering::SeqCst);
        if seq < before {
            return false;
        }
        self.library_focused.store(focused, Ordering::SeqCst);
        true
    }

    /// The library's own window gained the keyboard (or lost it, or
    /// closed): Edit → Undo and Redo are the library's while it has it.
    /// Whether that's new.
    pub(super) fn set_library_window_focused(&self, focused: bool) -> bool {
        self.library_window_focused.swap(focused, Ordering::SeqCst) != focused
    }

    /// What Edit → Undo and Redo would do now: the library's while the
    /// keyboard is in it (in the main window's library, or the library's own
    /// window), else the open milonga's (`session`, locked by the caller). Never fails: if the library can't be looked at (a crash
    /// left it locked), it's recorded and the milonga's are shown.
    pub(super) fn undo_labels(
        &self,
        session: &Session,
    ) -> (Option<&'static str>, Option<&'static str>) {
        if !self.library_focused.load(Ordering::Relaxed)
            && !self.library_window_focused.load(Ordering::Relaxed)
        {
            return session.undo_redo();
        }
        match self.library_locked() {
            Ok(library) => library.undo_redo(),
            Err(err) => {
                self.problems()
                    .record("showing the library's undo in the Edit menu", err);
                session.undo_redo()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};

    /// A file that exists in `dir`: its path. A name in a folder is given
    /// as its parts, so the path is the system's own (`\` on Windows), as
    /// the library's folder walk gives it.
    fn file(dir: &tempfile::TempDir, name: impl AsRef<Path>) -> String {
        let path = dir.path().join(name);
        std::fs::write(&path, b"not really audio").unwrap();
        path.to_string_lossy().into_owned()
    }

    /// A milonga of one tanda of `paths`, its files read.
    fn milonga(paths: &[&str]) -> Session {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(
            paths.iter().map(|p| TrackRef::new(*p)).collect(),
        ));
        Session::recovered(milonga, None, &TagMapping::default())
    }

    fn in_library(state: &AppState) -> Vec<String> {
        (state.library_locked().unwrap().entries())
            .map(|e| e.track.path.clone())
            .collect()
    }

    #[test]
    fn a_folder_is_added_with_its_subfolders_or_without_them() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("1944")).unwrap();
        let own = file(&dir, "Recuerdo.mp3");
        // Built as the scan builds it (on Windows, "1944/La yumba.mp3" would
        // keep its "/" and never match the scan's "\").
        let below = file(&dir, Path::new("1944").join("La yumba.mp3"));
        let folder = dir.path().to_string_lossy().into_owned();
        let state = AppState::for_tests();
        let only = state
            .library_add(std::slice::from_ref(&folder), false)
            .unwrap();
        assert_eq!(only.added, 1);
        assert_eq!(in_library(&state), [own]);
        let all = state.library_add(&[folder], true).unwrap();
        assert_eq!((all.added, all.already), (1, 1));
        assert!(in_library(&state).contains(&below));
    }

    #[test]
    fn the_milongas_files_that_exist_join_the_library_and_gone_ones_are_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let there = file(&dir, "there.mp3");
        let state = AppState::for_tests();
        state.library().use_file(dir.path().join("library.json"));
        let session = milonga(&[&there, "/gone/Vals.mp3"]);
        assert_eq!(state.library_learns(&session).unwrap().added, 1);
        assert_eq!(
            state.library_learns(&session).unwrap(),
            Learned::default(),
            "already in it"
        );
        state.library().flush();
        assert!(dir.path().join("library.json").exists());

        // Looked at again: nothing changed, then the file is gone.
        assert!(!state.check_library().unwrap());
        std::fs::remove_file(&there).unwrap();
        assert!(state.check_library().unwrap());
        assert!(state.library_locked().unwrap().view().tracks[0].missing);
        // Back (a drive plugged in again) and opened in a milonga: there again.
        file(&dir, "there.mp3");
        let session = milonga(&[&there]);
        assert!(state.library_learns(&session).unwrap().shown);
        assert!(!state.library_locked().unwrap().view().tracks[0].missing);
        // An empty library has nothing to look at.
        assert!(!AppState::for_tests().check_library().unwrap());
    }

    #[test]
    fn tags_written_back_reach_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let there = file(&dir, "there.mp3");
        let state = AppState::for_tests();
        let session = milonga(&[&there]);
        // Not in the library yet: nothing to renew.
        assert!(!state.library_renews(&session, &there).unwrap());
        state.library_learns(&session).unwrap();
        assert!(state.library_renews(&session, &there).unwrap());
        assert!(
            !state
                .library_renews(&session, "/not/in/the/milonga.mp3")
                .unwrap()
        );
    }

    #[test]
    fn files_and_folders_are_added_as_one_step_to_undo_and_redo() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Pugliese")).unwrap();
        let a = file(&dir, Path::new("Pugliese").join("a.mp3"));
        let b = file(&dir, "b.flac");
        let state = AppState::for_tests();
        let folder = dir.path().join("Pugliese").to_string_lossy().into_owned();
        let pdf = file(&dir, "notes.pdf");
        let added = state
            .library_add(&[folder.clone(), b.clone(), pdf], true)
            .unwrap();
        assert_eq!(
            added,
            LibraryAdded {
                added: 2,
                already: 0,
                skipped: 1
            }
        );
        let again = state.library_add(&[folder], true).unwrap();
        assert_eq!((again.added, again.already), (0, 1));

        // The library's own undo: the milonga is left alone.
        let mut session = milonga(&[&b]);
        assert!(state.set_library_focused(true, 1));
        assert_eq!(state.undo_labels(&session), (Some("Add to Library"), None));
        let undone = state.library_step(&mut session, Way::Undo).unwrap();
        assert_eq!(
            undone,
            LibraryUndone {
                action: Some("Add to Library".into()),
                kept: 1,
                milonga_changed: false,
                notes_changed: false
            }
        );
        assert_eq!(
            in_library(&state),
            std::slice::from_ref(&b),
            "the milonga has it"
        );
        state.library_step(&mut session, Way::Redo).unwrap();
        assert_eq!(in_library(&state), [a, b]);
        // The keyboard back in the milonga: the menu is the milonga's.
        assert!(state.set_library_focused(false, 3));
        // The library's own window with the keyboard: its again, until it
        // loses it.
        assert!(state.set_library_window_focused(true));
        assert!(!state.set_library_window_focused(true));
        assert_eq!(state.undo_labels(&session).0, Some("Add to Library"));
        assert!(state.set_library_window_focused(false));
        // An older message, arriving late: ignored.
        assert!(!state.set_library_focused(true, 2));
        assert_eq!(state.undo_labels(&session), (None, None));
        // Nothing to redo.
        let nothing = state.library_step(&mut session, Way::Redo).unwrap();
        assert_eq!(nothing.action, None);
    }

    #[test]
    fn removing_tracks_the_milonga_has_asks_then_takes_their_rows_too_undone_together() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (file(&dir, "a.mp3"), file(&dir, "b.mp3"));
        let state = AppState::for_tests();
        let mut session = milonga(&[&a, &a]);
        state.library_add(&[a.clone(), b.clone()], true).unwrap();
        let both = [a.clone(), b.clone()];

        assert_eq!(
            state
                .library_remove(&mut session, &both, RemoveMode::Ask)
                .unwrap(),
            LibraryRemoval::Ask { in_milonga: 1 }
        );
        assert_eq!(in_library(&state).len(), 2, "nothing yet");
        assert_eq!(
            state
                .library_remove(&mut session, &both, RemoveMode::All)
                .unwrap(),
            LibraryRemoval::Done {
                removed: 2,
                from_milonga: 1,
                kept: 0
            }
        );
        assert!(in_library(&state).is_empty());
        assert_eq!(session.milonga().paths().count(), 0, "both rows");
        assert_eq!(session.undo_redo().0, Some("Remove Tracks"));

        // The library's undo puts the rows back too.
        let undone = state.library_step(&mut session, Way::Undo).unwrap();
        assert!(undone.milonga_changed);
        assert_eq!(in_library(&state).len(), 2);
        assert_eq!(session.milonga().paths().count(), 2);
        let redone = state.library_step(&mut session, Way::Redo).unwrap();
        assert!(redone.milonga_changed);
        assert_eq!(session.milonga().paths().count(), 0);
        assert!(in_library(&state).is_empty());

        // Undone in the milonga instead: its rows back, and the library's
        // undo then leaves the milonga alone.
        session.undo().unwrap();
        let undone = state.library_step(&mut session, Way::Undo).unwrap();
        assert!(!undone.milonga_changed);
        assert_eq!(session.milonga().paths().count(), 2);
    }

    #[test]
    fn a_library_undo_never_takes_back_another_milongas_change() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (file(&dir, "a.mp3"), file(&dir, "b.mp3"));
        let state = AppState::for_tests();
        let mut first = milonga(&[&a]);
        state.library_add(std::slice::from_ref(&a), true).unwrap();
        state
            .library_remove(&mut first, std::slice::from_ref(&a), RemoveMode::All)
            .unwrap();

        // Another milonga opened, with a first change of its own.
        let mut other = milonga(&[]);
        other
            .add_tracks(
                vec![crate::library::tests::track(&b, "B")],
                DropTarget::NewTanda,
            )
            .unwrap();
        let undone = state.library_step(&mut other, Way::Undo).unwrap();
        assert!(!undone.milonga_changed);
        assert_eq!(other.milonga().paths().count(), 1, "its drop stays");
        assert_eq!(in_library(&state), [a], "the library's own change undone");
    }

    #[test]
    fn comments_are_undone_with_the_library_ratings_kept() {
        let state = AppState::for_tests();
        let mut session = milonga(&[]);
        assert!(
            state
                .set_comment("/old/a.mp3", Some("Great intro".into()))
                .unwrap()
        );
        assert!(
            !state
                .set_comment("/old/a.mp3", Some("Great intro".into()))
                .unwrap()
        );
        state.set_rating("/old/a.mp3", Some(4)).unwrap();
        assert!(state.set_library_focused(true, 1));
        assert_eq!(state.undo_labels(&session).0, Some("Edit Comment"));
        let note = |path: &str| state.library_locked().unwrap().notes().get(path).cloned();

        let undone = state.library_step(&mut session, Way::Undo).unwrap();
        assert_eq!(undone.action.as_deref(), Some("Edit Comment"));
        assert!(
            undone.notes_changed,
            "the other window asks for the comments again"
        );
        let old = note("/old/a.mp3").unwrap();
        assert_eq!((old.comment, old.rating), (None, Some(4)));
    }

    #[test]
    fn a_comments_undo_and_redo_are_saved_to_the_comments_file() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::for_tests();
        state.library().use_file(dir.path().join("library.json"));
        let mut session = milonga(&[]);
        let notes = || std::fs::read_to_string(dir.path().join("notes.json")).unwrap_or_default();
        state
            .set_comment("/a.mp3", Some("Great intro".into()))
            .unwrap();
        state.library().flush();
        assert!(notes().contains("Great intro"));
        state.library_step(&mut session, Way::Undo).unwrap();
        state.library().flush();
        assert!(!notes().contains("Great intro"), "undone, on disk too");
        state.library_step(&mut session, Way::Redo).unwrap();
        state.library().flush();
        assert!(notes().contains("Great intro"), "redone, on disk too");
    }

    #[test]
    fn removing_tracks_the_milonga_hasnt_doesnt_ask() {
        let dir = tempfile::tempdir().unwrap();
        let a = file(&dir, "a.mp3");
        let state = AppState::for_tests();
        let mut session = milonga(&[]);
        state.library_add(std::slice::from_ref(&a), true).unwrap();
        assert_eq!(
            state
                .library_remove(&mut session, &[a], RemoveMode::Ask)
                .unwrap(),
            LibraryRemoval::Done {
                removed: 1,
                from_milonga: 0,
                kept: 0
            }
        );
        assert_eq!(session.undo_redo(), (None, None), "no milonga step");
    }

    #[test]
    fn removing_only_unused_tracks_keeps_those_the_milonga_has_and_leaves_it_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            file(&dir, "a.mp3"),
            file(&dir, "b.mp3"),
            file(&dir, "c.mp3"),
        );
        let state = AppState::for_tests();
        let mut session = milonga(&[&a]);
        state
            .library_add(&[a.clone(), b.clone(), c.clone()], true)
            .unwrap();
        assert_eq!(
            state
                .library_remove(&mut session, &[a.clone(), b, c], RemoveMode::Unused)
                .unwrap(),
            LibraryRemoval::Done {
                removed: 2,
                from_milonga: 0,
                kept: 1
            }
        );
        assert_eq!(in_library(&state).len(), 1, "the milonga's");
        assert_eq!(session.milonga().paths().count(), 1);
        assert_eq!(session.undo_redo(), (None, None), "no milonga step");
        // One step of the library's: undone, all back.
        state.library_step(&mut session, Way::Undo).unwrap();
        assert_eq!(in_library(&state).len(), 3);
    }
}
