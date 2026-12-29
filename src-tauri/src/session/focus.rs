//! Where an undone or redone change shows, so the page can take the DJ
//! there (the owner's request, 2026-12-16: the change undone must be on the
//! screen). Worked out when the change is made, from the edit and the
//! milonga before and after it: one place for undo (in the milonga before),
//! one for redo (in the milonga after).

use std::collections::HashSet;

use serde::Serialize;
use ts_rs::TS;

use super::{DropTarget, Edit};
use crate::milonga::model::{ItemId, Milonga};

/// Where a change shows, for the page to go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Focus {
    /// The milonga's name, always on the screen.
    Title,
    /// The Milonga tab's section.
    Milonga { section: Section },
    /// A track, tanda or cortina slot: selected (its tab open), `section`
    /// of its tab in view.
    Item {
        id: ItemId,
        #[ts(optional = nullable)]
        section: Option<Section>,
    },
    /// Where something added was, now undone: scrolled to (the item at
    /// that place, if any); the selection is left as it is.
    Place {
        #[ts(optional = nullable)]
        id: Option<ItemId>,
    },
}

/// A part of a side-panel tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Section {
    /// The milonga's settings (fade time, gap).
    Settings,
    /// The display's look.
    Display,
}

/// Where to go after undoing and after redoing `edit`.
pub fn of_edit(edit: &Edit, before: &Milonga, after: &Milonga) -> (Focus, Focus) {
    let display = |id: Option<ItemId>| {
        id.map_or(
            Focus::Milonga {
                section: Section::Display,
            },
            |id| Focus::Item {
                id,
                section: Some(Section::Display),
            },
        )
    };
    let settings = Focus::Milonga {
        section: Section::Settings,
    };
    let both = |focus: Focus| (focus, focus);
    match *edit {
        Edit::MoveTrack { from, .. }
        | Edit::MoveTrackToNewTanda { from, .. }
        | Edit::MoveTrackToCortina { from, .. }
        | Edit::SetTrackOverrides { at: from, .. } => {
            both(item(track_id(before, from.tanda, from.index)))
        }
        Edit::MoveCortinaToTrack { slot, .. } | Edit::ClearCortina { slot } => {
            both(item(slot_id(before, slot)))
        }
        Edit::MoveTanda { from, .. } => both(item(tanda_id(before, from))),
        Edit::SetTandaOverrides { index, .. } | Edit::SetTandaName { index, .. } => {
            both(item(tanda_id(before, index)))
        }
        Edit::RemoveTrack { at } => {
            let tanda = tanda_id(after, at.tanda);
            (item(track_id(before, at.tanda, at.index)), place(tanda))
        }
        Edit::RemoveTanda { index } => (item(tanda_id(before, index)), place(near(after, index))),
        Edit::InsertTanda { index } => (place(near(before, index)), item(tanda_id(after, index))),
        Edit::RemoveItems { ref ids } => {
            // Undone: the first, in play order, of those it removed back;
            // redone: where it was.
            let first = first_removed(ids, before, after);
            let at = first.and_then(|id| where_is(before, id));
            (item(first), place(at))
        }
        Edit::SetTracksField { ref changes, .. } => {
            // The first of them in play order (the page keeps the others
            // selected, if they still are).
            let ids: Vec<ItemId> = changes.iter().map(|change| change.id).collect();
            both(item(first_row(&ids, before)))
        }
        Edit::RepairPaths { .. } => {
            // The first row repaired, in play order.
            let changed: Vec<ItemId> = before
                .row_paths()
                .zip(after.row_paths())
                .filter(|(was, now)| was != now)
                .map(|((id, _), _)| id)
                .collect();
            both(item(first_row(&changed, before)))
        }
        Edit::MoveItems { ref ids, .. } => {
            // The first of them, in play order, where it was or went.
            both(item(first_row(ids, before)))
        }
        Edit::ClearEmptyTandas => {
            // Undone: the first tanda that went, back; redone: its place.
            let gone = before
                .tandas()
                .enumerate()
                .find(|(_, tanda)| !after.tandas().any(|t| t.id == tanda.id));
            let index = gone.map_or(0, |(index, _)| u32::try_from(index).unwrap_or(u32::MAX));
            (
                item(gone.map(|(_, tanda)| tanda.id)),
                place(near(after, index)),
            )
        }
        Edit::SetFadeMs { .. }
        | Edit::SetCortinaFadeAt { .. }
        | Edit::SetTandaSizes { .. }
        | Edit::SetTrackGap { .. } => both(settings),
        Edit::SetTitle { .. } => both(Focus::Title),
        Edit::SetDisplayLook { .. } => both(display(None)),
        Edit::SetTandaLook { index, .. } | Edit::SetTandaUsesMilongaLook { index, .. } => {
            both(display(tanda_id(before, index)))
        }
        Edit::SetCortinaLook { slot, .. } | Edit::SetCortinaUsesMilongaLook { slot, .. } => {
            both(display(slot_id(before, slot)))
        }
    }
}

