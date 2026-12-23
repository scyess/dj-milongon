//! "Try to find missing files" in the open milonga (milestone 10, item 4):
//! which files are missing, and putting those found in their place. The
//! search itself (`tracks::find`) runs between the two, with no lock held.

use std::collections::HashSet;

use super::{Edit, ReadFiles, Session, SessionError};
use crate::milonga::model::{ItemId, PathMove};

/// The missing files to look for, and which milonga they're from: another
/// opened during the search (a Finder double-click) isn't repaired with
/// them.
#[derive(Debug)]
pub struct ToRepair {
    /// Each once, in play order.
    pub missing: Vec<String>,
    session: u64,
}

/// What a repair did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Repair {
    /// Files repaired (however many rows each).
    pub files: usize,
    /// Its step in the milonga's undo, by number (none if nothing changed).
    pub step: Option<u64>,
}

impl Session {
    /// The missing files: every track's and cortina's, or only the row
    /// `only`'s.
    pub fn to_repair(&self, only: Option<ItemId>) -> ToRepair {
        self.missing_where(|id, _| only.is_none_or(|only| only == id))
    }

    /// Those of `files` the milonga has, missing: the library's missing
    /// files found elsewhere (milestone 11), whose rows here follow.
    pub fn to_repair_files(&self, files: &HashSet<&str>) -> ToRepair {
        self.missing_where(|_, path| files.contains(path))
    }

    /// The missing files of the rows `wanted` picks, each once, in play order.
    fn missing_where(&self, wanted: impl Fn(ItemId, &str) -> bool) -> ToRepair {
        let mut missing: Vec<String> = Vec::new();
        for (id, path) in self.milonga.row_paths() {
            if let Some(path) = path
                && wanted(id, path)
                && self.file(path).missing
                && !missing.iter().any(|known| known == path)
            {
                missing.push(path.to_owned());
            }
        }
        ToRepair {
            missing,
            session: self.id,
        }
    }

    /// Puts the files found for `asked`'s in their place: their tags
    /// (`read`, read without the lock), then the rows (all with each file,
    /// or only the row `only`), one step to undo. What it repaired: a file
    /// no longer in the milonga (removed meanwhile) isn't.
    pub fn repair(
        &mut self,
        asked: &ToRepair,
        moves: Vec<PathMove>,
        only: Option<ItemId>,
        read: ReadFiles,
    ) -> Result<Repair, SessionError> {
        if asked.session != self.id {
            return Err(SessionError::Replaced);
        }
        // Counted on a copy (the edit makes one too, for undo).
        let files = self.milonga.clone().repair_paths(&moves, only);
        if files == 0 {
            return Ok(Repair::default());
        }
        let ReadFiles(read) = read;
        for (path, info) in read {
            self.keep_file(path, info);
        }
        self.apply(Edit::RepairPaths { moves, only })?;
        Ok(Repair {
            files,
            step: self.history.undo_id(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Milonga, Tanda, TrackRef};
    use crate::session::{Focus, read_files};
    use crate::tracks::tags::TagMapping;

    const TANGO: &str = "/gone/x/Tango.mp3";
    const CORTINA: &str = "/gone/Cortina.mp3";

    /// Two tandas, the first with the same missing file twice, and a
    /// missing cortina between them; nothing exists.
    fn session() -> Session {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new(TANGO),
            TrackRef::new(TANGO),
            TrackRef::new("/gone/Vals.mp3"),
        ]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/gone/Milonga.mp3")]));
        milonga.set_cortina(0, Some(CORTINA.into()));
        Session::recovered(milonga, None, &TagMapping::default())
    }

    /// A file that exists, standing for one found: (its folder, its path).
    fn found(name: &str) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, b"").unwrap();
        (dir, path.to_string_lossy().into_owned())
    }

    fn moves(from: &str, to: &str) -> Vec<PathMove> {
        vec![PathMove {
            from: from.to_owned(),
            to: to.to_owned(),
        }]
    }

    fn read(path: &str) -> ReadFiles {
        read_files([path], &TagMapping::default())
    }

    #[test]
    fn missing_files_are_listed_once_in_play_order() {
        let session = session();
        assert_eq!(
            session.to_repair(None).missing,
            [TANGO, "/gone/Vals.mp3", CORTINA, "/gone/Milonga.mp3"]
        );
        let view = session.view();
        let second = view.tandas[0].tracks[1].id;
        assert_eq!(session.to_repair(Some(second)).missing, [TANGO]);
        let cortina = view.cortinas[0].as_ref().unwrap().id;
        assert_eq!(session.to_repair(Some(cortina)).missing, [CORTINA]);
    }

