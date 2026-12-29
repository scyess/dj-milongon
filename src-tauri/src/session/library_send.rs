//! Library tracks sent into the open milonga with ➡ or ⌘↵ (milestone 21,
//! item 6; the owner's, 2026-12-28): where they go follows what the main
//! window has selected, which its page tells the session ([`Session::select`]):
//! a tanda, its end; a track, right after it; a cortina slot, into it. With
//! nothing selected (or several rows), the DJ chooses among the tandas, or
//! a new one ([`Session::tanda_choices`]); a milonga without tandas starts
//! one.

use serde::Serialize;
use ts_rs::TS;

use super::{DropTarget, Session, SessionError};
use crate::metadata::derive::{apply_tanda_overrides, derive_tanda};
use crate::milonga::model::ItemId;
use crate::tracks::Track;

/// A tanda ➡ can send tracks into, for the DJ to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TandaChoice {
    /// What the DJ sees it called: its name, or "Tanda N".
    pub label: String,
    /// Its orchestra and years, to tell it by ("Osvaldo Pugliese 1944";
    /// blank for a tanda without tracks).
    pub info: String,
}

/// What became of library tracks sent with ➡.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// In the milonga: how many went in, and how many a cortina slot
    /// left out (it takes one).
    Added { added: u32, unused: u32 },
    /// Nothing to go by: the tandas to choose from; nothing changed.
    Choose(Vec<TandaChoice>),
}

impl Session {
    /// What the main window has selected: one item's id (a tanda, a track,
    /// a cortina slot), or none (nothing, or several rows). `seq` counts
    /// the page's messages: one arriving after a later one (each runs on a
    /// thread of its own, waiting for the lock) is ignored. Whether taken.
    pub fn select(&mut self, id: Option<ItemId>, seq: u64) -> bool {
        if seq < self.selected_seq {
            return false;
        }
        self.selected_seq = seq;
        self.selected = id;
        true
    }

    /// Where ➡ sends library tracks now: by the selection, if it's still
    /// in the milonga (a tanda: its end; a track: after it; a cortina
    /// slot: into it); a new tanda if the milonga has none. `None`: the DJ
    /// chooses.
    pub fn send_target(&self) -> Option<DropTarget> {
        let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
        if self.milonga.tandas().next().is_none() {
            return Some(DropTarget::NewTanda);
        }
        let id = self.selected?;
        self.milonga
            .tandas()
            .enumerate()
            .find_map(|(t, tanda)| {
                if tanda.id == id {
                    return Some(DropTarget::Tanda { index: index(t) });
                }
                let i = tanda.tracks.iter().position(|track| track.id == id)?;
                Some(DropTarget::TandaAt {
                    index: index(t),
                    at: index(i + 1),
                })
            })
            .or_else(|| {
                let slot = self.milonga.cortinas().position(|slot| slot.id == id)?;
                Some(DropTarget::Cortina { slot: index(slot) })
            })
    }

    /// Where tracks sent now go: `chosen` (one of the tandas offered, or a
    /// new one), else by the selection; else the tandas to choose from.
    pub fn send_target_or(
        &self,
        chosen: Option<DropTarget>,
    ) -> Result<DropTarget, Vec<TandaChoice>> {
        chosen
            .or_else(|| self.send_target())
            .ok_or_else(|| self.tanda_choices())
    }

    /// ➡: `tracks` (read already) into the milonga, at `chosen`, else by
    /// the selection (`send_target_or`), one step to undo. Sent after the
    /// selected track, the last of them is where the next go, so tracks
    /// sent one by one keep their order (the page's selection unchanged).
    pub fn send(
        &mut self,
        tracks: Vec<Track>,
        chosen: Option<DropTarget>,
    ) -> Result<Sent, SessionError> {
        let target = match self.send_target_or(chosen) {
            Ok(target) => target,
            Err(tandas) => return Ok(Sent::Choose(tandas)),
        };
        let (added, unused) = self.add_tracks(tracks, target)?;
        if let (None, DropTarget::TandaAt { index, at }, 1..) = (chosen, target, added) {
            let last = at.saturating_add(added - 1);
            if let Ok(track) = self.milonga.track(index as usize, last as usize) {
                self.selected = Some(track.id);
            }
        }
        Ok(Sent::Added { added, unused })
    }

