//! Looking at the library's files again (at each start, and after the tag
//! mapping changed): which are gone, and the tags of those changed since
//! they were read. Three parts, so the slow one holds no lock: what to look
//! at ([`Library::to_check`]), looking ([`check`]), and keeping what was
//! found ([`Library::use_checked`]).

use std::collections::VecDeque;
use std::path::Path;

use super::{Library, Stamp};
use crate::tracks::Track;
use crate::tracks::tags::{TagMapping, read_track};

/// The files to look at, each with its stamp when its tags were read.
#[derive(Debug)]
pub struct ToCheck {
    /// In the library's order; taken from the front, batch by batch.
    files: VecDeque<(String, Option<Stamp>)>,
    mapping: TagMapping,
    /// Every file's tags are read again: the tag mapping isn't the one they
    /// were read with.
    all: bool,
}

impl ToCheck {
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Every file's tags are read again (a new tag mapping).
    pub fn reads_all(&self) -> bool {
        self.all
    }

    /// Whether it still has the file at `path` to look at.
    pub fn has(&self, path: &str) -> bool {
        self.files.iter().any(|(p, _)| p == path)
    }

    /// Up to `n` of its files, to look at now (a batch: what's found is
    /// shown as it comes): those of `first` it still has first (the rows
    /// the DJ sees: give them once, they're looked for in the whole list),
    /// then the rest in order. Those taken are its no longer.
    pub fn take(&mut self, n: usize, first: &[String]) -> ToCheck {
        let mut taken = VecDeque::new();
        for path in first {
            if taken.len() == n {
                break;
            }
            if let Some(i) = self.files.iter().position(|(p, _)| p == path)
                && let Some(file) = self.files.remove(i)
            {
                taken.push_back(file);
            }
        }
        while taken.len() < n {
            let Some(file) = self.files.pop_front() else {
                break;
            };
            taken.push_back(file);
        }
        ToCheck {
            files: taken,
            mapping: self.mapping.clone(),
            all: self.all,
        }
    }
}

/// What looking at a file found.
#[derive(Debug, PartialEq)]
enum Found {
    Missing,
    Same,
    /// Changed (or read again for the mapping): its tags now.
    Read(Box<Track>, Stamp),
}

/// What [`check`] found.
#[derive(Debug)]
pub struct Checked {
    found: Vec<(String, Option<Stamp>, Found)>,
    mapping: TagMapping,
    all: bool,
    /// The last of a check's files (all of them, or its last batch): with
    /// a new mapping, the library's tags are now all read with it.
    complete: bool,
}

impl Checked {
    /// One of a check's batches, not its last: the library's tags aren't
    /// all read with a new mapping yet (one cancelled now is read again
    /// whole at the next look).
    pub fn partial(mut self) -> Self {
        self.complete = false;
        self
    }
}

/// What keeping it changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// What the page shows (a track's tags, or whether it's missing).
    pub shown: bool,
    /// What's saved (tags, stamps, the mapping): the file is written again.
    pub saved: bool,
}

impl Library {
    /// Its files, to look at with `mapping` (the DJ's now).
    pub fn to_check(&self, mapping: &TagMapping) -> ToCheck {
        ToCheck {
            files: (self.entries.iter())
                .map(|(path, entry)| (path.clone(), entry.stamp))
                .collect(),
            mapping: mapping.clone(),
            all: *mapping != self.mapping,
        }
    }

    /// Keeps what `checked` found, unless it was read with a mapping other
    /// than `mapping` (the DJ's now: another check follows). A file whose
    /// entry changed meanwhile, or went, is left as it is now.
    pub fn use_checked(&mut self, checked: Checked, mapping: &TagMapping) -> Applied {
        let mut applied = Applied::default();
        if checked.mapping != *mapping {
            return applied;
        }
        for (path, asked, found) in checked.found {
            let Some(entry) = self.entries.get_mut(&path) else {
                continue;
            };
            if entry.stamp != asked {
                continue;
            }
            match found {
                Found::Missing => {
                    applied.shown |= !entry.missing;
                    entry.missing = true;
                }
                Found::Same => {
                    applied.shown |= entry.missing;
                    entry.missing = false;
                }
                Found::Read(track, stamp) => {
                    applied.shown |= entry.missing || entry.track != *track;
                    applied.saved = true;
                    entry.track = *track;
                    entry.stamp = Some(stamp);
                    entry.missing = false;
                }
            }
        }
        if checked.all && checked.complete && self.mapping != checked.mapping {
            self.mapping = checked.mapping;
            applied.saved = true;
        }
        applied
    }
}

