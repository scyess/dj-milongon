//! The library's own undo and redo (the owner's design, 2026-12-21): for
//! adding to it and removing from it, apart from the milonga's history,
//! neither ever breaking the rule that every file of the open milonga that
//! exists is in the library. Kept in memory until the app quits (opening a
//! milonga doesn't end it).
//!
//! Unlike the milonga's (copies of the whole milonga), each step keeps only
//! what changed, the tracks added or removed: 20,000 tracks copied for each
//! step would be heavy. In Java terms, the Command pattern rather than the
//! Memento.

use std::collections::VecDeque;

use super::{Entry, Library};

/// How many changes to the library can be undone.
pub const HISTORY_MAX: usize = 64;

/// What a step changed.
#[derive(Debug, Clone, PartialEq)]
enum Change {
    Added(Vec<Entry>),
    Removed(Vec<Entry>),
}

/// One change that can be undone or redone.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    change: Change,
    /// The milonga's own step that took the removed tracks' rows out of it,
    /// by number: undone (and redone) with this one while it's the
    /// milonga's latest.
    milonga: Option<u64>,
}

impl Step {
    /// For the Edit menu and the notice.
    fn action(&self) -> &'static str {
        match self.change {
            Change::Added(_) => "Add to Library",
            Change::Removed(_) => "Remove from Library",
        }
    }
}

/// The library's history.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct History {
    /// Oldest first.
    undo: VecDeque<Step>,
    /// The latest undone last.
    redo: Vec<Step>,
}

/// Which way through the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

/// What an undo or redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stepped {
    /// The change taken back or made again ("Remove from Library").
    pub action: &'static str,
    /// Tracks that stayed in the library, against the step: the open
    /// milonga has them (an add undone, a removal redone).
    pub kept: usize,
}

impl History {
    fn record(&mut self, change: Change, milonga: Option<u64>) {
        self.redo.clear();
        if self.undo.len() == HISTORY_MAX {
            self.undo.pop_front();
        }
        self.undo.push_back(Step { change, milonga });
    }

    /// What Undo and Redo would do now, for the Edit menu.
    pub fn actions(&self) -> (Option<&'static str>, Option<&'static str>) {
        (
            self.undo.back().map(Step::action),
            self.redo.last().map(Step::action),
        )
    }
}

impl Library {
    /// Adds `entries`, those it hasn't yet, as one step to undo. Tags read
    /// with another mapping than its own are kept without their stamp, to
    /// be read again at its next look (as in `add_known`). How many were
    /// added.
    pub fn add(&mut self, entries: Vec<Entry>, mapping: &crate::tracks::tags::TagMapping) -> usize {
        if self.entries.is_empty() {
            self.mapping = mapping.clone();
        }
        let own_mapping = *mapping == self.mapping;
        let mut added = Vec::new();
        for mut entry in entries {
            if self.entries.contains_key(&entry.track.path) {
                continue;
            }
            entry.stamp = entry.stamp.filter(|_| own_mapping);
            entry.missing = false;
            self.entries.insert(entry.track.path.clone(), entry.clone());
            added.push(entry);
        }
        let count = added.len();
        if count > 0 {
            self.history.record(Change::Added(added), None);
        }
        count
    }

