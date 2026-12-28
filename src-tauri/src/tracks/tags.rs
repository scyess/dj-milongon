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
use lofty::properties::FileProperties;
use lofty::tag::{ItemKey, Tag};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::Track;

/// The freeform MP4 atoms' "mean" that iTunes, and every reader, uses
/// (`----:com.apple.iTunes:NAME`).
pub(crate) const ITUNES_MEAN: &str = "com.apple.iTunes";

/// ID3v2 keeps a frame's several values in one, separated by this (the
/// standard's own separator).
pub(crate) const ID3V2_SEPARATOR: char = '\0';

/// A tag field that a track field can be read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "name", rename_all = "camelCase")]
#[ts(export)]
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
    /// Every field lofty has a key for, in the order the Settings window
    /// lists them.
    pub const STANDARD: [TagField; 9] = [
        TagField::Title,
        TagField::Artist,
        TagField::AlbumArtist,
        TagField::Album,
        TagField::Genre,
        TagField::Grouping,
        TagField::Date,
        TagField::Composer,
        TagField::Comment,
    ];

    /// The same field? Custom names match ignoring ASCII case, as when
    /// reading them.
    pub(crate) fn same(&self, other: &TagField) -> bool {
        match (self, other) {
            (TagField::Custom(a), TagField::Custom(b)) => a.eq_ignore_ascii_case(b),
            _ => self == other,
        }
    }

    /// The values of a standard field in a generic tag, in key order. A
    /// comment with a description isn't the Comment field: iTunes keeps
    /// gapless playback and volume data in comments named `iTunSMPB`,
    /// `iTunNORM`... (lofty gives every ID3v2 `COMM` frame the Comment key).
    pub(crate) fn values<'a>(&self, generic: &'a Tag) -> impl Iterator<Item = &'a str> {
        self.item_keys()
            .iter()
            .flat_map(move |key| generic.get_items(*key))
            .filter(|item| item.description().is_empty())
            .filter_map(|item| item.value().text())
    }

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

/// Which tag fields each track field is read from. The first non-empty field
/// wins; an empty list reads nothing (and a title then comes from the file's
/// name). "Write changes back" writes each field to the first in its list.
///
/// The DJ sets it in the Settings window; it's kept in the app's settings.
/// A field missing from the file takes its default (`#[serde(default)]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct TagMapping {
    pub title: Vec<TagField>,
    pub orchestra: Vec<TagField>,
    pub singer: Vec<TagField>,
    pub album: Vec<TagField>,
    pub year: Vec<TagField>,
    pub genre: Vec<TagField>,
}

impl Default for TagMapping {
    /// The owner's choice (2026-12-10): the orchestra from Artist, else
    /// Album Artist; the singer from a custom `SINGER` or `VOCALIST` tag,
    /// else Grouping. (Not Album Artist: on most albums that's the
    /// orchestra, and on a compilation "Various Artists".) Style isn't read
    /// from tags: it's set per tanda.
    fn default() -> Self {
        Self {
            title: vec![TagField::Title],
            orchestra: vec![TagField::Artist, TagField::AlbumArtist],
            singer: vec![
                TagField::Custom("SINGER".into()),
                TagField::Custom("VOCALIST".into()),
                TagField::Grouping,
            ],
            album: vec![TagField::Album],
            year: vec![TagField::Date],
            genre: vec![TagField::Genre],
        }
    }
}

impl TagMapping {
    /// Without blank custom names (the others trimmed) or a field listed
    /// twice for the same track field (the first is kept).
    pub fn tidy(self) -> Self {
        fn tidy_list(fields: Vec<TagField>) -> Vec<TagField> {
            let mut kept: Vec<TagField> = Vec::new();
            for field in fields {
                let field = match field {
                    TagField::Custom(name) if name.trim().is_empty() => continue,
                    TagField::Custom(name) => TagField::Custom(name.trim().to_owned()),
                    standard => standard,
                };
                if !kept.iter().any(|k| k.same(&field)) {
                    kept.push(field);
                }
            }
            kept
        }
        Self {
            title: tidy_list(self.title),
            orchestra: tidy_list(self.orchestra),
            singer: tidy_list(self.singer),
            album: tidy_list(self.album),
            year: tidy_list(self.year),
            genre: tidy_list(self.genre),
        }
    }
}

