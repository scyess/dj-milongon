//! A track's metadata, all of it, for the dialog that edits it (milestone
//! 15, step 9, the owner's): every tag the file has, custom ones included,
//! and the standard tags it lacks, blank (an MP3 without a track number
//! still shows Track Number), each with the track fields the tag mapping
//! reads from it (the 🗺️ by its name). Read with `tags.rs`' reading;
//! written back with `write::write_metadata`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use lofty::file::FileType;
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::mp4::{AtomData, AtomIdent, Ilst};
use lofty::tag::{ItemKey, SplitTag, Tag, TagType};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::tags::{
    FileTags, ID3V2_SEPARATOR, ITUNES_MEAN, NativeTag, TagError, TagField, TagMapping, mp4_tempo,
};

/// A file's metadata, as the dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrackMetadata {
    /// The file's format, as the DJ knows it ("MP3", "FLAC").
    pub format: String,
    #[ts(optional = nullable)]
    pub duration_ms: Option<u32>,
    #[ts(optional = nullable)]
    pub bitrate_kbps: Option<u32>,
    /// The standard tags the dialog always shows, then the file's other
    /// standard tags, then its custom ones, each in the file's order.
    pub tags: Vec<MetadataTag>,
}

/// One tag, and its values (none: the file hasn't it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct MetadataTag {
    pub key: MetadataKey,
    /// Its name for the DJ ("Track Number"; a custom tag's own).
    pub label: String,
    pub values: Vec<String>,
    /// Whether it can hold several values (a number, a track number say,
    /// only one: the dialog offers no "+" for it).
    pub multiple: bool,
    /// The track fields the tag mapping reads from it, which a change to
    /// it changes in the milonga.
    pub mapped: Vec<MappedField>,
}

/// A track field the tag mapping reads from tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum MappedField {
    Title,
    Orchestra,
    Singer,
    Album,
    Year,
    Genre,
}

/// Which tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "name", rename_all = "camelCase")]
#[ts(export)]
pub enum MetadataKey {
    /// A tag lofty knows, the same in every format, by its key's name
    /// ("TrackNumber"; `item_key`).
    Standard(String),
    /// A custom tag, by name: ID3v2 `TXXX` frame description, Vorbis
    /// comment key, or MP4 `----:com.apple.iTunes:` freeform atom name.
    Custom(String),
}

/// The standard tags every file's dialog shows, blank if it lacks them
/// (where its format has a place for them), in this order.
const SHOWN: [(ItemKey, &str); 18] = [
    (ItemKey::TrackTitle, "Title"),
    (ItemKey::TrackArtist, "Artist"),
    (ItemKey::AlbumTitle, "Album"),
    (ItemKey::AlbumArtist, "Album Artist"),
    (ItemKey::Composer, "Composer"),
    (ItemKey::Lyricist, "Lyricist"),
    (ItemKey::Conductor, "Conductor"),
    (ItemKey::Genre, "Genre"),
    (ItemKey::ContentGroup, "Grouping"),
    (ItemKey::RecordingDate, "Date"),
    (ItemKey::TrackNumber, "Track Number"),
    (ItemKey::TrackTotal, "Track Total"),
    (ItemKey::DiscNumber, "Disc Number"),
    (ItemKey::DiscTotal, "Disc Total"),
    (ItemKey::IntegerBpm, "BPM"),
    (ItemKey::Label, "Label"),
    (ItemKey::Comment, "Comment"),
    (ItemKey::CopyrightMessage, "Copyright"),
];

/// Better names than their keys' for some other standard tags.
const NAMES: [(ItemKey, &str); 8] = [
    (ItemKey::AppleId3v2ContentGroup, "Grouping (iTunes)"),
    (ItemKey::Year, "Year"),
    (ItemKey::UnsyncLyrics, "Lyrics"),
    (ItemKey::Isrc, "ISRC"),
    (ItemKey::EncodedBy, "Encoded By"),
    (ItemKey::EncoderSoftware, "Encoder"),
    (ItemKey::EncoderSettings, "Encoder Settings"),
    (ItemKey::Bpm, "BPM (Decimal)"),
];

/// The track fields the tag mapping reads, with where it reads each.
fn mapped_fields(mapping: &TagMapping) -> [(MappedField, &[TagField]); 6] {
    [
        (MappedField::Title, &mapping.title),
        (MappedField::Orchestra, &mapping.orchestra),
        (MappedField::Singer, &mapping.singer),
        (MappedField::Album, &mapping.album),
        (MappedField::Year, &mapping.year),
        (MappedField::Genre, &mapping.genre),
    ]
}