    /// Removes the tracks at `paths` it has, as one step to undo; `milonga`
    /// is the milonga's own step that took their rows out of it, if one
    /// did. How many were removed.
    pub fn remove<'a>(
        &mut self,
        paths: impl IntoIterator<Item = &'a str>,
        milonga: Option<u64>,
    ) -> usize {
        let removed: Vec<Entry> = (paths.into_iter())
            .filter_map(|path| self.entries.remove(path))
            .collect();
        let count = removed.len();
        if count > 0 {
            self.history.record(Change::Removed(removed), milonga);
        }
        count
    }

    /// The milonga's step that the next undo (or redo) also takes back (or
    /// makes again), if any: the caller does that first, while it's the
    /// milonga's latest.
    pub fn milonga_step(&self, way: Way) -> Option<u64> {
        match way {
            Way::Undo => self.history.undo.back()?.milonga,
            Way::Redo => self.history.redo.last()?.milonga,
        }
    }

    /// Takes back the last change, or makes the last one undone again
    /// (`way`). A track the open milonga has (`in_milonga`) is never taken
    /// out: it stays, and is counted. None if there's nothing to do.
    pub fn step(&mut self, way: Way, in_milonga: impl Fn(&str) -> bool) -> Option<Stepped> {
        let step = match way {
            Way::Undo => self.history.undo.pop_back()?,
            Way::Redo => self.history.redo.pop()?,
        };
        let action = step.action();
        let mut kept = 0;
        let taking_out = matches!(
            (&step.change, way),
            (Change::Added(_), Way::Undo) | (Change::Removed(_), Way::Redo)
        );
        let (Change::Added(entries) | Change::Removed(entries)) = &step.change;
        for entry in entries {
            let path = &entry.track.path;
            if taking_out {
                if in_milonga(path) {
                    kept += usize::from(self.entries.contains_key(path));
                } else {
                    self.entries.remove(path);
                }
            } else if !self.entries.contains_key(path) {
                self.entries.insert(path.clone(), entry.clone());
            }
        }
        match way {
            Way::Undo => self.history.redo.push(step),
            Way::Redo => self.history.undo.push_back(step),
        }
        Some(Stepped { action, kept })
    }

    /// What Undo and Redo would do now ("Remove from Library").
    pub fn undo_redo(&self) -> (Option<&'static str>, Option<&'static str>) {
        self.history.actions()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::track;
    use super::*;
    use crate::tracks::tags::TagMapping;

    fn entry(path: &str) -> Entry {
        Entry {
            track: track(path, path),
            stamp: None,
            missing: false,
        }
    }

    fn paths(library: &Library) -> Vec<&str> {
        library.entries().map(|e| e.track.path.as_str()).collect()
    }

    const NONE: fn(&str) -> bool = |_| false;

    #[test]
    fn an_add_is_undone_and_redone_keeping_what_the_milonga_has() {
        let mut library = Library::default();
        let mapping = TagMapping::default();
        assert_eq!(library.add(vec![entry("/a"), entry("/b")], &mapping), 2);
        // Those it has already aren't added again, nor recorded.
        assert_eq!(library.add(vec![entry("/a")], &mapping), 0);
        assert_eq!(library.undo_redo(), (Some("Add to Library"), None));

        // The milonga has /b now: undoing the add leaves it.
        let done = library.step(Way::Undo, |path| path == "/b").unwrap();
        assert_eq!(
            done,
            Stepped {
                action: "Add to Library",
                kept: 1
            }
        );
        assert_eq!(paths(&library), ["/b"]);
        assert_eq!(library.undo_redo(), (None, Some("Add to Library")));
        assert!(library.step(Way::Undo, NONE).is_none(), "nothing more");

        let done = library.step(Way::Redo, NONE).unwrap();
        assert_eq!(done.kept, 0);
        assert_eq!(paths(&library), ["/a", "/b"]);
        assert!(library.step(Way::Redo, NONE).is_none());
    }

    #[test]
    fn a_removal_is_undone_and_redone_never_taking_what_the_milonga_has() {
        let mut library = Library::default();
        library.add(
            vec![entry("/a"), entry("/b"), entry("/c")],
            &TagMapping::default(),
        );
        assert_eq!(library.remove(["/a", "/b", "/gone"], Some(7)), 2);
        assert_eq!(paths(&library), ["/c"]);
        assert_eq!(library.milonga_step(Way::Undo), Some(7));
        assert_eq!(library.milonga_step(Way::Redo), None);

        library.step(Way::Undo, NONE).unwrap();
        assert_eq!(paths(&library), ["/a", "/b", "/c"]);
        assert_eq!(library.milonga_step(Way::Redo), Some(7));
        // Put back in the milonga meanwhile: redoing leaves it.
        let done = library.step(Way::Redo, |path| path == "/a").unwrap();
        assert_eq!(done.kept, 1);
        assert_eq!(paths(&library), ["/a", "/c"]);
        // Nothing removed: no step.
        assert_eq!(library.remove(["/gone"], None), 0);
        assert_eq!(library.undo_redo().0, Some("Remove from Library"));
    }

    #[test]
    fn a_new_change_ends_what_could_be_redone_and_the_oldest_go() {
        let mut library = Library::default();
        let mapping = TagMapping::default();
        library.add(vec![entry("/a")], &mapping);
        library.step(Way::Undo, NONE);
        library.add(vec![entry("/b")], &mapping);
        assert_eq!(library.undo_redo(), (Some("Add to Library"), None));
        for n in 0..HISTORY_MAX + 5 {
            library.add(vec![entry(&format!("/{n}"))], &mapping);
        }
        let mut undone = 0;
        while library.step(Way::Undo, NONE).is_some() {
            undone += 1;
        }
        assert_eq!(undone, HISTORY_MAX);
    }

    #[test]
    fn tags_added_with_another_mapping_are_read_again_at_the_next_look() {
        let mut library = Library::default();
        let mut stamped = entry("/a");
        stamped.stamp = Some(crate::tracks::Stamp {
            modified_ms: 1,
            size: 1,
        });
        let mut custom = TagMapping::default();
        custom.title.clear();
        library.add(vec![stamped.clone()], &custom);
        assert_eq!(library.mapping(), &custom, "an empty library takes it");
        stamped.track.path = "/b".into();
        library.add(vec![stamped], &TagMapping::default());
        let stamps: Vec<_> = library.entries().map(|e| e.stamp.is_some()).collect();
        assert_eq!(stamps, [true, false]);
    }
}
