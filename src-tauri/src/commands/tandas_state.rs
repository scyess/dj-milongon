//! The app's rules for the library's saved tandas (its Tandas tab,
//! milestone 11) that need its other parts (the open milonga, the
//! library's tags), without Tauri, with unit tests: `tandas.rs` wires them
//! to the page. Locks in the app's order: the session (locked by the
//! caller), then the library.

use std::path::Path;

use super::*;
use crate::library::Library;
use crate::library::saved::new_id;
use crate::metadata::derive::{
    RunningTime, TrackTime, apply_tanda_overrides, apply_track_overrides, derive_tanda, tanda_time,
};
use crate::milonga::model::{ItemId, Tanda, TrackGap, TrackRef};
use crate::session::{AsSaved, UNNAMED_SAVED};
use crate::tracks::Track;

/// A saved tanda, as the Tandas tab lists it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedTandaView {
    pub id: String,
    pub name: String,
    #[ts(optional = nullable)]
    pub orchestra: Option<String>,
    #[ts(optional = nullable)]
    pub genre: Option<String>,
    /// Its tracks, in order (shown when it's opened, each with 🎧).
    pub tracks: Vec<SavedTrackView>,
    /// How long its tracks take, without a gap (a milonga's setting): a
    /// track the library hasn't, or whose file is missing, is of unknown
    /// length.
    pub time: RunningTime,
}

/// A saved tanda's track, as the Tandas tab lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedTrackView {
    /// Its title, its edits applied.
    pub title: String,
    /// Its file: what 🎧 previews.
    pub path: String,
    /// The library has its file as missing (one the library hasn't isn't
    /// known to be).
    pub missing: bool,
}

/// What saving a tanda to the library did, or would do.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum TandaSaving {
    /// Nothing yet: another saved tanda has the name `name`. The page asks
    /// "Replace [name]?", then calls again with `replace`.
    Ask { name: String },
    /// Saved: the milonga now (its tanda linked).
    Done { view: Box<MilongaView> },
}

/// What a saved tanda's track is, from the library's tags (or its file's
/// name, a file the library hasn't), its edits applied; and its length for
/// the tanda's time.
fn track_of(library: &Library, track: &TrackRef) -> (Track, TrackTime) {
    let entry = library.entry(&track.path);
    let tags = entry.map_or_else(
        || Track::placeholder(Path::new(&track.path)),
        |entry| entry.track.clone(),
    );
    let time = TrackTime {
        ms: tags.duration_ms,
        missing: entry.is_some_and(|entry| entry.missing),
    };
    (apply_track_overrides(&tags, &track.overrides), time)
}

impl AppState {
    /// The saved tandas, as the Tandas tab lists them: by name, their
    /// orchestra and genre as a milonga would show them.
    pub(super) fn saved_tandas_view(&self) -> Result<Vec<SavedTandaView>, CommandError> {
        let library = self.library_locked()?;
        Ok((library.saved().all().iter())
            .map(|saved| {
                let (tracks, times): (Vec<Track>, Vec<TrackTime>) = (saved.tanda.tracks.iter())
                    .map(|track| track_of(&library, track))
                    .unzip();
                let info = apply_tanda_overrides(derive_tanda(&tracks), &saved.tanda.overrides);
                // Each title moved out of its track (`tracks` isn't needed again).
                let listed = (saved.tanda.tracks.iter().zip(tracks).zip(&times))
                    .map(|((track, tags), time)| SavedTrackView {
                        title: tags.title,
                        path: track.path.clone(),
                        missing: time.missing,
                    })
                    .collect();
                SavedTandaView {
                    id: saved.id.clone(),
                    name: saved.tanda.name().unwrap_or(UNNAMED_SAVED).to_owned(),
                    orchestra: info.orchestra,
                    genre: info.genre,
                    tracks: listed,
                    time: tanda_time(times, TrackGap::None),
                }
            })
            .collect())
    }

    /// Tells the open milonga (`session`, locked by the caller) the saved
    /// tandas now: each linked tanda says whether it changed.
    pub(super) fn sync_saved(&self, session: &mut Session) -> Result<(), CommandError> {
        let saved = self.library_locked()?.saved().by_id();
        session.use_saved(saved);
        Ok(())
    }

    /// Tells the open milonga the saved tandas: at startup, once both are
    /// there.
    pub fn sync_saved_tandas(&self) -> Result<(), CommandError> {
        let mut session = self.session()?;
        self.sync_saved(&mut session)
    }