/// Where to go after undoing and after redoing a drop of files at `target`.
pub fn of_drop(target: DropTarget, before: &Milonga, after: &Milonga) -> (Focus, Focus) {
    match target {
        DropTarget::NewTanda => {
            let last = u32::try_from(after.tandas().count().saturating_sub(1)).unwrap_or(u32::MAX);
            (place(near(before, last)), item(tanda_id(after, last)))
        }
        DropTarget::NewTandaAt { index } => {
            (place(near(before, index)), item(tanda_id(after, index)))
        }
        DropTarget::Tanda { index } => {
            // The first of the tracks added, after those it had.
            let had = before.tanda(index as usize).map_or(0, |t| t.tracks.len());
            let first = track_id(after, index, u32::try_from(had).unwrap_or(u32::MAX));
            (place(tanda_id(before, index)), item(first))
        }
        DropTarget::TandaAt { index, at } => {
            // The first of the tracks added, where they went.
            let had = before.tanda(index as usize).map_or(0, |t| t.tracks.len());
            let first = track_id(after, index, at.min(u32::try_from(had).unwrap_or(u32::MAX)));
            (place(tanda_id(before, index)), item(first))
        }
        DropTarget::Cortina { slot } => {
            let focus = item(slot_id(after, slot));
            (focus, focus)
        }
    }
}

/// The item, selected; nothing (nowhere to go) if it isn't there.
fn item(id: Option<ItemId>) -> Focus {
    id.map_or(Focus::Place { id: None }, |id| Focus::Item {
        id,
        section: None,
    })
}

fn place(id: Option<ItemId>) -> Focus {
    Focus::Place { id }
}

fn tanda_id(milonga: &Milonga, index: u32) -> Option<ItemId> {
    milonga.tanda(index as usize).ok().map(|tanda| tanda.id)
}

fn track_id(milonga: &Milonga, tanda: u32, index: u32) -> Option<ItemId> {
    milonga
        .track(tanda as usize, index as usize)
        .ok()
        .map(|track| track.id)
}

fn slot_id(milonga: &Milonga, slot: u32) -> Option<ItemId> {
    milonga.cortinas().nth(slot as usize).map(|slot| slot.id)
}

/// The first row, in play order, that `ids` removed: a track gone from
/// `after`, or a slot filled before and empty after (not one already empty,
/// nor an id it didn't have).
fn first_removed(ids: &[ItemId], before: &Milonga, after: &Milonga) -> Option<ItemId> {
    let filled = |milonga: &Milonga, id: ItemId| {
        milonga
            .cortinas()
            .any(|slot| slot.id == id && slot.path.is_some())
    };
    let has_track = |milonga: &Milonga, id: ItemId| {
        milonga
            .tandas()
            .any(|tanda| tanda.tracks.iter().any(|track| track.id == id))
    };
    let removed = |id: ItemId| {
        ids.contains(&id)
            && ((has_track(before, id) && !has_track(after, id))
                || (filled(before, id) && !filled(after, id)))
    };
    before.row_ids().find(|&id| removed(id))
}

/// The first of `ids`, in play order, that's a row: a track, or a filled
/// cortina slot.
fn first_row(ids: &[ItemId], milonga: &Milonga) -> Option<ItemId> {
    // Rows are tracks and slots: those that aren't empty slots.
    let empty: HashSet<ItemId> = milonga
        .cortinas()
        .filter(|slot| slot.path.is_none())
        .map(|slot| slot.id)
        .collect();
    milonga
        .row_ids()
        .find(|id| ids.contains(id) && !empty.contains(id))
}

/// The item a removed track or emptied slot was in or is: its tanda, or the
/// slot itself.
fn where_is(milonga: &Milonga, id: ItemId) -> Option<ItemId> {
    if milonga.cortinas().any(|slot| slot.id == id) {
        return Some(id);
    }
    milonga
        .tandas()
        .find(|tanda| tanda.tracks.iter().any(|track| track.id == id))
        .map(|tanda| tanda.id)
}

