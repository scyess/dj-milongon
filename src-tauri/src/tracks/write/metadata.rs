//! The metadata dialog's changes saved into a file: any tag set to its new
//! values (none: removed), standard or custom, everything else kept
//! (milestone 15, step 9). Unlike [`write_fields`](super::write_fields),
//! no tag mapping: each change names its tag.

use std::path::Path;

use lofty::probe::Probe;
use lofty::tag::{ItemKey, MergeTag, SplitTag, TagType};
use serde::Deserialize;
use ts_rs::TS;

use super::custom::CustomFields;
use super::file::{TagEditor, rewrite, writable};
use super::{WriteError, in_step, set_standard};
use crate::tracks::metadata::{
    MetadataKey, custom_name_refused, holds_several, item_key, label, tag_type,
};
use crate::tracks::tags::TagField;

/// One tag's new values (none: it's removed from the file).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct TagChange {
    pub key: MetadataKey,
    pub values: Vec<String>,
}

/// A change resolved to where it's stored, its values trimmed, blank ones
/// left out.
enum Edit<'a> {
    /// A tag lofty knows.
    Standard(ItemKey, Vec<&'a str>),
    /// A custom tag, by name.
    Custom(&'a str, Vec<&'a str>),
}

/// Writes `changes` into the tags of the file at `path`, everything else
/// in it kept. Refused before the file is touched: a tag lofty doesn't
/// know, a number tag given something else, a one-value tag given several,
/// a custom tag's name the file can't have; before it's saved, a tag its
/// format has no place for. No changes: the file is left alone.
pub fn write_metadata(path: &Path, changes: &[TagChange]) -> Result<(), WriteError> {
    if changes.is_empty() {
        return Ok(());
    }
    let path = writable(path)?;
    let file_type = Probe::open(&path)?
        .guess_file_type()?
        .file_type()
        .ok_or(WriteError::UnknownFormat)?;
    let tag_type = tag_type(file_type).ok_or(WriteError::UnsupportedFormat(file_type))?;
    let edits = changes
        .iter()
        .map(|change| resolve(change, tag_type))
        .collect::<Result<Vec<_>, _>>()?;
    rewrite(&path, &TagEdits(edits))
}

/// A change, checked, with where it's stored.
fn resolve(change: &TagChange, tag_type: TagType) -> Result<Edit<'_>, WriteError> {
    let values: Vec<&str> = change
        .values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    match &change.key {
        MetadataKey::Standard(name) => {
            let key = item_key(name).ok_or_else(|| WriteError::UnknownTag(name.clone()))?;
            if !holds_several(key) && values.len() > 1 {
                return Err(WriteError::OneValue(label(key)));
            }
            // A number tag lofty would drop, saying nothing, if it isn't one.
            if (key.is_numeric() || key.is_flag())
                && values.iter().any(|value| value.parse::<u32>().is_err())
            {
                return Err(WriteError::NotANumber(label(key)));
            }
            // A BPM out of what music has would read back as none (an
            // MP4's is two bytes, the app reads 1 to 999).
            if key == ItemKey::IntegerBpm
                && values
                    .iter()
                    .any(|value| !value.parse().is_ok_and(|bpm: u32| (1..=999).contains(&bpm)))
            {
                return Err(WriteError::BpmRange);
            }
            Ok(Edit::Standard(key, values))
        }
        MetadataKey::Custom(name) => {
            check_custom_name(name, tag_type)?;
            Ok(Edit::Custom(name, values))
        }
    }
}

/// A custom tag's name the file's format can have (the metadata module's
/// rule, which the dialog asks before a tag is added).
fn check_custom_name(name: &str, tag_type: TagType) -> Result<(), WriteError> {
    match custom_name_refused(name, tag_type) {
        Some(why) => Err(WriteError::CustomName {
            name: name.to_owned(),
            why,
        }),
        None => Ok(()),
    }
}

struct TagEdits<'a>(Vec<Edit<'a>>);