    /// Saves the open milonga's tanda `id` to the library as the dialog
    /// set it (`as_saved`): over the saved tanda it's linked to ("Update
    /// in Library"), or as a new one (`as_new`: "Add New to Library…",
    /// even for a linked tanda, then linked to the new one). Another saved
    /// tanda of the same name is replaced only if `replace` (else the page
    /// asks): unlinked, it's saved over that one (keeping its id, so the tandas
    /// linked to it follow); linked to another, its own copy takes the new
    /// content and that one is removed (as by its ×: tandas linked to it
    /// are no longer). The milonga's tanda takes the name, orchestra and
    /// genre, and is linked: one step to undo. Refused while the saved
    /// tandas can't be saved, so nothing is lost at the app's end.
    pub(super) fn save_tanda(
        &self,
        session: &mut Session,
        id: ItemId,
        as_saved: &AsSaved,
        replace: bool,
        as_new: bool,
    ) -> Result<TandaSaving, CommandError> {
        if !self.library().saves_tandas() {
            return Err(CommandError::TandasNotSaved);
        }
        let linked = if as_new { None } else { session.linked_id(id)? };
        let clash = (self.library_locked()?.saved())
            .named(&as_saved.name, linked.as_deref())
            .map(|saved| saved.id.clone());
        if clash.is_some() && !replace {
            return Ok(TandaSaving::Ask {
                name: as_saved.name.trim().to_owned(),
            });
        }
        // Its own saved tanda, else the one of its name (its other tandas
        // follow), else a new one.
        let target = linked.or_else(|| clash.clone()).unwrap_or_else(new_id);
        let tanda = session.save_tanda(id, as_saved, &target)?;
        let mut library = self.library_locked()?;
        library.saved_mut().put(&target, tanda);
        if let Some(other) = clash.filter(|other| *other != target) {
            library.saved_mut().remove(&other);
        }
        drop(library);
        self.library().tandas_changed();
        self.sync_saved(session)?;
        Ok(TandaSaving::Done {
            view: Box::new(session.view()),
        })
    }

    /// Removes the saved tanda `id` from the library (the page asked
    /// first): the milonga's tandas linked to it are as if never saved.
    pub(super) fn remove_saved(&self, session: &mut Session, id: &str) -> Result<(), CommandError> {
        if self.library_locked()?.saved_mut().remove(id) {
            self.library().tandas_changed();
        }
        self.sync_saved(session)
    }

    /// The saved tanda `id`, to put in the milonga.
    pub(super) fn saved_tanda(&self, id: &str) -> Result<Tanda, CommandError> {
        let library = self.library_locked()?;
        let saved = library.saved().get(id).ok_or(CommandError::NoSavedTanda)?;
        Ok(saved.tanda.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::TrackOverrides;
    use crate::session::DropTarget;

    /// The app (its library saved in `dir`), a milonga of two tandas, with
    /// their ids.
    fn setup(dir: &tempfile::TempDir) -> (AppState, Session, ItemId, ItemId) {
        let state = AppState::for_tests();
        state.library().use_file(dir.path().join("library.json"));
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/Recuerdo.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/Nada.mp3")]));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        let view = session.view();
        let (a, b) = (view.tandas[0].id, view.tandas[1].id);
        (state, session, a, b)
    }

    fn as_saved(name: &str) -> AsSaved {
        AsSaved {
            name: name.into(),
            orchestra: Some("Osvaldo Pugliese".into()),
            genre: None,
        }
    }

    fn save(state: &AppState, session: &mut Session, id: ItemId, name: &str) -> MilongaView {
        match state
            .save_tanda(session, id, &as_saved(name), true, false)
            .unwrap()
        {
            TandaSaving::Done { view } => *view,
            TandaSaving::Ask { name } => panic!("asked about {name}"),
        }
    }

    /// Whether each tanda is linked, and changed (None: not linked).
    fn links(view: &MilongaView) -> Vec<Option<bool>> {
        (view.tandas.iter())
            .map(|t| t.library_link.as_ref().map(|link| link.changed))
            .collect()
    }

    fn names(state: &AppState) -> Vec<String> {
        let listed = state.saved_tandas_view().unwrap();
        listed.into_iter().map(|saved| saved.name).collect()
    }

    #[test]
    fn a_tanda_saved_is_listed_linked_and_written_back_over_itself() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, _) = setup(&dir);
        let view = save(&state, &mut session, a, "Pugliese 44");
        assert_eq!(view.tandas[0].name.as_deref(), Some("Pugliese 44"));
        assert_eq!(links(&view), [Some(false), None]);
        let listed = state.saved_tandas_view().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Pugliese 44");
        assert_eq!(listed[0].orchestra.as_deref(), Some("Osvaldo Pugliese"));
        assert_eq!(
            listed[0].tracks,
            [SavedTrackView {
                title: "Recuerdo".into(),
                path: "/m/Recuerdo.mp3".into(),
                missing: false,
            }],
            "by its file's name: not in the library, not known to be missing"
        );
        assert_eq!(listed[0].time.unknown, 1, "not in the library: unknown");

        // Written back (renamed meanwhile): the same saved tanda, renamed.
        let view = save(&state, &mut session, a, "Pugliese 1944");
        assert_eq!(
            view.tandas[0].library_link.as_ref().unwrap().name,
            "Pugliese 1944"
        );
        assert_eq!(names(&state), ["Pugliese 1944"]);
    }

