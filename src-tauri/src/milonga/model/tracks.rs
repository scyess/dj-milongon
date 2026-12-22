//! Removing and moving tracks (and cortinas into and out of their slots).
//! More of [`Milonga`]'s methods, in their own file, as `layout.rs` is;
//! tested with the rest, in `model`'s tests.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{EditError, Item, ItemId, Milonga, Tanda, TrackOverrides, TrackRef};

/// A missing file found elsewhere ("Try to find missing files"): the rows
/// with the file at `from` now play the one at `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PathMove {
    pub from: String,
    pub to: String,
}

impl Milonga {
    /// Every row's id and file, in play order: the tracks, and the cortina
    /// slots (an empty one's file is `None`).
    pub fn row_paths(&self) -> impl Iterator<Item = (ItemId, Option<&str>)> {
        self.items.iter().flat_map(|item| {
            // A tanda's rows or a slot's one, as one type: an Option is
            // iterable (none or one), so no boxing is needed.
            let (tracks, slot) = match item {
                Item::Tanda(tanda) => (Some(tanda.tracks.iter()), None),
                Item::Cortina(slot) => (None, Some((slot.id, slot.path.as_deref()))),
            };
            (tracks.into_iter().flatten())
                .map(|track| (track.id, Some(track.path.as_str())))
                .chain(slot)
        })
    }

    /// Points each row whose file is a move's `from` at its `to`: every
    /// such row, or only the row `only`. Their edits stay. How many of the
    /// moves were used (files repaired, however many rows each).
    pub fn repair_paths(&mut self, moves: &[PathMove], only: Option<ItemId>) -> usize {
        let to: HashMap<&str, &str> = (moves.iter())
            .map(|m| (m.from.as_str(), m.to.as_str()))
            .collect();
        let mut used: HashSet<&str> = HashSet::new();
        let mut repair = |id: ItemId, path: &mut String| {
            if only.is_none_or(|only| only == id)
                && let Some((&from, &new)) = to.get_key_value(path.as_str())
            {
                used.insert(from);
                new.clone_into(path);
            }
        };
        for item in &mut self.items {
            match item {
                Item::Tanda(tanda) => {
                    for track in &mut tanda.tracks {
                        repair(track.id, &mut track.path);
                    }
                }
                Item::Cortina(slot) => {
                    if let Some(path) = &mut slot.path {
                        repair(slot.id, path);
                    }
                }
            }
        }
        used.len()
    }

    /// Removes the tracks with these ids, and empties the cortina slots with
    /// them (several rows selected, then Delete). Tandas stay, even emptied
    /// (the owner's rule, 2026-12-17: "Clear empty tandas" removes them). Ids
    /// it doesn't have, and tandas', are left out.
    pub fn remove_items(&mut self, ids: &[ItemId]) {
        // A set: each lookup at once (like a Java HashSet, not List.contains).
        let ids: HashSet<ItemId> = ids.iter().copied().collect();
        for item in &mut self.items {
            match item {
                Item::Tanda(tanda) => tanda.tracks.retain(|track| !ids.contains(&track.id)),
                Item::Cortina(slot) => {
                    if ids.contains(&slot.id) {
                        slot.path = None;
                    }
                }
            }
        }
    }

    /// Removes a track. Its tanda stays, even if now empty: deleting a tanda
    /// is a separate, deliberate action.
    pub fn remove_track(&mut self, tanda: usize, index: usize) -> Result<TrackRef, EditError> {
        self.track(tanda, index)?;
        let tracks = &mut self
            .tanda_mut(tanda)
            .ok_or(EditError::NoSuchTanda(tanda))?
            .tracks;
        Ok(tracks.remove(index))
    }

    /// Moves a track, within a tanda or to another one. `to_index` is the
    /// track's position in the destination once it's there; past the end
    /// means last.
    pub fn move_track(
        &mut self,
        (from_tanda, from_index): (usize, usize),
        (to_tanda, to_index): (usize, usize),
    ) -> Result<(), EditError> {
        // Check both ends before changing anything, so a bad edit changes nothing.
        self.track(from_tanda, from_index)?;
        self.tanda(to_tanda)?;
        let track = self.remove_track(from_tanda, from_index)?;
        let tracks = &mut self
            .tanda_mut(to_tanda)
            .ok_or(EditError::NoSuchTanda(to_tanda))?
            .tracks;
        tracks.insert(to_index.min(tracks.len()), track);
        Ok(())
    }

    /// Moves a track into a new tanda: at place `at` (as
    /// [`Milonga::insert_tanda`]), or at the end (`None`, with a new cortina
    /// slot before it, as for any new tanda). The tanda it left stays, even
    /// if now empty.
    pub fn move_track_to_new_tanda(
        &mut self,
        (tanda, index): (usize, usize),
        at: Option<usize>,
    ) -> Result<(), EditError> {
        // Check both ends before changing anything.
        self.track(tanda, index)?;
        let count = self.tandas().count();
        let at = at.unwrap_or(count);
        if at > count {
            return Err(EditError::NoSuchTanda(at));
        }
        let track = self.remove_track(tanda, index)?;
        self.insert_tanda(at, Tanda::new(vec![track]))
    }

