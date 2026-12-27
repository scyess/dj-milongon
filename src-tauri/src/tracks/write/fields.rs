//! "Write changes back to original file": a track's fields (the DJ's
//! overrides) saved into its file's tags, where the tag mapping says.
//!
//! Where: a field is written to each tag in its mapping list down to the
//! first that has a value, that one included, so the file keeps the value
//! where it already was, and no tag read before it says otherwise. If no
//! tag has a value, only the first is written. Later tags are never
//! touched: Grouping, say, may mean something else to the DJ (the owner's
//! rule, 2026-12-10). Removing a field follows the same rule, so the app
//! may then read the field from a later tag.
//!
//! What: a tag with several values keeps all but the first, which the
//! track's field is (the owner's, 2026-12-26: "Pugliese", "Chanel" written
//! as "Osvaldo Pugliese" keeps "Chanel"); a field hidden removes every value
//! (else the next would show).

use std::path::Path;

use lofty::tag::{ItemKey, MergeTag, SplitTag};

use super::custom::CustomFields;
use super::file::{TagEditor, rewrite, writable};
use super::{WriteError, in_step, set_standard};
use crate::tracks::tags::{TagField, TagMapping, TagSources, read_sources};

/// A track field the DJ can override, and "Write changes back to original file" can save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Orchestra,
    Singer,
    Year,
    Genre,
}

/// One field to write: `Some(value)` sets it, `None` removes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWrite {
    pub field: Field,
    pub value: Option<String>,
}

impl TagMapping {
    /// Where a field is read from, in order.
    pub fn fields(&self, field: Field) -> &[TagField] {
        match field {
            Field::Title => &self.title,
            Field::Orchestra => &self.orchestra,
            Field::Singer => &self.singer,
            Field::Year => &self.year,
            Field::Genre => &self.genre,
        }
    }
}

impl TagSources {
    /// The tag a field was read from (`None`: no tag had a value).
    fn of(&self, field: Field) -> Option<&TagField> {
        match field {
            Field::Title => self.title.as_ref(),
            Field::Orchestra => self.orchestra.as_ref(),
            Field::Singer => self.singer.as_ref(),
            Field::Year => self.year.as_ref(),
            Field::Genre => self.genre.as_ref(),
        }
    }
}

