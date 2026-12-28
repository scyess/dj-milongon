//! Changing the open milonga: the edits the DJ makes in the editor, and
//! undoing and redoing them (`history.rs` keeps the copies, `focus.rs`
//! where each change shows).

use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Focus, Session, SessionError, TrackPos, focus};
use crate::milonga::look::{DisplayLook, LookError};
use crate::milonga::model::{
    EditError, ItemId, MoveTo, PathMove, Tanda, TandaOverrides, TrackField, TrackGap,
    TrackOverrides,
};
use crate::milonga::sizes::TandaSize;

/// A change the DJ makes in the editor. One command applies any of them, so
/// adding a kind of edit means one new variant (the command pattern; in Java,
/// a sealed interface of records).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Edit {
    /// `to.index` is the track's position in the destination tanda once moved.
    MoveTrack {
        from: TrackPos,
        to: TrackPos,
    },
    /// Starts a new tanda with the track: at place `at` (just above the
    /// tanda there, as `DropTarget::NewTandaAt`), or at the end without one,
    /// like dropping a file on "Drop here to start a new tanda". The tanda
    /// it left stays, even if empty.
    MoveTrackToNewTanda {
        from: TrackPos,
        #[serde(default)]
        #[ts(optional = nullable)]
        at: Option<u32>,
    },
    /// An empty tanda at place `index` (the "+" above a tanda), with an
    /// empty cortina slot after it.
    InsertTanda {
        index: u32,
    },
    /// Removes the tracks with these ids and empties the cortina slots with
    /// them (several rows selected, then Delete); tandas stay, even emptied.
    RemoveItems {
        ids: Vec<ItemId>,
    },
    /// "Clear empty tandas": removes the empty tandas that don't have a
    /// cortina on each side (`Milonga::clear_empty_tandas`).
    ClearEmptyTandas,
    /// Moves several rows (tracks, cortinas out of their slots) to one
    /// place, in play order (`Milonga::move_items`).
    MoveItems {
        ids: Vec<ItemId>,
        to: MoveTarget,
    },
    /// Moves a track into a cortina slot, replacing the cortina there. Its
    /// edits are left behind: a cortina shows as tagged.
    MoveTrackToCortina {
        from: TrackPos,
        slot: u32,
    },
    /// Moves a slot's cortina into a tanda (`to.index`: its position there
    /// once moved), leaving the slot empty.
    MoveCortinaToTrack {
        slot: u32,
        to: TrackPos,
    },
    /// Cortina slots stay where they are.
    MoveTanda {
        from: u32,
        to: u32,
    },
    RemoveTrack {
        at: TrackPos,
    },
    RemoveTanda {
        index: u32,
    },
    ClearCortina {
        slot: u32,
    },
    SetTrackOverrides {
        at: TrackPos,
        overrides: TrackOverrides,
    },
    /// One field edited for several tracks at once (several rows
    /// selected): each track, found by id, gets that field of its change;
    /// its other edits stay as they are. One step to undo. Ids no longer
    /// there are left out.
    SetTracksField {
        field: TrackField,
        changes: Vec<TrackChange>,
    },
    /// "Try to find missing files": the rows with each move's missing file
    /// play the file found for it (all of them, or only the row `only`).
    /// One step to undo, however many rows.
    RepairPaths {
        moves: Vec<PathMove>,
        #[serde(default)]
        #[ts(optional = nullable)]
        only: Option<ItemId>,
    },
    SetTandaOverrides {
        index: u32,
        overrides: TandaOverrides,
    },
    /// The milonga's fade time for "Fade cortina" (0.5 to 30 s; outside
    /// that, the nearest).
    SetFadeMs {
        ms: u32,
    },
    /// When a cortina fades by itself, in ms from its start (5 s to 10
    /// minutes; outside that, the nearest), or `None`: never.
    SetCortinaFadeAt {
        #[ts(optional = nullable)]
        ms: Option<u32>,
    },
    /// How many tracks each genre's tandas should have (the whole list;
    /// tidied: see `milonga::sizes::tidy_sizes`).
    SetTandaSizes {
        sizes: Vec<TandaSize>,
    },
    /// The silence after each track of a tanda.
    SetTrackGap {
        gap: TrackGap,
    },
    /// How the display window looks for this milonga.
    SetDisplayLook {
        look: DisplayLook,
    },
    /// A tanda's own look for the display (used while it plays, when it
    /// doesn't use the milonga's).
    SetTandaLook {
        index: u32,
        look: DisplayLook,
    },
    /// Whether a tanda uses the milonga's look ("Use Milonga Display"). Its
    /// own is kept either way; the first time it's used, it starts as a copy
    /// of the milonga's.
    #[serde(rename_all = "camelCase")]
    SetTandaUsesMilongaLook {
        index: u32,
        use_milonga: bool,
    },
    /// A cortina slot's own look for the display, as a tanda's.
    SetCortinaLook {
        slot: u32,
        look: DisplayLook,
    },
    /// Whether a cortina slot uses the milonga's look, as a tanda's.
    #[serde(rename_all = "camelCase")]
    SetCortinaUsesMilongaLook {
        slot: u32,
        use_milonga: bool,
    },
    /// Names a tanda. Blank or `None`: back to "Tanda N" by its place.
    SetTandaName {
        index: u32,
        name: Option<String>,
    },
    /// Renames the milonga (the file keeps its name). Blank or `None` names
    /// it after its file again.
    SetTitle {
        title: Option<String>,
    },
}

