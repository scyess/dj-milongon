//! The open milonga's side of the library's saved tandas (milestone 11):
//! which of its tandas are linked to one, and whether they've changed since
//! ([`Session::use_saved`], shown in each tanda's view); saving a tanda as
//! one; putting one in as a new tanda. Each change to the milonga is one
//! step to undo.

use std::collections::HashMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{DropTarget, Focus, ReadFiles, Session, SessionError, focus};
use crate::milonga::model::{EditError, ItemId, Tanda};

/// A milonga's tanda linked to a saved tanda: which, and whether it's the
/// same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryLink {
    /// The saved tanda's name: what writing back replaces ("Replace
    /// [name] in the library with this tanda?"), and the name kept if the
    /// milonga's tanda has none.
    pub name: String,
    /// It differs from its saved tanda (changed in the milonga, or the
    /// saved one replaced from another): "Write changes back to library".
    pub changed: bool,
}

/// What a saved tanda without a name (a hand-edited file) is called.
pub const UNNAMED_SAVED: &str = "Saved tanda";

/// What a tanda's dialog asked for, saving it: its name, and its orchestra
/// and genre as overrides (`None`: as derived from its tracks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsSaved {
    pub name: String,
    pub orchestra: Option<String>,
    pub genre: Option<String>,
}

impl Session {
    /// The library's saved tandas now, by id: each tanda linked to one says
    /// whether it's the same (`saved_link`).
    pub fn use_saved(&mut self, saved: HashMap<String, Tanda>) {
        self.saved_tandas = saved;
    }

    /// Whether the tanda `tanda` is linked to a saved tanda that's still
    /// there, and if so whether it's the same. None for one never linked,
    /// or whose saved tanda was removed: its id stays in the milonga, and
    /// is ignored (as if unlinked; saving it again links it anew).
    pub(super) fn library_link(&self, tanda: &Tanda) -> Option<LibraryLink> {
        let saved = self.saved_tandas.get(tanda.library_id()?)?;
        Some(LibraryLink {
            name: saved.name().unwrap_or(UNNAMED_SAVED).to_owned(),
            changed: !tanda.same_content(saved),
        })
    }

    /// The tanda with id `id`: its place, and itself.
    fn tanda_by_id(&self, id: ItemId) -> Result<(usize, &Tanda), SessionError> {
        (self.milonga.tandas().enumerate())
            .find(|(_, tanda)| tanda.id == id)
            .ok_or_else(|| SessionError::Edit(EditError::NoSuchTandaId))
    }

    /// The saved tanda the tanda `id` is linked to, if it's still there.
    pub fn linked_id(&self, id: ItemId) -> Result<Option<String>, SessionError> {
        let (_, tanda) = self.tanda_by_id(id)?;
        Ok(tanda
            .library_id()
            .filter(|linked| self.saved_tandas.contains_key(*linked))
            .map(str::to_owned))
    }

    /// Saves the tanda `id` as the saved tanda `saved_id`: its name and
    /// orchestra and genre as the dialog set them, linked to it; one step
    /// to undo ("Save Tanda to Library"). The tanda as saved.
    pub fn save_tanda(
        &mut self,
        id: ItemId,
        as_saved: &AsSaved,
        saved_id: &str,
    ) -> Result<Tanda, SessionError> {
        let (index, tanda) = self.tanda_by_id(id)?;
        let name = as_saved.name.trim();
        if name.is_empty() {
            return Err(EditError::BlankName.into());
        }
        if tanda.tracks.is_empty() {
            return Err(EditError::EmptyTanda.into());
        }
        let before = self.milonga.clone();
        let tanda = self
            .milonga
            .tanda_mut(index)
            .ok_or(EditError::NoSuchTanda(index))?;
        tanda.set_name(Some(name));
        tanda.overrides.orchestra = as_saved.orchestra.clone();
        tanda.overrides.genre = as_saved.genre.clone();
        tanda.link(Some(saved_id.to_owned()));
        let saved = tanda.clone();
        if self.milonga != before {
            self.dirty = self.differs_from_saved();
            let at = Focus::Item { id, section: None };
            self.history.record(
                before,
                "Save Tanda to Library",
                (at, at),
                None,
                Instant::now(),
            );
        }
        Ok(saved)
    }

