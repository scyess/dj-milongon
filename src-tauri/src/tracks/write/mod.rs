//! Saving into an audio file's tags: the DJ's edits to a track's fields
//! ("Write changes back to original file", [`write_fields`]), any of its
//! tags from the metadata dialog ([`write_metadata`]), and its BPM from
//! "Find BpM" ([`write_bpm`]).
//!
//! This is the only code that modifies audio files, and it only runs when the
//! DJ explicitly asks. It must never lose anything it wasn't asked to change:
//! cover art, custom tags, other fields.
//!
//! How: lofty can split a format's native tag (ID3v2, Vorbis comments, MP4
//! atoms) into a generic [`Tag`] holding the fields it understands, and a
//! remainder holding everything else (pictures, unknown frames). We edit the
//! generic part, merge the two back, then edit custom fields (`SINGER`)
//! directly on the native tag, which still has them (`custom.rs`).
//!
//! Safely: the tags are written into a copy in the file's folder, which
//! then replaces it in one step (`file.rs`), so a crash or a full disk
//! never leaves a half-written file, and a file being played isn't
//! disturbed.
//!
//! An MP3 (or AAC) file may also have an ID3v1 tag, an old fixed-size copy
//! of a few fields at its end that some apps still show, and a WAV a RIFF
//! INFO list: the fields they have are kept in step (`in_step.rs`).
//!
//! The files: `fields.rs` (a track's fields, by the tag mapping),
//! `metadata.rs` (any tag), `bpm.rs` (Find BpM's measured BPM), `file.rs`
//! (opening a file by its format and saving it through a copy, for all
//! three, one write at a time), `custom.rs` (custom tags, and an MP4's
//! tempo), `in_step.rs`.

mod bpm;
mod custom;
mod fields;
mod file;
mod in_step;
mod metadata;
#[cfg(test)]
mod testing;

use std::io;

use lofty::error::{FileEncodingError, FileParseError};
use lofty::file::FileType;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};
use thiserror::Error;

use super::tags::TagError;

pub use bpm::{clear_bpm, write_bpm};
pub use fields::{Field, FieldWrite, write_fields};
pub use file::close_writes;
pub(crate) use file::{replace_file, sync_folder};
pub use metadata::{TagChange, write_metadata};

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
    /// Why, all the way down (lofty's own says only "failed to write Mpeg
    /// file": the frame and its fault are in its sources).
    #[error("could not save the file: {}", causes(.0))]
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
    /// A tag the metadata dialog named that lofty doesn't know.
    #[error("“{0}” isn't a tag this app knows")]
    UnknownTag(String),
    /// A tag the file's format has no place for.
    #[error("this file's tag format has no place for “{0}”")]
    UnsupportedTag(String),
    /// A number tag (a track number, a BPM) given something else.
    #[error("{0} must be a whole number")]
    NotANumber(String),
    /// A tag that holds one value given several.
    #[error("{0} can hold only one value")]
    OneValue(String),
    /// A BPM given out of what music has.
    #[error("BPM must be from 1 to 999")]
    BpmRange,
    /// The app is quitting: no write starts.
    #[error("the app is quitting")]
    Quitting,
    /// A custom tag's name this file can't have, and why.
    #[error("“{name}” can't name a custom tag in this file: {why}")]
    CustomName { name: String, why: &'static str },
}

/// An error and each of its causes in turn: "failed to write Mpeg file:
/// failed to write Id3v2 tag: failed to write frame 'COMM': …".
fn causes(err: &dyn std::error::Error) -> String {
    let mut text = err.to_string();
    let mut cause = err.source();
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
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

/// Removes a standard field from every key it may be under, then writes
/// `values` (none: it's gone) under the first key the tag's format has.
/// False if the format has none of them. Comments with a description
/// aren't the field (see `TagField::values`), so they're kept: iTunes'
/// gapless playback data, for one.
fn set_standard(generic: &mut Tag, keys: &[ItemKey], values: &[&str]) -> bool {
    generic.retain(|item| !keys.contains(&item.key()) || !item.description().is_empty());
    let Some((first, rest)) = values.split_first() else {
        return true;
    };
    // `push`, not `insert`: insert would also replace the described comments.
    let text = |value: &str| ItemValue::Text(value.to_owned());
    let Some(key) = keys
        .iter()
        .copied()
        .find(|key| generic.push(TagItem::new(*key, text(first))))
    else {
        return false;
    };
    for value in rest {
        generic.push(TagItem::new(key, text(value)));
    }
    true
}