/// The tag each track field was read from: the first in its list with a
/// value (`None`: none had one). The DJ sees it in the track's panel (ⓘ),
/// and "Write changes back" writes down to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TagSources {
    #[ts(optional = nullable)]
    pub title: Option<TagField>,
    #[ts(optional = nullable)]
    pub orchestra: Option<TagField>,
    #[ts(optional = nullable)]
    pub singer: Option<TagField>,
    #[ts(optional = nullable)]
    pub album: Option<TagField>,
    /// Even if the value isn't a year the app understands.
    #[ts(optional = nullable)]
    pub year: Option<TagField>,
    #[ts(optional = nullable)]
    pub genre: Option<TagField>,
}

/// One value found in a file's tags: the tests' way to see what a file
/// holds after a write. (The Settings window listed a track's until
/// 2026-12-28; the Track Metadata dialog shows them now, read its own way.)
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundTag {
    pub field: TagField,
    pub value: String,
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
            bitrate_kbps: None,
            bpm: None,
            tag_error: Some(err.to_string()),
            sources: TagSources::default(),
        },
    }
}

/// The tag each track field of the file at `path` is read from now, for
/// "Write changes back" (which must know before it writes).
pub(crate) fn read_sources(path: &Path, mapping: &TagMapping) -> Result<TagSources, TagError> {
    Ok(FileTags::read(path)?.to_track(path, mapping).sources)
}

/// Every tag value in the file at `path` that a [`TagMapping`] can read:
/// the standard fields first, then the custom ones in the file's order.
/// A field with several values is listed once per value. (For the tests.)
#[cfg(test)]
pub(crate) fn list_tags(path: &Path) -> Result<Vec<FoundTag>, TagError> {
    Ok(FileTags::read(path)?.list())
}

/// The format's own tag, kept for [`TagField::Custom`] lookups.
pub(crate) enum NativeTag {
    Id3v2(Id3v2Tag),
    Vorbis(VorbisComments),
    Mp4(Ilst),
    None,
}

/// One file's tags, read once, in both of lofty's views (the metadata
/// dialog's reading uses them too: `metadata.rs`).
pub(crate) struct FileTags {
    pub(crate) generic: Option<Tag>,
    pub(crate) native: NativeTag,
    /// How long, and the audio's bit rate (kbps, 0 if unknown).
    pub(crate) sound: Sound,
}

/// A file's length and bit rate, from its format's properties.
#[derive(Clone, Copy)]
pub(crate) struct Sound {
    pub(crate) duration: Duration,
    pub(crate) kbps: u32,
}

/// A file's length and bit rate, from its format's properties (lofty
/// turns each format's into its `FileProperties`, the audio's own rate:
/// WAV's without its tags and cover art).
fn sound(properties: impl Into<FileProperties>) -> Sound {
    let properties = properties.into();
    Sound {
        duration: properties.duration(),
        // The audio's own rate; else (an Ogg file whose header leaves it
        // out) the whole file's.
        kbps: (properties.audio_bitrate())
            .filter(|kbps| *kbps > 0)
            .or(properties.overall_bitrate())
            .unwrap_or(0),
    }
}

impl FileTags {
    fn read(path: &Path) -> Result<Self, TagError> {
        Ok(Self::read_typed(path)?.1)
    }

