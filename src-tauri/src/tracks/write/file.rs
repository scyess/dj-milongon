//! Opening an audio file by its format, editing its tags (a [`TagEditor`]:
//! a track's fields, or any tags), and saving it through a copy that
//! replaces it in one step. The one way both writes reach a file.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::ogg::tag::VorbisComments;
use lofty::probe::Probe;
use lofty::tag::{MergeTag, SplitTag, Tag, TagType};

use super::WriteError;
use super::custom::CustomFields;

/// What a write changes in a file's tags: its native tag (ID3v2, Vorbis
/// comments, MP4 atoms), and the older tags kept in step (`in_step.rs`).
pub(super) trait TagEditor {
    /// Applies the edits to a native tag, keeping everything else in it.
    ///
    /// The `where` clause says: `T` can be split into a remainder and a
    /// generic tag, and merging that remainder with a generic tag gives a
    /// `T` back. In Java terms, a generic method bounded by two interfaces.
    fn edit<T>(&self, native: T) -> Result<T, WriteError>
    where
        T: SplitTag + CustomFields,
        T::Remainder: MergeTag<Merged = T>;

    /// Keeps an older tag (an MP3's ID3v1, a WAV's RIFF INFO) in step with
    /// the edits, for the fields it has.
    fn in_step<T>(&self, tag: T) -> T
    where
        T: SplitTag,
        T::Remainder: MergeTag<Merged = T>;
}

/// The real file at `path` (a symlinked track: the file it points to, so
/// the link is kept), if it's there and can be written: lofty would only
/// say "failed to parse file".
pub(super) fn writable(path: &Path) -> Result<PathBuf, WriteError> {
    let path = std::fs::canonicalize(path)?;
    File::options().read(true).write(true).open(&path)?;
    Ok(path)
}

/// One tag write at a time in the app (Find BpM's, in the background, the
/// metadata dialog's, the milonga's "Write changes back"), so two never
/// share the copy's name ([`copy_path`]) nor both edit the file as it was,
/// the later undoing the earlier; and none once the app quits, so it never
/// ends partway through a copy, left hidden in the music's folder. Its lock
/// is outside the app's order: it takes no other, and only the milonga's
/// "Write changes back" holds one while taking it (the session's, while it
/// writes, as it always has).
pub(crate) struct Writes {
    turn: Mutex<()>,
    closed: AtomicBool,
}

impl Writes {
    const fn new() -> Self {
        Self {
            turn: Mutex::new(()),
            closed: AtomicBool::new(false),
        }
    }

    /// This write's turn (waiting for one going on), or refused: the app
    /// is quitting. Nothing it guards can be left half done by a panic (the
    /// copy is removed or put in place), so a poisoned lock is as good as
    /// any.
    fn begin(&self) -> Result<MutexGuard<'_, ()>, WriteError> {
        let turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if self.closed.load(Ordering::SeqCst) {
            return Err(WriteError::Quitting);
        }
        Ok(turn)
    }

    /// The app quits: waits for a write going on, and refuses any after.
    fn close(&self) {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        self.closed.store(true, Ordering::SeqCst);
    }
}

static WRITES: Writes = Writes::new();

/// The app quits: a tag write going on (Find BpM's) finishes first, and
/// none starts after.
pub fn close_writes() {
    WRITES.close();
}