/// Looks at `asked`'s files: the slow part, with no lock held. A file whose
/// stamp changed (or every file, for a new mapping) has its tags read.
/// Stops, with nothing, once `stop` says so (a newer check has begun: its
/// findings would be thrown away).
pub fn check(asked: ToCheck, stop: impl Fn() -> bool) -> Option<Checked> {
    let ToCheck {
        files,
        mapping,
        all,
    } = asked;
    let mut found = Vec::with_capacity(files.len());
    for (path, before) in files {
        if stop() {
            return None;
        }
        let now = Stamp::of(Path::new(&path));
        let what = match now {
            None => Found::Missing,
            Some(now) if !all && Some(now) == before => Found::Same,
            Some(now) => Found::Read(Box::new(read_track(Path::new(&path), &mapping)), now),
        };
        found.push((path, before, what));
    }
    Some(Checked {
        found,
        mapping,
        all,
        complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::super::Entry;
    use super::super::tests::{file, track};
    use super::*;

    fn never() -> bool {
        false
    }

    /// A library of `paths`, each read when its file was as it is now.
    fn library(paths: &[&str]) -> Library {
        Library::new(
            paths.iter().map(|path| Entry {
                track: track(path, "As read"),
                stamp: Stamp::of(Path::new(path)),
                missing: false,
            }),
            TagMapping::default(),
        )
    }

    fn titles(library: &Library) -> Vec<(String, bool)> {
        (library.entries())
            .map(|e| (e.track.title.clone(), e.missing))
            .collect()
    }

    #[test]
    fn unchanged_files_are_left_gone_ones_flagged_and_changed_ones_read() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            file(&dir, "a.mp3"),
            file(&dir, "b.mp3"),
            file(&dir, "c.mp3"),
        );
        let mut library = library(&[&a, &b, &c]);
        std::fs::remove_file(&b).unwrap();
        std::fs::write(&c, b"longer than it was before").unwrap();

        let mapping = TagMapping::default();
        let asked = library.to_check(&mapping);
        assert_eq!(asked.len(), 3);
        assert!(!asked.all);
        let applied = library.use_checked(check(asked, never).unwrap(), &mapping);
        assert_eq!(
            applied,
            Applied {
                shown: true,
                saved: true
            }
        );
        // `c` read again: not audio, so titled by its file's name.
        assert_eq!(
            titles(&library),
            [
                ("As read".into(), false),
                ("As read".into(), true),
                ("c".into(), false)
            ]
        );

        // Nothing changed since: nothing to show or save.
        let applied =
            library.use_checked(check(library.to_check(&mapping), never).unwrap(), &mapping);
        assert_eq!(applied, Applied::default());

        // Back again: no longer missing (read again too, if its time
        // changed, as it may within the same millisecond).
        std::fs::write(&b, b"not really audio").unwrap();
        let applied =
            library.use_checked(check(library.to_check(&mapping), never).unwrap(), &mapping);
        assert!(applied.shown);
        assert!(!library.entries().nth(1).unwrap().missing);
    }

    #[test]
    fn a_check_stops_with_nothing_once_told_to() {
        let dir = tempfile::tempdir().unwrap();
        let a = file(&dir, "a.mp3");
        let library = library(&[&a]);
        assert!(check(library.to_check(&TagMapping::default()), || true).is_none());
    }

    #[test]
    fn a_new_mapping_reads_every_file_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let a = file(&dir, "a.mp3");
        let mut library = library(&[&a]);
        let mut mapping = TagMapping::default();
        mapping.title.clear();
        let asked = library.to_check(&mapping);
        assert!(asked.reads_all());
        let applied = library.use_checked(check(asked, never).unwrap(), &mapping);
        assert!(applied.saved);
        assert_eq!(library.mapping(), &mapping);
        assert_eq!(titles(&library), [("a".into(), false)]);
        assert!(!library.to_check(&mapping).reads_all(), "read with it now");
    }

    #[test]
    fn a_check_in_batches_takes_the_rows_seen_first_then_the_rest_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|name| file(&dir, &format!("{name}.mp3")))
            .collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let library = library(&refs);
        let mut rest = library.to_check(&TagMapping::default());
        let names = |batch: &ToCheck| -> Vec<String> {
            batch.files.iter().map(|(p, _)| p.clone()).collect()
        };
        // In view: `d`, and a path it hasn't (already looked at, say).
        let first = rest.take(2, &[paths[3].clone(), "/gone.mp3".into()]);
        assert_eq!(names(&first), [paths[3].clone(), paths[0].clone()]);
        let next = rest.take(9, &[]);
        assert_eq!(next.len(), 3);
        assert!(rest.is_empty());
    }

    #[test]
    fn a_new_mapping_is_the_librarys_only_once_its_last_batch_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (file(&dir, "a.mp3"), file(&dir, "b.mp3"));
        let mut library = library(&[&a, &b]);
        let mut mapping = TagMapping::default();
        mapping.title.clear();
        let mut rest = library.to_check(&mapping);
        let batch = check(rest.take(1, &[]), never).unwrap().partial();
        library.use_checked(batch, &mapping);
        // Cancelled now: still the old mapping, so all read again next time.
        assert!(library.to_check(&mapping).reads_all());
        library.use_checked(check(rest.take(1, &[]), never).unwrap(), &mapping);
        assert!(!library.to_check(&mapping).reads_all());
    }

    #[test]
    fn a_check_with_a_mapping_since_changed_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let a = file(&dir, "a.mp3");
        let mut library = library(&[&a]);
        std::fs::remove_file(&a).unwrap();
        let checked = check(library.to_check(&TagMapping::default()), never).unwrap();
        let mut now = TagMapping::default();
        now.title.clear();
        assert_eq!(library.use_checked(checked, &now), Applied::default());
        assert!(!library.entries().next().unwrap().missing);
    }

    #[test]
    fn an_entry_changed_or_gone_meanwhile_is_left_as_it_is_now() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (file(&dir, "a.mp3"), file(&dir, "b.mp3"));
        let mut library = library(&[&a, &b]);
        std::fs::write(&a, b"changed, and read again meanwhile").unwrap();
        std::fs::write(&b, b"changed too").unwrap();
        let mapping = TagMapping::default();
        let checked = check(library.to_check(&mapping), never).unwrap();
        // Meanwhile: `a` read again (a write-back), `b` gone from it.
        library.renew(
            &a,
            &track(&a, "Written back"),
            Stamp::of(Path::new(&a)),
            &mapping,
        );
        library.entries.remove(&b);
        library.use_checked(checked, &mapping);
        assert_eq!(titles(&library), [("Written back".into(), false)]);
    }
}
