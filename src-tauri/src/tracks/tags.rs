//! Reads one audio file's tags with lofty and maps them to a [`Track`].
//!
//! Tango libraries disagree on which tag holds the orchestra or the singer,
//! so the mapping from tag fields to track fields is configurable
//! ([`TagMapping`]). Each track field has an ordered list of tag fields; the
//! first non-empty one wins.
//!
//! Lofty offers two views of a file's tags. The generic [`Tag`] has the same
//! keys for every format (Artist, Album, ...) but drops keys it doesn't know,
//! such as a custom `SINGER` tag. The format's native tag (ID3v2, Vorbis
//! comments, MP4 atoms) keeps everything but has format-specific keys. We read
//! the file once and keep both: standard fields come from the generic view,
//! [`TagField::Custom`] fields from the native one.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lofty::aac::AacFile;
use lofty::config::ParseOptions;
use lofty::error::FileParseError;
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::iff::wav::WavFile;
use lofty::mp4::{AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::VorbisFile;
use lofty::ogg::tag::VorbisComments;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Track;

/// A tag field that a track field can be read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "camelCase")]
pub enum TagField {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    /// ID3v2 `TIT1` (or Apple's `GRP1`), Vorbis `GROUPING`, MP4 `©grp`.
    Grouping,
    /// The recording date (ID3v2 `TDRC`/`TYER`, Vorbis `DATE`, MP4 `©day`),
    /// falling back to a plain year tag.
    Date,
    Composer,
    Comment,
    /// A tag lofty has no standard key for, looked up by name: ID3v2 `TXXX`
    /// frame description, Vorbis comment key, or MP4 `----:com.apple.iTunes:`
    /// freeform atom name. Matching ignores ASCII case.
    Custom(String),
}

impl TagField {
    /// The generic keys to try for a standard field, in order.
    /// Custom fields have none; they are looked up in the native tag.
    pub(crate) fn item_keys(&self) -> &'static [ItemKey] {
        match self {
            TagField::Title => &[ItemKey::TrackTitle],
            TagField::Artist => &[ItemKey::TrackArtist],
            TagField::AlbumArtist => &[ItemKey::AlbumArtist],
            TagField::Album => &[ItemKey::AlbumTitle],
            TagField::Genre => &[ItemKey::Genre],
            TagField::Grouping => &[ItemKey::ContentGroup, ItemKey::AppleId3v2ContentGroup],
            TagField::Date => &[ItemKey::RecordingDate, ItemKey::Year],
            TagField::Composer => &[ItemKey::Composer],
            TagField::Comment => &[ItemKey::Comment],
            TagField::Custom(_) => &[],
        }
    }
}

/// Which tag fields each track field is read from. The first non-empty field wins.
///
/// Hard-coded to [`TagMapping::default`] for now; the settings UI comes in milestone 7.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagMapping {
    pub title: Vec<TagField>,
    pub orchestra: Vec<TagField>,
    pub singer: Vec<TagField>,
    pub album: Vec<TagField>,
    pub year: Vec<TagField>,
    pub genre: Vec<TagField>,
}

impl Default for TagMapping {
    /// The defaults from the plan: orchestra from Artist, singer from a custom
    /// `SINGER` tag then Album Artist, genre from Genre. (Style isn't read
    /// from tags: it's set per tanda, default Traditional; the owner's call.)
    fn default() -> Self {
        Self {
            title: vec![TagField::Title],
            orchestra: vec![TagField::Artist],
            singer: vec![TagField::Custom("SINGER".into()), TagField::AlbumArtist],
            album: vec![TagField::Album],
            year: vec![TagField::Date],
            genre: vec![TagField::Genre],
        }
    }
}

