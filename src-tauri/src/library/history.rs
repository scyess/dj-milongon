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
    /// Files found by "Repair": the entries `added` for them (none for one
    /// it had already), and the missing entries they `replaced`.
    Repaired {
        added: Vec<Entry>,
        replaced: Vec<Entry>,
    },
    Removed(Vec<Entry>),
    /// A track's comment, from `before` to `after` (a rating isn't undone).
    Comment {
        path: String,
        before: Option<String>,
        after: Option<String>,
    },
}

/// One change that can be undone or redone.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    change: Change,
    /// The milonga's own step that took the removed tracks' rows out of it
    /// (or repaired its rows with the files found), by number: undone (and
    /// redone) with this one while it's the milonga's latest.
    milonga: Option<u64>,
    /// The import whose tracks it added (`Library::add_to`), by number: its
    /// later batches join it, one step for the whole import.
    import: Option<u64>,
}

impl Step {
    /// For the Edit menu and the notice.
    fn action(&self) -> &'static str {
        match self.change {
            Change::Added(_) => "Add to Library",
            Change::Repaired { .. } => "Repair Missing Files",
            Change::Comment { .. } => "Edit Comment",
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
    /// The comments changed (not the tracks): their file is saved.
    pub notes: bool,
}

impl History {
    fn record(&mut self, change: Change, milonga: Option<u64>) {
        self.push(Step {
            change,
            milonga,
            import: None,
        });
    }

    fn push(&mut self, step: Step) {
        self.redo.clear();
        if self.undo.len() == HISTORY_MAX {
            self.undo.pop_front();
        }
        self.undo.push_back(step);
    }

    /// Tracks import `import` added: joined to its step if that's the
    /// latest (nothing undone since), else a new one.
    fn record_import(&mut self, mut added: Vec<Entry>, import: u64) {
        if self.redo.is_empty()
            && let Some(Step {
                change: Change::Added(earlier),
                import: Some(last),
                ..
            }) = self.undo.back_mut()
            && *last == import
        {
            earlier.append(&mut added);
            return;
        }
        self.push(Step {
            change: Change::Added(added),
            milonga: None,
            import: Some(import),
        });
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
        let added = self.insert_new(entries, mapping);
        let count = added.len();
        if count > 0 {
            self.history.record(Change::Added(added), None);
        }
        count
    }

    /// Adds `entries` (those it hasn't yet) for import `import`, one of
    /// its batches: the whole import one step to undo, however many
    /// batches (one cancelled keeps those in; ⌘Z takes them all out), but
    /// a new one if another change came between. How many were added.
    pub fn add_to(
        &mut self,
        entries: Vec<Entry>,
        mapping: &crate::tracks::tags::TagMapping,
        import: u64,
    ) -> usize {
        let added = self.insert_new(entries, mapping);
        let count = added.len();
        if count > 0 {
            self.history.record_import(added, import);
        }
        count
    }

    /// The files "Repair" found for its missing tracks (`found`: each
    /// missing path, and the found file's entry), in their place: each
    /// missing entry replaced by the found file's (or just gone, if it has
    /// that file already); one it no longer has (removed during the
    /// search) isn't. One step to undo, with the milonga's step that
    /// repaired its rows too (`milonga`), if one did. How many it repaired.
    pub fn repair(
        &mut self,
        found: Vec<(String, Entry)>,
        mapping: &crate::tracks::tags::TagMapping,
        milonga: Option<u64>,
    ) -> usize {
        let (added, replaced) = self.replace_found(found, mapping, true);
        let count = replaced.len();
        if count > 0 {
            self.history
                .record(Change::Repaired { added, replaced }, milonga);
        }
        count
    }

    /// The files the open milonga's "Repair" found (`found`, as for
    /// [`Library::repair`]), in place of its missing entries: not a step of
    /// its own undo (the milonga's has it). Whether anything changed.
    pub fn follow_repair(
        &mut self,
        found: Vec<(String, Entry)>,
        mapping: &crate::tracks::tags::TagMapping,
    ) -> bool {
        // The milonga's files must be in it: added even without an entry to replace.
        let (added, replaced) = self.replace_found(found, mapping, false);
        !added.is_empty() || !replaced.is_empty()
    }