    /// Puts the saved tanda `saved` (`saved_id`) in as a new tanda, linked
    /// to it, where `target` says: at the end, above a tanda, or after the
    /// tanda or cortina slot it was dropped on (it's always a new tanda,
    /// with cortina slots as needed). Its files' tags, `read`, are read
    /// without the lock. One step to undo ("Add Saved Tanda").
    pub fn insert_saved(
        &mut self,
        saved: &Tanda,
        saved_id: &str,
        target: DropTarget,
        read: ReadFiles,
    ) -> Result<(), SessionError> {
        let count = u32::try_from(self.milonga.tandas().count()).unwrap_or(u32::MAX);
        let index = match target {
            DropTarget::NewTanda => count,
            DropTarget::NewTandaAt { index } => index,
            // After the tanda dropped on, or the slot (between tanda `slot`
            // and the next): just before the next tanda.
            DropTarget::Tanda { index }
            | DropTarget::TandaAt { index, .. }
            | DropTarget::Cortina { slot: index } => index.saturating_add(1),
        }
        .min(count);
        let mut tanda = saved.fresh_copy();
        tanda.link(Some(saved_id.to_owned()));
        let ReadFiles(read) = read;
        for (path, info) in read {
            self.keep_file(path, info);
        }
        let before = self.milonga.clone();
        self.milonga.insert_tanda(index as usize, tanda)?;
        self.dirty = self.differs_from_saved();
        let at = DropTarget::NewTandaAt { index };
        let focus = focus::of_drop(at, &before, &self.milonga);
        self.history
            .record(before, "Add Saved Tanda", focus, None, Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Milonga, TrackRef};
    use crate::session::read_files;
    use crate::tracks::tags::TagMapping;

    fn session() -> Session {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/a.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/b.mp3")]));
        Session::recovered(milonga, None, &TagMapping::default())
    }

    fn link(name: &str, changed: bool) -> LibraryLink {
        LibraryLink {
            name: name.into(),
            changed,
        }
    }

    fn as_saved(name: &str) -> AsSaved {
        AsSaved {
            name: name.into(),
            orchestra: Some("Osvaldo Pugliese".into()),
            genre: None,
        }
    }

    #[test]
    fn a_tanda_saved_is_linked_the_same_until_changed_one_step_to_undo() {
        let mut session = session();
        let first = session.view().tandas[0].id;
        assert_eq!(session.view().tandas[0].library_link, None);
        let saved = session
            .save_tanda(first, &as_saved("Pugliese 44"), "s1")
            .unwrap();
        assert_eq!(saved.name(), Some("Pugliese 44"));
        assert_eq!(
            saved.overrides.orchestra.as_deref(),
            Some("Osvaldo Pugliese")
        );
        // Linked, but the library hasn't told it of its saved tandas yet.
        assert_eq!(session.view().tandas[0].library_link, None);
        session.use_saved(HashMap::from([("s1".to_owned(), saved)]));
        assert_eq!(
            session.view().tandas[0].library_link,
            Some(link("Pugliese 44", false))
        );
        assert_eq!(session.linked_id(first).unwrap().as_deref(), Some("s1"));

        // Changed in the milonga (its name): different.
        session
            .apply(crate::session::Edit::SetTandaName {
                index: 0,
                name: Some("Pugliese 1944".into()),
            })
            .unwrap();
        assert_eq!(
            session.view().tandas[0].library_link,
            Some(link("Pugliese 44", true))
        );
        // The saved tanda gone: as if never linked.
        session.use_saved(HashMap::new());
        assert_eq!(session.view().tandas[0].library_link, None);
        assert_eq!(session.linked_id(first).unwrap(), None);

        // Undo takes back the rename, then the save (name and link).
        session.undo().unwrap();
        assert_eq!(session.undo().unwrap().0, "Save Tanda to Library");
        assert_eq!(session.milonga().tanda(0).unwrap().library_id(), None);
    }

    #[test]
    fn a_blank_name_or_an_empty_tanda_is_refused_and_nothing_changes() {
        let mut session = session();
        let first = session.view().tandas[0].id;
        assert!(matches!(
            session.save_tanda(first, &as_saved("   "), "s1"),
            Err(SessionError::Edit(EditError::BlankName))
        ));
        session
            .apply(crate::session::Edit::RemoveTrack {
                at: crate::session::TrackPos { tanda: 0, index: 0 },
            })
            .unwrap();
        assert!(matches!(
            session.save_tanda(first, &as_saved("Pugliese 44"), "s1"),
            Err(SessionError::Edit(EditError::EmptyTanda))
        ));
        assert_eq!(session.milonga().tanda(0).unwrap().library_id(), None);
        // A tanda gone: refused too.
        assert!(matches!(
            session.save_tanda(ItemId::default(), &as_saved("Pugliese 44"), "s1"),
            Err(SessionError::Edit(EditError::NoSuchTandaId))
        ));
    }

    #[test]
    fn a_saved_tanda_goes_in_as_a_new_tanda_where_dropped_linked_with_its_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("Recuerdo.mp3")
            .to_string_lossy()
            .into_owned();
        std::fs::write(&path, b"").unwrap();
        let mut saved = Tanda::new(vec![TrackRef::new(path.clone())]);
        saved.set_name(Some("Pugliese 44"));
        let mut session = session();
        session.use_saved(HashMap::from([("s1".to_owned(), saved.clone())]));
        let read = || read_files([path.as_str()], &TagMapping::default());
        // Dropped on the first tanda: just after it.
        session
            .insert_saved(&saved, "s1", DropTarget::Tanda { index: 0 }, read())
            .unwrap();
        let view = session.view();
        assert_eq!(view.tandas.len(), 3);
        assert_eq!(view.tandas[1].name.as_deref(), Some("Pugliese 44"));
        assert_eq!(
            view.tandas[1].library_link,
            Some(link("Pugliese 44", false))
        );
        assert!(!view.tandas[1].tracks[0].missing, "its tags read");
        // Twice: its own ids each time.
        session
            .insert_saved(&saved, "s1", DropTarget::NewTanda, read())
            .unwrap();
        let view = session.view();
        assert_ne!(view.tandas[1].id, view.tandas[3].id);
        assert_ne!(view.tandas[1].tracks[0].id, view.tandas[3].tracks[0].id);
        // A slot dropped on: after it; past the end: at the end.
        session
            .insert_saved(&saved, "s1", DropTarget::Cortina { slot: 9 }, read())
            .unwrap();
        assert_eq!(session.view().tandas.len(), 5);
        assert_eq!(session.undo().unwrap().0, "Add Saved Tanda");
    }
}
