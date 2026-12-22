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
//!
//! Where: a field is written to each tag in its mapping list down to the
//! first that has a value, that one included, so the file keeps the value
//! where it already was, and no tag read before it says otherwise. If no
//! tag has a value, only the first is written. Later tags are never
//! touched: Grouping, say, may mean something else to the DJ (the owner's
//! rule, 2026-12-10). Removing a field follows the same rule, so the app
//! may then read the field from a later tag.
//!
//! Safely: the tags are written into a copy in the file's folder, which
//! then replaces it in one step ([`save_via_copy`]), so a crash or a full
//! disk never leaves a half-written file, and a file being played isn't
//! disturbed.
//!
//! An MP3 (or AAC) file may also have an ID3v1 tag, an old fixed-size copy
//! of a few fields at its end that some apps still show: the fields it has
//! (title, artist, album, year, genre) are kept in step.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::error::{FileEncodingError, FileParseError};
use lofty::file::{AudioFile, FileType};
use lofty::id3::v1::{GENRES, Id3v1Tag};
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::ogg::tag::VorbisComments;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue, MergeTag, SplitTag, Tag, TagItem};
use thiserror::Error;

use super::tags::{TagError, TagField, TagMapping, TagSources, read_sources};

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
    /// The copy couldn't be made or put in the file's place.
    #[error("could not save the file (it's unchanged): {0}")]
    Replace(io::Error),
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
    #[error(
        "{0:?} and {1:?} would both be written to the same tag in this file; \
         change one of them, or the tag mapping (Settings)"
    )]
    Conflict(Field, Field),
}

/// Reading the tags first (to see which have values) fails the same ways.
impl From<TagError> for WriteError {
    fn from(err: TagError) -> Self {
        match err {
            TagError::Io(err) => WriteError::Io(err),
            TagError::UnknownFormat => WriteError::UnknownFormat,
            TagError::UnsupportedFormat(file_type) => WriteError::UnsupportedFormat(file_type),
            TagError::Parse(err) => WriteError::Read(err),
        }
    }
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
    /// of them and written under the first the format has.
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

    // A symlinked track: write the real file (and keep the link), not a
    // copy put in the link's place.
    let path = &std::fs::canonicalize(path)?;
    // Fail early with a clear message if the file is gone or read-only
    // (lofty would only say "failed to parse file").
    File::options().read(true).write(true).open(path)?;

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
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
            let tag = edit(file.remove_id3v2().unwrap_or_default(), &edits)?;
            file.set_id3v2(tag);
            if let Some(old) = file.remove_id3v1() {
                file.set_id3v1(edit_id3v1(old, &edits));
            }
            save(&file, path)?;
        }
        FileType::Aac => {
            let mut file = lofty::aac::AacFile::read_from(&mut reader, options)?;
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
            let tag = edit(file.remove_id3v2().unwrap_or_default(), &edits)?;
            file.set_id3v2(tag);
            if let Some(old) = file.remove_id3v1() {
                file.set_id3v1(edit_id3v1(old, &edits));
            }
            save(&file, path)?;
        }
        FileType::Wav => {
            let mut file = lofty::iff::wav::WavFile::read_from(&mut reader, options)?;
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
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
            save(&file, path)?;
        }
        FileType::Flac => {
            let mut file = lofty::flac::FlacFile::read_from(&mut reader, options)?;
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
            let tag = edit(file.remove_vorbis_comments().unwrap_or_default(), &edits)?;
            file.set_vorbis_comments(tag);
            save(&file, path)?;
        }
        FileType::Vorbis => {
            let mut file = lofty::ogg::VorbisFile::read_from(&mut reader, options)?;
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
            let tag = edit(file.remove_vorbis_comments(), &edits)?;
            file.set_vorbis_comments(tag);
            save(&file, path)?;
        }
        FileType::Mp4 => {
            let mut file = lofty::mp4::Mp4File::read_from(&mut reader, options)?;
            // Closed before the file is replaced (Windows refuses to
            // replace an open file unless the drive is NTFS).
            drop(reader);
            let tag = edit(file.remove_ilst().unwrap_or_default(), &edits)?;
            file.set_ilst(tag);
            save(&file, path)?;
        }
        other => return Err(WriteError::UnsupportedFormat(other)),
    }
    Ok(())
}

/// Where the copy of `path` is written: in the same folder, with a short
/// name of its own (a long track name plus a suffix could pass the
/// system's limit). Starts with a dot: hidden on macOS.
fn copy_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(".djmilongon-{}.tmp", std::process::id()))
}

/// Writes `file`'s tags to the file at `path`, through a copy.
fn save(file: &impl AudioFile, path: &Path) -> Result<(), WriteError> {
    save_via_copy(
        path,
        |copy| {
            let mut handle = File::options().read(true).write(true).open(copy)?;
            file.save_to(&mut handle, WriteOptions::default())?;
            // On the disk before it becomes "the file".
            handle.sync_all()?;
            Ok(())
        },
        replace_file,
    )
}

