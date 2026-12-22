//! "Try to find missing files" (milestone 10, item 4): looks for each
//! missing file, by its name, in a folder the DJ chooses and its
//! subfolders. Several files of that name: the one whose folders best match
//! the missing path's, counted from the file upwards (for
//! `/files/songs/Tango.mp3`, `/randomdir/songs/Tango.mp3` beats
//! `/myfiles/Tango.mp3`); a tie is left alone, as a guess could pick the
//! wrong recording.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use icu_normalizer::ComposingNormalizerBorrowed;

use super::scan::find_audio_files;

/// Whether names are compared ignoring case: as the file system does, on a
/// Mac (as usually set up) and Windows; not on Linux.
const IGNORE_CASE: bool = cfg!(any(target_os = "macos", windows));

/// What the search found, for each missing path asked about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// Missing path → the file found for it.
    pub moves: Vec<(String, String)>,
    /// Missing paths with no file of their name.
    pub not_found: Vec<String>,
    /// Missing paths with several files of their name, none a better match.
    pub unclear: Vec<String>,
}

/// Looks for each of `missing` under `folder` (hidden files and folders
/// skipped, as when dropping). Slow for a big folder: no lock may be held.
pub fn find_missing(missing: &[String], folder: &Path) -> Found {
    choose(missing, &find_audio_files(folder))
}

/// The choice, among the files listed: see the module's rules.
fn choose(missing: &[String], files: &[PathBuf]) -> Found {
    // The files by name (as compared), for each missing one to find its
    // candidates. A path that isn't valid UTF-8 can't be kept in a
    // milonga: left out.
    let mut by_name: HashMap<String, Vec<(Vec<String>, &str)>> = HashMap::new();
    for file in files {
        let keys: Vec<String> = local_parts(file).iter().map(|part| key(part)).collect();
        if let (Some(name), Some(path)) = (keys.last(), file.to_str()) {
            by_name.entry(name.clone()).or_default().push((keys, path));
        }
    }
    let mut found = Found::default();
    for path in missing {
        let wanted: Vec<String> = written_parts(path).iter().map(|part| key(part)).collect();
        let candidates = wanted
            .last()
            .and_then(|name| by_name.get(name))
            .map_or(&[][..], Vec::as_slice);
        let scored: Vec<(usize, &str)> = candidates
            .iter()
            .map(|(keys, file)| (matching_folders(&wanted, keys), *file))
            .collect();
        let best = scored.iter().map(|(score, _)| *score).max();
        let mut winners = scored.iter().filter(|(score, _)| Some(*score) == best);
        match (winners.next(), winners.next()) {
            (None, _) => found.not_found.push(path.clone()),
            (Some(_), Some(_)) => found.unclear.push(path.clone()),
            (Some((_, file)), None) => found.moves.push((path.clone(), (*file).to_owned())),
        }
    }
    found
}

