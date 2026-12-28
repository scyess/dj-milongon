//! Reading and writing `.milonga` files. This is the only module that touches
//! the file format.
//!
//! A milonga file is YAML, with the items in play order:
//!
//! ```yaml
//! # DJ Milongón milonga
//! schemaVersion: 4
//! trackGap:            # optional; none means tracks play back to back
//!   mode: fixed        # or minimum
//!   ms: 2000
//! items:
//!   - type: tanda
//!     tracks:
//!       - path: /Music/Pugliese/Recuerdo.flac
//!       - path: /Music/Pugliese/La yumba.flac
//!         overrides:
//!           year: 1946         # or '' for no year
//!   - type: cortina
//!     path: /Music/Cortinas/Fly me to the moon.mp3
//!   - type: tanda
//!     overrides:
//!       singer: ''
//!     tracks:
//!       - path: /Music/Di Sarli/Bahía Blanca.mp3
//!   - type: cortina          # an empty slot has no path
//!   - type: tanda
//!     tracks: [...]
//! ```
//!
//! Version history (older versions stay loadable, converted on load):
//! - 1: JSON, with separate `tandas` and `cortinas` lists. JSON is valid YAML,
//!   so the same parser reads it.
//! - 2: YAML, one ordered `items` list.
//! - 3: a track's `year` override may be `''` (no year); tracks no longer have
//!   a `style` override (style is set per tanda). Version 2 files load as-is:
//!   their track `style` overrides are ignored.
//! - 4: optional `trackGap` (silence between the tracks of a tanda; since
//!   2026-12-14 after every track of a tanda, before a cortina too, with no
//!   format change). Older files have none, which means no gap.
//! - 5: optional `display` (how the display window looks; see `look.rs`).
//!   Older files have none, which means the default look.
//! - 6: optional `display.imageFade`. Older files have none: no fade.
//! - 7: optional `title` (the DJ's name for the milonga). Older files have
//!   none: the milonga is named after its file.
//! - 8: `fadeMs` renamed `cortinaFadeMs`, and always written (every milonga
//!   has its own fade time). Older files' `fadeMs` is read as `cortinaFadeMs`
//!   (a serde alias); a file with neither gets the app's default on opening.
//! - 9: optional `display` on a tanda and on a cortina slot (its own look,
//!   and whether to use it: see `OwnLook`). Older files have none: the
//!   milonga's look everywhere.
//! - 10: optional `name` on a tanda (the DJ's; without one it's "Tanda N").
//!   Older files have none.
//! - 11: optional `libraryId` on a tanda (the saved tanda it's linked to,
//!   milestone 11). Older files have none: no tanda linked. One whose saved
//!   tanda was removed stays, and is ignored.
//! - 12: optional `mainTextSize` and `cornerTextSize` in a `display` (the
//!   display's text sizes, in percent). Older files have none: 100%.
//! - 13: optional `cortinaFadeAtMs` (when a cortina fades by itself, from
//!   its start), `tandaSizes` (how many tracks each genre's tandas should
//!   have), and `showNextTanda` in a `display`. Older files have none:
//!   cortinas don't fade by themselves, the tracks per tanda are Settings'
//!   on opening (as a missing fade time), and the next tanda shows.
//!
//! A tanda's fields are those of the library's saved tandas too
//! (`saved.tandas`, `library::saved`): the same contract, the same version.
//!
//! Changing the format means bumping [`SCHEMA_VERSION`], adding a version to
//! the list above, and converting the old version in [`from_text`], and, if
//! a tanda changes, in [`versioned_parse`] too (the library's
//! `saved.tandas`: a DJ's saved tandas must load after an update).

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::look::DisplayLook;
use super::model::{Milonga, Tanda};
use crate::files::{replace_file, temp_path};

pub const SCHEMA_VERSION: u32 = 13;

/// The file extension, without the dot.
pub const EXTENSION: &str = "milonga";

/// The first line of every saved file, so it's recognizable in a text editor.
const HEADER_COMMENT: &str = "# DJ Milongón milonga\n";

#[derive(Debug, Error)]
pub enum FileError {
    #[error("could not read or write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("not a valid milonga file: {0}")]
    Parse(String),
    #[error("could not write the milonga: {0}")]
    Write(String),
    #[error(
        "this milonga was saved by a newer version of DJ Milongón (file format {found}, \
         this version reads up to {SCHEMA_VERSION})"
    )]
    NewerSchema { found: u32 },
    #[error("the milonga file is damaged: {0}")]
    Invalid(String),
    #[error("this file is too large to be a milonga (over {} MB)", MAX_FILE_BYTES / (1024 * 1024))]
    TooLarge,
}