/// A standard key's name in [`MetadataKey::Standard`]. Never saved (it
/// only goes to the page and back within a run), so lofty's own name
/// for the key (its `Debug`) is fine; a test checks every key has its
/// own, and comes back from it.
pub(crate) fn key_name(key: ItemKey) -> String {
    format!("{key:?}")
}

/// Every standard key, by its name, made once.
static KEYS: LazyLock<HashMap<String, ItemKey>> = LazyLock::new(|| {
    ItemKey::VARIANTS
        .iter()
        .map(|key| (key_name(*key), *key))
        .collect()
});

/// The key a [`MetadataKey::Standard`] names, if lofty has it.
pub(crate) fn item_key(name: &str) -> Option<ItemKey> {
    KEYS.get(name).copied()
}

/// Whether a standard tag can hold several values: not a number or a
/// flag (each format keeps only one: a track number, a BPM).
pub(crate) fn holds_several(key: ItemKey) -> bool {
    !key.is_numeric() && !key.is_flag()
}

/// A standard key's name for the DJ: ours, else its key's, in words
/// ("MusicBrainzReleaseId": "Music Brainz Release Id").
pub(crate) fn label(key: ItemKey) -> String {
    if let Some((_, name)) = SHOWN.iter().chain(&NAMES).find(|(k, _)| *k == key) {
        return (*name).to_owned();
    }
    let mut words = String::new();
    for c in key_name(key).chars() {
        if c.is_ascii_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.push(c);
    }
    words
}

/// The kind of tag a file of `file_type` keeps its metadata in (a write
/// makes one if it has none): `None` for a format the app doesn't write.
pub(crate) fn tag_type(file_type: FileType) -> Option<TagType> {
    match file_type {
        FileType::Mpeg | FileType::Aac | FileType::Wav => Some(TagType::Id3v2),
        FileType::Flac | FileType::Vorbis => Some(TagType::VorbisComments),
        FileType::Mp4 => Some(TagType::Mp4Ilst),
        _ => None,
    }
}

/// A format's name for the DJ.
fn format_name(file_type: FileType) -> String {
    match file_type {
        FileType::Mpeg => "MP3".to_owned(),
        FileType::Aac => "AAC".to_owned(),
        FileType::Wav => "WAV".to_owned(),
        FileType::Flac => "FLAC".to_owned(),
        FileType::Vorbis => "Ogg Vorbis".to_owned(),
        FileType::Mp4 => "MP4".to_owned(),
        other => format!("{other:?}"),
    }
}