/// The tanda at `index`, or the last one before it: where a tanda that was
/// there is gone from.
fn near(milonga: &Milonga, index: u32) -> Option<ItemId> {
    let count = milonga.tandas().count();
    let index = (index as usize).min(count.checked_sub(1)?);
    milonga.tandas().nth(index).map(|tanda| tanda.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};
    use crate::session::TrackPos;

    /// Two tandas, of tracks "a", "b" and "c".
    fn milonga() -> Milonga {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("a"), TrackRef::new("b")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("c")]));
        milonga
    }

    fn id_of(milonga: &Milonga, tanda: usize) -> ItemId {
        milonga.tanda(tanda).unwrap().id
    }

    #[test]
    fn a_track_or_tanda_changed_or_moved_is_gone_to_either_way() {
        let before = milonga();
        let b = before.track(0, 1).unwrap().id;
        let mut after = before.clone();
        after.move_track((0, 1), (1, 0)).unwrap();
        let edit = Edit::MoveTrack {
            from: TrackPos { tanda: 0, index: 1 },
            to: TrackPos { tanda: 1, index: 0 },
        };
        assert_eq!(
            of_edit(&edit, &before, &after),
            (item(Some(b)), item(Some(b)))
        );

        let edit = Edit::SetTandaName {
            index: 1,
            name: None,
        };
        let tanda = item(Some(id_of(&before, 1)));
        assert_eq!(of_edit(&edit, &before, &before), (tanda, tanda));
    }

    #[test]
    fn a_removal_undone_shows_what_came_back_and_redone_where_it_was() {
        let before = milonga();
        let mut after = before.clone();
        after.remove_tanda(1).unwrap();
        let (undo, redo) = of_edit(&Edit::RemoveTanda { index: 1 }, &before, &after);
        assert_eq!(undo, item(Some(id_of(&before, 1))));
        assert_eq!(redo, place(Some(id_of(&after, 0))), "the tanda before it");

        let mut after = before.clone();
        after.remove_track(0, 0).unwrap();
        let at = TrackPos { tanda: 0, index: 0 };
        let (undo, redo) = of_edit(&Edit::RemoveTrack { at }, &before, &after);
        assert_eq!(undo, item(Some(before.track(0, 0).unwrap().id)));
        assert_eq!(redo, place(Some(id_of(&before, 0))), "its tanda");
    }

    #[test]
    fn an_addition_redone_is_selected_and_undone_shows_its_place() {
        let before = milonga();
        let mut after = before.clone();
        after.insert_tanda(1, Tanda::default()).unwrap();
        let (undo, redo) = of_edit(&Edit::InsertTanda { index: 1 }, &before, &after);
        assert_eq!(
            undo,
            place(Some(id_of(&before, 1))),
            "the tanda it went above"
        );
        assert_eq!(redo, item(Some(id_of(&after, 1))));

        let mut after = before.clone();
        after.push_tanda(Tanda::new(vec![TrackRef::new("d")]));
        let (undo, redo) = of_drop(DropTarget::NewTanda, &before, &after);
        assert_eq!(undo, place(Some(id_of(&before, 1))), "the last before it");
        assert_eq!(redo, item(Some(id_of(&after, 2))));

        let mut after = before.clone();
        after.tanda_mut(0).unwrap().tracks.push(TrackRef::new("d"));
        let (undo, redo) = of_drop(DropTarget::Tanda { index: 0 }, &before, &after);
        assert_eq!(undo, place(Some(id_of(&before, 0))));
        assert_eq!(
            redo,
            item(Some(after.track(0, 2).unwrap().id)),
            "the first added"
        );

        // Into an empty milonga: nowhere to scroll to when undone.
        let empty = Milonga::default();
        let mut after = empty.clone();
        after.push_tanda(Tanda::new(vec![TrackRef::new("d")]));
        assert_eq!(of_drop(DropTarget::NewTanda, &empty, &after).0, place(None));
    }

    #[test]
    fn an_item_moved_between_a_tanda_and_a_slot_keeps_its_id_either_way() {
        let before = milonga();
        let b = before.track(0, 1).unwrap().id;
        let mut after = before.clone();
        after.move_track_to_cortina((0, 1), 0).unwrap();
        let from = TrackPos { tanda: 0, index: 1 };
        let edit = Edit::MoveTrackToCortina { from, slot: 0 };
        assert_eq!(
            of_edit(&edit, &before, &after),
            (item(Some(b)), item(Some(b)))
        );

        let back = after.clone();
        let mut again = after.clone();
        let to = TrackPos { tanda: 1, index: 0 };
        again.move_cortina_to_track(0, (1, 0)).unwrap();
        let edit = Edit::MoveCortinaToTrack { slot: 0, to };
        assert_eq!(
            of_edit(&edit, &back, &again),
            (item(Some(b)), item(Some(b)))
        );
    }

    #[test]
    fn a_drop_on_a_slot_or_above_a_tanda_is_gone_to() {
        let before = milonga();
        let mut after = before.clone();
        after.set_cortina(0, Some("k".into()));
        let slot = item(before.cortinas().next().map(|slot| slot.id));
        assert_eq!(
            of_drop(DropTarget::Cortina { slot: 0 }, &before, &after),
            (slot, slot)
        );

        let mut after = before.clone();
        after
            .insert_tanda(0, Tanda::new(vec![TrackRef::new("d")]))
            .unwrap();
        let (undo, redo) = of_drop(DropTarget::NewTandaAt { index: 0 }, &before, &after);
        assert_eq!(undo, place(Some(id_of(&before, 0))));
        assert_eq!(redo, item(Some(id_of(&after, 0))));
    }

    #[test]
    fn rows_removed_or_tandas_cleared_come_back_selected_when_undone() {
        let before = milonga();
        let b = before.track(0, 1).unwrap().id;
        let c = before.track(1, 0).unwrap().id;
        let mut after = before.clone();
        after.remove_items(&[b, c]);
        let (undo, redo) = of_edit(&Edit::RemoveItems { ids: vec![b, c] }, &before, &after);
        assert_eq!(undo, item(Some(b)));
        // An empty slot or a tanda first, a later track in play order: the
        // first row it really removed.
        let empty = before.cortinas().next().unwrap().id;
        let tanda = id_of(&before, 1);
        let ids = vec![empty, tanda, c, b];
        let (undo, _) = of_edit(&Edit::RemoveItems { ids }, &before, &after);
        assert_eq!(undo, item(Some(b)));
        assert_eq!(redo, place(Some(id_of(&before, 0))), "its tanda");

        let mut before = after.clone();
        before.insert_tanda(0, Tanda::default()).unwrap();
        let mut after = before.clone();
        after.clear_empty_tandas();
        let (undo, redo) = of_edit(&Edit::ClearEmptyTandas, &before, &after);
        assert_eq!(undo, item(Some(id_of(&before, 0))));
        assert_eq!(redo, place(Some(id_of(&after, 0))));
    }

    #[test]
    fn rows_moved_together_are_gone_to_by_the_first_even_a_cortina() {
        let mut before = milonga();
        before.set_cortina(0, Some("k".into()));
        let k = before.cortinas().next().unwrap().id;
        let c = before.track(1, 0).unwrap().id;
        let mut after = before.clone();
        let to = crate::milonga::model::MoveTo::Tanda { tanda: 0, index: 0 };
        after.move_items(&[c, k], to).unwrap();
        let edit = Edit::MoveItems {
            ids: vec![c, k],
            to: crate::session::MoveTarget::Tanda { tanda: 0, index: 0 },
        };
        // The cortina first in play order: its slot when undone, the track
        // it became (the same id) when redone.
        assert_eq!(
            of_edit(&edit, &before, &after),
            (item(Some(k)), item(Some(k)))
        );
        assert_eq!(after.track(0, 0).unwrap().id, k);
    }

    #[test]
    fn settings_looks_and_the_name_show_where_they_are_edited() {
        let before = milonga();
        let settings = Focus::Milonga {
            section: Section::Settings,
        };
        let focus = |edit: Edit| of_edit(&edit, &before, &before).0;
        assert_eq!(focus(Edit::SetFadeMs { ms: 4000 }), settings);
        assert_eq!(focus(Edit::SetCortinaFadeAt { ms: None }), settings);
        assert_eq!(focus(Edit::SetTandaSizes { sizes: Vec::new() }), settings);
        assert_eq!(focus(Edit::SetTitle { title: None }), Focus::Title);
        let look = before.display().clone();
        assert_eq!(
            focus(Edit::SetDisplayLook { look: look.clone() }),
            Focus::Milonga {
                section: Section::Display
            }
        );
        assert_eq!(
            focus(Edit::SetTandaLook { index: 1, look }),
            Focus::Item {
                id: id_of(&before, 1),
                section: Some(Section::Display)
            }
        );
        // A slot that isn't there: nothing to select.
        assert_eq!(focus(Edit::ClearCortina { slot: 9 }), place(None));
    }
}