/// The largest milonga file read: far beyond any real one (a 67-track
/// milonga is under 8 KB), with room for more metadata in later formats
/// (the owner's limit, 2026-12-14). A larger file is refused before it's
/// read: the YAML reader's own limits apply only once the text is in memory
/// (Vibe Check INV-04, `tests/hostile_milonga.rs`).
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// Just enough of the file to see which version it is.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    schema_version: u32,
}

/// The file's top level: the version, then the milonga's own fields.
/// `#[serde(flatten)]` puts the milonga's fields next to `schemaVersion`
/// instead of nesting them under another key.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File<M> {
    schema_version: u32,
    #[serde(flatten)]
    milonga: M,
}

/// Version 1: separate lists; `cortinas[i]` sat between `tandas[i]` and `tandas[i + 1]`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MilongaV1 {
    #[serde(default)]
    fade_ms: Option<u32>,
    tandas: Vec<Tanda>,
    cortinas: Vec<Option<CortinaV1>>,
}

#[derive(Deserialize)]
struct CortinaV1 {
    path: String,
}

impl MilongaV1 {
    fn upgrade(self) -> Result<Milonga, FileError> {
        let expected = self.tandas.len().saturating_sub(1);
        if self.cortinas.len() != expected {
            return Err(FileError::Invalid(format!(
                "{} tandas need {expected} cortina slots, but the file has {}",
                self.tandas.len(),
                self.cortinas.len()
            )));
        }
        let mut milonga = Milonga::with_fade_ms(self.fade_ms);
        for tanda in self.tandas {
            milonga.push_tanda(tanda);
        }
        for (slot, cortina) in self.cortinas.into_iter().enumerate() {
            milonga.set_cortina(slot, cortina.map(|c| c.path));
        }
        Ok(milonga)
    }
}

fn parse<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T, FileError> {
    serde_saphyr::from_str(text).map_err(|err| FileError::Parse(err.to_string()))
}

/// `value` as a file of this format's current version (`comment` first):
/// a milonga, or the library's saved tandas, which share its tandas.
pub fn versioned_text<T: Serialize>(comment: &str, value: &T) -> Result<String, FileError> {
    let file = File {
        schema_version: SCHEMA_VERSION,
        milonga: value,
    };
    let yaml = serde_saphyr::to_string(&file).map_err(|err| FileError::Write(err.to_string()))?;
    Ok(format!("{comment}{yaml}"))
}

/// What a file of this format holds, written since version `oldest` (the
/// library's saved tandas: 11). An older or newer version is refused.
pub fn versioned_parse<T: serde::de::DeserializeOwned>(
    text: &str,
    oldest: u32,
) -> Result<T, FileError> {
    let header: Header = parse(text)?;
    match header.schema_version {
        found if found > SCHEMA_VERSION => Err(FileError::NewerSchema { found }),
        // A later version that changes a tanda converts the older ones
        // here, as `from_text` does a milonga's.
        found if found >= oldest => Ok(parse::<File<T>>(text)?.milonga),
        found => Err(FileError::Parse(format!(
            "version {found} is older than these files"
        ))),
    }
}

/// Serializes a milonga to the current file format.
pub fn to_text(milonga: &Milonga) -> Result<String, FileError> {
    let file = File {
        schema_version: SCHEMA_VERSION,
        milonga,
    };
    let yaml = serde_saphyr::to_string(&file).map_err(|err| FileError::Write(err.to_string()))?;
    Ok(format!("{HEADER_COMMENT}{yaml}"))
}

