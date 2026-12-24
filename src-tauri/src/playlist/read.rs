//! Reading an M3U or M3U8 playlist (milestone 12, import): its files in
//! order, the name it gives itself (`#PLAYLIST:`), and what each entry's
//! `#EXTINF:` says of it ("Artist - Title"), which stands in for a missing
//! file's tags. Pure: the caller reads the bytes.

use std::path::{Component, Path, PathBuf};

/// One entry: its file, and the artist and title its `#EXTINF:` gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub artist: Option<String>,
    pub title: Option<String>,
}

/// What a playlist holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Playlist {
    /// The name it gives itself, if any.
    pub name: Option<String>,
    pub entries: Vec<Listed>,
    /// Entries that aren't files (a web address: a stream).
    pub skipped: usize,
}

impl Playlist {
    /// Its name: the one it gives itself, else its `file`'s (without the
    /// extension).
    pub fn name_or_file(&self, file: &Path) -> String {
        (self.name.clone())
            .or_else(|| {
                file.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Imported playlist".to_owned())
    }
}

/// The playlist in `bytes`, its relative paths read from `folder` (its
/// own). UTF-8 (a leading byte-order mark ignored); a line that isn't valid
/// UTF-8 is read as Windows Latin-1, the older `.m3u`'s usual encoding (line
/// by line: one stray byte doesn't spoil the rest). Lines end at `\n`,
/// `\r\n` or `\r` (the old Mac's).
pub fn read(bytes: &[u8], folder: &Path) -> Playlist {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut playlist = Playlist::default();
    let mut said: Option<(Option<String>, Option<String>)> = None;
    for line in bytes.split(|&b| b == b'\n' || b == b'\r').map(decode) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("#PLAYLIST:") {
            playlist.name = Some(name.trim().to_owned()).filter(|name| !name.is_empty());
        } else if let Some(info) = line.strip_prefix("#EXTINF:") {
            said = Some(extinf(info));
        } else if line.starts_with('#') {
            // Another directive, or a comment.
        } else {
            let (artist, title) = said.take().unwrap_or_default();
            match entry_path(line, folder) {
                Some(path) => playlist.entries.push(Listed {
                    path,
                    artist,
                    title,
                }),
                None => playlist.skipped += 1,
            }
        }
    }
    playlist
}

/// A line's `bytes` as text: UTF-8, or else Windows Latin-1 (code page
/// 1252). Neither has `\n` or `\r` inside another character, so the lines
/// split before decoding.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

/// A byte of Windows Latin-1: Latin-1 but for 0x80–0x9F, where Windows put
/// curly quotes, dashes, the euro sign and some letters.
fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
        '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{FFFD}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// An `#EXTINF:` line's artist and title: "181,Osvaldo Pugliese - Recuerdo"
/// (attributes before the comma, as some players write, are passed over).
fn extinf(info: &str) -> (Option<String>, Option<String>) {
    let Some((_, shown)) = info.split_once(',') else {
        return (None, None);
    };
    let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    match shown.split_once(" - ") {
        Some((artist, title)) => (text(artist), text(title)),
        None => (None, text(shown)),
    }
}

/// An entry's file: a path (relative ones from `folder`) or a `file:`
/// address. None for anything else (a web address).
fn entry_path(line: &str, folder: &Path) -> Option<String> {
    if let Some(address) = file_address(line) {
        return from_file_address(address);
    }
    if has_scheme(line) {
        return None;
    }
    if is_absolute(line) {
        // On Windows, as Explorer and the library write it: `C:\…`.
        return Some(if cfg!(windows) {
            line.replace('/', "\\")
        } else {
            line.to_owned()
        });
    }
    // From a playlist made on Windows, on a Mac: its folders split at `\`.
    let relative = if cfg!(windows) {
        line.to_owned()
    } else {
        line.replace('\\', "/")
    };
    Some(tidy(&folder.join(relative)).to_string_lossy().into_owned())
}

/// A web address (`http://`, `https://`, `rtsp://`…), not a file: a
/// scheme's letters, then "://" (a Windows drive letter has only ":\").
fn has_scheme(line: &str) -> bool {
    line.split_once("://").is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// A full path, here or on another system: `/…`, `C:\…`, `C:/…`, `\\server\…`.
fn is_absolute(line: &str) -> bool {
    let bytes = line.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    line.starts_with('/') || line.starts_with("\\\\") || drive || Path::new(line).is_absolute()
}

/// What follows `file:` (any case: schemes ignore it), if `line` is a
/// file's address.
fn file_address(line: &str) -> Option<&str> {
    let (scheme, rest) = line.split_at_checked(5)?;
    scheme.eq_ignore_ascii_case("file:").then_some(rest)
}

/// A `file:` address's path as this system writes it: `file:///Users/…`,
/// `file://localhost/Users/…` and `file:/Users/…` (as Java writes it) are
/// this computer's; `file://server/share/…` is a shared folder's
/// (`\\server\share\…` on Windows), and on Windows `file:///C:/Music/a.mp3`
/// is `C:\Music\a.mp3`. None for a relative one.
fn from_file_address(rest: &str) -> Option<String> {
    let path = match rest.strip_prefix("//") {
        Some(after) => {
            let (host, path) = after.split_at(after.find('/').unwrap_or(after.len()));
            if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
                path.to_owned()
            } else {
                format!("//{host}{path}")
            }
        }
        None if rest.starts_with('/') => rest.to_owned(),
        None => return None,
    };
    let path = percent_decoded(&path);
    if path.is_empty() {
        return None;
    }
    Some(if cfg!(windows) {
        let path = match path.as_bytes() {
            [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
            _ => &path,
        };
        path.replace('/', "\\")
    } else {
        path
    })
}

/// `%20`-style escapes decoded (as UTF-8; a broken escape is kept as it is).
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                // Two hex digits: one byte, below 256.
                out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `path` without `.` and with `..` taken back where it can be, as written
/// (not following links: the file may be missing). Above the root is the
/// root.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match tidy.components().next_back() {
                Some(Component::Normal(_)) => {
                    tidy.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => tidy.push(".."),
            },
            other => tidy.push(other.as_os_str()),
        }
    }
    tidy
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An absolute folder on this system, from its parts.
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

    /// A full path as this system writes it: on Windows, `/Music/a.mp3`
    /// is read as `\Music\a.mp3` (as the library keys it).
    fn native(path: &str) -> String {
        if cfg!(windows) {
            path.replace('/', "\\")
        } else {
            path.to_owned()
        }
    }

    /// An entry, its path as this system writes it.
    fn listed(path: &str, artist: Option<&str>, title: Option<&str>) -> Listed {
        Listed {
            path: native(path),
            artist: artist.map(Into::into),
            title: title.map(Into::into),
        }
    }

    #[test]
    fn an_extended_playlist_gives_its_name_and_each_files_artist_and_title() {
        let text = "\u{FEFF}#EXTM3U\r\n\
                    #PLAYLIST: Saturday \r\n\
                    #EXTINF:181,Osvaldo Pugliese - Recuerdo\r\n\
                    /Music/Recuerdo.mp3\r\n\
                    \r\n\
                    # a comment\r\n\
                    #EXTINF:-1 tvg-id=\"x\",Fanfare\r\n\
                    /Music/Fanfare.mp3\r\n\
                    /Music/Plain.mp3\r\n\
                    https://radio.example/stream\r\n";
        let playlist = read(text.as_bytes(), Path::new("/Playlists"));
        assert_eq!(playlist.name.as_deref(), Some("Saturday"));
        assert_eq!(
            playlist.entries,
            [
                listed(
                    "/Music/Recuerdo.mp3",
                    Some("Osvaldo Pugliese"),
                    Some("Recuerdo")
                ),
                listed("/Music/Fanfare.mp3", None, Some("Fanfare")),
                listed("/Music/Plain.mp3", None, None),
            ]
        );
        assert_eq!(playlist.skipped, 1);
    }

    #[test]
    fn an_extinf_belongs_to_the_next_entry_only() {
        let text = "#EXTINF:1,Fresedo - Vida mía\n\
                    https://radio.example/stream\n\
                    /Music/a.mp3\n\
                    #EXTINF:no comma\n\
                    /Music/b.mp3\n";
        let playlist = read(text.as_bytes(), Path::new("/"));
        assert_eq!(
            playlist.entries,
            [
                listed("/Music/a.mp3", None, None),
                listed("/Music/b.mp3", None, None)
            ]
        );
        assert_eq!(playlist.skipped, 1);
    }

    #[test]
    fn a_playlist_is_named_by_itself_else_by_its_file() {
        let file = Path::new("/p/Friday night.m3u8");
        let named = Playlist {
            name: Some("Saturday".into()),
            ..Playlist::default()
        };
        assert_eq!(named.name_or_file(file), "Saturday");
        assert_eq!(Playlist::default().name_or_file(file), "Friday night");
        assert_eq!(
            Playlist::default().name_or_file(Path::new("")),
            "Imported playlist"
        );
    }

    #[test]
    fn relative_paths_are_read_from_the_playlists_folder() {
        let folder = absolute(&["Music", "Playlists"]);
        let text = "Pugliese/Recuerdo.mp3\n../Cortinas/Fanfare.mp3\n./#1 Tangos/a.mp3\n\
             ..\\Win\\b.mp3\n../../../../Top.mp3\n";
        let playlist = read(text.as_bytes(), &folder);
        let expected = [
            absolute(&["Music", "Playlists", "Pugliese", "Recuerdo.mp3"]),
            absolute(&["Music", "Cortinas", "Fanfare.mp3"]),
            absolute(&["Music", "Playlists", "#1 Tangos", "a.mp3"]),
            absolute(&["Music", "Win", "b.mp3"]),
            // Above the root is the root.
            absolute(&["Top.mp3"]),
        ];
        let paths: Vec<PathBuf> = playlist
            .entries
            .iter()
            .map(|e| PathBuf::from(&e.path))
            .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn file_addresses_are_decoded_and_another_systems_full_paths_kept() {
        let text = "file:///Users/dj/Music/El%20Adi%C3%B3s.mp3\n\
                    file://localhost/Users/dj/a%2.mp3\n\
                    C:\\Music\\Tango.mp3\n\
                    \\\\server\\music\\b.mp3\n";
        let playlist = read(text.as_bytes(), Path::new("/p"));
        let paths: Vec<&str> = playlist.entries.iter().map(|e| e.path.as_str()).collect();
        let (adios, broken) = if cfg!(windows) {
            ("\\Users\\dj\\Music\\El Adiós.mp3", "\\Users\\dj\\a%2.mp3")
        } else {
            ("/Users/dj/Music/El Adiós.mp3", "/Users/dj/a%2.mp3")
        };
        assert_eq!(
            paths,
            [
                adios,
                broken,
                "C:\\Music\\Tango.mp3",
                "\\\\server\\music\\b.mp3"
            ]
        );
    }

    #[test]
    fn file_addresses_are_read_in_every_form() {
        let text = "file:/Users/dj/a.mp3\n\
                    FILE:///Users/dj/b.mp3\n\
                    file://LOCALHOST/Users/dj/c.mp3\n\
                    file://server/share/d%20e.mp3\n\
                    file:relative.mp3\n\
                    file://\n";
        let playlist = read(text.as_bytes(), Path::new("/p"));
        let paths: Vec<&str> = playlist.entries.iter().map(|e| e.path.as_str()).collect();
        let expected = if cfg!(windows) {
            [
                "\\Users\\dj\\a.mp3",
                "\\Users\\dj\\b.mp3",
                "\\Users\\dj\\c.mp3",
                "\\\\server\\share\\d e.mp3",
            ]
        } else {
            [
                "/Users/dj/a.mp3",
                "/Users/dj/b.mp3",
                "/Users/dj/c.mp3",
                "//server/share/d e.mp3",
            ]
        };
        assert_eq!(paths, expected);
        assert_eq!(playlist.skipped, 2);
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_full_path_is_written_with_backslashes() {
        let playlist = read(
            b"file:///C:/Music/a%20b.mp3\nC:/Music/c.mp3\n",
            Path::new("C:\\p"),
        );
        let paths: Vec<&str> = playlist.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["C:\\Music\\a b.mp3", "C:\\Music\\c.mp3"]);
    }

    #[test]
    fn a_file_that_isnt_utf8_is_read_as_windows_latin1() {
        // "Pasión – Ñ.mp3" in Windows-1252: ó 0xF3, en dash 0x96, Ñ 0xD1.
        let bytes = b"#EXTINF:1,Pasi\xF3n \x96 \xD1\n/Music/Pasi\xF3n.mp3\n";
        let playlist = read(bytes, Path::new("/"));
        assert_eq!(
            playlist.entries,
            [listed("/Music/Pasión.mp3", None, Some("Pasión – Ñ"))]
        );
        assert_eq!(windows_1252(0x81), '\u{FFFD}');
        assert_eq!(windows_1252(0x80), '€');
    }

    #[test]
    fn each_line_is_decoded_on_its_own_and_old_mac_line_ends_split() {
        // A UTF-8 line, then a stray Latin-1 one: the first stays as it is.
        let bytes = b"/Music/Pasi\xC3\xB3n.mp3\r/Music/Caf\xE9.mp3\r";
        let playlist = read(bytes, Path::new("/"));
        let paths: Vec<&str> = playlist.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [native("/Music/Pasión.mp3"), native("/Music/Café.mp3")]
        );
    }

    #[test]
    fn only_web_addresses_are_skipped() {
        assert!(has_scheme("http://x/y.mp3"));
        assert!(has_scheme("rtsp://x"));
        assert!(!has_scheme("C://odd"));
        assert!(!has_scheme("/Music/a.mp3"));
    }
}
