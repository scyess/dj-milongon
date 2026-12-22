//! Undo and redo: copies of the milonga from before each change (the owner's
//! design, 2026-12-16: snapshots, kept in memory only, the last
//! [`HISTORY_MAX`]). In Java terms, the Memento pattern: the history keeps
//! whole states, not how to reverse each change. A milonga is small (paths,
//! names, settings), so the copies cost little; each keeps its items' ids,
//! so the selection and playback follow what comes back.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::edit::MergeKey;
use super::focus::Focus;
use crate::milonga::model::Milonga;

/// How many changes can be undone (the owner's number, 2026-12-16).
pub const HISTORY_MAX: usize = 64;

/// Changes of one kind to one thing, each within this of the last, are one
/// step: a color picker or a slider being dragged sends dozens (the
/// owner's rule: a drag is one change).
pub const MERGE_WITHIN: Duration = Duration::from_secs(1);

/// One change that can be undone or redone.
#[derive(Debug, Clone)]
struct Step {
    /// Its number, the same while it's undone and redone, and never
    /// another step's in this run: the library's own history names a step
    /// of this one by it (a library removal that
    /// took rows out of the milonga).
    id: u64,
    /// The milonga on the other side of the change: before it (to undo),
    /// or after it (to redo).
    milonga: Milonga,
    /// What the change was, for the menu and the notice ("Move Track").
    action: &'static str,
    /// Where it shows: after undoing it, and after redoing it.
    focus: (Focus, Focus),
    /// Changes with the same key, close together, merge (`MERGE_WITHIN`).
    /// Only the latest change can take more: undone or redone, it's closed.
    merge: Option<MergeKey>,
    /// When it was made (or last merged into).
    at: Instant,
}

/// The milonga's history while it's open: lost when another is opened or a
/// new one started, and at exit.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// Oldest first.
    undo: VecDeque<Step>,
    /// The latest undone last.
    redo: Vec<Step>,
}

/// Numbers every step of every milonga's history in this run (an atomic
/// counter, like Java's `AtomicLong`): the library's history outlives a
/// milonga, so a number it keeps must never name another milonga's step.
static STEPS: AtomicU64 = AtomicU64::new(0);

impl History {
    /// A change was made: `before` is the milonga as it was. A new change
    /// can't be redone past, so the redo steps go. A change with the same
    /// `merge` key as the last one, within [`MERGE_WITHIN`] of it, joins it
    /// (undoing both at once).
    pub fn record(
        &mut self,
        before: Milonga,
        action: &'static str,
        focus: (Focus, Focus),
        merge: Option<MergeKey>,
        now: Instant,
    ) {
        self.redo.clear();
        if let Some(last) = self.undo.back_mut()
            && merge.is_some()
            && last.merge == merge
            && now.saturating_duration_since(last.at) <= MERGE_WITHIN
        {
            last.at = now;
            return;
        }
        if self.undo.len() == HISTORY_MAX {
            self.undo.pop_front();
        }
        self.undo.push_back(Step {
            id: STEPS.fetch_add(1, Ordering::Relaxed) + 1,
            milonga: before,
            action,
            focus,
            merge,
            at: now,
        });
    }

    /// Takes back the last change: puts the milonga as it was in `current`
    /// (keeping what was there, to redo it), and says what the change was
    /// and where it shows. None, and nothing changed, if there's nothing.
    pub fn undo(&mut self, current: &mut Milonga) -> Option<(&'static str, Focus)> {
        let Step {
            id,
            milonga,
            action,
            focus,
            at,
            ..
        } = self.undo.pop_back()?;
        // The change before it is closed too: a new one won't merge into it.
        if let Some(last) = self.undo.back_mut() {
            last.merge = None;
        }
        // Swapped, not copied (like swapping two references in Java).
        let after = std::mem::replace(current, milonga);
        self.redo.push(Step {
            id,
            milonga: after,
            action,
            focus,
            merge: None,
            at,
        });
        Some((action, focus.0))
    }