/// One track's edit, among several made at once (`Edit::SetTracksField`):
/// only the edited field of `overrides` is used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrackChange {
    pub id: ItemId,
    pub overrides: TrackOverrides,
}

/// Where several rows go (`Edit::MoveItems`), counted as the milonga is
/// before the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum MoveTarget {
    /// Into tanda `tanda`, before its track `index` (past the end: last).
    Tanda { tanda: u32, index: u32 },
    /// Into a new tanda at place `at` (the gap above that tanda), or at the
    /// end without one.
    NewTanda {
        #[serde(default)]
        #[ts(optional = nullable)]
        at: Option<u32>,
    },
}

impl From<MoveTarget> for MoveTo {
    fn from(target: MoveTarget) -> Self {
        match target {
            MoveTarget::Tanda { tanda, index } => MoveTo::Tanda {
                tanda: tanda as usize,
                index: index as usize,
            },
            MoveTarget::NewTanda { at } => MoveTo::NewTanda {
                at: at.map(|at| at as usize),
            },
        }
    }
}

/// Changes of one kind to one thing, close together, are one step in the
/// history (a drag): the display looks', by what they're the look of
/// (the milonga's, tanda `n`'s, cortina slot `n`'s). (In Java, a
/// sealed interface of records, compared by value.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeKey {
    Milonga,
    Tanda(u32),
    Cortina(u32),
}

/// What an edit is called in the Edit menu and the notice ("Undo Move
/// Track"), and the key that merges a drag's changes into one step: the
/// look's (a color picker, the image fade), of the same thing.
impl Edit {
    pub fn action(&self) -> &'static str {
        match self {
            Edit::MoveTrack { .. } => "Move Track",
            Edit::MoveTrackToNewTanda { .. } | Edit::InsertTanda { .. } => "New Tanda",
            Edit::RemoveItems { .. } => "Remove Tracks",
            Edit::ClearEmptyTandas => "Clear Empty Tandas",
            Edit::MoveItems { .. } => "Move Tracks",
            Edit::MoveTrackToCortina { .. } => "Move Track to Cortina",
            Edit::MoveCortinaToTrack { .. } => "Move Cortina to Tanda",
            Edit::MoveTanda { .. } => "Move Tanda",
            Edit::RemoveTrack { .. } => "Remove Track",
            Edit::RemoveTanda { .. } => "Remove Tanda",
            Edit::ClearCortina { .. } => "Remove Cortina",
            Edit::SetTrackOverrides { .. } => "Edit Track",
            Edit::SetTracksField { .. } => "Edit Tracks",
            Edit::RepairPaths { .. } => "Repair Missing Files",
            Edit::SetTandaOverrides { .. } => "Edit Tanda",
            Edit::SetFadeMs { .. } => "Fade Time",
            Edit::SetCortinaFadeAt { .. } => "Cortina Fade",
            Edit::SetTandaSizes { .. } => "Tanda Size",
            Edit::SetTrackGap { .. } => "Gap",
            Edit::SetTitle { .. } => "Rename Milonga",
            Edit::SetTandaName { .. } => "Rename Tanda",
            Edit::SetDisplayLook { .. }
            | Edit::SetTandaLook { .. }
            | Edit::SetCortinaLook { .. } => "Display Look",
            Edit::SetTandaUsesMilongaLook { .. } | Edit::SetCortinaUsesMilongaLook { .. } => {
                "Use Milonga Display"
            }
        }
    }

    pub fn merge_key(&self) -> Option<MergeKey> {
        match *self {
            Edit::SetDisplayLook { .. } => Some(MergeKey::Milonga),
            Edit::SetTandaLook { index, .. } => Some(MergeKey::Tanda(index)),
            Edit::SetCortinaLook { slot, .. } => Some(MergeKey::Cortina(slot)),
            _ => None,
        }
    }
}