#[derive(Debug, Error)]
pub enum TagError {
    #[error("could not read file: {0}")]
    Io(#[from] io::Error),
    #[error("not a recognized audio file")]
    UnknownFormat,
    #[error("unsupported audio format: {0:?}")]
    UnsupportedFormat(FileType),
    #[error("could not parse file: {0}")]
    Parse(#[from] FileParseError),
}

/// Reads `path` and maps its tags to a [`Track`].
///
/// Never fails: if the file can't be parsed, the track gets its file name as
/// the title and the error in [`Track::tag_error`], so the DJ still sees it.
pub fn read_track(path: &Path, mapping: &TagMapping) -> Track {
    match FileTags::read(path) {
        Ok(tags) => tags.to_track(path, mapping),
        Err(err) => Track {
            path: path.to_string_lossy().into_owned(),
            title: file_stem(path),
            orchestra: None,
            singer: None,
            album: None,
            year: None,
            genre: None,
            duration_ms: None,
            tag_error: Some(err.to_string()),
        },
    }
}

/// The format's own tag, kept for [`TagField::Custom`] lookups.
enum NativeTag {
    Id3v2(Id3v2Tag),
    Vorbis(VorbisComments),
    Mp4(Ilst),
    None,
}

/// One file's tags, read once, in both of lofty's views.
struct FileTags {
    generic: Option<Tag>,
    native: NativeTag,
    duration: Duration,
}

impl FileTags {
    fn read(path: &Path) -> Result<Self, TagError> {
        let probe = Probe::open(path)?.guess_file_type()?;
        let file_type = probe.file_type().ok_or(TagError::UnknownFormat)?;
        let mut reader = probe.into_inner();
        // Cover art can be large and we don't show it; skipping it speeds up scans.
        let options = ParseOptions::new().read_cover_art(false);

        // `match` on an enum must cover every variant, like a Java switch
        // expression over a sealed type; `other =>` is the catch-all.
        let tags = match file_type {
            FileType::Mpeg => {
                let file = MpegFile::read_from(&mut reader, options)?;
                Self::from_id3v2(file.id3v2(), file.properties().duration())
            }
            FileType::Aac => {
                let file = AacFile::read_from(&mut reader, options)?;
                Self::from_id3v2(file.id3v2(), file.properties().duration())
            }
            FileType::Wav => {
                let file = WavFile::read_from(&mut reader, options)?;
                let mut tags = Self::from_id3v2(file.id3v2(), file.properties().duration());
                // WAV files often carry only a RIFF INFO list, which has no custom fields.
                if tags.generic.is_none() {
                    tags.generic = file.riff_info().cloned().map(Tag::from);
                }
                tags
            }
            FileType::Flac => {
                let file = FlacFile::read_from(&mut reader, options)?;
                let duration = file.properties().duration();
                match file.vorbis_comments() {
                    Some(vc) => Self::from_vorbis(vc, duration),
                    None => Self::from_id3v2(file.id3v2(), duration),
                }
            }
            FileType::Vorbis => {
                let file = VorbisFile::read_from(&mut reader, options)?;
                Self::from_vorbis(file.vorbis_comments(), file.properties().duration())
            }
            FileType::Mp4 => {
                let file = Mp4File::read_from(&mut reader, options)?;
                let ilst = file.ilst().cloned();
                Self {
                    generic: ilst.clone().map(Tag::from),
                    native: ilst.map_or(NativeTag::None, NativeTag::Mp4),
                    duration: file.properties().duration(),
                }
            }
            other => return Err(TagError::UnsupportedFormat(other)),
        };
        Ok(tags)
    }

    fn from_id3v2(tag: Option<&Id3v2Tag>, duration: Duration) -> Self {
        // `Option<&T>::cloned()` turns a borrowed tag into an owned copy, like
        // a defensive copy in Java, so FileTags doesn't borrow from the file.
        let tag = tag.cloned();
        Self {
            generic: tag.clone().map(Tag::from),
            native: tag.map_or(NativeTag::None, NativeTag::Id3v2),
            duration,
        }
    }

    fn from_vorbis(vc: &VorbisComments, duration: Duration) -> Self {
        Self {
            generic: Some(Tag::from(vc.clone())),
            native: NativeTag::Vorbis(vc.clone()),
            duration,
        }
    }

    /// The first non-empty value among `fields`, trimmed.
    fn first(&self, fields: &[TagField]) -> Option<String> {
        fields
            .iter()
            .filter_map(|field| self.get(field))
            .map(str::trim)
            .find(|value| !value.is_empty())
            .map(str::to_owned)
    }

    fn get(&self, field: &TagField) -> Option<&str> {
        if let TagField::Custom(name) = field {
            return self.native.custom(name);
        }
        let generic = self.generic.as_ref()?;
        field
            .item_keys()
            .iter()
            .find_map(|key| generic.get_string(*key))
    }

    fn to_track(&self, path: &Path, mapping: &TagMapping) -> Track {
        let millis = self.duration.as_millis();
        Track {
            path: path.to_string_lossy().into_owned(),
            title: self
                .first(&mapping.title)
                .unwrap_or_else(|| file_stem(path)),
            orchestra: self.first(&mapping.orchestra),
            singer: self.first(&mapping.singer),
            album: self.first(&mapping.album),
            year: self.first(&mapping.year).as_deref().and_then(parse_year),
            genre: self.first(&mapping.genre),
            duration_ms: (millis > 0).then(|| u32::try_from(millis).ok()).flatten(),
            tag_error: None,
        }
    }
}

impl NativeTag {
    fn custom(&self, name: &str) -> Option<&str> {
        match self {
            NativeTag::Id3v2(tag) => tag.into_iter().find_map(|frame| match frame {
                Frame::UserText(ExtendedTextFrame {
                    description,
                    content,
                    ..
                }) if description.eq_ignore_ascii_case(name) => Some(&**content),
                _ => None,
            }),
            // Vorbis comment keys are case-insensitive by spec, and lofty's `get` honors that.
            NativeTag::Vorbis(vc) => vc.get(name),
            NativeTag::Mp4(ilst) => {
                let atom = ilst.into_iter().find(|atom| match atom.ident() {
                    AtomIdent::Freeform {
                        mean,
                        name: atom_name,
                    } => mean == "com.apple.iTunes" && atom_name.eq_ignore_ascii_case(name),
                    AtomIdent::Fourcc(_) => false,
                })?;
                atom.data().find_map(|data| match data {
                    AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.as_str()),
                    _ => None,
                })
            }
            NativeTag::None => None,
        }
    }
}

/// Extracts a year from a date tag: `1944`, `1944-05-23`, `23/05/1944`, `c. 1940`.
///
/// Takes the first run of exactly four digits and accepts it only if it's a
/// plausible recording year, so a stray catalog number isn't read as a year.
pub fn parse_year(value: &str) -> Option<i32> {
    value
        .split(|c: char| !c.is_ascii_digit())
        .find(|run| run.len() == 4)
        .and_then(|run| run.parse().ok())
        .filter(|year| (1850..=2100).contains(year))
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| PathBuf::from(path).to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    use lofty::config::WriteOptions;
    use lofty::mp4::Atom;
    use lofty::tag::TagExt;
    use tempfile::TempDir;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    /// The tagged fixture of every format, all with a custom SINGER tag.
    ///
    /// ffmpeg can't write MP4 freeform atoms, so the M4A is a temp copy with
    /// `----:com.apple.iTunes:SINGER` added by lofty. Keep the `TempDir`
    /// alive while using the paths: dropping it deletes the folder.
    fn tagged_fixtures() -> (TempDir, Vec<PathBuf>) {
        let dir = tempfile::tempdir().unwrap();
        let m4a = dir.path().join("tagged.m4a");
        std::fs::copy(fixture("tagged.m4a"), &m4a).unwrap();
        let mut file =
            Mp4File::read_from(&mut std::fs::File::open(&m4a).unwrap(), ParseOptions::new())
                .unwrap();
        let ilst = file.ilst_mut().unwrap();
        ilst.insert(Atom::new(
            AtomIdent::Freeform {
                mean: "com.apple.iTunes".into(),
                name: "SINGER".into(),
            },
            AtomData::UTF8("Alberto Morán".into()),
        ));
        ilst.save_to_path(&m4a, WriteOptions::default()).unwrap();

        let paths = vec![
            fixture("tagged.mp3"),
            fixture("tagged.flac"),
            fixture("tagged.ogg"),
            fixture("tagged.aac"),
            m4a,
        ];
        (dir, paths)
    }

    #[test]
    fn parse_year_handles_common_date_formats() {
        assert_eq!(parse_year("1944"), Some(1944));
        assert_eq!(parse_year("1944-05-23"), Some(1944));
        assert_eq!(parse_year("23/05/1944"), Some(1944));
        assert_eq!(parse_year("c. 1940"), Some(1940));
        assert_eq!(parse_year(" 1939 "), Some(1939));
    }

    #[test]
    fn parse_year_rejects_non_years() {
        assert_eq!(parse_year(""), None);
        assert_eq!(parse_year("unknown"), None);
        assert_eq!(parse_year("44"), None);
        assert_eq!(
            parse_year("123456"),
            None,
            "longer digit runs are not years"
        );
        assert_eq!(parse_year("0042"), None, "implausible year");
    }

    /// Every tagged fixture carries the same tags, written by ffmpeg in each
    /// format's native way (see tests/fixtures/make-fixtures.sh).
    #[test]
    fn reads_mapped_fields_from_every_tagged_format() {
        let (_dir, paths) = tagged_fixtures();
        for path in &paths {
            let name = path.display();
            let track = read_track(path, &TagMapping::default());
            assert_eq!(track.tag_error, None, "{name}");
            assert_eq!(track.title, "Recuerdo", "{name}");
            assert_eq!(
                track.orchestra.as_deref(),
                Some("Osvaldo Pugliese"),
                "{name}"
            );
            assert_eq!(
                track.singer.as_deref(),
                Some("Alberto Morán"),
                "{name}: custom SINGER tag should win over Album Artist"
            );
            assert_eq!(track.album.as_deref(), Some("Ausencia"), "{name}");
            assert_eq!(track.year, Some(1944), "{name}");
            assert_eq!(track.genre.as_deref(), Some("Tango"), "{name}");
            let ms = track.duration_ms.unwrap_or(0);
            // Raw AAC has no length in the file: it's estimated from the bitrate.
            assert!((900..=1300).contains(&ms), "{name}: duration {ms}ms");
        }
    }

    #[test]
    fn reads_a_wav_whose_only_tags_are_riff_info() {
        let track = read_track(&fixture("riff.wav"), &TagMapping::default());
        assert_eq!(track.tag_error, None);
        assert_eq!(track.title, "Recuerdo");
        assert_eq!(track.orchestra.as_deref(), Some("Osvaldo Pugliese"));
        assert_eq!(track.genre.as_deref(), Some("Tango"));
    }

    #[test]
    fn a_format_without_tag_support_is_listed_with_an_error() {
        let track = read_track(&fixture("untagged.aiff"), &TagMapping::default());
        assert_eq!(track.title, "untagged", "the file name stands in");
        let error = track.tag_error.unwrap_or_default();
        assert!(error.contains("Aiff"), "{error}");
    }

    #[test]
    fn untagged_file_falls_back_to_file_name() {
        let track = read_track(&fixture("untagged.wav"), &TagMapping::default());
        assert_eq!(track.tag_error, None);
        assert_eq!(track.title, "untagged");
        assert_eq!(track.orchestra, None);
        assert_eq!(track.singer, None);
        assert_eq!(track.year, None);
        assert!(track.duration_ms.is_some());
    }

    #[test]
    fn unparseable_file_is_listed_with_an_error() {
        let track = read_track(&fixture("corrupt.mp3"), &TagMapping::default());
        assert_eq!(track.title, "corrupt");
        assert!(track.tag_error.is_some());
        assert_eq!(track.duration_ms, None);
    }

    #[test]
    fn mapping_falls_back_to_later_fields() {
        // No file has a NOPE tag, so the singer comes from Album Artist.
        let mapping = TagMapping {
            singer: vec![TagField::Custom("NOPE".into()), TagField::AlbumArtist],
            ..TagMapping::default()
        };
        let track = read_track(&fixture("tagged.flac"), &mapping);
        assert_eq!(track.singer.as_deref(), Some("Osvaldo Pugliese"));

        // The committed M4A fixture has no SINGER atom, so the default mapping
        // falls back too.
        let track = read_track(&fixture("tagged.m4a"), &TagMapping::default());
        assert_eq!(track.singer.as_deref(), Some("Osvaldo Pugliese"));
    }

    #[test]
    fn custom_fields_match_case_insensitively() {
        let mapping = TagMapping {
            singer: vec![TagField::Custom("singer".into())],
            ..TagMapping::default()
        };
        let (_dir, paths) = tagged_fixtures();
        for path in &paths {
            let name = path.display();
            let track = read_track(path, &mapping);
            assert_eq!(track.singer.as_deref(), Some("Alberto Morán"), "{name}");
        }
    }
}
