//! Finds audio files inside folders dropped on the milonga.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
    find_audio_files_in(source, true)
}

/// [`find_audio_files`], in `source`'s subfolders too or not
/// (`subfolders`: a folder's own tracks only, the library's "Add Music"
/// when the DJ says so).
pub fn find_audio_files_in(source: &Path, subfolders: bool) -> Vec<PathBuf> {
    /// Never stopped.
    static ON: AtomicBool = AtomicBool::new(false);
    let mut files: Vec<PathBuf> = audio_files_in(source, subfolders, &ON).collect();
    files.sort();
    files
}

/// [`find_audio_files_in`]'s files, as they're found (in the folders'
/// order, not sorted): a long search (a big library's import) can say how
/// far it got; it ends at once once `stop` is set (a folder of thousands
/// of other files too: every entry is pruned).
pub fn audio_files_in<'a>(
    source: &Path,
    subfolders: bool,
    stop: &'a AtomicBool,
) -> impl Iterator<Item = PathBuf> + 'a {
    WalkDir::new(source)
        .follow_links(true)
        .max_depth(if subfolders { usize::MAX } else { 1 })
        .into_iter()
        // `filter_entry` prunes: returning false for a folder skips its whole subtree.
        // Depth 0 is the dropped item itself, which the DJ chose, so it's never hidden.
        .filter_entry(move |entry| {
            !stop.load(Ordering::Relaxed) && (entry.depth() == 0 || !is_hidden(entry))
        })
        // Unreadable entries (permissions, loops) are skipped, not fatal.
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && is_audio_file(entry.path()))
        .map(DirEntry::into_path)
}

/// Hidden: named with a dot, or on Windows marked hidden or a system's
/// (a drive's `$RECYCLE.BIN`, `System Volume Information`).
fn is_hidden(entry: &DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.') || hidden_by_system(entry)
}

#[cfg(windows)]
fn hidden_by_system(entry: &DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    entry
        .metadata()
        .is_ok_and(|metadata| metadata.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(not(windows))]
fn hidden_by_system(_entry: &DirEntry) -> bool {
    false
}

/// Whether `path` is a folder with tracks in its subfolders (not hidden
/// ones, which a scan skips anyway): the library asks then whether to add
/// those too. A subfolder with none (an album's `Artwork`) changes nothing,
/// so isn't asked about. Stops at the first track found.
pub fn has_subfolder_tracks(path: &Path) -> bool {
    WalkDir::new(path)
        .follow_links(true)
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !is_hidden(entry))
        .filter_map(Result::ok)
        .any(|entry| {
            entry.depth() >= 2 && entry.file_type().is_file() && is_audio_file(entry.path())
        })
}

/// Those of `paths` that are folders with tracks in their subfolders.
pub fn nested_folders(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|path| has_subfolder_tracks(Path::new(path)))
        .collect()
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
    fn a_folders_own_tracks_alone_and_whether_its_subfolders_have_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("Pugliese/Recuerdo.mp3"));
        touch(&root.join("Pugliese/1944/Remastered/La yumba.mp3"));
        touch(&root.join("Pugliese/.hidden/x.mp3"));
        touch(&root.join("Di Sarli/Bahía Blanca.mp3"));
        touch(&root.join("Di Sarli/.cache/y.mp3"));
        touch(&root.join("Di Sarli/Artwork/cover.jpg"));
        let pugliese = root.join("Pugliese");
        assert_eq!(
            find_audio_files_in(&pugliese, false),
            vec![pugliese.join("Recuerdo.mp3")]
        );
        assert_eq!(find_audio_files_in(&pugliese, true).len(), 2);
        assert!(has_subfolder_tracks(&pugliese), "two levels down");
        assert!(
            !has_subfolder_tracks(&root.join("Di Sarli")),
            "a hidden one's, and artwork"
        );
        assert!(
            !has_subfolder_tracks(&pugliese.join("Recuerdo.mp3")),
            "a file"
        );
        assert!(!has_subfolder_tracks(&root.join("gone")));
        let path = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(
            nested_folders(vec![path(&pugliese), path(&root.join("Di Sarli"))]),
            [path(&pugliese)]
        );
    }

    #[test]
    fn a_missing_path_yields_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_audio_files(&dir.path().join("unplugged")).is_empty());
    }
}