/// Saves the file at `path` through a copy, so it's only ever replaced by
/// a complete new version (Vibe Check DATA-04): the copy is made in the
/// same folder (a rename is only one step within one disk), `save` writes
/// the tags into it and flushes it to the disk, then `replace` (a rename)
/// puts it in the original's place. If anything fails before that, the
/// copy is removed and the original is as it was.
///
/// A file being played is left undisturbed too: playback reads on from the
/// version it opened, which the rename doesn't touch (macOS; Windows 10
/// and 11 on NTFS drives. Elsewhere on Windows, replacing a file another
/// program has open fails: the write is refused, the original kept).
fn save_via_copy(
    path: &Path,
    save: impl FnOnce(&Path) -> Result<(), WriteError>,
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<(), WriteError> {
    let copy = copy_path(path);
    // A copy left by an earlier crash goes (a file or a link; anything else
    // there is left alone, and the copy then fails).
    if std::fs::symlink_metadata(&copy).is_ok_and(|m| !m.is_dir()) {
        std::fs::remove_file(&copy).map_err(WriteError::Replace)?;
    }
    let result = (|| {
        std::fs::copy(path, &copy).map_err(WriteError::Replace)?;
        save(&copy)?;
        replace(&copy, path).map_err(WriteError::Replace)
    })();
    match result {
        Ok(()) => {
            sync_folder(path);
            Ok(())
        }
        Err(err) => {
            // The copy this made (not a folder in its place, which
            // `remove_file` won't touch).
            let _ = std::fs::remove_file(&copy);
            Err(err)
        }
    }
}

/// Renames `copy` over `path`. On Windows, a moment after the copy was
/// closed, an antivirus scan or the search indexer may still have it open:
/// tried a few times.
pub(crate) fn replace_file(copy: &Path, path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    for _ in 0..4 {
        match std::fs::rename(copy, path) {
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            done => return done,
        }
    }
    std::fs::rename(copy, path)
}

/// Makes the rename itself last through a power loss, as far as the system
/// allows (best effort: the write is done either way). macOS and Linux
/// only: NTFS journals the rename.
pub(crate) fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    #[cfg(not(unix))]
    let _ = path;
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
        if let Target::Standard(keys, field) = target
            && !set_standard(&mut generic, keys, *value)
        {
            return Err(WriteError::UnsupportedField(*field));
        }
    }
    let mut native = remainder.merge_tag(generic);
    for (target, value) in edits {
        if let Target::Custom(name, _) = target {
            native.set_custom(name, *value);
        }
    }
    Ok(native)
}

/// Removes a standard field from every key it may be under, then (for
/// `Some`) writes it under the first key the tag's format has. False if the
/// format has none of them. Comments with a description aren't the field
/// (see `TagField::values`), so they're kept: iTunes' gapless playback
/// data, for one.
fn set_standard(generic: &mut Tag, keys: &[ItemKey], value: Option<&str>) -> bool {
    generic.retain(|item| !keys.contains(&item.key()) || !item.description().is_empty());
    match value {
        // `push`, not `insert`: insert would also replace the described comments.
        Some(value) => keys
            .iter()
            .any(|key| generic.push(TagItem::new(*key, ItemValue::Text(value.to_owned())))),
        None => true,
    }
}

/// Keeps an ID3v1 tag in step with the edits, for the fields it has room
/// for (title, artist, album, year, genre; the others are skipped). Its
/// fields are short: lofty cuts a long value to fit when saving.
fn edit_id3v1(tag: Id3v1Tag, edits: &[(Target<'_>, Option<&str>)]) -> Id3v1Tag {
    let (remainder, mut generic) = tag.split_tag();
    for (target, value) in edits {
        if let Target::Standard(keys, _) = target {
            // ID3v1 stores a genre as its number in a fixed list, matched
            // by exact name: "tango" must be spelled "Tango" to be kept.
            let value = value.map(|value| {
                GENRES
                    .iter()
                    .find(|genre| {
                        keys.contains(&ItemKey::Genre) && genre.eq_ignore_ascii_case(value)
                    })
                    .map_or(value, |genre| *genre)
            });
            // False only for a field ID3v1 has no room for: nothing to keep in step.
            let _ = set_standard(&mut generic, keys, value);
        }
    }
    remainder.merge_tag(generic)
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

    /// The file names in `path`'s folder, sorted.
    fn folder_of(path: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_write_that_fails_partway_leaves_the_original_as_it_was() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        // Something in the copy's place makes the write fail.
        std::fs::create_dir(copy_path(&path)).unwrap();
        let result = write_fields(&path, &TagMapping::default(), &[set(Field::Singer, "X")]);
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before, "not a byte changed");
        assert!(copy_path(&path).is_dir(), "what was there is left alone");
        assert_eq!(
            folder_of(&path).len(),
            2,
            "nothing else left: {:?}",
            folder_of(&path)
        );
    }

    #[test]
    fn a_failed_save_or_replace_leaves_no_copy_and_the_original_as_it_was() {
        let (_dir, path) = copy_of("tagged.mp3");
        let before = std::fs::read(&path).unwrap();
        let failed_save = save_via_copy(
            &path,
            |copy| {
                std::fs::write(copy, b"half written")?;
                Err(WriteError::UnknownFormat)
            },
            |copy, path| std::fs::rename(copy, path),
        );
        assert!(failed_save.is_err());
        let failed_replace = save_via_copy(
            &path,
            |copy| Ok(std::fs::write(copy, b"new version")?),
            |_, _| Err(io::Error::other("the disk went away")),
        );
        assert!(matches!(failed_replace, Err(WriteError::Replace(_))));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(folder_of(&path), ["tagged.mp3"], "no copy left behind");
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
    fn a_copy_left_by_an_earlier_crash_is_replaced_not_kept() {
        let (_dir, path) = copy_of("tagged.mp3");
        std::fs::write(copy_path(&path), b"half a file from a crash").unwrap();
        write_fields(
            &path,
            &TagMapping::default(),
            &[set(Field::Singer, "Raúl Berón")],
        )
        .unwrap();
        let track = read_track(&path, &TagMapping::default());
        assert_eq!(track.singer.as_deref(), Some("Raúl Berón"));
        assert_eq!(folder_of(&path), ["tagged.mp3"]);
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
