//! Finds audio files inside folders dropped on the milonga.

use std::path::{Path, PathBuf};

use walkdir::{DirEntry, WalkDir};

/// File extensions treated as audio, lowercase. These are the formats both
/// lofty (tags) and symphonia (playback, milestone 5) handle.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "aac", "wav", "ogg"];

/// Returns `true` if the path has one of the [`AUDIO_EXTENSIONS`], ignoring case.
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDIO_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

/// Lists the audio files under `source`, which may be a folder or a single file.
/// (The name is about where the search starts: whatever the DJ dropped.)
///
/// - Hidden files and folders (names starting with `.`) are skipped. This also
///   skips the `._name.mp3` metadata files macOS leaves on external drives.
/// - Symlinks are followed; walkdir detects symlink loops and reports them as
///   errors, which are skipped like unreadable folders.
/// - The result is sorted, so scans are deterministic.
pub fn find_audio_files(source: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(source)
        .follow_links(true)
        .into_iter()
        // `filter_entry` prunes: returning false for a folder skips its whole subtree.
        // Depth 0 is the dropped item itself, which the DJ chose, so it's never hidden.
        .filter_entry(|entry| entry.depth() == 0 || !is_hidden(entry))
        // Unreadable entries (permissions, loops) are skipped, not fatal.
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && is_audio_file(entry.path()))
        .map(DirEntry::into_path)
        .collect();
    files.sort();
    files
}

fn is_hidden(entry: &DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn recognizes_audio_extensions_ignoring_case() {
        assert!(is_audio_file(Path::new("/m/a.mp3")));
        assert!(is_audio_file(Path::new("/m/a.FLAC")));
        assert!(is_audio_file(Path::new("/m/a.M4a")));
        assert!(!is_audio_file(Path::new("/m/cover.jpg")));
        assert!(!is_audio_file(Path::new("/m/noext")));
        assert!(!is_audio_file(Path::new("/m/a.opus")));
    }

    #[test]
    fn finds_nested_audio_files_and_skips_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("Pugliese/1944/Recuerdo.mp3"));
        touch(&root.join("Pugliese/1944/cover.jpg"));
        touch(&root.join("Di Sarli/Bahía Blanca.FLAC"));
        touch(&root.join("Di Sarli/._Bahía Blanca.FLAC")); // macOS AppleDouble
        touch(&root.join(".Trashes/deleted.mp3"));
        touch(&root.join("notes.txt"));

        let found = find_audio_files(root);

        assert_eq!(
            found,
            vec![
                root.join("Di Sarli/Bahía Blanca.FLAC"),
                root.join("Pugliese/1944/Recuerdo.mp3"),
            ]
        );
    }

    #[test]
    fn a_single_file_source_yields_itself() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cortina.mp3");
        touch(&file);
        assert_eq!(find_audio_files(&file), vec![file]);
    }

    #[test]
    fn a_hidden_source_chosen_by_the_dj_is_still_scanned() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join(".music");
        touch(&source.join("a.mp3"));
        assert_eq!(find_audio_files(&source), vec![source.join("a.mp3")]);
    }

    #[test]
    fn a_missing_path_yields_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_audio_files(&dir.path().join("unplugged")).is_empty());
    }
}
