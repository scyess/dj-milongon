//! How many tracks a tanda of each genre should have ("Tango: 4", "Milonga:
//! 3"; milestone 18, "Highlight Incomplete", the owner's, 2026-12-27): each
//! milonga keeps its own list, a new one (or one opened without any)
//! starting with Settings' list, as with the fade time ([`MilongaDefaults`]).
//!
//! In the file: `tandaSizes: [{genre: Tango, tracks: 4}, …]`.

use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

/// A tanda of `genre` should have `tracks` tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TandaSize {
    pub genre: String,
    /// Read leniently: any whole number is brought within [`TANDA_SIZES`]
    /// (by [`tidy_sizes`]), and anything else is the usual 4, so a
    /// hand-edited file or settings never fail for it.
    #[serde(deserialize_with = "any_tracks")]
    pub tracks: u8,
}

/// A number of tracks: within a byte as it is, a larger or negative one
/// at the nearest end (then clamped), anything else 4.
fn any_tracks<'de, D: Deserializer<'de>>(reader: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Tracks {
        Whole(i64),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Tracks::deserialize(reader)? {
        Tracks::Whole(n) => u8::try_from(n.max(0)).unwrap_or(u8::MAX),
        Tracks::Other(_) => 4,
    })
}

/// How few and how many tracks a genre's tandas may be set to have.
pub const TANDA_SIZES: std::ops::RangeInclusive<u8> = 1..=12;

/// How many genres a list holds, at most (a hand-edited file aside, never
/// near it).
const MAX_GENRES: usize = 100;

/// `sizes` as kept: each genre trimmed, a blank one dropped, each genre
/// once (case aside, as the tandas' genres are compared; the first kept),
/// its tracks within [`TANDA_SIZES`].
pub fn tidy_sizes(sizes: Vec<TandaSize>) -> Vec<TandaSize> {
    let mut kept: Vec<TandaSize> = Vec::new();
    // Each genre as compared, so a long list (a damaged file) is quick.
    let mut seen: HashSet<String> = HashSet::new();
    for size in sizes {
        if kept.len() == MAX_GENRES {
            break;
        }
        let genre = size.genre.trim();
        if genre.is_empty() || !seen.insert(genre_key(genre)) {
            continue;
        }
        kept.push(TandaSize {
            genre: genre.to_owned(),
            tracks: size.tracks.clamp(*TANDA_SIZES.start(), *TANDA_SIZES.end()),
        });
    }
    kept
}

/// A genre as compared: case and surrounding spaces aside (Settings'
/// genre colors are kept so too).
pub fn genre_key(genre: &str) -> String {
    genre.trim().to_lowercase()
}

/// Two genres are one, case and surrounding spaces aside (as the
/// derivation compares a tanda's values).
pub fn same_genre(a: &str, b: &str) -> bool {
    genre_key(a) == genre_key(b)
}

/// Reads a milonga's list through [`tidy_sizes`] (a hand-edited file).
pub(super) fn deserialize_sizes<'de, D: Deserializer<'de>>(
    reader: D,
) -> Result<Option<Vec<TandaSize>>, D::Error> {
    Ok(Option::<Vec<TandaSize>>::deserialize(reader)?.map(tidy_sizes))
}

/// What a new milonga starts with, from Settings, and what one opened
/// from a file without them gets: the fade time and the tracks per tanda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilongaDefaults {
    pub fade_ms: u32,
    pub tanda_sizes: Vec<TandaSize>,
}

impl MilongaDefaults {
    /// A fade time, and no genres' sizes (every tanda then 3 or 4).
    pub fn with_fade_ms(fade_ms: u32) -> Self {
        Self {
            fade_ms,
            tanda_sizes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(genre: &str, tracks: u8) -> TandaSize {
        TandaSize {
            genre: genre.into(),
            tracks,
        }
    }

    #[test]
    fn a_damaged_list_is_read_leniently_and_quickly() {
        let read: Vec<TandaSize> =
            serde_json::from_str(r#"[{"genre": "Tango", "tracks": 300}, {"genre": "Vals", "tracks": -1}, {"genre": "Milonga", "tracks": "three"}]"#)
                .unwrap();
        assert_eq!(
            tidy_sizes(read),
            [size("Tango", 12), size("Vals", 1), size("Milonga", 4)]
        );
        // Fifty thousand genres: the first hundred kept, at once.
        let many = (0..50_000)
            .map(|n| size(&format!("Genre {n}"), 3))
            .collect();
        let started = std::time::Instant::now();
        assert_eq!(tidy_sizes(many).len(), MAX_GENRES);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn a_list_keeps_each_genre_once_trimmed_and_within_limits() {
        let tidy = tidy_sizes(vec![
            size(" Tango ", 4),
            size("", 3),
            size("tango", 3),
            size("Chacarera", 0),
            size("Vals", 40),
        ]);
        assert_eq!(
            tidy,
            [size("Tango", 4), size("Chacarera", 1), size("Vals", 12)]
        );
    }
}