    /// Takes out the entries at the missing paths of `found`, and puts in
    /// the found files' it hasn't (only those replacing one, if
    /// `replacing`): (those put in, those taken out).
    fn replace_found(
        &mut self,
        found: Vec<(String, Entry)>,
        mapping: &crate::tracks::tags::TagMapping,
        replacing: bool,
    ) -> (Vec<Entry>, Vec<Entry>) {
        let mut replaced = Vec::new();
        let mut entries = Vec::new();
        for (from, entry) in found {
            match self.entries.remove(&from) {
                Some(old) => replaced.push(old),
                None if replacing => continue,
                None => {}
            }
            entries.push(entry);
        }
        (self.insert_new(entries, mapping), replaced)
    }

    /// Puts in those of `entries` it hasn't (as in `add_known`, tags read
    /// with another mapping than its own lose their stamp): those put in.
    fn insert_new(
        &mut self,
        entries: Vec<Entry>,
        mapping: &crate::tracks::tags::TagMapping,
    ) -> Vec<Entry> {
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
        added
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
        // Every kind of change, the compiler checks (in Java terms, a
        // pattern-matching switch over a sealed interface).
        let done = match &step.change {
            Change::Comment {
                path,
                before,
                after,
            } => {
                let comment = if way == Way::Undo { before } else { after };
                self.notes.set_comment(path, comment.clone());
                Stepped {
                    action,
                    kept: 0,
                    notes: true,
                }
            }
            Change::Added(entries) | Change::Removed(entries) => {
                let taking_out = matches!(
                    (&step.change, way),
                    (Change::Added(_), Way::Undo) | (Change::Removed(_), Way::Redo)
                );
                let kept = if taking_out {
                    self.take_out(entries, &in_milonga)
                } else {
                    self.put_back(entries);
                    0
                };
                Stepped {
                    action,
                    kept,
                    notes: false,
                }
            }
            Change::Repaired { added, replaced } => {
                let (out, back) = match way {
                    Way::Undo => (added, replaced),
                    Way::Redo => (replaced, added),
                };
                let kept = self.take_out(out, &in_milonga);
                self.put_back(back);
                Stepped {
                    action,
                    kept,
                    notes: false,
                }
            }
        };
        match way {
            Way::Undo => self.history.redo.push(step),
            Way::Redo => self.history.undo.push_back(step),
        }
        Some(done)
    }

    /// Takes `entries` out, but those the open milonga has (`in_milonga`):
    /// how many of those stayed.
    fn take_out(&mut self, entries: &[Entry], in_milonga: impl Fn(&str) -> bool) -> usize {
        let mut kept = 0;
        for entry in entries {
            let path = &entry.track.path;
            if in_milonga(path) {
                kept += usize::from(self.entries.contains_key(path));
            } else {
                self.entries.remove(path);
            }
        }
        kept
    }

    /// Puts `entries` back, those it hasn't.
    fn put_back(&mut self, entries: &[Entry]) {
        for entry in entries {
            if !self.entries.contains_key(&entry.track.path) {
                (self.entries).insert(entry.track.path.clone(), entry.clone());
            }
        }
    }

    /// Sets `path`'s comment (blank: none), as one step to undo; nothing if
    /// it's the same. Whether it changed.
    pub fn set_comment(&mut self, path: &str, comment: Option<String>) -> bool {
        let before = self.notes.set_comment(path, comment);
        let after = self.notes.get(path).and_then(|note| note.comment.clone());
        if before == after {
            return false;
        }
        let change = Change::Comment {
            path: path.to_owned(),
            before,
            after,
        };
        self.history.record(change, None);
        true
    }

    /// Sets `path`'s rating (none, or 1 to 5): not a step to undo.
    pub fn set_rating(&mut self, path: &str, rating: Option<u8>) {
        self.notes.set_rating(path, rating);
    }