impl Session {
    /// Applies an edit. A bad edit (e.g. a position that no longer exists)
    /// changes nothing. Unsaved changes are flagged only if something changed.
    pub fn apply(&mut self, edit: Edit) -> Result<(), SessionError> {
        let before = self.milonga.clone();
        let (action, merge) = (edit.action(), edit.merge_key());
        let recorded = edit.clone();
        let milonga = &mut self.milonga;
        match edit {
            Edit::MoveTrack { from, to } => milonga.move_track(from.get(), to.get())?,
            Edit::MoveTrackToNewTanda { from, at } => {
                milonga.move_track_to_new_tanda(from.get(), at.map(|at| at as usize))?;
            }
            Edit::InsertTanda { index } => {
                milonga.insert_tanda(index as usize, Tanda::default())?
            }
            Edit::RemoveItems { ids } => milonga.remove_items(&ids),
            Edit::ClearEmptyTandas => {
                milonga.clear_empty_tandas();
            }
            Edit::MoveItems { ids, to } => milonga.move_items(&ids, to.into())?,
            Edit::MoveTrackToCortina { from, slot } => {
                milonga.move_track_to_cortina(from.get(), slot as usize)?;
            }
            Edit::MoveCortinaToTrack { slot, to } => {
                milonga.move_cortina_to_track(slot as usize, to.get())?;
            }
            Edit::MoveTanda { from, to } => milonga.move_tanda(from as usize, to as usize)?,
            Edit::RemoveTrack { at } => {
                let (tanda, index) = at.get();
                milonga.remove_track(tanda, index)?;
            }
            Edit::RemoveTanda { index } => {
                milonga.remove_tanda(index as usize)?;
            }
            Edit::ClearCortina { slot } => {
                if !milonga.set_cortina(slot as usize, None) {
                    return Err(EditError::NoSuchSlot(slot as usize).into());
                }
            }
            Edit::SetTrackOverrides { at, overrides } => {
                let (tanda, index) = at.get();
                milonga.set_track_overrides(tanda, index, overrides)?;
            }
            Edit::SetTracksField { field, changes } => {
                for TrackChange { id, overrides } in changes {
                    if let Some(track) = milonga.track_by_id_mut(id) {
                        field.copy(&overrides, &mut track.overrides);
                    }
                }
            }
            Edit::RepairPaths { moves, only } => {
                milonga.repair_paths(&moves, only);
            }
            Edit::SetTandaOverrides { index, overrides } => {
                milonga.set_tanda_overrides(index as usize, overrides)?;
            }
            Edit::SetFadeMs { ms } => milonga.set_fade_ms(ms),
            Edit::SetCortinaFadeAt { ms } => milonga.set_cortina_fade_at_ms(ms),
            Edit::SetTandaSizes { sizes } => milonga.set_tanda_sizes(sizes),
            Edit::SetTrackGap { gap } => milonga.set_track_gap(gap),
            Edit::SetTitle { title } => milonga.set_title(title.as_deref()),
            Edit::SetTandaName { index, name } => {
                let index = index as usize;
                milonga
                    .tanda_mut(index)
                    .ok_or(EditError::NoSuchTanda(index))?
                    .set_name(name.as_deref());
            }
            Edit::SetDisplayLook { look } => {
                let look = checked_look(look, Some(milonga.display()))?;
                milonga.set_display(look);
            }
            Edit::SetTandaLook { index, look } => {
                let index = index as usize;
                let own = milonga
                    .tanda_look_mut(index)
                    .ok_or(EditError::NoSuchTanda(index))?;
                own.look = Some(checked_look(look, own.look.as_ref())?);
            }
            Edit::SetCortinaLook { slot, look } => {
                let slot = slot as usize;
                let own = milonga
                    .cortina_look_mut(slot)
                    .ok_or(EditError::NoSuchSlot(slot))?;
                own.look = Some(checked_look(look, own.look.as_ref())?);
            }
            Edit::SetTandaUsesMilongaLook { index, use_milonga } => {
                let index = index as usize;
                let milonga_look = milonga.display().clone();
                milonga
                    .tanda_look_mut(index)
                    .ok_or(EditError::NoSuchTanda(index))?
                    .use_own(!use_milonga, &milonga_look);
            }
            Edit::SetCortinaUsesMilongaLook { slot, use_milonga } => {
                let slot = slot as usize;
                let milonga_look = milonga.display().clone();
                milonga
                    .cortina_look_mut(slot)
                    .ok_or(EditError::NoSuchSlot(slot))?
                    .use_own(!use_milonga, &milonga_look);
            }
        }
        if self.milonga != before {
            self.dirty = self.differs_from_saved();
            let focus = focus::of_edit(&recorded, &before, &self.milonga);
            self.history
                .record(before, action, focus, merge, Instant::now());
        }
        Ok(())
    }