    /// The tandas to choose from, in order (the page adds "New Tanda"):
    /// each one's name and header, worked out alone (not the whole view).
    pub fn tanda_choices(&self) -> Vec<TandaChoice> {
        self.milonga
            .tandas()
            .enumerate()
            .map(|(index, tanda)| {
                let tracks: Vec<Track> = tanda
                    .tracks
                    .iter()
                    .map(|r| self.track_view(r.id, &r.path, &r.overrides).track)
                    .collect();
                let info = apply_tanda_overrides(derive_tanda(&tracks), &tanda.overrides);
                TandaChoice {
                    label: tanda.label(index),
                    info: [info.orchestra, info.years]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" "),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::placeholder_track;
    use super::*;
    use crate::milonga::sizes::MilongaDefaults;
    use crate::tracks::Track;

    fn track(path: &str) -> Track {
        Track {
            orchestra: Some("Osvaldo Pugliese".into()),
            year: Some(1944),
            ..placeholder_track(Path::new(path))
        }
    }

    /// A milonga of two tandas: "a", "b"; then "c"; a cortina slot between.
    fn milonga() -> Session {
        let mut session = Session::new(&MilongaDefaults::with_fade_ms(3000));
        session
            .add_tracks(vec![track("/a"), track("/b")], DropTarget::NewTanda)
            .unwrap();
        session
            .add_tracks(vec![track("/c")], DropTarget::NewTanda)
            .unwrap();
        session
    }

    #[test]
    fn a_milonga_without_tandas_starts_one_whatever_is_selected() {
        let mut session = Session::new(&MilongaDefaults::with_fade_ms(3000));
        // Any id: a fresh one, which nothing has.
        session.select(Some(ItemId::default()), 1);
        assert_eq!(session.send_target(), Some(DropTarget::NewTanda));
    }

    #[test]
    fn sends_to_a_selected_tandas_end_after_a_track_or_into_a_slot() {
        let mut session = milonga();
        let view = session.view();
        session.select(Some(view.tandas[1].id), 1);
        assert_eq!(session.send_target(), Some(DropTarget::Tanda { index: 1 }));
        session.select(Some(view.tandas[0].tracks[0].id), 2);
        assert_eq!(
            session.send_target(),
            Some(DropTarget::TandaAt { index: 0, at: 1 })
        );
        session.select(Some(view.cortina_ids[0]), 3);
        assert_eq!(session.send_target(), Some(DropTarget::Cortina { slot: 0 }));
    }

    #[test]
    fn a_selection_told_late_is_ignored() {
        let mut session = milonga();
        let view = session.view();
        assert!(session.select(Some(view.tandas[1].id), 5));
        // An earlier message, arriving after (another thread got the lock first).
        assert!(!session.select(Some(view.tandas[0].id), 4));
        assert_eq!(session.send_target(), Some(DropTarget::Tanda { index: 1 }));
    }

    #[test]
    fn a_choice_wins_else_the_selection_else_the_tandas_are_offered() {
        let mut session = milonga();
        let tandas = session.send_target_or(None).unwrap_err();
        assert_eq!(tandas.len(), 2);
        assert_eq!(
            session.send(vec![track("/x")], None).unwrap(),
            Sent::Choose(tandas)
        );
        assert_eq!(session.view().tandas[0].tracks.len(), 2, "nothing changed");
        session.select(Some(session.view().tandas[1].id), 1);
        assert_eq!(
            session.send_target_or(Some(DropTarget::NewTanda)),
            Ok(DropTarget::NewTanda)
        );
        assert_eq!(
            session.send_target_or(None),
            Ok(DropTarget::Tanda { index: 1 })
        );
    }

    #[test]
    fn asks_with_nothing_selected_or_the_selection_gone() {
        let mut session = milonga();
        assert_eq!(session.send_target(), None);
        session.select(Some(ItemId::default()), 1);
        assert_eq!(session.send_target(), None);
        assert_eq!(
            session.tanda_choices(),
            [
                TandaChoice {
                    label: "Tanda 1".into(),
                    info: "Osvaldo Pugliese 1944".into()
                },
                TandaChoice {
                    label: "Tanda 2".into(),
                    info: "Osvaldo Pugliese 1944".into()
                },
            ]
        );
    }

    /// Tanda `t`'s tracks' paths.
    fn paths(session: &Session, t: usize) -> Vec<String> {
        session.view().tandas[t]
            .tracks
            .iter()
            .map(|t| t.track.path.clone())
            .collect()
    }

    #[test]
    fn tracks_sent_after_a_track_go_right_after_it_in_one_step_in_their_order() {
        let mut session = milonga();
        let after = session.view().tandas[0].tracks[0].id;
        session.select(Some(after), 1);
        let sent = session.send(vec![track("/x"), track("/y")], None).unwrap();
        assert_eq!(
            sent,
            Sent::Added {
                added: 2,
                unused: 0
            }
        );
        assert_eq!(paths(&session, 0), ["/a", "/x", "/y", "/b"]);
        // One by one after it: in the order sent, not the other way round.
        session.send(vec![track("/z")], None).unwrap();
        assert_eq!(paths(&session, 0), ["/a", "/x", "/y", "/z", "/b"]);
        session.undo().unwrap();
        session.undo().unwrap();
        assert_eq!(session.view().tandas[0].tracks.len(), 2);
        // Past the tanda's end (a stale position): at its end.
        let at = DropTarget::TandaAt { index: 1, at: 9 };
        session.add_tracks(vec![track("/z")], at).unwrap();
        assert_eq!(session.view().tandas[1].tracks[1].track.path, "/z");
    }
}