    #[test]
    fn a_saved_tandas_tracks_are_listed_with_the_librarys_titles_and_their_files() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, _) = setup(&dir);
        *state.library_locked().unwrap() = Library::new(
            [crate::library::Entry {
                track: crate::library::tests::track("/m/Recuerdo.mp3", "Recuerdo (1944)"),
                stamp: None,
                missing: true,
            }],
            TagMapping::default(),
        );
        // Its title edited in the milonga before it was saved.
        let edit = Edit::SetTrackOverrides {
            at: TrackPos { tanda: 0, index: 0 },
            overrides: TrackOverrides {
                title: Some("Recuerdo (Morán)".into()),
                ..TrackOverrides::default()
            },
        };
        session.apply(edit).unwrap();
        save(&state, &mut session, a, "Pugliese 44");
        let listed = state.saved_tandas_view().unwrap();
        assert_eq!(
            listed[0].tracks,
            [SavedTrackView {
                title: "Recuerdo (Morán)".into(),
                path: "/m/Recuerdo.mp3".into(),
                missing: true,
            }],
            "its edit applied; its file missing: no 🎧"
        );
    }

    #[test]
    fn another_of_the_same_name_is_replaced_only_once_the_dj_agreed() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, b) = setup(&dir);
        save(&state, &mut session, a, "Pugliese 44");
        let asked = state
            .save_tanda(&mut session, b, &as_saved(" pugliese 44 "), false, false)
            .unwrap();
        assert!(matches!(asked, TandaSaving::Ask { ref name } if name == "pugliese 44"));
        assert_eq!(names(&state), ["Pugliese 44"], "nothing yet");
        let view = save(&state, &mut session, b, "pugliese 44");
        // The one replaced keeps its id: the first tanda, linked to it, differs now.
        assert_eq!(names(&state), ["pugliese 44"]);
        assert_eq!(links(&view), [Some(true), Some(false)]);
    }

    #[test]
    fn a_linked_tanda_renamed_as_another_replaces_it_its_links_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, b) = setup(&dir);
        save(&state, &mut session, a, "Pugliese 44");
        save(&state, &mut session, b, "Di Sarli 41");
        let asked = state
            .save_tanda(&mut session, a, &as_saved("Di Sarli 41"), false, false)
            .unwrap();
        assert!(matches!(asked, TandaSaving::Ask { .. }));
        let view = save(&state, &mut session, a, "Di Sarli 41");
        // Its own copy took the name; the other's gone, and b is unlinked.
        assert_eq!(names(&state), ["Di Sarli 41"]);
        assert_eq!(links(&view), [Some(false), None]);
    }

    #[test]
    fn a_linked_tanda_added_new_is_a_second_copy_linked_to_it_the_first_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, _) = setup(&dir);
        save(&state, &mut session, a, "Pugliese 44");
        let first = session.linked_id(a).unwrap().unwrap();
        // Under its own name: asked first, as any other of that name.
        let asked = state
            .save_tanda(&mut session, a, &as_saved("Pugliese 44"), false, true)
            .unwrap();
        assert!(matches!(asked, TandaSaving::Ask { .. }));
        state
            .save_tanda(&mut session, a, &as_saved("Pugliese 44 (II)"), false, true)
            .unwrap();
        assert_eq!(names(&state), ["Pugliese 44", "Pugliese 44 (II)"]);
        let second = session.linked_id(a).unwrap().unwrap();
        assert_ne!(first, second, "linked to the new copy");
    }

    #[test]
    fn nothing_is_saved_while_the_saved_tandas_cant_be() {
        let (state, mut session, a, _) = setup(&tempfile::tempdir().unwrap());
        let unsaved = AppState::for_tests();
        let refused = unsaved.save_tanda(&mut session, a, &as_saved("Pugliese 44"), false, false);
        assert!(matches!(refused, Err(CommandError::TandasNotSaved)));
        assert_eq!(session.milonga().tanda(0).unwrap().library_id(), None);
        drop(state);
    }

    #[test]
    fn a_saved_tanda_removed_unlinks_the_milongas_and_saving_again_links_anew() {
        let dir = tempfile::tempdir().unwrap();
        let (state, mut session, a, _) = setup(&dir);
        save(&state, &mut session, a, "Pugliese 44");
        let id = state.saved_tandas_view().unwrap()[0].id.clone();
        let tanda = state.saved_tanda(&id).unwrap();
        let read = crate::session::read_files([], &TagMapping::default());
        session
            .insert_saved(&tanda, &id, DropTarget::NewTanda, read)
            .unwrap();
        assert_eq!(links(&session.view()), [Some(false), None, Some(false)]);

        state.remove_saved(&mut session, &id).unwrap();
        assert!(names(&state).is_empty());
        assert_eq!(links(&session.view()), [None, None, None]);
        assert!(matches!(
            state.saved_tanda(&id),
            Err(CommandError::NoSavedTanda)
        ));

        // Saved again: a new saved tanda, under a new id.
        save(&state, &mut session, a, "Pugliese 44");
        let again = state.saved_tandas_view().unwrap()[0].id.clone();
        assert_ne!(again, id);
        assert_eq!(links(&session.view()), [Some(false), None, None]);
    }
}