impl TagEditor for TagEdits<'_> {
    fn edit<T>(&self, native: T) -> Result<T, WriteError>
    where
        T: SplitTag + CustomFields,
        T::Remainder: MergeTag<Merged = T>,
    {
        let (remainder, mut generic) = native.split_tag();
        // An MP4's BPM is its `tmpo` atom, a number, which the generic tag
        // would write as text, beside the one it had (`custom.rs`).
        let mp4 = generic.tag_type() == TagType::Mp4Ilst;
        let mut tempo = None;
        for edit in &self.0 {
            match edit {
                Edit::Standard(ItemKey::IntegerBpm, values) if mp4 => {
                    let bpm = values.first().map(|value| value.parse::<u16>()).transpose();
                    tempo =
                        Some(bpm.map_err(|_| WriteError::NotANumber(label(ItemKey::IntegerBpm)))?);
                }
                Edit::Standard(key, values) => {
                    if !set_standard(&mut generic, std::slice::from_ref(key), values) {
                        return Err(WriteError::UnsupportedTag(label(*key)));
                    }
                }
                Edit::Custom(..) => {}
            }
        }
        let mut native = remainder.merge_tag(generic);
        if let Some(bpm) = tempo {
            native.set_tempo(bpm);
        }
        for edit in &self.0 {
            if let Edit::Custom(name, values) = edit {
                native.set_custom(name, values);
            }
        }
        Ok(native)
    }

    fn in_step<T>(&self, tag: T) -> T
    where
        T: SplitTag,
        T::Remainder: MergeTag<Merged = T>,
    {
        in_step::sync(
            tag,
            self.0.iter().filter_map(|edit| match edit {
                // A date: an ID3v1 tag keeps it as a year (which lofty
                // prefers to a date when merging), so both.
                Edit::Standard(ItemKey::RecordingDate | ItemKey::Year, values) => {
                    Some((TagField::Date.item_keys(), values.first().copied()))
                }
                Edit::Standard(key, values) => {
                    Some((std::slice::from_ref(key), values.first().copied()))
                }
                Edit::Custom(..) => None,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{FORMATS, copy_of};
    use super::*;
    use crate::tracks::metadata::{TrackMetadata, key_name, read_metadata};
    use crate::tracks::tags::{TagMapping, read_track};
    use lofty::id3::v1::Id3v1Tag;

    fn change(key: MetadataKey, values: &[&str]) -> TagChange {
        TagChange {
            key,
            values: values.iter().map(|v| (*v).to_owned()).collect(),
        }
    }

    fn standard(key: ItemKey) -> MetadataKey {
        MetadataKey::Standard(key_name(key))
    }

    fn values(metadata: &TrackMetadata, key: &MetadataKey) -> Vec<String> {
        metadata
            .tags
            .iter()
            .find(|tag| match (&tag.key, key) {
                (MetadataKey::Custom(a), MetadataKey::Custom(b)) => a.eq_ignore_ascii_case(b),
                (a, b) => a == b,
            })
            .map(|tag| tag.values.clone())
            .unwrap_or_default()
    }

    #[test]
    fn any_tag_is_set_added_or_removed_in_every_format_the_rest_kept() {
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            write_metadata(
                &path,
                &[
                    change(standard(ItemKey::TrackNumber), &["3"]),
                    change(standard(ItemKey::Composer), &[" Osvaldo Pugliese "]),
                    change(standard(ItemKey::AlbumTitle), &[]),
                    change(MetadataKey::Custom("singer".into()), &["Roberto Chanel"]),
                    change(MetadataKey::Custom("RECORDED".into()), &["1944", ""]),
                ],
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"));
            let after = read_metadata(&path, &TagMapping::default()).unwrap();
            let get = |key: MetadataKey| values(&after, &key);
            assert_eq!(get(standard(ItemKey::TrackNumber)), ["3"], "{name}");
            assert_eq!(
                get(standard(ItemKey::Composer)),
                ["Osvaldo Pugliese"],
                "{name}"
            );
            assert!(get(standard(ItemKey::AlbumTitle)).is_empty(), "{name}");
            assert_eq!(
                get(MetadataKey::Custom("SINGER".into())),
                ["Roberto Chanel"],
                "{name}"
            );
            assert_eq!(
                get(MetadataKey::Custom("RECORDED".into())),
                ["1944"],
                "{name}"
            );
            // Untouched.
            assert_eq!(get(standard(ItemKey::TrackTitle)), ["Recuerdo"], "{name}");
            let track = read_track(&path, &TagMapping::default());
            assert_eq!(
                track.orchestra.as_deref(),
                Some("Osvaldo Pugliese"),
                "{name}"
            );
            assert_eq!(track.singer.as_deref(), Some("Roberto Chanel"), "{name}");
        }
    }

    #[test]
    fn a_tag_keeps_several_values_in_every_format() {
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            let singers = ["Alberto Morán", "Roberto Chanel"];
            write_metadata(
                &path,
                &[
                    change(MetadataKey::Custom("SINGER".into()), &singers),
                    change(standard(ItemKey::Genre), &["Tango", "Vals"]),
                ],
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"));
            let after = read_metadata(&path, &TagMapping::default()).unwrap();
            assert_eq!(
                values(&after, &MetadataKey::Custom("SINGER".into())),
                singers,
                "{name}"
            );
            assert_eq!(
                values(&after, &standard(ItemKey::Genre)),
                ["Tango", "Vals"],
                "{name}"
            );
        }
    }

    #[test]
    fn a_tag_lofty_doesnt_know_is_refused_before_touching_the_file() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        let result = write_metadata(
            &path,
            &[change(MetadataKey::Standard("NoSuchKey".into()), &["x"])],
        );
        assert!(matches!(result, Err(WriteError::UnknownTag(name)) if name == "NoSuchKey"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_tag_the_format_has_no_place_for_is_refused_and_the_file_left_alone() {
        // A key MP4 has no place for, tried there.
        let (_dir, path) = copy_of("tagged.m4a");
        let before = std::fs::read(&path).unwrap();
        let unsupported = ItemKey::VARIANTS
            .iter()
            .copied()
            .find(|key| key.map_key(lofty::tag::TagType::Mp4Ilst).is_none())
            .unwrap();
        let result = write_metadata(&path, &[change(standard(unsupported), &["x"])]);
        assert!(
            matches!(result, Err(WriteError::UnsupportedTag(_))),
            "{result:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn an_id3v1_tag_follows_a_standard_change_and_not_a_custom_one() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;
        use lofty::mpeg::MpegFile;
        let (_dir, path) = copy_of("tagged.mp3");
        let read = |path: &Path| {
            MpegFile::read_from(&mut std::fs::File::open(path).unwrap(), ParseOptions::new())
                .unwrap()
        };
        let mut file = read(&path);
        file.set_id3v1(Id3v1Tag {
            title: Some("Recuerdo".into()),
            artist: Some("Osvaldo Pugliese".into()),
            ..Id3v1Tag::default()
        });
        file.save_to_path(&path, WriteOptions::default()).unwrap();

        write_metadata(
            &path,
            &[
                change(standard(ItemKey::TrackTitle), &["Gallo ciego", "ignored"]),
                change(standard(ItemKey::TrackArtist), &[]),
                change(MetadataKey::Custom("SINGER".into()), &["Chanel"]),
            ],
        )
        .unwrap();
        let v1 = read(&path).id3v1().cloned().unwrap();
        assert_eq!(v1.title.as_deref(), Some("Gallo ciego"), "its first value");
        assert_eq!(v1.artist, None);
    }

    #[test]
    fn several_values_of_an_id3v2_custom_tag_read_as_the_first_in_the_milonga() {
        let (_dir, path) = copy_of("tagged.mp3");
        let singers = ["Alberto Morán", "Roberto Chanel"];
        write_metadata(
            &path,
            &[change(MetadataKey::Custom("SINGER".into()), &singers)],
        )
        .unwrap();
        let track = read_track(&path, &TagMapping::default());
        assert_eq!(
            track.singer.as_deref(),
            Some("Alberto Morán"),
            "not one string with a NUL"
        );
        let listed = crate::tracks::tags::list_tags(&path).unwrap();
        let values: Vec<&str> = listed
            .iter()
            .filter(|tag| tag.field == crate::tracks::tags::TagField::Custom("SINGER".into()))
            .map(|tag| tag.value.as_str())
            .collect();
        assert_eq!(values, singers, "the Settings window lists each");
    }

    #[test]
    fn a_number_tag_takes_one_whole_number_or_the_file_is_left_alone() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        let not_a_number =
            write_metadata(&path, &[change(standard(ItemKey::TrackNumber), &["A1"])]);
        assert!(
            matches!(not_a_number, Err(WriteError::NotANumber(label)) if label == "Track Number")
        );
        let two = write_metadata(
            &path,
            &[change(standard(ItemKey::IntegerBpm), &["120", "130"])],
        );
        assert!(matches!(two, Err(WriteError::OneValue(label)) if label == "BPM"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // No changes: the file isn't even rewritten.
        write_metadata(&path, &[]).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn an_m4as_bpm_is_shown_and_written_as_its_tempo_atom() {
        let (_dir, path) = copy_of("tagged.m4a");
        let bpm = standard(ItemKey::IntegerBpm);
        super::super::write_bpm(&path, 126).unwrap();
        let shown = read_metadata(&path, &TagMapping::default()).unwrap();
        assert_eq!(values(&shown, &bpm), ["126"], "its tmpo atom, a number");
        write_metadata(&path, &[change(bpm.clone(), &["64"])]).unwrap();
        let after = read_metadata(&path, &TagMapping::default()).unwrap();
        assert_eq!(values(&after, &bpm), ["64"], "replaced, not added beside");
        assert_eq!(read_track(&path, &TagMapping::default()).bpm, Some(64));
        write_metadata(&path, &[change(bpm.clone(), &[])]).unwrap();
        let removed = read_metadata(&path, &TagMapping::default()).unwrap();
        assert!(values(&removed, &bpm).is_empty());
        for out in ["0", "1000", "40000"] {
            let refused = write_metadata(&path, &[change(bpm.clone(), &[out])]);
            assert!(matches!(refused, Err(WriteError::BpmRange)), "{out}");
        }
    }

    #[test]
    fn removing_a_track_number_keeps_its_total_and_reads_as_none() {
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            let set = [
                change(standard(ItemKey::TrackNumber), &["3"]),
                change(standard(ItemKey::TrackTotal), &["12"]),
            ];
            write_metadata(&path, &set).unwrap_or_else(|err| panic!("{name}: {err}"));
            write_metadata(&path, &[change(standard(ItemKey::TrackNumber), &[])]).unwrap();
            let after = read_metadata(&path, &TagMapping::default()).unwrap();
            assert!(
                values(&after, &standard(ItemKey::TrackNumber)).is_empty(),
                "{name}: not \"0\""
            );
            assert_eq!(
                values(&after, &standard(ItemKey::TrackTotal)),
                ["12"],
                "{name}"
            );
        }
    }

    #[test]
    fn a_date_reaches_an_id3v1_tags_year() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;
        use lofty::mpeg::MpegFile;
        let (_dir, path) = copy_of("tagged.mp3");
        let read = |path: &Path| {
            MpegFile::read_from(&mut std::fs::File::open(path).unwrap(), ParseOptions::new())
                .unwrap()
        };
        let mut file = read(&path);
        file.set_id3v1(Id3v1Tag {
            year: Some(1944),
            ..Id3v1Tag::default()
        });
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        write_metadata(
            &path,
            &[change(standard(ItemKey::RecordingDate), &["1946-03-01"])],
        )
        .unwrap();
        assert_eq!(read(&path).id3v1().cloned().unwrap().year, Some(1946));
        write_metadata(&path, &[change(standard(ItemKey::RecordingDate), &[])]).unwrap();
        // Nothing left in it: lofty saves no ID3v1 tag at all.
        assert_eq!(read(&path).id3v1().and_then(|tag| tag.year), None);
    }

    #[test]
    fn a_wav_with_only_riff_info_is_written_and_its_list_kept_in_step() {
        let (_dir, path) = copy_of("riff.wav");
        write_metadata(
            &path,
            &[
                change(standard(ItemKey::TrackTitle), &["Gallo ciego"]),
                change(standard(ItemKey::TrackArtist), &[]),
            ],
        )
        .unwrap();
        let after = read_metadata(&path, &TagMapping::default()).unwrap();
        assert_eq!(
            values(&after, &standard(ItemKey::TrackTitle)),
            ["Gallo ciego"]
        );
        assert!(values(&after, &standard(ItemKey::TrackArtist)).is_empty());
        // Everything removed: the ID3v2 tag isn't saved, so the list is what's read.
        write_metadata(
            &path,
            &[
                change(standard(ItemKey::TrackTitle), &[]),
                change(standard(ItemKey::AlbumTitle), &[]),
                change(standard(ItemKey::RecordingDate), &[]),
                change(standard(ItemKey::Genre), &[]),
                change(standard(ItemKey::AlbumArtist), &[]),
                change(standard(ItemKey::ContentGroup), &[]),
            ],
        )
        .unwrap();
        let after = read_metadata(&path, &TagMapping::default()).unwrap();
        assert!(
            values(&after, &standard(ItemKey::TrackTitle)).is_empty(),
            "it doesn't come back"
        );
    }

    #[test]
    fn a_flac_with_only_id3v2_keeps_its_tags_when_written() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;
        use lofty::flac::FlacFile;
        use lofty::id3::v2::{AttachedPictureFrame, Frame};
        use lofty::ogg::OggPictureStorage;
        use lofty::picture::{MimeType, Picture, PictureType};
        use lofty::tag::TagExt;
        let (_dir, mp3) = copy_of("tagged.mp3");
        let mut id3v2 = lofty::mpeg::MpegFile::read_from(
            &mut std::fs::File::open(&mp3).unwrap(),
            ParseOptions::new(),
        )
        .unwrap()
        .id3v2()
        .cloned()
        .unwrap();
        // With a cover, which must survive.
        id3v2.insert(Frame::Picture(AttachedPictureFrame::new(
            lofty::TextEncoding::UTF8,
            Picture::unchecked(vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4])
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        )));
        // A FLAC without Vorbis comments, an ID3v2 tag in front of it (as
        // some taggers leave them; lofty writes none there itself).
        let (_dir, path) = copy_of("tagged.flac");
        TagType::VorbisComments
            .remove_from_path(&path, WriteOptions::default())
            .unwrap();
        let flac = |path: &Path| {
            FlacFile::read_from(&mut std::fs::File::open(path).unwrap(), ParseOptions::new())
                .unwrap()
        };
        assert!(flac(&path).vorbis_comments().is_none());
        let mut bytes = Vec::new();
        id3v2.dump_to(&mut bytes, WriteOptions::default()).unwrap();
        bytes.extend(std::fs::read(&path).unwrap());
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(read_track(&path, &TagMapping::default()).title, "Recuerdo");

        write_metadata(
            &path,
            &[change(standard(ItemKey::Composer), &["Osvaldo Pugliese"])],
        )
        .unwrap();
        let track = read_track(&path, &TagMapping::default());
        assert_eq!(track.title, "Recuerdo");
        assert_eq!(
            flac(&path).pictures().len(),
            1,
            "the cover moved to the FLAC's own"
        );
        assert!(flac(&path).id3v2().is_none(), "the ID3v2 tag gone");
        assert_eq!(
            track.singer.as_deref(),
            Some("Alberto Morán"),
            "its custom tags too"
        );
    }

    #[test]
    fn a_custom_name_the_file_cant_have_is_refused_and_the_file_left_alone() {
        let (_dir, path) = copy_of("tagged.flac");
        let before = std::fs::read(&path).unwrap();
        for name in ["", " ", "AÑO", "A=B", "TITLE"] {
            let result = write_metadata(&path, &[change(MetadataKey::Custom(name.into()), &["x"])]);
            assert!(
                matches!(result, Err(WriteError::CustomName { .. })),
                "{name:?}: {result:?}"
            );
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // ID3v2 takes any name but a standard tag's own.
        let (_dir, mp3) = copy_of("tagged.mp3");
        let release = ItemKey::MusicBrainzReleaseId
            .map_key(TagType::Id3v2)
            .unwrap();
        let result = write_metadata(&mp3, &[change(MetadataKey::Custom(release.into()), &["x"])]);
        assert!(
            matches!(result, Err(WriteError::CustomName { .. })),
            "{result:?}"
        );
        write_metadata(
            &mp3,
            &[change(MetadataKey::Custom("AÑO".into()), &["1944"])],
        )
        .unwrap();
    }

    #[test]
    fn a_comment_change_keeps_itunes_described_comments() {
        use lofty::config::WriteOptions;
        use lofty::id3::v2::{CommentFrame, Frame, Id3v2Tag};
        use lofty::tag::TagExt;
        let (_dir, path) = copy_of("tagged.mp3");
        let mut tag = Id3v2Tag::default();
        tag.insert(Frame::Comment(CommentFrame::new(
            lofty::TextEncoding::UTF8,
            *b"eng",
            "iTunNORM".to_owned(),
            "0000 1111".to_owned(),
        )));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        write_metadata(&path, &[change(standard(ItemKey::Comment), &["From a CD"])]).unwrap();
        let file = lofty::read_from_path(&path).unwrap();
        let id3 = lofty::file::TaggedFileExt::tag(&file, TagType::Id3v2).unwrap();
        let comments: Vec<(&str, &str)> = id3
            .get_items(ItemKey::Comment)
            .map(|item| (item.description(), item.value().text().unwrap_or("")))
            .collect();
        assert!(
            comments.contains(&("iTunNORM", "0000 1111")),
            "{comments:?}"
        );
        assert!(comments.contains(&("", "From a CD")), "{comments:?}");
    }
}
