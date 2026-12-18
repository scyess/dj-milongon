//! The milonga's play order, and what comes after the playing item. Pure
//! functions, so the rules can be tested without audio.
//!
//! Playback is continuous: each tanda's tracks, then the cortina after it,
//! then the next tanda. Empty cortina slots are skipped.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::milonga::model::{Item, ItemId, Milonga, TrackGap};

/// Where an item is in the milonga, as the UI counts: tanda and track
/// number, or cortina slot, all from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PlayPos {
    Track { tanda: u32, index: u32 },
    Cortina { slot: u32 },
}

/// Something to play: a track, or a filled cortina slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: ItemId,
    pub path: String,
    pub at: PlayPos,
}

impl PlayPos {
    pub fn is_cortina(self) -> bool {
        matches!(self, PlayPos::Cortina { .. })
    }
}

impl Entry {
    pub fn is_cortina(&self) -> bool {
        self.at.is_cortina()
    }
}

/// Everything playable, in play order: each item's id, file and place,
/// borrowed (nothing copied). The one walk both [`play_order`] and
/// [`place_of`] use, so they can't disagree. (In Java terms, a method
/// returning a `Stream` both callers consume.)
fn playable(milonga: &Milonga) -> impl Iterator<Item = (ItemId, &str, PlayPos)> + '_ {
    let (mut tanda, mut slot) = (0u32, 0u32);
    milonga.items().iter().flat_map(
        move |item| -> Box<dyn Iterator<Item = (ItemId, &str, PlayPos)> + '_> {
            match item {
                Item::Tanda(t) => {
                    let here = tanda;
                    tanda += 1;
                    Box::new((0u32..).zip(&t.tracks).map(move |(index, track)| {
                        let at = PlayPos::Track { tanda: here, index };
                        (track.id, track.path.as_str(), at)
                    }))
                }
                Item::Cortina(cortina) => {
                    let here = slot;
                    slot += 1;
                    let at = PlayPos::Cortina { slot: here };
                    Box::new(
                        cortina
                            .path
                            .as_deref()
                            .map(|path| (cortina.id, path, at))
                            .into_iter(),
                    )
                }
            }
        },
    )
}

/// Everything playable, in play order.
pub fn play_order(milonga: &Milonga) -> Vec<Entry> {
    playable(milonga)
        .map(|(id, path, at)| Entry {
            id,
            path: path.to_owned(),
            at,
        })
        .collect()
}

/// Where the item with `id` is in the play order now (a track, or a filled
/// cortina slot), if it's there. Copies nothing: the playback view asks on
/// every update while playing.
pub fn place_of(milonga: &Milonga, id: ItemId) -> Option<PlayPos> {
    playable(milonga)
        .find(|(other, ..)| *other == id)
        .map(|(.., at)| at)
}

/// `entry` as it is in `order` now (an item dragged between a tanda and a
/// cortina slot keeps its id but changes kind and place), or as it was if
/// it's no longer there. Its file stays the one it started with.
pub fn as_it_is_now(order: &[Entry], entry: &Entry) -> Entry {
    match order.iter().find(|e| e.id == entry.id) {
        Some(now) => Entry {
            at: now.at,
            ..entry.clone()
        },
        None => entry.clone(),
    }
}

/// The playing (or last played) item, and what came after it in the play
/// order when last seen. If it's removed from the milonga, playback
/// continues with the first of those still there: after a removed track,
/// the next one; after a removed tanda, what followed the tanda (not what
/// now sits at the old position, which may be the middle of the next
/// tanda). Later reorders don't change that choice (the owner's call: the
/// playing tanda is removed only in rare cases).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    id: ItemId,
    /// The ids after it in the play order, as last seen.
    following: Vec<ItemId>,
}

impl Cursor {
    pub fn new(order: &[Entry], at: usize) -> Option<Self> {
        let entry = order.get(at)?;
        let mut cursor = Self {
            id: entry.id,
            following: Vec::new(),
        };
        cursor.remember(order, at);
        Some(cursor)
    }

    /// On the item `id`, wherever it is in `order`; `None` if it isn't.
    pub fn on(order: &[Entry], id: ItemId) -> Option<Self> {
        let at = order.iter().position(|entry| entry.id == id)?;
        Self::new(order, at)
    }

    /// The cursor moved on to `id` (the item that started next): where
    /// `order` has it, or, if it was removed meanwhile, remembering what came
    /// after it (from `previous`, the cursor on the item before; there always
    /// is one, since playing starts with `new`).
    pub fn advance(previous: Option<&Cursor>, order: &[Entry], id: ItemId) -> Self {
        Self::on(order, id).unwrap_or_else(|| {
            let Some(previous) = previous else {
                return Self {
                    id,
                    following: Vec::new(),
                };
            };
            // Its place among what followed the item before (if gone from
            // that list too, everything there still came after it).
            let after = previous
                .following
                .iter()
                .position(|other| *other == id)
                .map_or(0, |at| at + 1);
            Self {
                id,
                following: previous.following[after..].to_vec(),
            }
        })
    }