    /// Takes back the last change: what it was (for the menu and the
    /// notice) and where it shows; None if there's none. Back where it was
    /// last saved, it has no unsaved changes.
    pub fn undo(&mut self) -> Option<(&'static str, Focus)> {
        let done = self.history.undo(&mut self.milonga)?;
        self.dirty = self.differs_from_saved();
        Some(done)
    }

    /// Makes the last undone change again (what, and where it shows); None
    /// if there's none.
    pub fn redo(&mut self) -> Option<(&'static str, Focus)> {
        let done = self.history.redo(&mut self.milonga)?;
        self.dirty = self.differs_from_saved();
        Some(done)
    }

    /// Takes back the change numbered `id`, if it's the last one (the
    /// library's undo of a removal that took rows out of the milonga).
    pub fn undo_if_last(&mut self, id: u64) -> Option<(&'static str, Focus)> {
        if self.history.undo_id() == Some(id) {
            self.undo()
        } else {
            None
        }
    }

    /// Makes the change numbered `id` again, if it's the last one undone.
    pub fn redo_if_last(&mut self, id: u64) -> Option<(&'static str, Focus)> {
        if self.history.redo_id() == Some(id) {
            self.redo()
        } else {
            None
        }
    }

    /// Removes every row with one of `paths`' files (tracks, cortinas), one
    /// step to undo ("Remove Tracks"): those tracks left the library. The
    /// step's number, if any row was removed.
    pub fn remove_files(&mut self, paths: &HashSet<&str>) -> Result<Option<u64>, SessionError> {
        let ids: Vec<ItemId> = (self.milonga.row_paths())
            .filter(|(_, path)| path.is_some_and(|path| paths.contains(path)))
            .map(|(id, _)| id)
            .collect();
        if ids.is_empty() {
            return Ok(None);
        }
        self.apply(Edit::RemoveItems { ids })?;
        Ok(self.history.undo_id())
    }

    /// What Undo and Redo would do now ("Move Track"), for the Edit menu.
    pub fn undo_redo(&self) -> (Option<&'static str>, Option<&'static str>) {
        (self.history.undo_action(), self.history.redo_action())
    }

    /// Whether the milonga isn't as last opened or saved (a recovered one
    /// never was here: always).
    pub(super) fn differs_from_saved(&self) -> bool {
        self.saved.as_ref() != Some(&self.milonga)
    }
}

/// A look for the display, checked; a newly chosen image must be there (one
/// that's missing already, `before`'s, from another machine say, doesn't
/// block changing the rest).
fn checked_look(
    look: DisplayLook,
    before: Option<&DisplayLook>,
) -> Result<DisplayLook, SessionError> {
    let look = look.checked()?;
    if let Some(path) = &look.image
        && Some(&look.image) != before.map(|before| &before.image)
        && !Path::new(path).is_file()
    {
        return Err(LookError::ImageNotFound(path.clone()).into());
    }
    Ok(look)
}