/// Why a custom tag can't have a name the DJ gave (the metadata dialog's
/// "Add Custom Tag"), or reading the file failed.
#[derive(Debug, Error)]
pub enum CustomTagError {
    #[error(transparent)]
    Read(#[from] TagError),
    #[error("“{name}” can't name a custom tag in this file: {why}")]
    Refused { name: String, why: &'static str },
}

/// Why `name` can't name a custom tag in a file of `tag_type`, if it
/// can't: blank; a Vorbis comment's key not plain letters, digits and
/// punctuation; a standard tag's own name there (it would be written beside
/// it, or over it).
pub(crate) fn custom_name_refused(name: &str, tag_type: TagType) -> Option<&'static str> {
    if name.trim().is_empty() {
        return Some("it's blank");
    }
    // A Vorbis comment's key: plain letters, digits and punctuation, no "=".
    let vorbis_key = name.chars().all(|c| (' '..='}').contains(&c) && c != '=');
    if tag_type == TagType::VorbisComments && !vorbis_key {
        return Some(
            "its tags allow only unaccented letters (A–Z), digits, spaces and punctuation, without “=”",
        );
    }
    let standard = match tag_type {
        TagType::Mp4Ilst => ItemKey::from_key(tag_type, &format!("----:{ITUNES_MEAN}:{name}")),
        _ => ItemKey::from_key(tag_type, name),
    };
    standard.map(|_| "it's a standard tag's name")
}

/// The tag named `name` (trimmed) to add in the dialog ("Add Custom Tag"),
/// for the file at `path`, in this order (names compared ignoring ASCII
/// case, as the files' own are):
/// - one the dialog shows already (a standard tag by its name for the DJ,
///   "Title"; a custom one by its own): it, to go to;
/// - a standard tag lofty knows by this name (its key in this format, MOOD
///   in a FLAC; or its name for the DJ, "Mood"): it, blank (a custom tag of
///   that name would be written beside it, and read by no player);
/// - else a new custom tag, blank, with what `mapping` reads from it, or
///   why the file can't have that name.
pub fn custom_tag(
    path: &Path,
    name: &str,
    mapping: &TagMapping,
) -> Result<MetadataTag, CustomTagError> {
    let name = name.trim();
    let refused = |why| CustomTagError::Refused {
        name: name.to_owned(),
        why,
    };
    if name.is_empty() {
        return Err(refused("it's blank"));
    }
    let (tag_type, metadata) = read_typed(path, mapping)?;
    if let Some(shown) = metadata
        .tags
        .iter()
        .find(|tag| tag.label.eq_ignore_ascii_case(name))
    {
        return Ok(shown.clone());
    }
    let own_key = match tag_type {
        TagType::Mp4Ilst => ItemKey::from_key(tag_type, &format!("----:{ITUNES_MEAN}:{name}"))
            .or_else(|| ItemKey::from_key(tag_type, name)),
        _ => ItemKey::from_key(tag_type, name),
    };
    let standard = own_key.or_else(|| {
        ItemKey::supported_keys(tag_type)
            .iter()
            .copied()
            .find(|key| label(*key).eq_ignore_ascii_case(name))
    });
    if let Some(standard) = standard {
        let key = MetadataKey::Standard(key_name(standard));
        if let Some(shown) = metadata.tags.into_iter().find(|tag| tag.key == key) {
            return Ok(shown);
        }
        return Ok(MetadataTag {
            mapped: mapped(mapping, &key, tag_type),
            key,
            label: label(standard),
            values: Vec::new(),
            multiple: holds_several(standard),
        });
    }
    if let Some(why) = custom_name_refused(name, tag_type) {
        return Err(refused(why));
    }
    let key = MetadataKey::Custom(name.to_owned());
    Ok(MetadataTag {
        mapped: mapped(mapping, &key, tag_type),
        key,
        label: name.to_owned(),
        values: Vec::new(),
        multiple: true,
    })
}

/// The metadata of the file at `path`, with what `mapping` reads from it.
pub fn read_metadata(path: &Path, mapping: &TagMapping) -> Result<TrackMetadata, TagError> {
    Ok(read_typed(path, mapping)?.1)
}

/// [`read_metadata`], and the kind of tag the file keeps it in.
fn read_typed(path: &Path, mapping: &TagMapping) -> Result<(TagType, TrackMetadata), TagError> {
    let (file_type, file) = FileTags::read_typed(path)?;
    let tag_type = tag_type(file_type).ok_or(TagError::UnsupportedFormat(file_type))?;
    let empty = Tag::new(tag_type);
    let generic = file.generic.as_ref().unwrap_or(&empty);
    let supported = ItemKey::supported_keys(tag_type);

    let mut keys: Vec<ItemKey> = SHOWN
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| supported.contains(key) || !standard_values(generic, *key).is_empty())
        .collect();
    // The file's other standard tags, in its order (text ones: not a
    // picture's or a web address's).
    for item in generic.items() {
        let key = item.key();
        let shown = SHOWN.iter().any(|(k, _)| *k == key);
        if !shown
            && !keys.contains(&key)
            && item.description().is_empty()
            && item.value().text().is_some()
        {
            keys.push(key);
        }
    }

    let mut tags: Vec<MetadataTag> = keys
        .into_iter()
        .map(|key| {
            let name = MetadataKey::Standard(key_name(key));
            let mut values = standard_values(generic, key);
            // An MP4's BPM, its `tmpo` atom: a number, which lofty's
            // generic view leaves out.
            if key == ItemKey::IntegerBpm
                && values.is_empty()
                && let NativeTag::Mp4(ilst) = &file.native
            {
                values.extend(mp4_tempo(ilst).map(|bpm| bpm.to_string()));
            }
            MetadataTag {
                mapped: mapped(mapping, &name, tag_type),
                key: name,
                label: label(key),
                values,
                multiple: holds_several(key),
            }
        })
        .collect();
    for (name, values) in customs(&file.native) {
        let key = MetadataKey::Custom(name.clone());
        tags.push(MetadataTag {
            mapped: mapped(mapping, &key, tag_type),
            key,
            label: name,
            values,
            multiple: true,
        });
    }