    fn remember(&mut self, order: &[Entry], at: usize) {
        self.following = order[at + 1..].iter().map(|entry| entry.id).collect();
    }

    /// Where the item is now, or `None` if it was removed. Updates what's
    /// remembered of the order.
    pub fn locate(&mut self, order: &[Entry]) -> Option<usize> {
        let found = order.iter().position(|entry| entry.id == self.id);
        if let Some(index) = found {
            self.remember(order, index);
        }
        found
    }

    /// The position of what plays after this item: the next one, or, if this
    /// one was removed, the first of those that followed it still there (the
    /// end, if none is).
    pub fn next_index(&mut self, order: &[Entry]) -> usize {
        match self.locate(order) {
            Some(index) => index + 1,
            None => self
                .following
                .iter()
                .find_map(|id| order.iter().position(|entry| entry.id == *id))
                .unwrap_or(order.len()),
        }
    }
}

/// The entry at a position in the milonga.
pub fn find(order: &[Entry], at: PlayPos) -> Option<usize> {
    order.iter().position(|entry| entry.at == at)
}

/// The silence to put after an item, by the milonga's setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    None,
    Fixed(Duration),
    /// At least this much, counting the silence already in the files.
    AtLeast(Duration),
}

/// The silence after `before`, by the milonga's setting: after every track
/// of a tanda, whatever follows (the next track, a cortina, the next
/// tanda), and never after a cortina (the owner's rule, 2026-12-14). A
/// track removed while it plays is still a track: it gets one too.
pub fn gap_after(before: &Entry, setting: TrackGap) -> Gap {
    if before.is_cortina() {
        return Gap::None;
    }
    match setting {
        TrackGap::None => Gap::None,
        TrackGap::Fixed { ms } => Gap::Fixed(Duration::from_millis(ms.into())),
        TrackGap::Minimum { ms } => Gap::AtLeast(Duration::from_millis(ms.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};

    /// Tandas of tracks named by path; cortina slots filled as given ("" = empty).
    fn milonga(tandas: &[&[&str]], cortinas: &[&str]) -> Milonga {
        let mut milonga = Milonga::default();
        for tracks in tandas {
            milonga.push_tanda(Tanda::new(
                tracks.iter().map(|p| TrackRef::new(*p)).collect(),
            ));
        }
        for (slot, path) in cortinas.iter().enumerate() {
            milonga.set_cortina(slot, Some((*path).to_owned()).filter(|p| !p.is_empty()));
        }
        milonga
    }

    fn paths(order: &[Entry]) -> Vec<&str> {
        order.iter().map(|e| e.path.as_str()).collect()
    }

    #[test]
    fn an_items_place_is_found_as_in_the_play_order() {
        // An empty tanda counts too.
        let m = milonga(&[&["a1", "a2"], &[], &["b1"], &["c1"]], &["k", "", ""]);
        let order = play_order(&m);
        for entry in &order {
            assert_eq!(place_of(&m, entry.id), Some(entry.at));
        }
        assert_eq!(order.len(), 5);
        let empty = m.cortinas().nth(1).unwrap().id;
        assert_eq!(place_of(&m, empty), None, "an empty slot isn't played");
        assert_eq!(place_of(&m, ItemId::default()), None);
    }
    #[test]
    fn plays_tandas_and_their_cortinas_in_order_skipping_empty_slots() {
        let m = milonga(&[&["a1", "a2"], &["b1"], &["c1"]], &["", "cortina"]);
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a1", "a2", "b1", "cortina", "c1"]);
        assert_eq!(order[1].at, PlayPos::Track { tanda: 0, index: 1 });
        assert_eq!(order[3].at, PlayPos::Cortina { slot: 1 });
        assert_eq!(order[4].at, PlayPos::Track { tanda: 2, index: 0 });
    }

    #[test]
    fn the_next_item_follows_the_playing_one_through_edits() {
        let mut m = milonga(&[&["a1", "a2"], &["b1"]], &["cortina"]);
        let order = play_order(&m);
        let mut cursor = Cursor::new(&order, 0).unwrap(); // a1 is playing

        // The DJ moves a1 to the end of the first tanda: a2 is now before it.
        m.move_track((0, 0), (0, 1)).unwrap();
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a2", "a1", "cortina", "b1"]);
        assert_eq!(order[cursor.next_index(&order)].path, "cortina");
    }

    #[test]
    fn playback_follows_a_track_moved_into_a_cortina_slot_and_back() {
        let mut m = milonga(&[&["a1", "a2"], &["b1", "b2"]], &[""]);
        let mut cursor = Cursor::new(&play_order(&m), 0).unwrap(); // a1 is playing
        // a1 becomes the cortina: what follows it is the next tanda.
        m.move_track_to_cortina((0, 0), 0).unwrap();
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a2", "a1", "b1", "b2"]);
        assert_eq!(
            order[cursor.locate(&order).unwrap()].at,
            PlayPos::Cortina { slot: 0 }
        );
        assert_eq!(order[cursor.next_index(&order)].path, "b1");
        // And back, into the second tanda's middle.
        m.move_cortina_to_track(0, (1, 1)).unwrap();
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a2", "b1", "a1", "b2"]);
        assert_eq!(order[cursor.next_index(&order)].path, "b2");
    }

    #[test]
    fn if_the_playing_item_is_removed_the_one_in_its_place_is_next() {
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        let mut cursor = Cursor::new(&play_order(&m), 1).unwrap(); // a2 is playing
        m.remove_track(0, 1).unwrap();
        let order = play_order(&m);
        assert_eq!(order[cursor.next_index(&order)].path, "a3");
    }

    #[test]
    fn if_the_playing_tanda_is_removed_what_followed_it_is_next() {
        // The owner's report: a tanda's 2nd (or 4th) track playing, the
        // tanda removed: the next tanda must start at its first track.
        for playing in [1, 3] {
            let mut m = milonga(
                &[&["a1", "a2", "a3", "a4"], &["b1", "b2", "b3", "b4"]],
                &[""],
            );
            let mut cursor = Cursor::new(&play_order(&m), playing).unwrap();
            m.remove_tanda(0).unwrap();
            let order = play_order(&m);
            assert_eq!(
                order[cursor.next_index(&order)].path,
                "b1",
                "playing {playing}"
            );
        }

        // A middle tanda: what followed it, its cortina included if it stays.
        let mut m = milonga(&[&["a1"], &["b1", "b2", "b3"], &["c1"]], &["", "after b"]);
        let mut cursor = Cursor::new(&play_order(&m), 3).unwrap(); // b2
        m.remove_tanda(1).unwrap();
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a1", "after b", "c1"]);
        assert_eq!(order[cursor.next_index(&order)].path, "after b");
    }

    #[test]
    fn if_the_playing_cortinas_slot_is_emptied_the_next_tanda_is_next() {
        let mut m = milonga(&[&["a1"], &["b1", "b2"]], &["cortina"]);
        let mut cursor = Cursor::new(&play_order(&m), 1).unwrap(); // the cortina
        m.set_cortina(0, None);
        let order = play_order(&m);
        assert_eq!(order[cursor.next_index(&order)].path, "b1");
    }

    #[test]
    fn if_everything_after_the_playing_item_is_removed_nothing_is_next() {
        let mut m = milonga(&[&["a1"], &["b1", "b2"]], &[""]);
        let mut cursor = Cursor::new(&play_order(&m), 1).unwrap(); // b1
        m.remove_tanda(1).unwrap();
        let order = play_order(&m);
        assert!(order.get(cursor.next_index(&order)).is_none());
    }

    #[test]
    fn an_item_removed_before_it_started_is_followed_by_what_came_after_it() {
        // a1 playing, a2 queued; a2 is removed, but its audio had already
        // started (the deck was ahead of the edit): next is a3.
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        let order = play_order(&m);
        let mut cursor = Cursor::new(&order, 0).unwrap();
        let a2 = order[1].id;
        m.remove_track(0, 1).unwrap();
        let order = play_order(&m);
        // The edit's refresh: the cursor on a1 sees the new order first.
        assert_eq!(order[cursor.next_index(&order)].path, "a3");
        let mut moved = Cursor::advance(Some(&cursor), &order, a2);
        assert_eq!(order[moved.next_index(&order)].path, "a3");
    }

    #[test]
    fn after_the_last_item_there_is_nothing() {
        let m = milonga(&[&["a1"]], &[]);
        let order = play_order(&m);
        let mut cursor = Cursor::new(&order, 0).unwrap();
        assert!(order.get(cursor.next_index(&order)).is_none());
    }

    #[test]
    fn finds_entries_by_position() {
        let m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        let order = play_order(&m);
        assert_eq!(find(&order, PlayPos::Cortina { slot: 0 }), Some(1));
        assert_eq!(find(&order, PlayPos::Track { tanda: 1, index: 0 }), Some(2));
        assert_eq!(find(&order, PlayPos::Track { tanda: 5, index: 0 }), None);
    }

    #[test]
    fn every_track_gets_the_gap_whatever_follows_and_cortinas_none() {
        let m = milonga(&[&["a1", "a2"], &["b1"], &["c1"]], &["cortina", ""]);
        let order = play_order(&m);
        assert_eq!(paths(&order), ["a1", "a2", "cortina", "b1", "c1"]);
        let fixed = TrackGap::Fixed { ms: 2000 };
        let gap = Gap::Fixed(Duration::from_secs(2));

        assert_eq!(gap_after(&order[0], fixed), gap, "to the next track");
        assert_eq!(gap_after(&order[1], fixed), gap, "to the cortina");
        assert_eq!(gap_after(&order[2], fixed), Gap::None, "after the cortina");
        assert_eq!(gap_after(&order[3], fixed), gap, "to the next tanda");
        assert_eq!(gap_after(&order[0], TrackGap::None), Gap::None);
        assert_eq!(
            gap_after(&order[0], TrackGap::Minimum { ms: 2000 }),
            Gap::AtLeast(Duration::from_secs(2))
        );
    }
}
