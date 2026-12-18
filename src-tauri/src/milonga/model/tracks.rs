//! Removing and moving tracks (and cortinas into and out of their slots).
//! More of [`Milonga`]'s methods, in their own file, as `layout.rs` is;
//! tested with the rest, in `model`'s tests.

use std::collections::HashSet;

use super::{EditError, Item, ItemId, Milonga, Tanda, TrackOverrides, TrackRef};

impl Milonga {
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
        let id = source.id;
        source.id = ItemId::default();
        let tracks = &mut self
            .tanda_mut(tanda)
            .ok_or(EditError::NoSuchTanda(tanda))?
            .tracks;
        let at = index.min(tracks.len());
        tracks.insert(
            at,
            TrackRef {
                path,
                overrides: TrackOverrides::default(),
                id,
            },
        );
        Ok(())
    }
}
