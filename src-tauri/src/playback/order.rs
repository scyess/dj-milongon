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

impl Entry {
    pub fn is_cortina(&self) -> bool {
        matches!(self.at, PlayPos::Cortina { .. })
    }
}

/// Everything playable, in play order.
pub fn play_order(milonga: &Milonga) -> Vec<Entry> {
    let mut order = Vec::new();
    let (mut tanda, mut slot) = (0u32, 0u32);
    for item in milonga.items() {
        match item {
            Item::Tanda(t) => {
                for (index, track) in (0u32..).zip(&t.tracks) {
                    order.push(Entry {
                        id: track.id,
                        path: track.path.clone(),
                        at: PlayPos::Track { tanda, index },
                    });
                }
                tanda += 1;
            }
            Item::Cortina(cortina) => {
                if let Some(path) = &cortina.path {
                    order.push(Entry {
                        id: cortina.id,
                        path: path.clone(),
                        at: PlayPos::Cortina { slot },
                    });
                }
                slot += 1;
            }
        }
    }
    order
}

/// The playing (or last played) item, and where it was in the play order
/// when last seen. If it's removed from the milonga, playback continues with
/// whatever took its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub id: ItemId,
    pub index: usize,
}

impl Cursor {
    pub fn new(order: &[Entry], at: usize) -> Option<Self> {
        order.get(at).map(|entry| Self {
            id: entry.id,
            index: at,
        })
    }

    /// Where the item is now, or `None` if it was removed. Updates `index`.
    pub fn locate(&mut self, order: &[Entry]) -> Option<usize> {
        let found = order.iter().position(|entry| entry.id == self.id);
        if let Some(index) = found {
            self.index = index;
        }
        found
    }

    /// The position of what plays after this item: the next one, or, if this
    /// one was removed, the one now in its place.
    pub fn next_index(&mut self, order: &[Entry]) -> usize {
        match self.locate(order) {
            Some(index) => index + 1,
            None => self.index,
        }
    }
}

/// The entry at a position in the milonga.
pub fn find(order: &[Entry], at: PlayPos) -> Option<usize> {
    order.iter().position(|entry| entry.at == at)
}

/// The silence to put between two consecutive items, by the milonga's
/// setting. Only tracks of the same tanda get a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    None,
    Fixed(Duration),
    /// At least this much, counting the silence already in the files.
    AtLeast(Duration),
}

pub fn gap_between(before: &Entry, after: &Entry, setting: TrackGap) -> Gap {
    let same_tanda = matches!(
        (before.at, after.at),
        (PlayPos::Track { tanda: a, .. }, PlayPos::Track { tanda: b, .. }) if a == b
    );
    if !same_tanda {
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
    fn if_the_playing_item_is_removed_the_one_in_its_place_is_next() {
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        let mut cursor = Cursor::new(&play_order(&m), 1).unwrap(); // a2 is playing
        m.remove_track(0, 1).unwrap();
        let order = play_order(&m);
        assert_eq!(order[cursor.next_index(&order)].path, "a3");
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
    fn only_tracks_of_the_same_tanda_get_a_gap() {
        let m = milonga(&[&["a1", "a2"], &["b1"]], &["cortina"]);
        let order = play_order(&m);
        let fixed = TrackGap::Fixed { ms: 2000 };
        let two_seconds = Duration::from_secs(2);

        assert_eq!(
            gap_between(&order[0], &order[1], fixed),
            Gap::Fixed(two_seconds)
        );
        assert_eq!(
            gap_between(&order[1], &order[2], fixed),
            Gap::None,
            "to the cortina"
        );
        assert_eq!(
            gap_between(&order[2], &order[3], fixed),
            Gap::None,
            "from the cortina"
        );
        assert_eq!(gap_between(&order[0], &order[1], TrackGap::None), Gap::None);
        assert_eq!(
            gap_between(&order[0], &order[1], TrackGap::Minimum { ms: 2000 }),
            Gap::AtLeast(two_seconds)
        );
    }

    #[test]
    fn consecutive_tandas_without_a_cortina_get_no_gap() {
        let m = milonga(&[&["a1"], &["b1"]], &[""]);
        let order = play_order(&m);
        assert_eq!(
            gap_between(&order[0], &order[1], TrackGap::Fixed { ms: 2000 }),
            Gap::None
        );
    }
}