    /// The file's tags, and its format.
    pub(crate) fn read_typed(path: &Path) -> Result<(FileType, Self), TagError> {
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
                Self::from_id3v2(file.id3v2(), sound(*file.properties()))
            }
            FileType::Aac => {
                let file = AacFile::read_from(&mut reader, options)?;
                Self::from_id3v2(file.id3v2(), sound(*file.properties()))
            }
            FileType::Wav => {
                let file = WavFile::read_from(&mut reader, options)?;
                let mut tags = Self::from_id3v2(file.id3v2(), sound(*file.properties()));
                // WAV files often carry only a RIFF INFO list, which has no custom fields.
                if tags.generic.is_none() {
                    tags.generic = file.riff_info().cloned().map(Tag::from);
                }
                tags
            }
            FileType::Flac => {
                let file = FlacFile::read_from(&mut reader, options)?;
                let sound = sound(*file.properties());
                match file.vorbis_comments() {
                    Some(vc) => Self::from_vorbis(vc, sound),
                    None => Self::from_id3v2(file.id3v2(), sound),
                }
            }
            FileType::Vorbis => {
                let file = VorbisFile::read_from(&mut reader, options)?;
                Self::from_vorbis(file.vorbis_comments(), sound(*file.properties()))
            }
            FileType::Mp4 => {
                let file = Mp4File::read_from(&mut reader, options)?;
                let ilst = file.ilst().cloned();
                Self {
                    generic: ilst.clone().map(Tag::from),
                    native: ilst.map_or(NativeTag::None, NativeTag::Mp4),
                    sound: sound(file.properties().clone()),
                }
            }
            other => return Err(TagError::UnsupportedFormat(other)),
        };
        Ok((file_type, tags))
    }

    fn from_id3v2(tag: Option<&Id3v2Tag>, sound: Sound) -> Self {
        // `Option<&T>::cloned()` turns a borrowed tag into an owned copy, like
        // a defensive copy in Java, so FileTags doesn't borrow from the file.
        let tag = tag.cloned();
        Self {
            generic: tag.clone().map(Tag::from),
            native: tag.map_or(NativeTag::None, NativeTag::Id3v2),
            sound,
        }
    }

    fn from_vorbis(vc: &VorbisComments, sound: Sound) -> Self {
        Self {
            generic: Some(Tag::from(vc.clone())),
            native: NativeTag::Vorbis(vc.clone()),
            sound,
        }
    }

    /// The first non-empty value among `fields`, trimmed.
    fn first(&self, fields: &[TagField]) -> Option<(String, TagField)> {
        fields.iter().find_map(|field| {
            let value = self.get(field)?.trim();
            (!value.is_empty()).then(|| (value.to_owned(), field.clone()))
        })
    }

    fn get(&self, field: &TagField) -> Option<&str> {
        if let TagField::Custom(name) = field {
            return self.native.custom(name);
        }
        field.values(self.generic.as_ref()?).next()
    }

    #[cfg(test)]
    fn list(&self) -> Vec<FoundTag> {
        let mut found: Vec<FoundTag> = Vec::new();
        let mut add = |field: TagField, value: &str| {
            let value = value.trim();
            let new = !found
                .iter()
                .any(|f| f.field.same(&field) && f.value == value);
            if !value.is_empty() && new {
                found.push(FoundTag {
                    field,
                    value: value.to_owned(),
                });
            }
        };
        if let Some(generic) = &self.generic {
            for field in TagField::STANDARD {
                for value in field.values(generic) {
                    add(field.clone(), value);
                }
            }
        }
        for (name, value) in self.native.customs() {
            add(TagField::Custom(name.to_owned()), value);
        }
        found
    }

    /// The file's BPM: the decimal one where the format has it (Vorbis'
    /// `BPM`, iTunes' own), else the whole one (`TBPM`), rounded; for an
    /// MP4, its `tmpo` atom, a number (which lofty's generic view leaves
    /// out: only text comes through it). None without one, or one that
    /// isn't a number from 1 to 999.
    fn bpm(&self) -> Option<u32> {
        let text = self.generic.as_ref().and_then(|generic| {
            [ItemKey::Bpm, ItemKey::IntegerBpm]
                .into_iter()
                .flat_map(|key| generic.get_items(key))
                .filter_map(|item| item.value().text())
                .find_map(parse_bpm)
        });
        text.or_else(|| match &self.native {
            NativeTag::Mp4(ilst) => mp4_tempo(ilst),
            _ => None,
        })
    }

    fn to_track(&self, path: &Path, mapping: &TagMapping) -> Track {
        let millis = self.sound.duration.as_millis();
        // Each field's value, and the tag it came from, apart (`unzip`).
        let (title, title_source) = self.first(&mapping.title).unzip();
        let (orchestra, orchestra_source) = self.first(&mapping.orchestra).unzip();
        let (singer, singer_source) = self.first(&mapping.singer).unzip();
        let (album, album_source) = self.first(&mapping.album).unzip();
        let (year, year_source) = self.first(&mapping.year).unzip();
        let (genre, genre_source) = self.first(&mapping.genre).unzip();
        Track {
            path: path.to_string_lossy().into_owned(),
            title: title.unwrap_or_else(|| file_stem(path)),
            orchestra,
            singer,
            album,
            year: year.as_deref().and_then(parse_year),
            genre,
            duration_ms: (millis > 0).then(|| u32::try_from(millis).ok()).flatten(),
            bitrate_kbps: (self.sound.kbps > 0).then_some(self.sound.kbps),
            bpm: self.bpm(),
            tag_error: None,
            sources: TagSources {
                title: title_source,
                orchestra: orchestra_source,
                singer: singer_source,
                album: album_source,
                year: year_source,
                genre: genre_source,
            },
        }
    }
}