/// Edits the tags of the file at `path` (as [`writable`] gives it) with
/// `editor`, and saves it.
pub(super) fn rewrite(path: &Path, editor: &impl TagEditor) -> Result<(), WriteError> {
    let _turn = WRITES.begin()?;
    let probe = Probe::open(path)?.guess_file_type()?;
    let file_type = probe.file_type().ok_or(WriteError::UnknownFormat)?;
    let mut reader = probe.into_inner();
    // Read everything, cover art included: saving writes back what was read.
    let options = ParseOptions::new();

    // Each arm takes the native tag out of the file (or starts an empty one),
    // edits it, puts it back, and saves. `remove_*` takes ownership like
    // `Optional.orElseGet` on a field you then null out; `set_*` puts it back.
    // The reader is closed before the file is replaced (Windows refuses to
    // replace an open file unless the drive is NTFS).
    match file_type {
        FileType::Mpeg => {
            let mut file = lofty::mpeg::MpegFile::read_from(&mut reader, options)?;
            drop(reader);
            let tag = editor.edit(file.remove_id3v2().unwrap_or_default())?;
            file.set_id3v2(savable(tag));
            if let Some(old) = file.remove_id3v1() {
                file.set_id3v1(editor.in_step(old));
            }
            save(&file, path)
        }
        FileType::Aac => {
            let mut file = lofty::aac::AacFile::read_from(&mut reader, options)?;
            drop(reader);
            let tag = editor.edit(file.remove_id3v2().unwrap_or_default())?;
            file.set_id3v2(savable(tag));
            if let Some(old) = file.remove_id3v1() {
                file.set_id3v1(editor.in_step(old));
            }
            save(&file, path)
        }
        FileType::Wav => {
            let mut file = lofty::iff::wav::WavFile::read_from(&mut reader, options)?;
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
            file.set_id3v2(savable(editor.edit(existing)?));
            // Its RIFF INFO list too: read when there's no ID3v2 tag (one
            // left empty isn't saved), and shown by other apps.
            if let Some(old) = file.remove_riff_info() {
                file.set_riff_info(editor.in_step(old));
            }
            save(&file, path)
        }
        FileType::Flac => {
            let mut file = lofty::flac::FlacFile::read_from(&mut reader, options)?;
            drop(reader);
            // An ID3v2 tag in a FLAC (not its format's own: some taggers
            // leave one) can't be saved there, so it goes. A FLAC with only
            // that: its Vorbis comments, which the app reads first, start
            // from it, pictures included (else its tags would seem gone).
            let id3v2 = file.remove_id3v2();
            let existing = file
                .remove_vorbis_comments()
                .unwrap_or_else(|| id3v2.as_ref().map(vorbis_from).unwrap_or_default());
            file.set_vorbis_comments(editor.edit(existing)?);
            save_stripping(&file, path, id3v2.is_some())
        }
        FileType::Vorbis => {
            let mut file = lofty::ogg::VorbisFile::read_from(&mut reader, options)?;
            drop(reader);
            let tag = editor.edit(file.remove_vorbis_comments())?;
            file.set_vorbis_comments(tag);
            save(&file, path)
        }
        FileType::Mp4 => {
            let mut file = lofty::mp4::Mp4File::read_from(&mut reader, options)?;
            drop(reader);
            let tag = editor.edit(file.remove_ilst().unwrap_or_default())?;
            file.set_ilst(tag);
            save(&file, path)
        }
        other => Err(WriteError::UnsupportedFormat(other)),
    }
}

/// ID3's language for "not known" (the standard's own).
const UNKNOWN_LANGUAGE: [u8; 3] = *b"XXX";

/// `tag` as it can be saved: a comment's or lyrics' language that isn't
/// three letters (some tagging program's garbage, `00 0D 03` say) becomes
/// "XXX", ID3's "not known", the text kept. lofty reads such a frame but
/// refuses to write it, so the file couldn't be written at all (the
/// owner's file, 2026-12-28).
fn savable(mut tag: Id3v2Tag) -> Id3v2Tag {
    // Changed in place, every frame kept (`true`): lofty's frame list has
    // no other way to reach them mutably (it gives a read-only slice).
    tag.retain_mut(|frame| {
        let language = match frame {
            Frame::Comment(comment) => &mut comment.language,
            Frame::UnsynchronizedText(lyrics) => &mut lyrics.language,
            _ => return true,
        };
        if !language.iter().all(u8::is_ascii_alphabetic) {
            *language = UNKNOWN_LANGUAGE;
        }
        true
    });
    tag
}

/// Vorbis comments with an ID3v2 tag's fields: the standard ones and its
/// pictures (lofty's conversion), and its custom ones (`TXXX`) under their
/// names, where a Vorbis key can be one.
fn vorbis_from(id3v2: &Id3v2Tag) -> VorbisComments {
    let mut vorbis = VorbisComments::from(Tag::from(id3v2.clone()));
    for frame in id3v2 {
        if let Frame::UserText(ExtendedTextFrame {
            description,
            content,
            ..
        }) = frame
        {
            for value in content.split(crate::tracks::tags::ID3V2_SEPARATOR) {
                // `push` leaves out a key a Vorbis comment can't have.
                vorbis.push(description.to_ascii_uppercase(), value.to_owned());
            }
        }
    }
    vorbis
}