/// Parses any supported version of the file format, checking the milonga's rules.
pub fn from_text(text: &str) -> Result<Milonga, FileError> {
    let header: Header = parse(text)?;
    let mut milonga = match header.schema_version {
        1 => parse::<File<MilongaV1>>(text)?.milonga.upgrade()?,
        // Versions 2 to 12 are subsets of 13 (a missing `trackGap` means none,
        // a missing `display` the default look, or for a tanda or slot the
        // milonga's, a missing `imageFade` no fade, a missing `title` the
        // file's name, a missing tanda `name` "Tanda N", a missing
        // `libraryId` no link, a missing `mainTextSize` or `cornerTextSize`
        // 100%, a missing `cortinaFadeAtMs` no fading by itself, a missing
        // `showNextTanda` the next tanda shown, a missing `tandaSizes`
        // filled from Settings on opening; `fadeMs` is read as
        // `cortinaFadeMs`), apart from version 2's track `style` overrides,
        // which serde skips as unknown fields.
        2..=13 => parse::<File<Milonga>>(text)?.milonga,
        found if found > SCHEMA_VERSION => return Err(FileError::NewerSchema { found }),
        found => return Err(FileError::Invalid(format!("unknown file format {found}"))),
    };
    milonga.check().map_err(FileError::Invalid)?;
    // A look that fails its checks (a hand-edited file) is dropped for the
    // default (a tanda's or slot's: for the milonga's), rather than refusing
    // the whole milonga.
    if milonga.display().check().is_err() {
        milonga.set_display(DisplayLook::default());
    }
    milonga.drop_invalid_looks();
    Ok(milonga)
}

pub fn load(path: &Path) -> Result<Milonga, FileError> {
    let io_error = |source| FileError::Io {
        path: path.to_owned(),
        source,
    };
    let file = fs::File::open(path).map_err(io_error)?;
    let size = file.metadata().map_err(io_error)?.len();
    if size > MAX_FILE_BYTES {
        return Err(FileError::TooLarge);
    }
    // Reads no further than just past the limit, should the file have grown
    // since (or be a device that reports no size): memory stays bounded.
    // As bytes first, so a character cut at the limit can't pass for a
    // damaged file; sized up front, so the buffer isn't grown by doubling.
    let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileError::TooLarge);
    }
    let text = String::from_utf8(bytes)
        .map_err(|err| io_error(io::Error::new(io::ErrorKind::InvalidData, err)))?;
    from_text(&text)
}

/// Saves the milonga to `path`, safely: the text goes to a temporary file next
/// to it, which then replaces the old file in one step (a rename). If the app
/// crashes or the disk fills up mid-save, the previous version stays intact.
pub fn save(path: &Path, milonga: &Milonga) -> Result<(), FileError> {
    let text = to_text(milonga)?;
    replace_file(path, text.as_bytes()).map_err(|source| FileError::Io {
        path: path.to_owned(),
        source,
    })
}

/// Where the version before the last save is kept: `Saturday.milonga` →
/// `Saturday.milonga.previous`, in the same folder.
pub fn previous_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".previous");
    path.with_file_name(name)
}

/// Saves the milonga to `path` as [`save`] does, keeping the file it
/// replaces as its previous version (`<name>.previous`: one version back).
/// The old file is copied aside (and flushed to the disk) first, and put in
/// place only once the save succeeded, so a failed save leaves the earlier
/// previous version too. Saving what the file already says keeps the
/// previous version as it is (⌘S out of habit mustn't throw it away).
///
/// If the previous version can't be kept, the save goes ahead: `Some` says
/// why (not being able to save would be worse).
pub fn save_keeping_previous(
    path: &Path,
    milonga: &Milonga,
) -> Result<Option<io::Error>, FileError> {
    // The file is read only if it's the same size (a large file chosen by
    // Save As isn't read at all).
    let new = to_text_or_empty(milonga);
    let unchanged = fs::metadata(path).is_ok_and(|old| old.len() == new.len() as u64)
        && fs::read_to_string(path).is_ok_and(|old| old == new);
    let staged = if unchanged {
        Ok(None)
    } else {
        stage_previous(path)
    };
    if let Err(err) = save(path, milonga) {
        if let Ok(Some(temp)) = &staged {
            let _ = fs::remove_file(temp);
        }
        return Err(err);
    }
    Ok(match staged {
        Ok(None) => None,
        Ok(Some(temp)) => fs::rename(&temp, previous_path(path)).err().inspect(|_| {
            let _ = fs::remove_file(&temp);
        }),
        Err(err) => Some(err),
    })
}

fn to_text_or_empty(milonga: &Milonga) -> String {
    to_text(milonga).unwrap_or_default()
}