    #[test]
    fn found_files_are_put_in_place_as_one_step_to_undo_and_redo() {
        let mut session = session();
        let (_dir, tango) = found("Tango.mp3");
        let view = session.view();
        let (first, second) = (view.tandas[0].tracks[0].id, view.tandas[0].tracks[1].id);

        // Only the one row asked for.
        let asked = session.to_repair(Some(second));
        let repaired = session.repair(&asked, moves(TANGO, &tango), Some(second), read(&tango));
        assert_eq!(repaired.unwrap().files, 1);
        let tracks = &session.view().tandas[0].tracks;
        assert!(tracks[0].missing && !tracks[1].missing);
        assert_eq!(tracks[1].track.path, tango);
        session.undo().unwrap();

        // Every row with the file: one file, one step.
        let asked = session.to_repair(None);
        assert_eq!(
            session
                .repair(&asked, moves(TANGO, &tango), None, read(&tango))
                .unwrap()
                .files,
            1
        );
        let view = session.view();
        assert!(!view.tandas[0].tracks[0].missing && !view.tandas[0].tracks[1].missing);
        assert!(view.tandas[0].tracks[2].missing);
        assert!(session.dirty);
        let (action, focus) = session.undo().unwrap();
        assert_eq!(action, "Repair Missing Files");
        assert_eq!(
            focus,
            Focus::Item {
                id: first,
                section: None
            }
        );
        assert!(session.view().tandas[0].tracks[1].missing, "all undone");

        // Nothing found: nothing changes, no step made, so the one undone
        // can still be redone.
        assert_eq!(
            session
                .repair(
                    &asked,
                    Vec::new(),
                    None,
                    read_files([], &TagMapping::default())
                )
                .unwrap()
                .files,
            0
        );
        assert_eq!(session.redo().unwrap().0, "Repair Missing Files");
        let tracks = &session.view().tandas[0].tracks;
        assert!(!tracks[0].missing && !tracks[1].missing);
        assert_eq!(tracks[1].track.path, tango);
    }

    #[test]
    fn a_cortina_is_repaired_too_but_only_the_row_asked_for() {
        let mut session = session();
        let (_dir, cortina) = found("Cortina.mp3");
        let view = session.view();
        let (slot, track) = (
            view.cortinas[0].as_ref().unwrap().id,
            view.tandas[0].tracks[0].id,
        );

        // Another row asked for: the cortina stays as it was.
        let asked = session.to_repair(Some(track));
        let moved = moves(CORTINA, &cortina);
        assert_eq!(
            session
                .repair(&asked, moved.clone(), Some(track), read(&cortina))
                .unwrap()
                .files,
            0
        );
        assert!(session.view().cortinas[0].as_ref().unwrap().missing);

        let asked = session.to_repair(Some(slot));
        assert_eq!(
            session
                .repair(&asked, moved, Some(slot), read(&cortina))
                .unwrap()
                .files,
            1
        );
        let view = session.view();
        let slot = view.cortinas[0].as_ref().unwrap();
        assert!(!slot.missing);
        assert_eq!(slot.track.path, cortina);
    }

    #[test]
    fn files_asked_for_by_path_are_those_the_milonga_has_missing_and_their_step_is_numbered() {
        let mut session = session();
        let asked =
            session.to_repair_files(&HashSet::from(["/elsewhere/Other.mp3", CORTINA, TANGO]));
        assert_eq!(asked.missing, [TANGO, CORTINA], "in play order");

        let (_dir, tango) = found("Tango.mp3");
        let done = session
            .repair(&asked, moves(TANGO, &tango), None, read(&tango))
            .unwrap();
        assert_eq!(done.files, 1);
        let step = done.step.expect("a step to undo");
        assert!(session.undo_if_last(step).is_some());
        assert!(session.view().tandas[0].tracks[0].missing);
    }

    #[test]
    fn another_milonga_opened_during_the_search_is_left_alone() {
        let asked = session().to_repair(None);
        let mut other = session();
        let (_dir, tango) = found("Tango.mp3");
        assert!(matches!(
            other.repair(&asked, moves(TANGO, &tango), None, read(&tango)),
            Err(SessionError::Replaced)
        ));
        assert!(other.view().tandas[0].tracks[0].missing);
    }
}