impl NativeTag {
    /// Every value a [`TagField::Custom`] can read, with its name. For
    /// Vorbis comments, whose keys are all free text, the keys the standard
    /// fields read (`ARTIST`, `DATE`...) are left out. (For [`list_tags`].)
    #[cfg(test)]
    fn customs(&self) -> Vec<(&str, &str)> {
        match self {
            NativeTag::Id3v2(tag) => tag
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::UserText(ExtendedTextFrame {
                        description,
                        content,
                        ..
                    }) => Some((&**description, &**content)),
                    _ => None,
                })
                // Several values, one frame (the metadata dialog writes them so).
                .flat_map(|(name, content)| {
                    content
                        .split(ID3V2_SEPARATOR)
                        .map(move |value| (name, value))
                })
                .collect(),
            NativeTag::Vorbis(vc) => {
                let read_as_standard = |key: &str| {
                    ItemKey::from_key(lofty::tag::TagType::VorbisComments, key).is_some_and(
                        |item| {
                            TagField::STANDARD
                                .iter()
                                .any(|field| field.item_keys().contains(&item))
                        },
                    )
                };
                vc.items()
                    .filter(|(key, _)| !read_as_standard(key))
                    .collect()
            }
            NativeTag::Mp4(ilst) => ilst
                .into_iter()
                .filter_map(|atom| match atom.ident() {
                    AtomIdent::Freeform { mean, name } if mean == ITUNES_MEAN => Some((name, atom)),
                    _ => None,
                })
                .flat_map(|(name, atom)| {
                    atom.data().filter_map(move |data| match data {
                        AtomData::UTF8(s) | AtomData::UTF16(s) => Some((&**name, s.as_str())),
                        _ => None,
                    })
                })
                .collect(),
            NativeTag::None => Vec::new(),
        }
    }

    fn custom(&self, name: &str) -> Option<&str> {
        match self {
            NativeTag::Id3v2(tag) => tag.into_iter().find_map(|frame| match frame {
                // Of several values in one frame, the first.
                Frame::UserText(ExtendedTextFrame {
                    description,
                    content,
                    ..
                }) if description.eq_ignore_ascii_case(name) => content
                    .split(ID3V2_SEPARATOR)
                    .map(str::trim)
                    .find(|value| !value.is_empty()),
                _ => None,
            }),
            // Vorbis comment keys are case-insensitive by spec, and lofty's `get` honors that.
            NativeTag::Vorbis(vc) => vc.get(name),
            NativeTag::Mp4(ilst) => {
                let atom = ilst.into_iter().find(|atom| match atom.ident() {
                    AtomIdent::Freeform {
                        mean,
                        name: atom_name,
                    } => mean == ITUNES_MEAN && atom_name.eq_ignore_ascii_case(name),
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

/// An MP4's `tmpo` atom: a whole number, as iTunes and the DJ apps write it
/// (a signed or unsigned integer, or two bytes of an implicit type), or
/// text; within 1 to 999.
pub(crate) fn mp4_tempo(ilst: &Ilst) -> Option<u32> {
    let atom = ilst.get(&AtomIdent::Fourcc(*b"tmpo"))?;
    atom.data()
        .find_map(|data| match data {
            AtomData::SignedInteger(n) => u32::try_from(*n).ok(),
            AtomData::UnsignedInteger(n) => Some(*n),
            AtomData::UTF8(text) => parse_bpm(text),
            AtomData::Unknown { data, .. } => <[u8; 2]>::try_from(data.as_slice())
                .ok()
                .map(|b| u32::from(u16::from_be_bytes(b))),
            _ => None,
        })
        .filter(|bpm| (1..=999).contains(bpm))
}

/// A BPM tag's value as a whole number: "128", "127.6" (rounded), within
/// what music has (1 to 999); else none.
fn parse_bpm(text: &str) -> Option<u32> {
    let bpm: f64 = text.trim().parse().ok()?;
    let rounded = bpm.round();
    // In range: the cast can't truncate (like a checked Java `(int)`).
    (1.0..=999.0).contains(&rounded).then_some(rounded as u32)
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
    fn reads_the_bpm_tag_whole_or_decimal_rounded() {
        use lofty::file::TaggedFileExt;
        let dir = tempfile::tempdir().unwrap();
        // MP3: ID3's TBPM, whole. FLAC: Vorbis' BPM, a decimal.
        for (name, key, value, wanted) in [
            ("tagged.mp3", ItemKey::IntegerBpm, "128", 128),
            ("tagged.flac", ItemKey::Bpm, "127.6", 128),
        ] {
            let path = dir.path().join(name);
            std::fs::copy(fixture(name), &path).unwrap();
            let mut file = lofty::read_from_path(&path).unwrap();
            let tag = file.primary_tag_mut().unwrap();
            tag.insert_text(key, value.into());
            tag.save_to_path(&path, WriteOptions::default()).unwrap();
            let track = read_track(&path, &TagMapping::default());
            assert_eq!(track.bpm, Some(wanted), "{name}");
        }
        // An M4A's tmpo, a number, as iTunes writes it (written through
        // the native atoms: lofty's generic view would write text).
        let m4a = dir.path().join("tagged.m4a");
        std::fs::copy(fixture("tagged.m4a"), &m4a).unwrap();
        let mut file =
            Mp4File::read_from(&mut std::fs::File::open(&m4a).unwrap(), ParseOptions::new())
                .unwrap();
        let ilst = file.ilst_mut().unwrap();
        ilst.insert(Atom::new(
            AtomIdent::Fourcc(*b"tmpo"),
            AtomData::SignedInteger(126),
        ));
        ilst.save_to_path(&m4a, WriteOptions::default()).unwrap();
        assert_eq!(read_track(&m4a, &TagMapping::default()).bpm, Some(126));
        // None in a fixture without one.
        assert_eq!(
            read_track(&fixture("tagged.ogg"), &TagMapping::default()).bpm,
            None
        );
    }

    #[test]
    fn a_bpm_is_a_whole_number_of_beats_or_none() {
        assert_eq!(parse_bpm("128"), Some(128));
        assert_eq!(parse_bpm(" 63.5 "), Some(64));
        assert_eq!(parse_bpm("0"), None);
        assert_eq!(parse_bpm("fast"), None);
        assert_eq!(parse_bpm("12000"), None);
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
            // Every format says its bit rate (the fixtures are small: a few
            // to a few hundred kbps, never 0 or absurd).
            let kbps = track.bitrate_kbps.unwrap_or(0);
            assert!((1..=5000).contains(&kbps), "{name}: {kbps} kbps");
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

        // The committed M4A fixture has no SINGER atom (nor VOCALIST), so
        // the default mapping falls back to Grouping.
        let track = read_track(&fixture("tagged.m4a"), &TagMapping::default());
        assert_eq!(track.singer.as_deref(), Some("Traditional"));

        // Apple Lossless in the same container: the same tags, and its length
        // (read from the `alac` box rather than AAC's).
        let track = read_track(&fixture("alac.m4a"), &TagMapping::default());
        assert_eq!(track.tag_error, None);
        assert_eq!(
            (track.title.as_str(), track.orchestra.as_deref()),
            ("Recuerdo", Some("Osvaldo Pugliese"))
        );
        let ms = track.duration_ms.unwrap_or_default();
        assert!((900..1300).contains(&ms), "{ms} ms");

        // Nothing to read from: no singer, and the title is the file's name.
        let nothing = TagMapping {
            title: vec![],
            singer: vec![],
            ..TagMapping::default()
        };
        let track = read_track(&fixture("tagged.flac"), &nothing);
        assert_eq!((track.title.as_str(), track.singer), ("tagged", None));
    }

    #[test]
    fn the_default_mapping_is_the_owners_choice() {
        let mapping = TagMapping::default();
        assert_eq!(mapping.orchestra, [TagField::Artist, TagField::AlbumArtist]);
        assert_eq!(
            mapping.singer,
            [
                TagField::Custom("SINGER".into()),
                TagField::Custom("VOCALIST".into()),
                TagField::Grouping
            ]
        );
        assert_eq!(mapping.clone().tidy(), mapping, "already tidy");
    }

    #[test]
    fn tidying_drops_blank_and_repeated_fields() {
        let custom = |name: &str| TagField::Custom(name.into());
        let mapping = TagMapping {
            title: vec![],
            singer: vec![
                custom(" Cantor "),
                TagField::Grouping,
                custom("cantor"),
                custom(""),
                TagField::Grouping,
                custom("Voz"),
            ],
            ..TagMapping::default()
        }
        .tidy();
        assert_eq!(
            mapping.singer,
            [custom("Cantor"), TagField::Grouping, custom("Voz")]
        );
        assert_eq!(mapping.title, [], "an empty list stays empty");
    }

    #[test]
    fn lists_every_tag_a_mapping_can_read() {
        let (_dir, paths) = tagged_fixtures();
        for path in &paths {
            let name = path.display();
            let found = list_tags(path).unwrap();
            let has = |field: TagField, value: &str| {
                found
                    .iter()
                    .any(|f| f.field.same(&field) && f.value == value)
            };
            assert!(has(TagField::Title, "Recuerdo"), "{name}: {found:?}");
            assert!(has(TagField::Artist, "Osvaldo Pugliese"), "{name}");
            assert!(has(TagField::AlbumArtist, "Osvaldo Pugliese"), "{name}");
            assert!(has(TagField::Grouping, "Traditional"), "{name}");
            assert!(has(TagField::Date, "1944-05-23"), "{name}");
            assert!(
                has(TagField::Custom("SINGER".into()), "Alberto Morán"),
                "{name}: {found:?}"
            );
            // A Vorbis comment the standard fields read isn't listed again
            // as a custom one.
            assert!(
                !found.iter().any(
                    |f| matches!(&f.field, TagField::Custom(n) if n.eq_ignore_ascii_case("artist"))
                ),
                "{name}: {found:?}"
            );
            let standard_first = found
                .iter()
                .skip_while(|f| !matches!(f.field, TagField::Custom(_)))
                .all(|f| matches!(f.field, TagField::Custom(_)));
            assert!(standard_first, "{name}: {found:?}");
        }
        assert_eq!(list_tags(&fixture("untagged.wav")).unwrap(), []);
        assert!(list_tags(&fixture("corrupt.mp3")).is_err());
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