    /// Makes the last undone change again in `current`, and says what it was
    /// and where it shows. None, and nothing changed, if there's nothing.
    pub fn redo(&mut self, current: &mut Milonga) -> Option<(&'static str, Focus)> {
        let Step {
            id,
            milonga,
            action,
            focus,
            at,
            ..
        } = self.redo.pop()?;
        let before = std::mem::replace(current, milonga);
        self.undo.push_back(Step {
            id,
            milonga: before,
            action,
            focus,
            merge: None,
            at,
        });
        Some((action, focus.1))
    }

    /// What Undo would take back ("Move Track"), if anything.
    pub fn undo_action(&self) -> Option<&'static str> {
        self.undo.back().map(|step| step.action)
    }

    /// What Redo would make again, if anything.
    pub fn redo_action(&self) -> Option<&'static str> {
        self.redo.last().map(|step| step.action)
    }

    /// The number of the change Undo would take back, if any.
    pub fn undo_id(&self) -> Option<u64> {
        self.undo.back().map(|step| step.id)
    }

    /// The number of the change Redo would make again, if any.
    pub fn redo_id(&self) -> Option<u64> {
        self.redo.last().map(|step| step.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Section;

    #[test]
    fn a_step_keeps_its_number_while_undone_and_redone() {
        let mut history = History::default();
        let now = Instant::now();
        history.record(milonga(1), "One", F, None, now);
        history.record(milonga(2), "Two", F, None, now);
        let two = history.undo_id().unwrap();
        // One that merges keeps the number of the step it joins.
        history.record(milonga(3), "Look", F, LOOK, now);
        let look = history.undo_id().unwrap();
        history.record(milonga(4), "Look", F, LOOK, now);
        assert_eq!(history.undo_id(), Some(look));
        assert_ne!(look, two);
        assert_eq!(history.redo_id(), None);
        // Another milonga's history never gives a number again.
        let mut other = History::default();
        other.record(milonga(1), "One", F, None, now);
        assert!(other.undo_id() > Some(look));
        undo(&mut history, 5);
        assert_eq!(history.redo_id(), Some(look));
        assert_eq!(history.undo_id(), Some(two));
        redo(&mut history, 3);
        assert_eq!(history.undo_id(), Some(look));
    }

    /// Where a test's changes show: not what these tests are about.
    const F: (Focus, Focus) = (Focus::Title, Focus::Title);
    const LOOK: Option<MergeKey> = Some(MergeKey::Milonga);

    /// A milonga told apart by its name, a number.
    fn milonga(number: u32) -> Milonga {
        let mut milonga = Milonga::default();
        milonga.set_title(Some(&number.to_string()));
        milonga
    }

    fn number(milonga: &Milonga) -> u32 {
        milonga
            .title()
            .and_then(|t| t.parse().ok())
            .unwrap_or(u32::MAX)
    }

    /// Undoes with the milonga numbered `now`: the number put back, and the action.
    fn undo(history: &mut History, now: u32) -> Option<(u32, &'static str)> {
        let mut current = milonga(now);
        let (action, _) = history.undo(&mut current)?;
        Some((number(&current), action))
    }

    fn redo(history: &mut History, now: u32) -> Option<(u32, &'static str)> {
        let mut current = milonga(now);
        let (action, _) = history.redo(&mut current)?;
        Some((number(&current), action))
    }

    #[test]
    fn undo_and_redo_go_back_and_forth_through_the_changes() {
        let mut history = History::default();
        let now = Instant::now();
        assert_eq!(history.undo_action(), None);
        history.record(milonga(1), "First", F, None, now);
        history.record(milonga(2), "Second", F, None, now);
        assert_eq!(history.undo_action(), Some("Second"));

        assert_eq!(undo(&mut history, 3), Some((2, "Second")));
        assert_eq!(history.redo_action(), Some("Second"));
        assert_eq!(history.undo_action(), Some("First"));
        assert_eq!(undo(&mut history, 2), Some((1, "First")));
        let mut current = milonga(1);
        assert!(history.undo(&mut current).is_none(), "nothing left");
        assert_eq!(number(&current), 1, "and nothing changed");

        assert_eq!(redo(&mut history, 1), Some((2, "First")));
        assert_eq!(redo(&mut history, 2), Some((3, "Second")));
        assert_eq!(redo(&mut history, 3), None);
        assert_eq!(history.undo_action(), Some("Second"));
    }

    #[test]
    fn undo_and_redo_say_where_the_change_shows() {
        let mut history = History::default();
        let settings = Focus::Milonga {
            section: Section::Settings,
        };
        let focus = (settings, Focus::Title);
        history.record(milonga(1), "Fade Time", focus, None, Instant::now());
        let mut current = milonga(2);
        assert_eq!(history.undo(&mut current), Some(("Fade Time", settings)));
        assert_eq!(
            history.redo(&mut current),
            Some(("Fade Time", Focus::Title))
        );
    }

    #[test]
    fn a_new_change_ends_what_could_be_redone() {
        let mut history = History::default();
        let now = Instant::now();
        history.record(milonga(1), "First", F, None, now);
        undo(&mut history, 2);
        assert_eq!(history.redo_action(), Some("First"));
        history.record(milonga(1), "Other", F, None, now);
        assert_eq!(history.redo_action(), None);
    }

    #[test]
    fn it_keeps_the_last_64_changes() {
        let mut history = History::default();
        let now = Instant::now();
        for n in 0..70 {
            history.record(milonga(n), "Change", F, None, now);
        }
        let mut undone = Vec::new();
        while let Some((n, _)) = undo(&mut history, 999) {
            undone.push(n);
        }
        assert_eq!(undone.len(), HISTORY_MAX);
        assert_eq!(undone.last(), Some(&6), "the oldest six went");
    }

    #[test]
    fn a_drag_of_changes_to_one_thing_is_one_step() {
        let mut history = History::default();
        let start = Instant::now();
        history.record(milonga(1), "Display Look", F, LOOK, start);
        // Each within a second of the last, though the drag takes longer.
        for (n, ms) in [(2, 500), (3, 1200), (4, 1900)] {
            let at = start + Duration::from_millis(ms);
            history.record(milonga(n), "Display Look", F, LOOK, at);
        }
        let back = undo(&mut history, 9);
        assert_eq!(back, Some((1, "Display Look")), "before the drag");
        assert_eq!(undo(&mut history, 1), None);

        // A pause, another thing, or no key: separate steps.
        let mut history = History::default();
        history.record(milonga(1), "Display Look", F, LOOK, start);
        let later = start + MERGE_WITHIN + Duration::from_millis(1);
        history.record(milonga(2), "Display Look", F, LOOK, later);
        let tanda = Some(MergeKey::Tanda(0));
        history.record(milonga(3), "Display Look", F, tanda, later);
        history.record(milonga(4), "Move Track", F, None, later);
        history.record(milonga(5), "Move Track", F, None, later);
        let mut steps = 0;
        while undo(&mut history, 0).is_some() {
            steps += 1;
        }
        assert_eq!(steps, 5);
    }

    #[test]
    fn an_undone_or_redone_step_takes_no_more_changes() {
        let now = Instant::now();
        // Redone, then changed again: a step of its own.
        let mut history = History::default();
        history.record(milonga(1), "Display Look", F, LOOK, now);
        undo(&mut history, 2);
        redo(&mut history, 1);
        history.record(milonga(2), "Display Look", F, LOOK, now);
        assert_eq!(undo(&mut history, 3), Some((2, "Display Look")));

        // The step before an undone one, changed again: its own step too.
        let mut history = History::default();
        history.record(milonga(1), "Display Look", F, LOOK, now);
        history.record(milonga(2), "Fade Time", F, None, now);
        undo(&mut history, 3);
        history.record(milonga(2), "Display Look", F, LOOK, now);
        assert_eq!(undo(&mut history, 4), Some((2, "Display Look")));
        assert_eq!(undo(&mut history, 2), Some((1, "Display Look")));
    }
}
