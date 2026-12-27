//! The older tags a file may carry beside its main one, kept in step with a
//! write: an MP3's (or AAC's) ID3v1 tag, a fixed-size copy of a few fields
//! at its end; a WAV's RIFF INFO list, which the app reads when there's no
//! ID3v2 tag, and other apps show. Neither has custom tags.

use lofty::id3::v1::GENRES;
use lofty::tag::{ItemKey, MergeTag, SplitTag};

use super::set_standard;
use crate::tracks::tags::parse_year;

/// Keeps `tag` in step with `edits` (each a field's keys and its new value,
/// none: removed), for the fields it has room for (ID3v1: title, artist,
/// album, year, comment, track number, genre; the others are skipped). An
/// ID3v1 tag's fields are short: lofty cuts a long value to fit when saving.
pub(super) fn sync<'a, T>(
    tag: T,
    edits: impl IntoIterator<Item = (&'a [ItemKey], Option<&'a str>)>,
) -> T
where
    T: SplitTag,
    T::Remainder: MergeTag<Merged = T>,
{
    let (remainder, mut generic) = tag.split_tag();
    for (keys, value) in edits {
        // A date as its year: an ID3v1 tag keeps only that (lofty would
        // drop "1946-03-01" whole).
        let year = keys
            .iter()
            .any(|key| matches!(key, ItemKey::RecordingDate | ItemKey::Year))
            .then(|| value.and_then(parse_year).map(|year| year.to_string()));
        let value = match &year {
            Some(year) => year.as_deref(),
            // ID3v1 stores a genre as its number in a fixed list, matched
            // by exact name: "tango" must be spelled "Tango" to be kept.
            None => value.map(|value| {
                GENRES
                    .iter()
                    .find(|genre| {
                        keys.contains(&ItemKey::Genre) && genre.eq_ignore_ascii_case(value)
                    })
                    .map_or(value, |genre| *genre)
            }),
        };
        // False only for a field it has no room for: nothing to keep in step.
        let _ = set_standard(&mut generic, keys, value.as_slice());
    }
    remainder.merge_tag(generic)
}
