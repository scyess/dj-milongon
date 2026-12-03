//! "Write changes back to original file": saves the DJ's edits into an audio file's tags.
//!
//! This is the only code that modifies audio files, and it only runs when the
//! DJ explicitly asks. It must never lose anything it wasn't asked to change:
//! cover art, custom tags, other fields.
//!
//! How: lofty can split a format's native tag (ID3v2, Vorbis comments, MP4
//! atoms) into a generic [`Tag`] holding the fields it understands, and a
//! remainder holding everything else (pictures, unknown frames). We edit the
//! generic part, merge the two back, then edit custom fields (`SINGER`)
//! directly on the native tag, which still has them.

use std::fs::File;
use std::io;
use std::path::Path;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::error::{FileEncodingError, FileParseError};
use lofty::file::{AudioFile, FileType};
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::ogg::tag::VorbisComments;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, MergeTag, SplitTag, Tag};
use thiserror::Error;

use super::tags::{TagField, TagMapping};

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

#[derive(Debug, Error)]
pub enum WriteError {
    #[error("could not open the file: {0}")]
    Io(#[from] io::Error),
    #[error("not a recognized audio file")]
    UnknownFormat,
    #[error("writing tags to {0:?} files isn't supported")]
    UnsupportedFormat(FileType),
    #[error("could not read the file: {0}")]
    Read(#[from] FileParseError),
    #[error("could not save the file: {0}")]
    Save(#[from] FileEncodingError),
    #[error("this file's tag format has no place for the {0:?} field")]
    UnsupportedField(Field),
    #[error("the tag mapping doesn't say where to store {0:?}")]
    Unmapped(Field),
}

impl TagMapping {
    /// Where a field is read from, in order. Writing uses the first entry.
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

/// An edit resolved to where it's stored in the tags.
enum Target<'a> {
    /// A field lofty knows, in the generic tag.
    Standard(ItemKey, Field),
    /// A custom field, by name, in the native tag.
    Custom(&'a str),
}

/// Writes `writes` into the tags of the file at `path`, using the first tag
/// field the mapping lists for each. Everything else in the file is kept.
pub fn write_fields(
    path: &Path,
    mapping: &TagMapping,
    writes: &[FieldWrite],
) -> Result<(), WriteError> {
    let edits = writes
        .iter()
        .map(|write| {
            let target = match mapping.fields(write.field).first() {
                None => return Err(WriteError::Unmapped(write.field)),
                Some(TagField::Custom(name)) => Target::Custom(name),
                Some(standard) => {
                    let key = *standard
                        .item_keys()
                        .first()
                        .ok_or(WriteError::Unmapped(write.field))?;
                    Target::Standard(key, write.field)
                }
            };
            Ok((target, write.value.as_deref()))
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Fail early with a clear message if the file is gone or read-only
    // (lofty would only say "failed to parse file").
    File::options().read(true).write(true).open(path)?;

    let probe = Probe::open(path)?.guess_file_type()?;
    let file_type = probe.file_type().ok_or(WriteError::UnknownFormat)?;
    let mut reader = probe.into_inner();
    // Read everything, cover art included: saving writes back what was read.
    let options = ParseOptions::new();

    // Each arm takes the native tag out of the file (or starts an empty one),
    // edits it, puts it back, and saves. `remove_*` takes ownership like
    // `Optional.orElseGet` on a field you then null out; `set_*` puts it back.
    match file_type {
        FileType::Mpeg => {
            let mut file = lofty::mpeg::MpegFile::read_from(&mut reader, options)?;
            let tag = edit(file.remove_id3v2().unwrap_or_default(), &edits)?;
            file.set_id3v2(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        FileType::Aac => {
            let mut file = lofty::aac::AacFile::read_from(&mut reader, options)?;
            let tag = edit(file.remove_id3v2().unwrap_or_default(), &edits)?;
            file.set_id3v2(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        FileType::Wav => {
            let mut file = lofty::iff::wav::WavFile::read_from(&mut reader, options)?;
            // A WAV may only have a RIFF INFO list, which has no custom fields.
            // Start the new ID3v2 tag from it, so the reader (which prefers
            // ID3v2) still sees the existing title, artist and so on.
            let existing = file.remove_id3v2().unwrap_or_else(|| {
                file.riff_info()
                    .cloned()
                    .map(|riff| Id3v2Tag::from(Tag::from(riff)))
                    .unwrap_or_default()
            });
            let tag = edit(existing, &edits)?;
            file.set_id3v2(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        FileType::Flac => {
            let mut file = lofty::flac::FlacFile::read_from(&mut reader, options)?;
            let tag = edit(file.remove_vorbis_comments().unwrap_or_default(), &edits)?;
            file.set_vorbis_comments(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        FileType::Vorbis => {
            let mut file = lofty::ogg::VorbisFile::read_from(&mut reader, options)?;
            let tag = edit(file.remove_vorbis_comments(), &edits)?;
            file.set_vorbis_comments(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        FileType::Mp4 => {
            let mut file = lofty::mp4::Mp4File::read_from(&mut reader, options)?;
            let tag = edit(file.remove_ilst().unwrap_or_default(), &edits)?;
            file.set_ilst(tag);
            file.save_to_path(path, WriteOptions::default())?;
        }
        other => return Err(WriteError::UnsupportedFormat(other)),
    }
    Ok(())
}

/// Applies the edits to a native tag, keeping everything else in it.
///
/// The `where` clause says: `T` can be split into a remainder and a generic
/// tag, and merging that remainder with a generic tag gives a `T` back. In
/// Java terms, a generic method bounded by two interfaces.
fn edit<T>(native: T, edits: &[(Target<'_>, Option<&str>)]) -> Result<T, WriteError>
where
    T: SplitTag + CustomFields,
    T::Remainder: MergeTag<Merged = T>,
{
    let (remainder, mut generic) = native.split_tag();
    for (target, value) in edits {
        if let Target::Standard(key, field) = target {
            generic.remove_key(*key);
            if let Some(value) = value
                && !generic.insert_text(*key, (*value).to_owned())
            {
                return Err(WriteError::UnsupportedField(*field));
            }
        }
    }
    let mut native = remainder.merge_tag(generic);
    for (target, value) in edits {
        if let Target::Custom(name) = target {
            native.set_custom(name, *value);
        }
    }
    Ok(native)
}

/// Custom fields live in the native tag, each format in its own way.
/// (A trait is Rust's interface; each `impl` below is one implementation.)
trait CustomFields {
    /// Sets (`Some`) or removes (`None`) the custom field `name`, matching an
    /// existing field's name ignoring case (and keeping its spelling).
    fn set_custom(&mut self, name: &str, value: Option<&str>);
}

impl CustomFields for Id3v2Tag {
    /// ID3v2: a `TXXX` frame whose description is the field name.
    fn set_custom(&mut self, name: &str, value: Option<&str>) {
        let existing: Vec<String> = (&*self)
            .into_iter()
            .filter_map(|frame| match frame {
                Frame::UserText(ExtendedTextFrame { description, .. })
                    if description.eq_ignore_ascii_case(name) =>
                {
                    Some(description.to_string())
                }
                _ => None,
            })
            .collect();
        for description in &existing {
            self.remove_user_text(description);
        }
        if let Some(value) = value {
            let description = existing
                .into_iter()
                .next()
                .unwrap_or_else(|| name.to_owned());
            self.insert_user_text(description, value.to_owned());
        }
    }
}

impl CustomFields for VorbisComments {
    /// Vorbis comments: keys are case-insensitive, conventionally uppercase.
    fn set_custom(&mut self, name: &str, value: Option<&str>) {
        // `remove` is lazy: it only removes as the returned iterator is consumed.
        self.remove(name).for_each(drop);
        if let Some(value) = value {
            self.insert(name.to_ascii_uppercase(), value.to_owned());
        }
    }
}

const ITUNES_MEAN: &str = "com.apple.iTunes";

impl CustomFields for Ilst {
    /// MP4: a freeform `----:com.apple.iTunes:NAME` atom.
    fn set_custom(&mut self, name: &str, value: Option<&str>) {
        let existing: Vec<String> = (&*self)
            .into_iter()
            .filter_map(|atom| match atom.ident() {
                AtomIdent::Freeform {
                    mean,
                    name: atom_name,
                } if mean == ITUNES_MEAN && atom_name.eq_ignore_ascii_case(name) => {
                    Some(atom_name.to_string())
                }
                _ => None,
            })
            .collect();
        for atom_name in &existing {
            let ident = AtomIdent::Freeform {
                mean: ITUNES_MEAN.into(),
                name: atom_name.as_str().into(),
            };
            self.remove(&ident).for_each(drop);
        }
        if let Some(value) = value {
            let atom_name = existing
                .into_iter()
                .next()
                .unwrap_or_else(|| name.to_owned());
            self.insert(Atom::new(
                AtomIdent::Freeform {
                    mean: ITUNES_MEAN.into(),
                    name: atom_name.into(),
                },
                AtomData::UTF8(value.to_owned()),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracks::tags::read_track;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::TagExt;
    use std::path::PathBuf;
    use tempfile::TempDir;

    const FORMATS: [&str; 5] = [
        "tagged.mp3",
        "tagged.flac",
        "tagged.m4a",
        "tagged.ogg",
        "tagged.aac",
    ];

    /// A temp copy of a fixture: writing to the real fixtures would break other tests.
    fn copy_of(name: &str) -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
            &path,
        )
        .unwrap();
        (dir, path)
    }

    fn set(field: Field, value: &str) -> FieldWrite {
        FieldWrite {
            field,
            value: Some(value.to_owned()),
        }
    }

    fn remove(field: Field) -> FieldWrite {
        FieldWrite { field, value: None }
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

    #[test]
    fn a_read_only_file_is_an_error_and_left_alone() {
        let (_dir, path) = copy_of("tagged.mp3");
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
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
        assert!(matches!(err, WriteError::Io(_)), "{err}");
        assert!(err.to_string().contains("No such file"), "{err}");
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
}