/// Where the copy of `path` is written: in the same folder, with a short
/// name of its own (a long track name plus a suffix could pass the
/// system's limit). Starts with a dot: hidden on macOS.
fn copy_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(".djmilongon-{}.tmp", std::process::id()))
}

/// Writes `file`'s tags to the file at `path`, through a copy.
fn save(file: &impl AudioFile, path: &Path) -> Result<(), WriteError> {
    save_stripping(file, path, false)
}

/// [`save`], also taking an ID3v2 tag out of the copy first (`strip_id3v2`:
/// a FLAC's, which saving its own tags would leave in front of them).
fn save_stripping(file: &impl AudioFile, path: &Path, strip_id3v2: bool) -> Result<(), WriteError> {
    save_via_copy(
        path,
        |copy| {
            let mut handle = File::options().read(true).write(true).open(copy)?;
            if strip_id3v2 {
                TagType::Id3v2.remove_from(&mut handle, WriteOptions::default())?;
            }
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

#[cfg(test)]
mod tests {
    #[test]
    fn once_the_app_quits_no_write_starts() {
        let writes = Writes::new();
        drop(writes.begin().unwrap());
        writes.close();
        assert!(matches!(writes.begin(), Err(WriteError::Quitting)));
    }

    use super::super::fields::{Field, write_fields};
    use super::super::testing::{copy_of, folder_of, set};
    use super::*;
    use crate::tracks::tags::{TagMapping, read_track};

    #[test]
    fn a_comment_whose_language_isnt_three_letters_is_saved_as_unknown_its_text_kept() {
        use lofty::TextEncoding;
        use lofty::id3::v2::CommentFrame;

        // A comment some tagging program wrote with garbage for its
        // language (`00 0D 03`): written with a good one, then patched.
        let (_dir, path) = copy_of("tagged.mp3");
        let reader = &mut File::open(&path).unwrap();
        let mut file = lofty::mpeg::MpegFile::read_from(reader, ParseOptions::new()).unwrap();
        let mut id3 = file.remove_id3v2().unwrap_or_default();
        id3.insert(Frame::Comment(CommentFrame::new(
            TextEncoding::Latin1,
            *b"eng",
            "djm",
            "VG 214",
        )));
        file.set_id3v2(id3);
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes
            .windows(7)
            .position(|w| w == b"engdjm\0")
            .expect("the comment's language and description");
        bytes[at..at + 3].copy_from_slice(&[0, 13, 3]);
        std::fs::write(&path, &bytes).unwrap();

        write_fields(
            &path,
            &TagMapping::default(),
            &[set(Field::Genre, "Milonga")],
        )
        .unwrap();
        let after = read_track(&path, &TagMapping::default());
        assert_eq!(after.genre.as_deref(), Some("Milonga"));
        let reader = &mut File::open(&path).unwrap();
        let saved = lofty::mpeg::MpegFile::read_from(reader, ParseOptions::new()).unwrap();
        // Every comment frame (`comments()` gives only those without a description).
        let comment = saved
            .id3v2()
            .unwrap()
            .into_iter()
            .find_map(|frame| match frame {
                Frame::Comment(comment) if comment.description == "djm" => Some(comment.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            (comment.language, comment.content.as_ref()),
            (*b"XXX", "VG 214")
        );
    }

    #[test]
    fn a_save_that_fails_says_why_all_the_way_down() {
        /// An error with what caused it, as lofty's are.
        #[derive(Debug)]
        struct Why(&'static str, Option<Box<Why>>);
        impl std::fmt::Display for Why {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.0)
            }
        }
        impl std::error::Error for Why {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                self.1.as_deref().map(|why| why as _)
            }
        }
        let frame = Why("failed to write frame 'COMM'", None);
        let file = Why("failed to write Mpeg file", Some(Box::new(frame)));
        assert_eq!(
            super::super::causes(&file),
            "failed to write Mpeg file: failed to write frame 'COMM'"
        );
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
}