    let millis = file.sound.duration.as_millis();
    Ok((
        tag_type,
        TrackMetadata {
            format: format_name(file_type),
            duration_ms: (millis > 0).then(|| u32::try_from(millis).ok()).flatten(),
            bitrate_kbps: (file.sound.kbps > 0).then_some(file.sound.kbps),
            tags,
        },
    ))
}

/// A standard tag's values, trimmed, in the file's order (lofty has split
/// an ID3v2 frame's several values already). A comment with a description
/// isn't the Comment tag (iTunes' gapless playback data: see
/// `TagField::values`), so it's left out, and a write keeps it. A track or
/// disc number of 0 is none: a file with only a total keeps it so ("0/12").
fn standard_values(generic: &Tag, key: ItemKey) -> Vec<String> {
    let numbered = matches!(key, ItemKey::TrackNumber | ItemKey::DiscNumber);
    generic
        .get_items(key)
        .filter(|item| item.description().is_empty())
        .filter_map(|item| item.value().text())
        .map(str::trim)
        .filter(|value| !value.is_empty() && !(numbered && *value == "0"))
        .map(str::to_owned)
        .collect()
}

/// The custom tags in a native tag (what's left once lofty has taken the
/// tags it knows), each with its values, by its first spelling (names
/// match ignoring case), in the file's order.
fn customs(native: &NativeTag) -> Vec<(String, Vec<String>)> {
    let found: Vec<(String, String)> = match native {
        NativeTag::Id3v2(tag) => {
            let (remainder, _) = tag.clone().split_tag();
            Id3v2Tag::from(remainder)
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::UserText(ExtendedTextFrame {
                        description,
                        content,
                        ..
                    }) => Some((description.to_string(), content.to_string())),
                    _ => None,
                })
                .flat_map(|(name, content)| {
                    content
                        .split(ID3V2_SEPARATOR)
                        .map(|value| (name.clone(), value.to_owned()))
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        NativeTag::Vorbis(vc) => {
            let (remainder, _) = vc.clone().split_tag();
            remainder
                .items()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        }
        NativeTag::Mp4(ilst) => {
            let (remainder, _) = ilst.clone().split_tag();
            Ilst::from(remainder)
                .into_iter()
                .filter_map(|atom| match atom.ident() {
                    AtomIdent::Freeform { mean, name } if mean == ITUNES_MEAN => {
                        Some((name.to_string(), atom))
                    }
                    _ => None,
                })
                .flat_map(|(name, atom)| {
                    atom.data()
                        .filter_map(|data| match data {
                            AtomData::UTF8(s) | AtomData::UTF16(s) => {
                                Some((name.clone(), s.clone()))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        NativeTag::None => Vec::new(),
    };
    let mut customs: Vec<(String, Vec<String>)> = Vec::new();
    for (name, value) in found {
        let value = value.trim();
        let slot = match customs
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            Some(i) => i,
            None => {
                customs.push((name, Vec::new()));
                customs.len() - 1
            }
        };
        if !value.is_empty() {
            customs[slot].1.push(value.to_owned());
        }
    }
    customs
}

/// The track fields `mapping` reads from the tag `key`.
fn mapped(mapping: &TagMapping, key: &MetadataKey, tag_type: TagType) -> Vec<MappedField> {
    mapped_fields(mapping)
        .into_iter()
        .filter(|(_, fields)| fields.iter().any(|field| reads(field, key, tag_type)))
        .map(|(field, _)| field)
        .collect()
}

/// Whether the tag mapping's `field` reads the tag `key`.
fn reads(field: &TagField, key: &MetadataKey, tag_type: TagType) -> bool {
    match (field, key) {
        (TagField::Custom(name), MetadataKey::Custom(custom)) => name.eq_ignore_ascii_case(custom),
        // A custom name that's a standard tag's own in this format, where
        // `tags.rs` would find it reading the custom one.
        (TagField::Custom(name), MetadataKey::Standard(standard)) => item_key(standard)
            .and_then(|key| key.map_key(tag_type))
            .is_some_and(|native| custom_name(native, tag_type).eq_ignore_ascii_case(name)),
        (field, MetadataKey::Standard(standard)) => {
            item_key(standard).is_some_and(|key| field.item_keys().contains(&key))
        }
        (_, MetadataKey::Custom(_)) => false,
    }
}

/// The name a custom tag would have to have to be read as the standard tag
/// whose own key in `tag_type` is `native`, as `tags.rs` reads custom tags:
/// a Vorbis comment's key; an ID3v2 `TXXX` frame's description (not a frame
/// of its own, `TIT2`); an MP4 freeform atom's name. None matches: "".
fn custom_name(native: &str, tag_type: TagType) -> &str {
    match tag_type {
        TagType::VorbisComments => native,
        TagType::Id3v2 => {
            let frame_id = native.len() == 4
                && native
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            if frame_id { "" } else { native }
        }
        TagType::Mp4Ilst => native
            .strip_prefix("----:")
            .and_then(|rest| rest.strip_prefix(ITUNES_MEAN))
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(""),
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn tag<'a>(metadata: &'a TrackMetadata, key: &MetadataKey) -> &'a MetadataTag {
        metadata
            .tags
            .iter()
            .find(|tag| tag.key.eq(key) || matches!((&tag.key, key), (MetadataKey::Custom(a), MetadataKey::Custom(b)) if a.eq_ignore_ascii_case(b)))
            .unwrap_or_else(|| panic!("{key:?} in {:?}", metadata.tags))
    }

    fn standard(key: ItemKey) -> MetadataKey {
        MetadataKey::Standard(key_name(key))
    }

    #[test]
    fn every_tag_is_shown_with_the_standard_ones_a_file_lacks_and_what_the_milonga_reads() {
        for name in [
            "tagged.mp3",
            "tagged.flac",
            "tagged.m4a",
            "tagged.ogg",
            "tagged.aac",
        ] {
            let metadata = read_metadata(&fixture(name), &TagMapping::default()).unwrap();
            let title = tag(&metadata, &standard(ItemKey::TrackTitle));
            assert_eq!(title.values, ["Recuerdo"], "{name}");
            assert_eq!(title.label, "Title");
            assert_eq!(title.mapped, [MappedField::Title], "{name}");
            let artist = tag(&metadata, &standard(ItemKey::TrackArtist));
            assert_eq!(artist.values, ["Osvaldo Pugliese"], "{name}");
            assert_eq!(artist.mapped, [MappedField::Orchestra], "{name}");
            // Not in the file, shown blank.
            let track = tag(&metadata, &standard(ItemKey::TrackNumber));
            assert!(track.values.is_empty(), "{name}: {track:?}");
            assert_eq!(track.label, "Track Number");
            assert!(track.mapped.is_empty());
            assert!(!track.multiple, "{name}: a number, one value");
            assert!(artist.multiple, "{name}");
            // A custom tag, which the mapping reads as the singer (not in
            // the M4A fixture: ffmpeg can't write it there, make-fixtures.sh).
            if name != "tagged.m4a" {
                let singer = tag(&metadata, &MetadataKey::Custom("SINGER".into()));
                assert_eq!(singer.values, ["Alberto Morán"], "{name}");
                assert_eq!(singer.mapped, [MappedField::Singer], "{name}");
                assert!(singer.multiple);
            }
            // The standard ones first, in the dialog's order.
            assert_eq!(metadata.tags[0].label, "Title", "{name}");
            assert!(metadata.duration_ms.is_some(), "{name}");
        }
    }

    #[test]
    fn a_format_and_length_for_the_dj_and_none_for_a_format_not_written() {
        let mp3 = read_metadata(&fixture("tagged.mp3"), &TagMapping::default()).unwrap();
        assert_eq!(mp3.format, "MP3");
        assert!(matches!(
            read_metadata(&fixture("untagged.aiff"), &TagMapping::default()),
            Err(TagError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn a_wav_with_only_riff_info_shows_it() {
        let metadata = read_metadata(&fixture("riff.wav"), &TagMapping::default()).unwrap();
        assert_eq!(metadata.format, "WAV");
        assert!(
            !tag(&metadata, &standard(ItemKey::TrackTitle))
                .values
                .is_empty()
        );
    }

    #[test]
    fn standard_keys_have_names_for_the_dj() {
        assert_eq!(label(ItemKey::TrackNumber), "Track Number");
        assert_eq!(label(ItemKey::Isrc), "ISRC");
        assert_eq!(
            label(ItemKey::MusicBrainzReleaseId),
            "Music Brainz Release Id"
        );
        assert_eq!(item_key("TrackNumber"), Some(ItemKey::TrackNumber));
        assert_eq!(item_key("NoSuchKey"), None);
    }

    #[test]
    fn a_custom_name_is_read_as_a_standard_tag_only_where_tags_rs_would_find_it() {
        let with = |name: &str| TagMapping {
            genre: vec![TagField::Custom(name.into())],
            ..TagMapping::default()
        };
        let genre = [MappedField::Genre];
        // A Vorbis comment's key.
        let track = standard(ItemKey::TrackNumber);
        assert_eq!(
            mapped(&with("tracknumber"), &track, TagType::VorbisComments),
            genre
        );
        // ID3v2: a TXXX description lofty knows, never a frame of its own.
        let release = standard(ItemKey::MusicBrainzReleaseId);
        let id3_name = ItemKey::MusicBrainzReleaseId
            .map_key(TagType::Id3v2)
            .unwrap();
        assert_eq!(mapped(&with(id3_name), &release, TagType::Id3v2), genre);
        let title = standard(ItemKey::TrackTitle);
        assert!(!mapped(&with("TIT2"), &title, TagType::Id3v2).contains(&MappedField::Genre));
        // MP4: a freeform atom's name.
        let mp4_key = ItemKey::MusicBrainzReleaseId
            .map_key(TagType::Mp4Ilst)
            .unwrap();
        let mp4_name = mp4_key.rsplit(':').next().unwrap();
        assert_eq!(mapped(&with(mp4_name), &release, TagType::Mp4Ilst), genre);
        assert!(!mapped(&with("©nam"), &title, TagType::Mp4Ilst).contains(&MappedField::Genre));
    }

    #[test]
    fn every_standard_key_has_a_name_of_its_own_that_comes_back() {
        for key in ItemKey::VARIANTS {
            assert_eq!(item_key(&key_name(*key)), Some(*key), "{key:?}");
        }
        assert_eq!(KEYS.len(), ItemKey::VARIANTS.len(), "no two alike");
    }

    #[test]
    fn a_tag_to_add_is_the_files_own_a_standard_one_or_a_new_custom_one() {
        let mapping = TagMapping::default();
        let added = |file: &str, name: &str| custom_tag(&fixture(file), name, &mapping).unwrap();
        // Shown already (a custom one, a name's case aside; a standard one
        // by its name for the DJ): it, to go to.
        let singer = added("tagged.flac", " singer ");
        assert_eq!(singer.values, ["Alberto Morán"]);
        let title = added("tagged.mp3", "title");
        assert_eq!(title.key, standard(ItemKey::TrackTitle));
        assert_eq!(title.values, ["Recuerdo"]);
        // A standard tag the file lacks, by its key (MOOD in a FLAC) or its
        // name ("Mood" in an MP3, whose key is TMOO): it, blank.
        let mood = added("tagged.flac", "MOOD");
        assert_eq!(mood.key, standard(ItemKey::Mood));
        assert!(mood.values.is_empty());
        assert_eq!(added("tagged.mp3", "Mood").key, standard(ItemKey::Mood));
        let id = added("tagged.m4a", "MusicBrainz Album Id");
        assert_eq!(id.key, standard(ItemKey::MusicBrainzReleaseId));
        // Else a new custom one, blank, with what the mapping reads.
        let new = added("tagged.m4a", "SINGER");
        assert_eq!(new.key, MetadataKey::Custom("SINGER".into()));
        assert!(new.values.is_empty() && new.multiple);
        assert_eq!(new.mapped, [MappedField::Singer]);
        let recorded = added("tagged.mp3", "RECORDED AT");
        assert!(recorded.mapped.is_empty());
    }

    #[test]
    fn a_custom_tags_name_the_file_cant_have_is_refused_saying_why() {
        let mapping = TagMapping::default();
        let refused = |file: &str, name: &str| match custom_tag(&fixture(file), name, &mapping) {
            Err(CustomTagError::Refused { why, .. }) => why,
            other => panic!("{file} {name:?}: {other:?}"),
        };
        assert_eq!(refused("tagged.flac", "  "), "it's blank");
        assert!(refused("tagged.flac", "AÑO").contains("unaccented letters"));
        // ID3v2 takes any other name.
        assert!(custom_tag(&fixture("tagged.mp3"), "AÑO", &mapping).is_ok());
        let err = custom_tag(&fixture("tagged.flac"), "A=B", &mapping).unwrap_err();
        assert_eq!(
            err.to_string(),
            "“A=B” can't name a custom tag in this file: its tags allow only unaccented letters (A–Z), digits, spaces and punctuation, without “=”"
        );
    }
}