/// A copy of the file at `path` (if any) beside its previous version's
/// place, flushed to the disk: ready to become it.
fn stage_previous(path: &Path) -> io::Result<Option<PathBuf>> {
    if !path.is_file() {
        return Ok(None);
    }
    let temp = temp_path(&previous_path(path));
    let staged = fs::copy(path, &temp)
        .and_then(|_| fs::File::options().write(true).open(&temp))
        .and_then(|file| file.sync_all());
    match staged {
        Ok(()) => Ok(Some(temp)),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err)
        }
    }
}

/// Adds the `.milonga` extension if the DJ typed a name without it.
pub fn with_extension(path: &Path) -> PathBuf {
    let has_extension = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION));
    if has_extension {
        path.to_owned()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(EXTENSION);
        PathBuf::from(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{
        OwnLook, TandaOverrides, TrackGap, TrackOverrides, TrackRef, YearOverride,
    };

    fn sample() -> Milonga {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new("/Music/Pugliese/Recuerdo.flac"),
            TrackRef::with_overrides(
                "/Music/Pugliese/La yumba.flac",
                TrackOverrides {
                    year: Some(YearOverride::Year(1946)),
                    ..TrackOverrides::default()
                },
            ),
        ]));
        let mut di_sarli = Tanda::new(vec![TrackRef::new("/Music/Di Sarli/Bahía Blanca.mp3")]);
        di_sarli.overrides = TandaOverrides {
            singer: Some(String::new()),
            ..TandaOverrides::default()
        };
        milonga.push_tanda(di_sarli);
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(
            "/Music/Biagi/Quejas de bandoneón.mp3",
        )]));
        milonga.set_cortina(0, Some("/Music/Cortinas/One.mp3".into()));
        milonga
    }

    #[test]
    fn round_trips_through_yaml() {
        let milonga = sample();
        let text = to_text(&milonga).unwrap();
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn writes_items_in_play_order() {
        let text = to_text(&sample()).unwrap();
        assert!(
            text.starts_with("# DJ Milongón milonga\nschemaVersion: 13\n"),
            "{text}"
        );

        // Tracks and cortinas appear in the file in the order they play.
        let order = [
            "Recuerdo.flac",
            "La yumba.flac",
            "Cortinas/One.mp3",
            "Bahía Blanca.mp3",
            "Quejas de bandoneón.mp3",
        ];
        let positions: Vec<usize> = order.iter().map(|name| text.find(name).unwrap()).collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]), "{text}");

        assert!(text.contains("type: tanda"), "{text}");
        assert!(text.contains("type: cortina"), "{text}");
        assert!(
            !text.contains('{'),
            "block style, not JSON-like flow style:\n{text}"
        );
        assert!(
            !text.contains("overrides: {}"),
            "empty overrides are left out:\n{text}"
        );
    }

    /// YAML's classic trap: unquoted `no`, `yes`, `null`, `1939`, `~` can come
    /// back as booleans, null or numbers. Every string must survive as written.
    #[test]
    fn tricky_strings_survive_a_round_trip() {
        let tricky = [
            "no",
            "No",
            "yes",
            "on",
            "off",
            "true",
            "null",
            "~",
            "1939",
            "1e3",
            "0x1F",
            "-",
            "- dash",
            ": colon",
            "a: b",
            "# hash",
            "it's",
            "\"quoted\"",
            " padded ",
            "",
            "multi\nline",
            "Mañana",
            "@at",
            "*star",
            "&amp",
            "!bang",
            "%pct",
            "[x]",
            "{y}",
            "|",
            ">",
        ];
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(
            tricky
                .iter()
                .map(|s| {
                    TrackRef::with_overrides(
                        format!("/Music/{s}.mp3"),
                        TrackOverrides {
                            title: Some((*s).to_owned()),
                            singer: Some((*s).to_owned()),
                            ..TrackOverrides::default()
                        },
                    )
                })
                .collect(),
        ));
        let text = to_text(&milonga).unwrap();
        assert_eq!(from_text(&text).unwrap(), milonga, "{text}");
    }

    #[test]
    fn an_empty_milonga_round_trips() {
        let text = to_text(&Milonga::default()).unwrap();
        assert_eq!(from_text(&text).unwrap(), Milonga::default());
    }

    #[test]
    fn version_1_json_files_still_load() {
        // Exactly what milestone 3 wrote.
        let v1 = r#"{
  "schemaVersion": 1,
  "tandas": [
    {
      "tracks": [
        { "path": "/Music/Pugliese/Recuerdo.flac" },
        { "path": "/Music/Pugliese/La yumba.flac", "overrides": { "year": 1946 } }
      ]
    },
    {
      "tracks": [{ "path": "/Music/Di Sarli/Bahía Blanca.mp3" }],
      "overrides": { "singer": "" }
    },
    { "tracks": [{ "path": "/Music/Biagi/Quejas de bandoneón.mp3" }] }
  ],
  "cortinas": [{ "path": "/Music/Cortinas/One.mp3" }, null]
}
"#;
        assert_eq!(from_text(v1).unwrap(), sample());
    }

    #[test]
    fn version_2_files_still_load_without_their_track_styles() {
        let v2 = "schemaVersion: 2
items:
- type: tanda
  tracks:
  - path: /Music/a.mp3
    overrides:
      style: Nuevo
      year: 1946
  overrides:
    style: Alternative
";
        let milonga = from_text(v2).unwrap();
        let tanda = milonga.tandas().next().unwrap();
        assert_eq!(
            tanda.overrides.style.as_deref(),
            Some("Alternative"),
            "tanda style kept"
        );
        assert_eq!(
            tanda.tracks[0].overrides,
            TrackOverrides {
                year: Some(YearOverride::Year(1946)),
                ..TrackOverrides::default()
            }
        );
    }

    #[test]
    fn the_track_gap_round_trips_and_is_left_out_when_there_is_none() {
        let mut milonga = sample();
        assert!(!to_text(&milonga).unwrap().contains("trackGap"));

        milonga.set_track_gap(TrackGap::Minimum { ms: 2500 });
        let text = to_text(&milonga).unwrap();
        assert!(
            text.contains("trackGap:\n  mode: minimum\n  ms: 2500\n"),
            "{text}"
        );
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn version_3_files_load_with_no_track_gap() {
        let v3 = "schemaVersion: 3
items:
- type: tanda
  tracks:
  - path: /Music/a.mp3
";
        assert_eq!(from_text(v3).unwrap().track_gap(), TrackGap::None);
    }

    #[test]
    fn the_title_round_trips_and_older_files_have_none() {
        let mut milonga = Milonga::default();
        let text = to_text(&milonga).unwrap();
        assert!(!text.contains("title"), "no title, none written: {text}");

        milonga.set_title(Some("Milonga del Sábado"));
        let text = to_text(&milonga).unwrap();
        assert!(text.contains("title: Milonga del Sábado"), "{text}");
        assert_eq!(from_text(&text).unwrap(), milonga);

        let v6 = "schemaVersion: 6\nitems: []\n";
        assert_eq!(from_text(v6).unwrap().title(), None);
        // YAML's tricky strings stay strings.
        milonga.set_title(Some("no"));
        let reloaded = from_text(&to_text(&milonga).unwrap()).unwrap();
        assert_eq!(reloaded.title(), Some("no"));
    }

    #[test]
    fn when_a_cortina_fades_by_itself_is_saved_and_off_in_older_files() {
        let mut milonga = Milonga::default();
        assert_eq!(
            from_text(&to_text(&milonga).unwrap())
                .unwrap()
                .cortina_fade_at_ms(),
            None
        );
        milonga.set_cortina_fade_at_ms(Some(45_000));
        let text = to_text(&milonga).unwrap();
        assert!(text.contains("cortinaFadeAtMs: 45000"), "{text}");
        assert_eq!(from_text(&text).unwrap().cortina_fade_at_ms(), Some(45_000));
        // Version 12 had none: off.
        let v12 = "schemaVersion: 12\ncortinaFadeMs: 3000\nitems: []\n";
        assert_eq!(from_text(v12).unwrap().cortina_fade_at_ms(), None);
        // A hand-edited one is kept within limits.
        let at = |ms: u32| {
            let text = format!("schemaVersion: 13\ncortinaFadeAtMs: {ms}\nitems: []\n");
            from_text(&text).unwrap().cortina_fade_at_ms()
        };
        assert_eq!(at(0), Some(5_000));
        assert_eq!(at(9_999_999), Some(600_000));
    }

    #[test]
    fn the_cortina_fade_time_is_written_as_such_and_read_from_older_files() {
        let mut milonga = Milonga::default();
        milonga.set_fade_ms(4500);
        let text = to_text(&milonga).unwrap();
        assert!(text.contains("cortinaFadeMs: 4500"), "{text}");
        assert!(!text.contains("\nfadeMs"), "{text}");
        assert_eq!(from_text(&text).unwrap().fade_ms(), 4500);

        let v7 = "schemaVersion: 7\nfadeMs: 6000\nitems: []\n";
        assert_eq!(from_text(v7).unwrap().fade_ms(), 6000);
        let v4 = "schemaVersion: 4\nfadeMs: 2000\nitems: []\n";
        assert_eq!(from_text(v4).unwrap().fade_ms(), 2000);
    }

    #[test]
    fn a_hand_edited_fade_time_is_kept_within_limits() {
        let fade = |text: &str| from_text(text).unwrap().fade_ms();
        assert_eq!(fade("schemaVersion: 8\ncortinaFadeMs: 0\nitems: []\n"), 500);
        assert_eq!(
            fade("schemaVersion: 8\ncortinaFadeMs: 99000\nitems: []\n"),
            30_000
        );
        assert_eq!(fade("schemaVersion: 6\nfadeMs: 1\nitems: []\n"), 500);
        let v1 = r#"{"schemaVersion": 1, "fadeMs": 4000000000, "tandas": [], "cortinas": []}"#;
        assert_eq!(fade(v1), 30_000);
        let v1 = r#"{"schemaVersion": 1, "fadeMs": 2500, "tandas": [], "cortinas": []}"#;
        assert_eq!(fade(v1), 2500);
    }

    #[test]
    fn a_file_with_both_names_for_the_fade_time_is_refused() {
        // A hand-edited mix of old and new: serde sees one field twice.
        let both = "schemaVersion: 8\nfadeMs: 1000\ncortinaFadeMs: 2000\nitems: []\n";
        assert!(from_text(both).is_err());
    }

    #[test]
    fn a_hand_edited_title_is_tidied_and_a_blank_one_means_none() {
        let text = "schemaVersion: 7\ntitle: '   '\nitems: []\n";
        assert_eq!(from_text(text).unwrap().title(), None);
        let text = "schemaVersion: 7\ntitle: '  Sábado  '\nitems: []\n";
        let milonga = from_text(text).unwrap();
        assert_eq!(milonga.title(), Some("Sábado"));
        let mut tidy = Milonga::default();
        tidy.set_title(Some("Sábado"));
        assert_eq!(milonga, tidy, "equal to one named in the app");
    }

    #[test]
    fn version_4_files_load_with_the_default_look() {
        let v4 = "schemaVersion: 4
items:
- type: tanda
  tracks:
  - path: /Music/a.mp3
";
        assert!(from_text(v4).unwrap().display().is_default());
    }

    #[test]
    fn the_display_look_round_trips_and_is_left_out_when_default() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/a.mp3")]));
        let text = to_text(&milonga).unwrap();
        assert!(
            !text.contains("display"),
            "the default look isn't written: {text}"
        );

        // An absolute path on this system (Windows' have a drive letter).
        let salon = std::env::temp_dir().join("salon.jpg");
        milonga.set_display(DisplayLook {
            image: Some(salon.to_string_lossy().into_owned()),
            image_fade: 40,
            font: "Cinzel".into(),
            main_text_size: 120,
            corner_text_size: 80,
            ..DisplayLook::default()
        });
        let text = to_text(&milonga).unwrap();
        assert!(
            text.contains("image: ") && text.contains("salon.jpg"),
            "{text}"
        );
        assert!(text.contains("imageFade: 40"), "{text}");
        assert!(text.contains("mainTextSize: 120"), "{text}");
        assert!(text.contains("cornerTextSize: 80"), "{text}");
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn a_tandas_and_a_slots_own_looks_round_trip_and_are_left_out_when_unused() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/a.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/b.mp3")]));
        let plain = to_text(&milonga).unwrap();
        assert!(!plain.contains("display"), "{plain}");

        let look = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        // A tanda using its own look; a slot that has one but uses the
        // milonga's (kept all the same).
        let own = milonga.tanda_look_mut(1).unwrap();
        own.use_milonga = false;
        own.look = Some(look.clone());
        milonga.cortina_look_mut(0).unwrap().look = Some(look);
        let text = to_text(&milonga).unwrap();
        assert!(text.contains("useMilonga: false"), "{text}");
        assert_eq!(text.matches("font: Cinzel").count(), 2, "{text}");
        assert!(text.starts_with(&format!(
            "# DJ Milongón milonga\nschemaVersion: {SCHEMA_VERSION}"
        )));
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn a_tandas_name_round_trips_and_is_left_out_when_it_has_none() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/a.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/b.mp3")]));
        assert!(!to_text(&milonga).unwrap().contains("name:"));
        milonga.tanda_mut(1).unwrap().set_name(Some("Di Sarli set"));
        let text = to_text(&milonga).unwrap();
        assert_eq!(text.matches("name: Di Sarli set").count(), 1, "{text}");
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn a_tandas_link_to_the_library_round_trips_and_version_10_files_have_none() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/a.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/b.mp3")]));
        milonga.tanda_mut(1).unwrap().link(Some("19a2b-0".into()));
        let text = to_text(&milonga).unwrap();
        assert_eq!(text.matches("libraryId: 19a2b-0").count(), 1, "{text}");
        let read = from_text(&text).unwrap();
        assert_eq!(read, milonga);
        assert_eq!(read.tanda(0).unwrap().library_id(), None);
        // The link is no part of the tanda itself: the same content.
        assert!(
            read.tanda(1)
                .unwrap()
                .same_content(&Tanda::new(vec![TrackRef::new("/b.mp3")]))
        );
        let v10 = "schemaVersion: 10
cortinaFadeMs: 3000
items:
- type: tanda
  tracks:
  - path: /a.mp3
";
        assert_eq!(from_text(v10).unwrap().tanda(0).unwrap().library_id(), None);
    }

    #[test]
    fn version_9_files_load_with_no_tanda_names_and_a_blank_one_is_none() {
        let v9 = "schemaVersion: 9
cortinaFadeMs: 3000
items:
- type: tanda
  tracks:
  - path: /a.mp3
";
        assert_eq!(from_text(v9).unwrap().tanda(0).unwrap().name(), None);
        let blank = "schemaVersion: 10
cortinaFadeMs: 3000
items:
- type: tanda
  name: '   '
  tracks:
  - path: /a.mp3
";
        assert_eq!(from_text(blank).unwrap().tanda(0).unwrap().name(), None);
    }

    #[test]
    fn version_8_files_load_with_the_milongas_look_everywhere() {
        let v8 = "schemaVersion: 8
cortinaFadeMs: 3000
items:
- type: tanda
  tracks:
  - path: /a.mp3
- type: cortina
- type: tanda
  tracks:
  - path: /b.mp3
";
        let milonga = from_text(v8).unwrap();
        assert_eq!(milonga.tanda(0).unwrap().display, OwnLook::default());
        assert_eq!(
            milonga.cortinas().next().unwrap().display,
            OwnLook::default()
        );
    }

    #[test]
    fn an_invalid_own_look_in_a_file_is_dropped_for_the_milongas() {
        let text = "schemaVersion: 9
cortinaFadeMs: 3000
items:
- type: tanda
  tracks:
  - path: /a.mp3
  display:
    useMilonga: false
    look:
      textColor: not a color
";
        let milonga = from_text(text).unwrap();
        let own = &milonga.tanda(0).unwrap().display;
        assert!(!own.use_milonga, "the choice stays");
        assert_eq!(own.look, None, "the look goes");
    }

    #[test]
    fn version_5_looks_load_with_no_image_fade() {
        let v5 = "schemaVersion: 5
display:
  font: Cinzel
items: []
";
        let milonga = from_text(v5).unwrap();
        assert_eq!(milonga.display().font, "Cinzel");
        assert_eq!(milonga.display().image_fade, 0);
    }

    #[test]
    fn version_11_looks_load_at_full_size() {
        let v11 = "schemaVersion: 11
display:
  font: Cinzel
items: []
";
        let look = from_text(v11).unwrap().display().clone();
        assert_eq!(look.font, "Cinzel");
        assert_eq!((look.main_text_size, look.corner_text_size), (100, 100));
    }

    #[test]
    fn a_look_that_fails_its_checks_loads_as_the_default() {
        let text = "schemaVersion: 5
display:
  textColor: red
  image: /Users/dj/notes.txt
items: []
";
        assert!(from_text(text).unwrap().display().is_default());

        for fade in ["101", "300", "-5", "40%", "40.5"] {
            let text = format!(
                "schemaVersion: 6\ndisplay:\n  font: Cinzel\n  imageFade: {fade}\nitems: []\n"
            );
            let milonga = from_text(&text).unwrap_or_else(|err| panic!("{fade}: {err}"));
            assert!(milonga.display().is_default(), "{fade}");
        }

        for size in ["49", "201", "300", "-5", "120%", "1.5"] {
            for field in ["mainTextSize", "cornerTextSize"] {
                let text = format!(
                    "schemaVersion: 12\ndisplay:\n  font: Cinzel\n  {field}: {size}\nitems: []\n"
                );
                let milonga =
                    from_text(&text).unwrap_or_else(|err| panic!("{field} {size}: {err}"));
                assert!(milonga.display().is_default(), "{field} {size}");
            }
        }
    }

    #[test]
    fn a_hidden_year_round_trips_as_an_empty_string() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::with_overrides(
            "/Music/a.mp3",
            TrackOverrides {
                year: Some(YearOverride::Hidden),
                ..TrackOverrides::default()
            },
        )]));
        let text = to_text(&milonga).unwrap();
        assert!(text.contains("year: \"\""), "{text}");
        assert_eq!(from_text(&text).unwrap(), milonga);
    }

    #[test]
    fn a_year_override_that_is_not_a_year_is_refused() {
        let text = "schemaVersion: 3
items:
- type: tanda
  tracks:
  - path: /Music/a.mp3
    overrides:
      year: soon
";
        assert!(matches!(from_text(text), Err(FileError::Parse(_))));
    }

    #[test]
    fn a_version_1_file_with_the_wrong_number_of_cortina_slots_is_refused() {
        let v1 = r#"{ "schemaVersion": 1, "tandas": [{ "tracks": [] }], "cortinas": [null] }"#;
        assert!(matches!(from_text(v1), Err(FileError::Invalid(_))));
    }

    #[test]
    fn files_from_a_newer_version_are_refused() {
        let newer = SCHEMA_VERSION + 1;
        let err = from_text(&format!("schemaVersion: {newer}\nitems: []\n")).unwrap_err();
        assert!(
            matches!(err, FileError::NewerSchema { found } if found == newer),
            "{err}"
        );
    }

    #[test]
    fn items_that_do_not_alternate_are_refused() {
        let text = "schemaVersion: 2\nitems:\n  - type: tanda\n  - type: tanda\n";
        assert!(matches!(from_text(text), Err(FileError::Invalid(_))));
    }

    #[test]
    fn unknown_item_types_are_refused() {
        let text = "schemaVersion: 2\nitems:\n  - type: announcement\n";
        assert!(matches!(from_text(text), Err(FileError::Parse(_))));
    }

    #[test]
    fn non_milonga_text_is_refused() {
        assert!(matches!(from_text("{}"), Err(FileError::Parse(_))));
        assert!(matches!(from_text("not: [valid"), Err(FileError::Parse(_))));
        assert!(matches!(
            from_text("just some text"),
            Err(FileError::Parse(_))
        ));
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");

        save(&path, &sample()).unwrap();
        save(&path, &sample()).unwrap(); // overwriting works too

        assert_eq!(load(&path).unwrap(), sample());
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Saturday.milonga"]);
    }

    #[test]
    fn a_failed_save_keeps_the_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        save(&path, &Milonga::default()).unwrap();

        // A folder where the temp file would go makes the write fail.
        fs::create_dir(dir.path().join(".Saturday.milonga.tmp")).unwrap();
        assert!(save(&path, &sample()).is_err());

        assert_eq!(load(&path).unwrap(), Milonga::default());
    }

    #[test]
    fn loading_a_missing_file_names_it() {
        let err = load(Path::new("/nowhere/Saturday.milonga")).unwrap_err();
        assert!(
            err.to_string().contains("/nowhere/Saturday.milonga"),
            "{err}"
        );
    }

    #[test]
    fn with_extension_adds_it_only_when_missing() {
        assert_eq!(
            with_extension(Path::new("/m/Saturday")),
            Path::new("/m/Saturday.milonga")
        );
        assert_eq!(
            with_extension(Path::new("/m/Saturday.milonga")),
            Path::new("/m/Saturday.milonga")
        );
        assert_eq!(
            with_extension(Path::new("/m/Saturday.MILONGA")),
            Path::new("/m/Saturday.MILONGA")
        );
        assert_eq!(
            with_extension(Path::new("/m/Sat. 12.3")),
            Path::new("/m/Sat. 12.3.milonga")
        );
    }
}
