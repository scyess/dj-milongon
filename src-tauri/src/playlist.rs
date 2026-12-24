//! M3U and M3U8 playlists (milestone 12): the only code that writes and
//! reads them (`read`), and groups an imported one's tracks (`group`). A playlist is a list of files in play order; the
//! extended form adds a header (`#EXTM3U`), the playlist's name
//! (`#PLAYLIST:`) and each entry's length and "Artist - Title"
//! (`#EXTINF:`), which is all a milonga shares with it. Both formats are
//! written in UTF-8 (the owner's choice, 2026-12-23: a `.m3u` in the
//! system's older encoding can't hold every file name). Pure, but for
//! asking which drive a folder is on (`same_volume`) and writing the file
//! (`save`); it uses nothing else of the app's but `files`.

pub mod group;
pub mod read;

use std::fmt::Write as _;
use std::io;
use std::path::{Component, Path, PathBuf};

/// One entry of a playlist: a file, and what the extended form says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    /// Its length in seconds, if known.
    pub seconds: Option<u32>,
    /// Its artist: in a milonga, the orchestra.
    pub artist: Option<String>,
    pub title: String,
}

/// The two formats: only their extension differs (both UTF-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PlaylistFormat {
    M3u8,
    M3u,
}

impl PlaylistFormat {
    fn extension(self) -> &'static str {
        match self {
            PlaylistFormat::M3u8 => "m3u8",
            PlaylistFormat::M3u => "m3u",
        }
    }
}

/// `path` with `format`'s extension added, unless it has a playlist's
/// already (the DJ may type either): never another kind of file's name
/// (a Save dialog's filter is only a suggestion), so a milonga or an audio
/// file is never written over.
pub fn with_extension(path: &Path, format: PlaylistFormat) -> PathBuf {
    let is_playlist = path.extension().is_some_and(|ext| {
        [PlaylistFormat::M3u8, PlaylistFormat::M3u]
            .iter()
            .any(|f| ext.eq_ignore_ascii_case(f.extension()))
    });
    if is_playlist {
        return path.to_owned();
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(format.extension());
    PathBuf::from(name)
}

/// How the files are named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paths {
    /// Each file's full path.
    Full,
    /// From the playlist's folder (`../Music/…`), so the two can move
    /// together; a file on another drive keeps its full path.
    Relative,
}

/// A playlist's text, and the entries left out of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    /// Entries whose file's name has a line break, which no playlist can
    /// hold (a file's name is never changed: it would name another).
    pub left_out: usize,
}

/// The playlist's text: `name` (the milonga's) and `entries` in order, the
/// files named as `paths` says, from `folder` (the playlist's), a file
/// on a drive `same_volume` says isn't the folder's keeping its full path.
/// Lines end in `\n`, as most players write them; every player reads it.
pub fn write(
    name: &str,
    entries: &[Entry],
    paths: Paths,
    folder: &Path,
    same_volume: impl Fn(&Path, &Path) -> bool,
) -> Written {
    let mut text = String::from("#EXTM3U\n");
    let mut left_out = 0;
    let name = one_line(name);
    if !name.is_empty() {
        let _ = writeln!(text, "#PLAYLIST:{name}");
    }
    for entry in entries {
        if entry.path.contains(['\r', '\n']) {
            left_out += 1;
            continue;
        }
        let file = Path::new(&entry.path);
        let named = match paths {
            Paths::Full => None,
            Paths::Relative => relative_path(file, folder, &same_volume),
        };
        let seconds = entry.seconds.map_or(-1, i64::from);
        let title = one_line(&entry.title);
        let shown = match entry.artist.as_deref().map(one_line) {
            Some(artist) if !artist.is_empty() => format!("{artist} - {title}"),
            _ => title,
        };
        let _ = writeln!(text, "#EXTINF:{seconds},{shown}");
        let _ = writeln!(text, "{}", named.as_deref().unwrap_or(&entry.path));
    }
    Written { text, left_out }
}