/// An edit resolved to where it's stored in the tags.
enum Target<'a> {
    /// A field lofty knows, in the generic tag, under any of these keys
    /// (Grouping: ID3v2's `TIT1` or Apple's `GRP1`): it's removed from all
    /// of them and written under the first the format has, the other values
    /// of the key it was read from (the first with any) kept after it.
    Standard(&'static [ItemKey], Field),
    /// A custom field, by name, in the native tag.
    Custom(&'a str, Field),
}

impl Target<'_> {
    fn field(&self) -> Field {
        match self {
            Target::Standard(_, field) | Target::Custom(_, field) => *field,
        }
    }

    /// The same tag? (Two track fields' lists can share one.)
    fn same(&self, other: &Target<'_>) -> bool {
        match (self, other) {
            (Target::Standard(a, _), Target::Standard(b, _)) => a == b,
            (Target::Custom(a, _), Target::Custom(b, _)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

/// Writes `writes` into the tags of the file at `path`, each field to the
/// tags the module's rule says. Everything else in the file is kept.
pub fn write_fields(
    path: &Path,
    mapping: &TagMapping,
    writes: &[FieldWrite],
) -> Result<(), WriteError> {
    if let Some(unmapped) = writes.iter().find(|w| mapping.fields(w.field).is_empty()) {
        return Err(WriteError::Unmapped(unmapped.field));
    }
    let path = &writable(path)?;

    // Which tags have a value now decides where each field goes.
    let sources = read_sources(path, mapping)?;
    let mut edits = Vec::new();
    for write in writes {
        let fields = mapping.fields(write.field);
        let last = sources
            .of(write.field)
            .and_then(|source| fields.iter().position(|f| f.same(source)))
            .unwrap_or(0);
        for field in fields.iter().take(last + 1) {
            let target = match field {
                TagField::Custom(name) => Target::Custom(name, write.field),
                standard => Target::Standard(standard.item_keys(), write.field),
            };
            edits.push((target, write.value.as_deref()));
        }
    }
    // Two fields written to one tag with different values: the file could
    // keep only one, so write neither.
    for (i, (a, a_value)) in edits.iter().enumerate() {
        if let Some((b, _)) = edits[i + 1..]
            .iter()
            .find(|(b, b_value)| a.same(b) && a_value != b_value)
        {
            return Err(WriteError::Conflict(a.field(), b.field()));
        }
    }
    rewrite(path, &FieldEdits(edits))
}

/// A tag's values once its first is the field's `value`, the rest kept
/// (`now`, as the file has them); none for a field hidden (`None`).
fn first_replaced(value: Option<&str>, now: Vec<String>) -> Vec<String> {
    match value {
        Some(value) => std::iter::once(value.to_owned())
            .chain(now.into_iter().skip(1))
            .collect(),
        None => Vec::new(),
    }
}

/// The edits of a [`write_fields`], each with its value (`None`: removed).
struct FieldEdits<'a>(Vec<(Target<'a>, Option<&'a str>)>);

impl TagEditor for FieldEdits<'_> {
    fn edit<T>(&self, native: T) -> Result<T, WriteError>
    where
        T: SplitTag + CustomFields,
        T::Remainder: MergeTag<Merged = T>,
    {
        let (remainder, mut generic) = native.split_tag();
        for (target, value) in &self.0 {
            if let Target::Standard(keys, field) = target {
                // The rest kept only from the key the field was read from (the
                // first with values): another of its keys (Apple's GRP1 beside
                // TIT1, a Vorbis YEAR beside DATE) goes, as it always did.
                let now = keys
                    .iter()
                    .map(|key| {
                        generic
                            .get_items(*key)
                            .filter(|item| item.description().is_empty())
                            .filter_map(|item| item.value().text())
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .find(|values| !values.is_empty())
                    .unwrap_or_default();
                let values = first_replaced(*value, now);
                let values: Vec<&str> = values.iter().map(String::as_str).collect();
                if !set_standard(&mut generic, keys, &values) {
                    return Err(WriteError::UnsupportedField(*field));
                }
            }
        }
        let mut native = remainder.merge_tag(generic);
        for (target, value) in &self.0 {
            if let Target::Custom(name, _) = target {
                let values = first_replaced(*value, native.custom_values(name));
                let values: Vec<&str> = values.iter().map(String::as_str).collect();
                native.set_custom(name, &values);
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
            self.0.iter().filter_map(|(target, value)| match target {
                Target::Standard(keys, _) => Some((*keys, *value)),
                Target::Custom(..) => None,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{FORMATS, copy_of, folder_of, remove, set};
    use super::*;
    use crate::tracks::tags::read_track;
    use lofty::config::{ParseOptions, WriteOptions};
    use lofty::file::{AudioFile, FileType};
    use lofty::id3::v1::Id3v1Tag;
    use lofty::id3::v2::Frame;
    use lofty::mp4::AtomIdent;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::TagExt;
    use std::fs::File;
    use std::io;

    #[test]
    fn a_tag_with_several_values_keeps_all_but_the_first_and_hiding_clears_them() {
        use super::super::metadata::{TagChange, write_metadata};
        use crate::tracks::metadata::{MetadataKey, key_name, read_metadata};
        use lofty::tag::ItemKey;
        let artist = MetadataKey::Standard(key_name(ItemKey::TrackArtist));
        let singer = MetadataKey::Custom("SINGER".into());
        let values_of = |path: &Path, key: &MetadataKey| {
            read_metadata(path, &TagMapping::default())
                .unwrap()
                .tags
                .into_iter()
                .find(|tag| match (&tag.key, key) {
                    (MetadataKey::Custom(a), MetadataKey::Custom(b)) => a.eq_ignore_ascii_case(b),
                    (a, b) => a == b,
                })
                .map(|tag| tag.values)
                .unwrap_or_default()
        };
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            let two = |key: &MetadataKey, values: [&str; 2]| TagChange {
                key: key.clone(),
                values: values.map(str::to_owned).to_vec(),
            };
            write_metadata(
                &path,
                &[
                    two(&artist, ["Pugliese", "Roberto Chanel"]),
                    two(&singer, ["Alberto Morán", "Jorge Maciel"]),
                ],
            )
            .unwrap();
            write_fields(
                &path,
                &TagMapping::default(),
                &[
                    set(Field::Orchestra, "Osvaldo Pugliese"),
                    set(Field::Singer, "Roberto Chanel"),
                ],
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"));
            assert_eq!(
                values_of(&path, &artist),
                ["Osvaldo Pugliese", "Roberto Chanel"],
                "{name}"
            );
            assert_eq!(
                values_of(&path, &singer),
                ["Roberto Chanel", "Jorge Maciel"],
                "{name}"
            );
            // Hidden: every value goes (else the next would show).
            write_fields(&path, &TagMapping::default(), &[remove(Field::Singer)]).unwrap();
            assert!(values_of(&path, &singer).is_empty(), "{name}");
        }
    }

    #[test]
    fn writes_every_field_in_every_format() {
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            let writes = [
                set(Field::Title, "La yumba"),
                set(Field::Orchestra, "Pugliese"),
                set(Field::Singer, "Roberto Chanel"),
                set(Field::Year, "1946"),
                set(Field::Genre, "Milonga"),
            ];
            write_fields(&path, &TagMapping::default(), &writes).unwrap();

            let track = read_track(&path, &TagMapping::default());
            assert_eq!(track.tag_error, None, "{name}");
            assert_eq!(track.title, "La yumba", "{name}");
            assert_eq!(track.orchestra.as_deref(), Some("Pugliese"), "{name}");
            assert_eq!(track.singer.as_deref(), Some("Roberto Chanel"), "{name}");
            assert_eq!(track.year, Some(1946), "{name}");
            assert_eq!(track.genre.as_deref(), Some("Milonga"), "{name}");
            assert_eq!(
                track.album.as_deref(),
                Some("Ausencia"),
                "{name}: untouched field kept"
            );
            assert!(track.duration_ms.is_some(), "{name}: still playable audio");
        }
    }
    #[test]
    fn writing_keeps_other_custom_fields() {
        // A custom field the app doesn't edit (OTHER) must survive a write.
        let other = TagMapping {
            genre: vec![TagField::Custom("OTHER".into())],
            ..TagMapping::default()
        };
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            write_fields(&path, &other, &[set(Field::Genre, "keep me")]).unwrap();

            write_fields(
                &path,
                &TagMapping::default(),
                &[set(Field::Singer, "Roberto Chanel")],
            )
            .unwrap();

            assert_eq!(
                read_track(&path, &other).genre.as_deref(),
                Some("keep me"),
                "{name}"
            );
            assert_eq!(
                read_track(&path, &TagMapping::default()).singer.as_deref(),
                Some("Roberto Chanel"),
                "{name}"
            );
        }
    }
    #[test]
    fn a_custom_field_is_replaced_not_duplicated_whatever_its_case() {
        let lower = TagMapping {
            singer: vec![TagField::Custom("singer".into())],
            ..TagMapping::default()
        };
        for name in ["tagged.mp3", "tagged.flac", "tagged.ogg", "tagged.aac"] {
            // The fixtures already have SINGER (uppercase).
            let (_dir, path) = copy_of(name);
            write_fields(&path, &lower, &[set(Field::Singer, "Roberto Chanel")]).unwrap();
            let only_singer = TagMapping {
                singer: vec![TagField::Custom("SINGER".into())],
                ..TagMapping::default()
            };
            assert_eq!(
                read_track(&path, &only_singer).singer.as_deref(),
                Some("Roberto Chanel"),
                "{name}: the existing SINGER was updated"
            );
        }
    }
    #[test]
    fn none_removes_a_field() {
        let only_singer = TagMapping {
            singer: vec![TagField::Custom("SINGER".into())],
            ..TagMapping::default()
        };
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            write_fields(
                &path,
                &TagMapping::default(),
                &[remove(Field::Singer), remove(Field::Year)],
            )
            .unwrap();
            let track = read_track(&path, &only_singer);
            assert_eq!(track.singer, None, "{name}");
            assert_eq!(track.year, None, "{name}");
            assert_eq!(track.title, "Recuerdo", "{name}");
        }
    }
    #[test]
    fn cover_art_survives_a_write() {
        for name in ["tagged.mp3", "tagged.flac", "tagged.m4a"] {
            let (_dir, path) = copy_of(name);
            // Give the copy a cover with lofty's generic API, then edit it with ours.
            let mut tagged = lofty::read_from_path(&path).unwrap();
            use lofty::file::TaggedFileExt;
            let tag = tagged.primary_tag_mut().unwrap();
            tag.push_picture(
                Picture::unchecked(vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4])
                    .pic_type(PictureType::CoverFront)
                    .mime_type(MimeType::Png)
                    .build(),
            );
            tag.save_to_path(&path, WriteOptions::default()).unwrap();

            write_fields(
                &path,
                &TagMapping::default(),
                &[set(Field::Singer, "Roberto Chanel")],
            )
            .unwrap();

            let after = lofty::read_from_path(&path).unwrap();
            let pictures: usize = after.tags().iter().map(|t| t.pictures().len()).sum();
            assert_eq!(pictures, 1, "{name}: the cover is still there");
        }
    }
    #[test]
    fn a_wav_with_no_tags_gets_them() {
        let (_dir, path) = copy_of("untagged.wav");
        write_fields(
            &path,
            &TagMapping::default(),
            &[
                set(Field::Orchestra, "Pugliese"),
                set(Field::Singer, "Morán"),
            ],
        )
        .unwrap();
        let track = read_track(&path, &TagMapping::default());
        assert_eq!(track.orchestra.as_deref(), Some("Pugliese"));
        assert_eq!(track.singer.as_deref(), Some("Morán"));
        assert_eq!(
            track.title, "untagged",
            "no title tag yet, so still the file name"
        );
    }
    #[test]
    fn a_damaged_file_is_not_written() {
        let (_dir, path) = copy_of("corrupt.mp3");
        let before = std::fs::read(&path).unwrap();
        assert!(write_fields(&path, &TagMapping::default(), &[set(Field::Singer, "X")]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    #[cfg(unix)]
    #[test]
    fn a_symlinked_track_writes_to_the_real_file_and_stays_a_link() {
        let (dir, real) = copy_of("tagged.mp3");
        let link = dir.path().join("link.mp3");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_fields(
            &link,
            &TagMapping::default(),
            &[set(Field::Singer, "Raúl Berón")],
        )
        .unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let track = read_track(&real, &TagMapping::default());
        assert_eq!(track.singer.as_deref(), Some("Raúl Berón"));
        assert_eq!(folder_of(&real), ["link.mp3", "tagged.mp3"]);
    }
    #[test]
    fn writing_a_file_being_played_doesnt_disturb_playback() {
        use std::io::Read;
        for name in FORMATS.into_iter().chain(["riff.wav", "untagged.wav"]) {
            let (_dir, path) = copy_of(name);
            let original = std::fs::read(&path).unwrap();
            // Playback has the file open, partway through.
            let mut playing = File::open(&path).unwrap();
            let mut read = vec![0; 100];
            playing.read_exact(&mut read).unwrap();

            write_fields(
                &path,
                &TagMapping::default(),
                &[set(Field::Singer, "Raúl Berón")],
            )
            .unwrap();

            // It reads on, undisturbed: the file as it was when opened.
            playing.read_to_end(&mut read).unwrap();
            assert!(read == original, "{name}: playback read changed bytes");
            // Opened again (the next time it plays), it has the new tags.
            let track = read_track(&path, &TagMapping::default());
            assert_eq!(track.singer.as_deref(), Some("Raúl Berón"), "{name}");
            assert_eq!(folder_of(&path), [name], "{name}: no copy left behind");
        }
    }
    #[test]
    fn a_read_only_file_is_an_error_and_left_alone() {
        let (_dir, path) = copy_of("tagged.mp3");
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        // A user that ignores file permissions (root, as in many agents'
        // containers) can still write it: nothing to test there.
        if std::fs::File::options().write(true).open(&path).is_ok() {
            return;
        }
        let err =
            write_fields(&path, &TagMapping::default(), &[set(Field::Singer, "X")]).unwrap_err();
        assert!(matches!(err, WriteError::Io(_)), "{err}");
        assert_eq!(
            read_track(&path, &TagMapping::default()).singer.as_deref(),
            Some("Alberto Morán")
        );
    }
    #[test]
    fn a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err =
            write_fields(&dir.path().join("gone.mp3"), &TagMapping::default(), &[]).unwrap_err();
        // By its kind: the message differs between systems.
        assert!(
            matches!(&err, WriteError::Io(e) if e.kind() == io::ErrorKind::NotFound),
            "{err}"
        );
    }
    #[test]
    fn an_mp4_custom_field_is_replaced_keeping_its_spelling() {
        let (_dir, path) = copy_of("tagged.m4a");
        let custom = |name: &str| TagMapping {
            singer: vec![TagField::Custom(name.into())],
            ..TagMapping::default()
        };
        write_fields(&path, &custom("Singer"), &[set(Field::Singer, "Morán")]).unwrap();
        write_fields(&path, &custom("SINGER"), &[set(Field::Singer, "Chanel")]).unwrap();

        let file =
            lofty::mp4::Mp4File::read_from(&mut File::open(&path).unwrap(), ParseOptions::new())
                .unwrap();
        let singers: Vec<String> = file
            .ilst()
            .unwrap()
            .into_iter()
            .filter_map(|atom| match atom.ident() {
                AtomIdent::Freeform { name, .. } if name.eq_ignore_ascii_case("singer") => {
                    Some(name.to_string())
                }
                _ => None,
            })
            .collect();
        assert_eq!(singers, ["Singer"], "one atom, spelled as it was");
        assert_eq!(
            read_track(&path, &custom("SINGER")).singer.as_deref(),
            Some("Chanel")
        );

        write_fields(&path, &custom("singer"), &[remove(Field::Singer)]).unwrap();
        assert_eq!(read_track(&path, &custom("Singer")).singer, None);
    }
    #[test]
    fn a_wav_with_only_riff_info_keeps_its_tags() {
        // The new ID3v2 tag starts from the RIFF INFO list, so nothing is lost.
        let (_dir, path) = copy_of("riff.wav");
        write_fields(
            &path,
            &TagMapping::default(),
            &[set(Field::Singer, "Morán")],
        )
        .unwrap();
        let track = read_track(&path, &TagMapping::default());
        assert_eq!(track.title, "Recuerdo");
        assert_eq!(track.orchestra.as_deref(), Some("Osvaldo Pugliese"));
        assert_eq!(track.singer.as_deref(), Some("Morán"));
    }
    #[test]
    fn a_field_the_mapping_has_no_place_for_is_refused_before_touching_the_file() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        let nowhere = TagMapping {
            singer: vec![],
            ..TagMapping::default()
        };
        let err = write_fields(&path, &nowhere, &[set(Field::Singer, "X")]).unwrap_err();
        assert!(matches!(err, WriteError::Unmapped(Field::Singer)), "{err}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    #[test]
    fn a_format_without_tag_support_is_refused_and_left_alone() {
        let (_dir, path) = copy_of("untagged.aiff");
        let before = std::fs::read(&path).unwrap();
        let err =
            write_fields(&path, &TagMapping::default(), &[set(Field::Singer, "X")]).unwrap_err();
        assert!(
            matches!(err, WriteError::UnsupportedFormat(FileType::Aiff)),
            "{err}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    /// The singer as read from just `field` of the file at `path`.
    fn singer_in(path: &Path, field: TagField) -> Option<String> {
        let only = TagMapping {
            singer: vec![field],
            ..TagMapping::default()
        };
        read_track(path, &only).singer
    }
    fn custom(name: &str) -> TagField {
        TagField::Custom(name.into())
    }
    /// Sets (or with `None` removes) one tag of the file, as a test's setup.
    fn put(path: &Path, field: TagField, value: Option<&str>) {
        let only = TagMapping {
            singer: vec![field],
            ..TagMapping::default()
        };
        let write = FieldWrite {
            field: Field::Singer,
            value: value.map(str::to_owned),
        };
        write_fields(path, &only, &[write]).unwrap();
    }
    /// The fixture has SINGER "Alberto Morán" and Grouping "Traditional";
    /// the default singer list is SINGER, VOCALIST, Grouping.
    fn singers(path: &Path) -> [Option<String>; 3] {
        [
            singer_in(path, custom("SINGER")),
            singer_in(path, custom("VOCALIST")),
            singer_in(path, TagField::Grouping),
        ]
    }
    fn some(value: &str) -> Option<String> {
        Some(value.to_owned())
    }
    #[test]
    fn a_value_goes_down_to_the_tag_it_was_read_from_and_no_further() {
        for name in FORMATS {
            let (_dir, path) = copy_of(name);
            if name == "tagged.m4a" {
                // ffmpeg can't write SINGER into an M4A.
                put(&path, custom("SINGER"), Some("Alberto Morán"));
            }
            let mapping = TagMapping::default();

            // Read from SINGER, the first: only it is written.
            write_fields(&path, &mapping, &[set(Field::Singer, "Chanel")]).unwrap();
            assert_eq!(
                singers(&path),
                [some("Chanel"), None, some("Traditional")],
                "{name}"
            );

            // Read from VOCALIST: the blank SINGER above it too.
            put(&path, custom("SINGER"), None);
            put(&path, custom("VOCALIST"), Some("Morán"));
            write_fields(&path, &mapping, &[set(Field::Singer, "Ruiz")]).unwrap();
            assert_eq!(
                singers(&path),
                [some("Ruiz"), some("Ruiz"), some("Traditional")],
                "{name}"
            );

            // Nothing to read from: only the first.
            put(&path, custom("SINGER"), None);
            put(&path, custom("VOCALIST"), None);
            put(&path, TagField::Grouping, None);
            write_fields(&path, &mapping, &[set(Field::Singer, "Podestá")]).unwrap();
            assert_eq!(singers(&path), [some("Podestá"), None, None], "{name}");
        }
    }
    #[test]
    fn removing_a_field_clears_down_to_where_it_was_read_and_leaves_later_tags() {
        let (_dir, path) = copy_of("tagged.mp3");
        let mapping = TagMapping::default();
        put(&path, custom("SINGER"), None);
        put(&path, custom("VOCALIST"), Some("Morán"));
        write_fields(&path, &mapping, &[remove(Field::Singer)]).unwrap();
        assert_eq!(singers(&path), [None, None, some("Traditional")]);
        // The singer is now read from Grouping.
        assert_eq!(
            read_track(&path, &mapping).singer.as_deref(),
            Some("Traditional")
        );

        // Read from Grouping (as "Instrumental" was in the owner's file):
        // removing clears it, so the file reads no singer.
        write_fields(&path, &mapping, &[remove(Field::Singer)]).unwrap();
        assert_eq!(singers(&path), [None, None, None]);
    }
    #[test]
    fn an_id3v1_tag_is_kept_in_step() {
        use lofty::mpeg::MpegFile;
        let (_dir, path) = copy_of("tagged.mp3");
        let read = |path: &Path| {
            MpegFile::read_from(&mut File::open(path).unwrap(), ParseOptions::new()).unwrap()
        };
        let mut file = read(&path);
        file.set_id3v1(Id3v1Tag {
            title: Some("Recuerdo".into()),
            artist: Some("Osvaldo Pugliese".into()),
            album: Some("Ausencia".into()),
            year: Some(2002),
            comment: Some("from a CD".into()),
            track_number: Some(9),
            genre: Some(113), // Tango
        });
        file.save_to_path(&path, WriteOptions::default()).unwrap();

        let writes = [
            remove(Field::Year),
            set(Field::Orchestra, "Pugliese"),
            set(Field::Singer, "Chanel"),
            set(Field::Genre, "Milonga"),
        ];
        write_fields(&path, &TagMapping::default(), &writes).unwrap();
        let v1 = read(&path).id3v1().cloned().unwrap();
        assert_eq!(v1.year, None, "the year is gone from the old tag too");
        assert_eq!(v1.artist.as_deref(), Some("Pugliese"));
        assert_eq!(v1.title.as_deref(), Some("Recuerdo"), "unchanged");
        assert_eq!(v1.comment.as_deref(), Some("from a CD"), "unchanged");
        assert_eq!(v1.track_number, Some(9), "unchanged");
        assert_eq!(v1.genre, None, "Milonga isn't one of ID3v1's genres");
        assert_eq!(read_track(&path, &TagMapping::default()).year, None);

        write_fields(&path, &TagMapping::default(), &[set(Field::Year, "1946")]).unwrap();
        assert_eq!(read(&path).id3v1().unwrap().year, Some(1946));

        // A file without one doesn't get one.
        let (_dir, plain) = copy_of("tagged.mp3");
        write_fields(&plain, &TagMapping::default(), &[set(Field::Year, "1946")]).unwrap();
        assert!(read(&plain).id3v1().is_none());
    }
    #[test]
    fn a_standard_field_is_removed_under_every_key_it_may_have() {
        // Grouping can be ID3v2's TIT1 or Apple's GRP1: a file with both
        // still had it after removing only one.
        let (_dir, path) = copy_of("tagged.mp3");
        let mut file =
            lofty::mpeg::MpegFile::read_from(&mut File::open(&path).unwrap(), ParseOptions::new())
                .unwrap();
        let tag = file.id3v2_mut().unwrap();
        tag.insert(Frame::Text(lofty::id3::v2::TextInformationFrame::new(
            lofty::id3::v2::FrameId::Valid("GRP1".into()),
            lofty::TextEncoding::UTF8,
            "Apple grouping",
        )));
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let grouping = TagMapping {
            singer: vec![TagField::Grouping],
            ..TagMapping::default()
        };
        assert!(read_track(&path, &grouping).singer.is_some());
        write_fields(&path, &grouping, &[remove(Field::Singer)]).unwrap();
        assert_eq!(read_track(&path, &grouping).singer, None);
    }
    #[test]
    fn a_fields_other_values_are_kept_only_from_the_key_it_was_read_from() {
        use super::super::metadata::{TagChange, write_metadata};
        use crate::tracks::metadata::{MetadataKey, key_name, read_metadata};
        use lofty::tag::ItemKey;
        let values_of = |path: &Path, key: ItemKey| {
            read_metadata(path, &TagMapping::default())
                .unwrap()
                .tags
                .into_iter()
                .find(|tag| tag.key == MetadataKey::Standard(key_name(key)))
                .map(|tag| tag.values)
                .unwrap_or_default()
        };
        // An MP3 with Grouping as both TIT1 and Apple's GRP1 (taggers write
        // both for iTunes): the old value doesn't stay as a second one.
        let (_dir, path) = copy_of("tagged.mp3");
        let mut file =
            lofty::mpeg::MpegFile::read_from(&mut File::open(&path).unwrap(), ParseOptions::new())
                .unwrap();
        let tag = file.id3v2_mut().unwrap();
        for id in ["TIT1", "GRP1"] {
            tag.insert(Frame::Text(lofty::id3::v2::TextInformationFrame::new(
                lofty::id3::v2::FrameId::Valid(id.into()),
                lofty::TextEncoding::UTF8,
                "Chanel",
            )));
        }
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let grouping = TagMapping {
            singer: vec![TagField::Grouping],
            ..TagMapping::default()
        };
        write_fields(&path, &grouping, &[set(Field::Singer, "Roberto Chanel")]).unwrap();
        assert_eq!(values_of(&path, ItemKey::ContentGroup), ["Roberto Chanel"]);
        assert!(values_of(&path, ItemKey::AppleId3v2ContentGroup).is_empty());

        // A FLAC with DATE and YEAR: the old year doesn't stay as a second date.
        let (_dir, path) = copy_of("tagged.flac");
        let year = TagChange {
            key: MetadataKey::Standard(key_name(ItemKey::Year)),
            values: vec!["1946".into()],
        };
        write_metadata(&path, &[year]).unwrap();
        write_fields(&path, &TagMapping::default(), &[set(Field::Year, "1947")]).unwrap();
        assert_eq!(values_of(&path, ItemKey::RecordingDate), ["1947"]);
        assert!(values_of(&path, ItemKey::Year).is_empty());

        // Read from a later tag in its list: the earlier ones get the value
        // alone, the one it was read from keeps its others.
        let (_dir, path) = copy_of("tagged.flac");
        let groups = TagChange {
            key: MetadataKey::Standard(key_name(ItemKey::ContentGroup)),
            values: vec!["A".into(), "B".into()],
        };
        let no_singer = TagChange {
            key: MetadataKey::Custom("SINGER".into()),
            values: vec![],
        };
        write_metadata(&path, &[groups, no_singer]).unwrap();
        write_fields(&path, &TagMapping::default(), &[set(Field::Singer, "V")]).unwrap();
        assert_eq!(values_of(&path, ItemKey::ContentGroup), ["V", "B"]);
        assert_eq!(
            read_track(&path, &TagMapping::default()).singer.as_deref(),
            Some("V")
        );
    }

    #[test]
    fn a_value_replaces_the_first_and_hiding_leaves_none() {
        let now = || vec!["A".to_owned(), "B".to_owned(), "C".to_owned()];
        assert_eq!(first_replaced(Some("X"), now()), ["X", "B", "C"]);
        assert_eq!(first_replaced(Some("X"), Vec::new()), ["X"]);
        assert!(first_replaced(None, now()).is_empty());
    }

    #[test]
    fn itunes_comments_are_not_the_comment_field_and_survive_writing_it() {
        use lofty::id3::v2::CommentFrame;
        use lofty::mpeg::MpegFile;
        let (_dir, path) = copy_of("tagged.mp3");
        let read = |path: &Path| {
            MpegFile::read_from(&mut File::open(path).unwrap(), ParseOptions::new()).unwrap()
        };
        let mut file = read(&path);
        let tag = file.id3v2_mut().unwrap();
        tag.insert(Frame::Comment(CommentFrame::new(
            lofty::TextEncoding::UTF8,
            *b"eng",
            "iTunSMPB".to_owned(),
            " 00000000 00000210 000007E8".to_owned(),
        )));
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let comment = TagMapping {
            singer: vec![TagField::Comment],
            ..TagMapping::default()
        };
        assert_eq!(read_track(&path, &comment).singer, None, "not a comment");
        assert!(
            !crate::tracks::tags::list_tags(&path)
                .unwrap()
                .iter()
                .any(|t| t.value.contains("00000210")),
            "not listed"
        );

        write_fields(&path, &comment, &[set(Field::Singer, "Chanel")]).unwrap();
        assert_eq!(
            read_track(&path, &comment).singer.as_deref(),
            Some("Chanel")
        );
        write_fields(&path, &comment, &[remove(Field::Singer)]).unwrap();
        assert_eq!(read_track(&path, &comment).singer, None);

        let kept = read(&path);
        let itunes = kept.id3v2().unwrap().into_iter().any(|frame| {
            matches!(frame, Frame::Comment(c) if c.description == "iTunSMPB" && c.content.contains("00000210"))
        });
        assert!(itunes, "the gapless playback data is still there");
    }
    #[test]
    fn two_fields_written_to_one_tag_with_different_values_write_nothing() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        // Album Artist (which has a value) in both lists.
        let shared = TagMapping {
            orchestra: vec![TagField::AlbumArtist],
            singer: vec![custom("NOPE"), TagField::AlbumArtist],
            ..TagMapping::default()
        };
        let err = write_fields(
            &path,
            &shared,
            &[
                set(Field::Orchestra, "Pugliese"),
                set(Field::Singer, "Chanel"),
            ],
        )
        .unwrap_err();
        assert!(
            matches!(err, WriteError::Conflict(Field::Orchestra, Field::Singer)),
            "{err}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);

        // The same value is no conflict.
        write_fields(
            &path,
            &shared,
            &[
                set(Field::Orchestra, "Pugliese"),
                set(Field::Singer, "Pugliese"),
            ],
        )
        .unwrap();
        assert_eq!(
            singer_in(&path, TagField::AlbumArtist).as_deref(),
            Some("Pugliese")
        );
    }
    #[test]
    fn the_id3v1_genre_is_matched_ignoring_case_and_only_the_genre() {
        use lofty::mpeg::MpegFile;
        let (_dir, path) = copy_of("tagged.mp3");
        let read = |path: &Path| {
            MpegFile::read_from(&mut File::open(path).unwrap(), ParseOptions::new()).unwrap()
        };
        let mut file = read(&path);
        file.set_id3v1(Id3v1Tag {
            album: Some("Ausencia".into()),
            ..Id3v1Tag::default()
        });
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let writes = [set(Field::Genre, "tango"), set(Field::Title, "tango")];
        write_fields(&path, &TagMapping::default(), &writes).unwrap();
        let v1 = read(&path).id3v1().cloned().unwrap();
        assert_eq!(v1.genre, Some(113), "Tango");
        assert_eq!(v1.title.as_deref(), Some("tango"), "a title as written");
    }
}