/// How many folders match (names as compared, [`key`]), counting from the
/// file's own folder upwards and stopping at the first that doesn't.
fn matching_folders(wanted: &[String], candidate: &[String]) -> usize {
    // The folders: every name but the last (a view, like Java's subList).
    // A function, not a closure: it returns part of what it's given.
    fn folders(keys: &[String]) -> &[String] {
        keys.split_last().map_or(&[], |(_, rest)| rest)
    }
    folders(wanted)
        .iter()
        .rev()
        .zip(folders(candidate).iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

/// A name as compared: its accents written one way (Unicode's NFC: a Mac
/// drive may name "Corazón" with the accent as a separate mark, Windows
/// with "ó"), and in lower case where the file system ignores case.
fn key(name: &str) -> String {
    let name = ComposingNormalizerBorrowed::new_nfc().normalize(name);
    if IGNORE_CASE {
        name.to_lowercase()
    } else {
        name.into_owned()
    }
}

/// A path's file name, as the milonga wrote it (on any system).
pub fn written_name(path: &str) -> String {
    written_parts(path).pop().unwrap_or_default()
}

/// The names in a path as the milonga wrote it, perhaps on another system:
/// split at `/` and `\` both (a milonga made on Windows, opened on a Mac).
fn written_parts(path: &str) -> Vec<String> {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The folder and file names of a path on this system.
fn local_parts(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn files(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    fn missing(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn the_file_whose_folders_match_best_is_chosen() {
        let found = choose(
            &missing(&["/files/songs/Tango.mp3"]),
            &files(&[
                "/myfiles/Tango.mp3",
                "/randomdir/songs/Tango.mp3",
                "/x/Other.mp3",
            ]),
        );
        assert_eq!(
            found.moves,
            [(
                "/files/songs/Tango.mp3".to_owned(),
                "/randomdir/songs/Tango.mp3".to_owned()
            )]
        );
        assert!(found.not_found.is_empty() && found.unclear.is_empty());
    }

    #[test]
    fn folders_count_only_while_they_match_from_the_file_upwards() {
        // "music" matches higher up, but "b" breaks the run first.
        let found = choose(
            &missing(&["/music/a/songs/T.mp3"]),
            &files(&["/music/b/T.mp3", "/other/a/songs/T.mp3"]),
        );
        assert_eq!(found.moves[0].1, "/other/a/songs/T.mp3");
    }

    #[test]
    fn a_tie_is_left_alone_and_a_missing_name_not_found() {
        let found = choose(
            &missing(&["/old/songs/Tango.mp3", "/old/Gone.mp3", ""]),
            &files(&["/a/songs/Tango.mp3", "/b/songs/Tango.mp3"]),
        );
        assert!(found.moves.is_empty());
        assert_eq!(found.unclear, ["/old/songs/Tango.mp3"]);
        assert_eq!(found.not_found, ["/old/Gone.mp3", ""]);
    }

    #[test]
    fn a_milonga_from_windows_is_repaired_on_any_system() {
        let found = choose(
            &missing(&[r"C:\Music\Fresedo\Canto.mp3"]),
            &files(&[
                "/Volumes/Tango/Fresedo/Canto.mp3",
                "/Volumes/Tango/Canto.mp3",
            ]),
        );
        assert_eq!(found.moves[0].1, "/Volumes/Tango/Fresedo/Canto.mp3");
    }

    #[test]
    fn names_ignore_case_where_the_file_system_does() {
        let found = choose(
            &missing(&["/old/SONGS/tango.MP3"]),
            &files(&["/new/songs/Tango.mp3"]),
        );
        if IGNORE_CASE {
            assert_eq!(found.moves[0].1, "/new/songs/Tango.mp3");
        } else {
            assert_eq!(found.not_found, ["/old/SONGS/tango.MP3"]);
        }
    }

    #[test]
    fn accents_match_however_they_are_written() {
        // "ó" as one character (Windows), and as "o" and an accent mark (a
        // Mac drive), in the folder and in the name.
        let found = choose(
            &missing(&["/old/Canci\u{f3}n/Coraz\u{f3}n.mp3"]),
            &files(&[
                "/new/Cancio\u{301}n/Corazo\u{301}n.mp3",
                "/new/Other/Corazo\u{301}n.mp3",
            ]),
        );
        assert_eq!(found.moves[0].1, "/new/Cancio\u{301}n/Corazo\u{301}n.mp3");
    }

    #[test]
    fn with_no_folder_matching_it_is_a_tie_unless_one_file_alone() {
        // A file right in the chosen folder: no folders to match.
        let found = choose(&missing(&["/a/b/c/T.mp3"]), &files(&["/T.mp3"]));
        assert_eq!(found.moves[0].1, "/T.mp3");
        let found = choose(&missing(&["/a/b/c/T.mp3"]), &files(&["/T.mp3", "/x/T.mp3"]));
        assert_eq!(found.unclear, ["/a/b/c/T.mp3"]);
    }

    #[test]
    fn files_are_looked_for_in_the_folder_and_its_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("Tango").join("Fresedo");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("Canto.mp3"), b"").unwrap();
        fs::write(dir.path().join(".Canto.mp3"), b"").unwrap();
        let found = find_missing(&missing(&["/old/Fresedo/Canto.mp3"]), dir.path());
        let expected = nested.join("Canto.mp3");
        // The temporary folder may be reached through a link (macOS'
        // /var → /private/var): compare the files themselves.
        assert_eq!(
            fs::canonicalize(&found.moves[0].1).unwrap(),
            fs::canonicalize(expected).unwrap()
        );
    }
}