/// `text` on one line: a line break in a tag would start a new entry.
fn one_line(text: &str) -> String {
    text.split(['\r', '\n'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

/// `file`'s path from `folder` (both absolute), with `..` for each folder
/// up, written with `/` (which every system's players read, so a playlist
/// made on Windows plays on a Mac): none if `same_volume` says they're on
/// different drives, or on Windows if they start differently (a drive
/// letter, a share). A name starting with `#` (a comment's mark) starts
/// with `./`.
pub fn relative_path(
    file: &Path,
    folder: &Path,
    same_volume: impl Fn(&Path, &Path) -> bool,
) -> Option<String> {
    if !file.is_absolute() || !folder.is_absolute() || !same_volume(file, folder) {
        return None;
    }
    let file: Vec<Component> = file.components().collect();
    let folder: Vec<Component> = folder.components().collect();
    if file.first() != folder.first() {
        return None;
    }
    let shared = file.iter().zip(&folder).take_while(|(a, b)| a == b).count();
    let ups = (shared..folder.len()).map(|_| "..".to_owned());
    let downs = file[shared..]
        .iter()
        .map(|part| part.as_os_str().to_string_lossy().into_owned());
    let relative = ups.chain(downs).collect::<Vec<_>>().join("/");
    Some(if relative.starts_with('#') {
        format!("./{relative}")
    } else {
        relative
    })
}

/// Whether `file` (or, if it's missing, the nearest folder above it that
/// exists) is on the same drive as `folder`. On macOS and Linux every path
/// starts at `/`, so it asks the system; on Windows a path's drive letter
/// or share says it (`relative_path` compares them).
pub fn same_volume(file: &Path, folder: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let device = |path: &Path| {
            path.ancestors()
                .find_map(|there| std::fs::metadata(there).ok())
                .map(|meta| meta.dev())
        };
        matches!((device(file), device(folder)), (Some(a), Some(b)) if a == b)
    }
    #[cfg(not(unix))]
    {
        let _ = (file, folder);
        true
    }
}

/// Writes the playlist's `text` to `path`, safely (`files::replace_file`):
/// a playlist already there is replaced only once all of it is written.
pub fn save(path: &Path, text: &str) -> io::Result<()> {
    crate::files::replace_file(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, seconds: Option<u32>, artist: Option<&str>, title: &str) -> Entry {
        Entry {
            path: path.into(),
            seconds,
            artist: artist.map(Into::into),
            title: title.into(),
        }
    }

    const ONE_DRIVE: fn(&Path, &Path) -> bool = |_, _| true;

    /// An absolute path on this system, from its parts.
    fn absolute(parts: &[&str]) -> PathBuf {
        let mut path = if cfg!(windows) {
            PathBuf::from("C:\\")
        } else {
            PathBuf::from("/")
        };
        for part in parts {
            path.push(part);
        }
        path
    }

    #[test]
    fn a_playlist_lists_each_file_with_its_length_artist_and_title() {
        let entries = [
            entry(
                "/Music/Pugliese/Recuerdo.mp3",
                Some(181),
                Some("Osvaldo Pugliese"),
                "Recuerdo",
            ),
            entry("/Music/Cortinas/Fanfare.mp3", None, None, "Fanfare"),
            entry("/Music/a.mp3", Some(1), Some("Pugliese"), ""),
        ];
        let written = write(
            "Saturday",
            &entries,
            Paths::Full,
            Path::new("/P"),
            ONE_DRIVE,
        );
        assert_eq!(
            written.text,
            "#EXTM3U\n\
             #PLAYLIST:Saturday\n\
             #EXTINF:181,Osvaldo Pugliese - Recuerdo\n\
             /Music/Pugliese/Recuerdo.mp3\n\
             #EXTINF:-1,Fanfare\n\
             /Music/Cortinas/Fanfare.mp3\n\
             #EXTINF:1,Pugliese - \n\
             /Music/a.mp3\n"
        );
        assert_eq!(written.left_out, 0);
    }

    #[test]
    fn line_breaks_in_tags_never_start_an_entry_and_a_file_named_with_one_is_left_out() {
        let entries = [
            entry("/m/a.mp3", Some(1), Some(" \n"), "Line one\r\nline two"),
            entry("/m/two\nlines.mp3", None, None, "x"),
        ];
        let written = write(" ", &entries, Paths::Full, Path::new("/"), ONE_DRIVE);
        assert_eq!(
            written,
            Written {
                text: "#EXTM3U\n#EXTINF:1,Line one line two\n/m/a.mp3\n".into(),
                left_out: 1,
            }
        );
    }

    #[test]
    fn paths_can_be_relative_to_the_playlists_folder_always_with_slashes() {
        let folder = absolute(&["Music", "Playlists"]);
        let near = absolute(&["Music", "Playlists", "Pugliese", "Recuerdo.mp3"]);
        let up = absolute(&["Music", "Cortinas", "Fanfare.mp3"]);
        let beside = absolute(&["Music", "a.mp3"]);
        let relative = |file: &Path| relative_path(file, &folder, ONE_DRIVE);
        assert_eq!(relative(&near).as_deref(), Some("Pugliese/Recuerdo.mp3"));
        assert_eq!(relative(&up).as_deref(), Some("../Cortinas/Fanfare.mp3"));
        assert_eq!(relative(&beside).as_deref(), Some("../a.mp3"));
        assert_eq!(relative(Path::new("relative.mp3")), None);
        // A name a player would take for a comment.
        let hashed = absolute(&["Music", "Playlists", "#1 Tangos", "a.mp3"]);
        assert_eq!(relative(&hashed).as_deref(), Some("./#1 Tangos/a.mp3"));

        let entries = [entry(&up.to_string_lossy(), None, None, "Fanfare")];
        let written = write("", &entries, Paths::Relative, &folder, ONE_DRIVE);
        assert_eq!(
            written.text,
            "#EXTM3U\n#EXTINF:-1,Fanfare\n../Cortinas/Fanfare.mp3\n"
        );
    }

    #[test]
    fn a_file_on_another_drive_keeps_its_full_path() {
        let folder = absolute(&["Volumes", "USB", "Playlists"]);
        let file = absolute(&["Users", "dj", "Music", "a.mp3"]);
        let another = |_: &Path, _: &Path| false;
        assert_eq!(relative_path(&file, &folder, another), None);
        let entries = [entry(&file.to_string_lossy(), None, None, "a")];
        let written = write("", &entries, Paths::Relative, &folder, another);
        assert!(
            written
                .text
                .ends_with(&format!("{}\n", file.to_string_lossy()))
        );
    }

    #[test]
    fn a_folder_is_on_its_own_drive_and_a_missing_file_on_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone").join("a.mp3");
        assert!(same_volume(&missing, dir.path()));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_another_drive_or_share_keeps_its_full_path() {
        let folder = Path::new("C:\\Playlists");
        assert_eq!(
            relative_path(Path::new("D:\\Music\\a.mp3"), folder, ONE_DRIVE),
            None
        );
        let share = Path::new("\\\\server\\music\\Playlists");
        assert_eq!(
            relative_path(Path::new("\\\\server\\music\\a.mp3"), share, ONE_DRIVE).as_deref(),
            Some("../a.mp3")
        );
        assert_eq!(
            relative_path(Path::new("\\\\other\\music\\a.mp3"), share, ONE_DRIVE),
            None
        );
    }

    #[test]
    fn a_playlist_gets_its_formats_extension_unless_it_has_a_playlists() {
        let named = |path: &str, format| with_extension(Path::new(path), format);
        assert_eq!(
            named("/p/Saturday", PlaylistFormat::M3u8),
            Path::new("/p/Saturday.m3u8")
        );
        assert_eq!(
            named("/p/Saturday.M3U", PlaylistFormat::M3u8),
            Path::new("/p/Saturday.M3U")
        );
        assert_eq!(
            named("/p/Sat.m3u8", PlaylistFormat::M3u),
            Path::new("/p/Sat.m3u8")
        );
        assert_eq!(
            named("/p/Saturday.milonga", PlaylistFormat::M3u),
            Path::new("/p/Saturday.milonga.m3u")
        );
    }

    #[test]
    fn a_playlist_is_saved_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.m3u8");
        save(&path, "#EXTM3U\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "#EXTM3U\n");
    }
}