    /// Moves a track into cortina slot `slot`, replacing the cortina there
    /// (owner's rules, 2026-12-15). Its overrides are left behind (a cortina
    /// shows as tagged; the page says which, from its view before). The
    /// slot takes the track's id, so playback and the page's selection
    /// follow it.
    pub fn move_track_to_cortina(
        &mut self,
        (tanda, index): (usize, usize),
        slot: usize,
    ) -> Result<(), EditError> {
        // Check both ends before changing anything.
        self.track(tanda, index)?;
        self.slot_mut(slot).ok_or(EditError::NoSuchSlot(slot))?;
        let track = self.remove_track(tanda, index)?;
        let target = self.slot_mut(slot).ok_or(EditError::NoSuchSlot(slot))?;
        target.path = Some(track.path);
        target.id = track.id;
        Ok(())
    }

    /// Moves cortina slot `slot`'s cortina into a tanda, at `index` once
    /// there (past the end: last). The slot is left empty, with a new id:
    /// the cortina's goes with it, for playback and the selection.
    pub fn move_cortina_to_track(
        &mut self,
        slot: usize,
        (tanda, index): (usize, usize),
    ) -> Result<(), EditError> {
        self.tanda(tanda)?;
        let source = self.slot_mut(slot).ok_or(EditError::NoSuchSlot(slot))?;
        let path = source.path.take().ok_or(EditError::EmptySlot(slot))?;
        // The slot gets a new id; the cortina keeps its own.
        let id = source.id;
        source.id = ItemId::default();
        let tracks = &mut self
            .tanda_mut(tanda)
            .ok_or(EditError::NoSuchTanda(tanda))?
            .tracks;
        let at = index.min(tracks.len());
        tracks.insert(at, TrackRef::from_cortina(path, id));
        Ok(())
    }

    /// The track with `id`, wherever it is.
    pub fn track_by_id_mut(&mut self, id: ItemId) -> Option<&mut TrackRef> {
        self.items.iter_mut().find_map(|item| match item {
            Item::Tanda(tanda) => tanda.tracks.iter_mut().find(|track| track.id == id),
            Item::Cortina(_) => None,
        })
    }

    /// Moves several rows (tracks, and cortinas out of their slots) to one
    /// place, in play order (several rows dragged: milestone 10, item 2).
    /// `to` is counted as the milonga is before the move. A cortina leaves
    /// its slot empty (with a new id; its own goes with it, as when one is
    /// dragged alone). Tandas stay, even emptied. Ids it doesn't have, or
    /// empty slots, are left out.
    pub fn move_items(&mut self, ids: &[ItemId], to: MoveTo) -> Result<(), EditError> {
        let count = self.tandas().count();
        let ids: HashSet<ItemId> = ids.iter().copied().collect();
        // Checked first (a bad target changes nothing); in a tanda, where it
        // lands once the moved tracks before it there are gone.
        let to = match to {
            MoveTo::NewTanda { at: Some(at) } if at > count => {
                return Err(EditError::NoSuchTanda(at));
            }
            MoveTo::Tanda { tanda, index } => {
                let tracks = &self.tanda(tanda)?.tracks;
                let moved_before = tracks
                    .iter()
                    .take(index)
                    .filter(|track| ids.contains(&track.id))
                    .count();
                MoveTo::Tanda {
                    tanda,
                    index: index.min(tracks.len()) - moved_before,
                }
            }
            new => new,
        };
        let mut moved = Vec::new();
        for item in &mut self.items {
            match item {
                Item::Tanda(tanda) => {
                    let (going, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut tanda.tracks)
                        .into_iter()
                        .partition(|track| ids.contains(&track.id));
                    tanda.tracks = staying;
                    moved.extend(going);
                }
                Item::Cortina(slot) if ids.contains(&slot.id) => {
                    if let Some(path) = slot.path.take() {
                        // The slot gets a new id; the cortina keeps its own.
                        let id = slot.id;
                        slot.id = ItemId::default();
                        moved.push(TrackRef::from_cortina(path, id));
                    }
                }
                Item::Cortina(_) => {}
            }
        }
        if moved.is_empty() {
            return Ok(());
        }
        match to {
            MoveTo::Tanda { tanda, index } => {
                let tracks = &mut self
                    .tanda_mut(tanda)
                    .ok_or(EditError::NoSuchTanda(tanda))?
                    .tracks;
                let index = index.min(tracks.len());
                tracks.splice(index..index, moved);
                Ok(())
            }
            MoveTo::NewTanda { at } => self.insert_tanda(at.unwrap_or(count), Tanda::new(moved)),
        }
    }
}

impl TrackRef {
    /// A cortina moved into a tanda: a track of its file, with no edits (a
    /// cortina shows as tagged), keeping its id (playback and the
    /// selection follow it).
    fn from_cortina(path: String, id: ItemId) -> Self {
        Self {
            path,
            overrides: TrackOverrides::default(),
            id,
        }
    }
}

/// Where several rows go ([`Milonga::move_items`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTo {
    /// Into tanda `tanda`, before its track `index` (past the end: last).
    Tanda { tanda: usize, index: usize },
    /// Into a new tanda at place `at` (with an empty slot after it), or at
    /// the end.
    NewTanda { at: Option<usize> },
}