    /// A file found moved ("Repair"): its notes copied to the new path.
    /// Whether any were.
    pub fn copy_notes(&mut self, from: &str, to: &str) -> bool {
        self.notes.copy(from, to)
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
                kept: 1,
                notes: false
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
    fn files_found_by_repair_replace_the_missing_and_are_undone_with_the_milongas_step() {
        let mapping = TagMapping::default();
        let mut gone = entry("/old/a");
        gone.missing = true;
        let mut library = Library::new([gone, entry("/old/b"), entry("/new/b")], mapping.clone());
        let found = vec![
            ("/old/a".to_owned(), entry("/new/a")),
            // Found a file it has already: the missing entry just goes.
            ("/old/b".to_owned(), entry("/new/b")),
        ];
        assert_eq!(library.repair(found, &mapping, Some(3)), 2);
        assert_eq!(paths(&library), ["/new/a", "/new/b"]);
        assert_eq!(library.undo_redo().0, Some("Repair Missing Files"));
        assert_eq!(library.milonga_step(Way::Undo), Some(3));

        library.step(Way::Undo, NONE).unwrap();
        assert_eq!(paths(&library), ["/new/b", "/old/a", "/old/b"]);
        assert!(library.entry("/old/a").unwrap().missing, "as it was");
        library.step(Way::Redo, NONE).unwrap();
        assert_eq!(paths(&library), ["/new/a", "/new/b"]);
        // Nothing to repair (removed during the search, say): nothing
        // added, no step.
        let again = vec![("/old/a".to_owned(), entry("/elsewhere/a"))];
        assert_eq!(library.repair(again, &mapping, None), 0);
        assert!(library.entry("/elsewhere/a").is_none());
        assert_eq!(library.milonga_step(Way::Undo), Some(3));

        // Undone while the milonga still has the file found (its step no
        // longer its last): it stays, beside the missing one put back.
        let done = library.step(Way::Undo, |path| path == "/new/a").unwrap();
        assert_eq!(done.kept, 1);
        assert_eq!(paths(&library), ["/new/a", "/new/b", "/old/a", "/old/b"]);
    }

    #[test]
    fn the_milongas_repair_replaces_the_missing_entry_without_a_step_of_its_own() {
        let mut library = Library::default();
        let mapping = TagMapping::default();
        library.add(vec![entry("/old/a")], &mapping);
        let found = vec![("/old/a".to_owned(), entry("/new/a"))];
        assert!(library.follow_repair(found.clone(), &mapping));
        assert_eq!(paths(&library), ["/new/a"]);
        assert_eq!(library.undo_redo().0, Some("Add to Library"), "no step");
        assert!(!library.follow_repair(found, &mapping));
    }

    #[test]
    fn a_comment_is_undone_and_redone_a_rating_not() {
        let mut library = Library::default();
        assert!(library.set_comment("/a", Some("Great intro".into())));
        assert!(
            !library.set_comment("/a", Some("Great intro".into())),
            "the same"
        );
        assert!(library.set_comment("/a", Some("Great intro, long ending".into())));
        library.set_rating("/a", Some(4));
        assert_eq!(library.undo_redo(), (Some("Edit Comment"), None));
        let comment = |library: &Library| library.notes().get("/a").and_then(|n| n.comment.clone());

        library.step(Way::Undo, NONE).unwrap();
        assert_eq!(comment(&library), Some("Great intro".into()));
        library.step(Way::Undo, NONE).unwrap();
        assert_eq!(comment(&library), None);
        // The rating stays: it isn't undone.
        assert_eq!(library.notes().get("/a").unwrap().rating, Some(4));
        library.step(Way::Redo, NONE).unwrap();
        assert_eq!(comment(&library), Some("Great intro".into()));
        assert!(library.copy_notes("/a", "/b"));
        assert_eq!(library.notes().get("/b").unwrap().rating, Some(4));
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
