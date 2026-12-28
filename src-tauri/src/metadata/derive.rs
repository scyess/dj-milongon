//! Pure functions: what the DJ sees for a track or tanda, given the tags and
//! the DJ's overrides. No I/O; everything here is unit-tested directly.
//!
//! Layering, from bottom to top:
//! 1. the file's tags ([`Track`]),
//! 2. the track's overrides in the milonga ([`apply_track_overrides`]),
//! 3. the tanda header derived from those tracks ([`derive_tanda`]),
//! 4. the tanda's overrides ([`apply_tanda_overrides`]).
//!
//! Also the running times of tandas and the milonga ([`tanda_time`], [`milonga_time`]).

use std::iter::Sum;
use std::ops::Add;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::milonga::model::{TandaOverrides, TrackGap, TrackOverrides};
use crate::milonga::sizes::{TandaSize, same_genre};
use crate::tracks::Track;

/// A tanda's header, as shown in the editor and on the display window.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TandaInfo {
    /// The most common orchestra among the tracks.
    pub orchestra: Option<String>,
    /// Only set if every track has the same singer.
    pub singer: Option<String>,
    /// "1939 – 1943", or "1944" if every track is from the same year.
    pub years: Option<String>,
    /// The most common genre (Tango, Vals, Milonga).
    pub genre: Option<String>,
    /// Traditional, Nuevo or Alternative. Set on the tanda, not read from
    /// tags; [`DEFAULT_STYLE`] unless the DJ changes it.
    pub style: Option<String>,
}

/// A tanda's style when the DJ hasn't set one (the owner's call: style isn't
/// read from tags, where it's rarely set reliably).
pub const DEFAULT_STYLE: &str = "Traditional";

/// A text override: `None` keeps the value, `Some("")` blanks it, anything else replaces it.
fn override_text(value: Option<String>, override_: Option<&String>) -> Option<String> {
    match override_ {
        None => value,
        Some(text) if text.trim().is_empty() => None,
        Some(text) => Some(text.trim().to_owned()),
    }
}

/// The track as the DJ sees it in this milonga: tags with overrides applied.
pub fn apply_track_overrides(track: &Track, overrides: &TrackOverrides) -> Track {
    // `..track.clone()` copies the remaining fields (path, album, duration...),
    // like a copy constructor that changes a few fields.
    Track {
        // A blank title would make the track unidentifiable, so it falls back to the tag.
        title: overrides
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map_or_else(|| track.title.clone(), str::to_owned),
        orchestra: override_text(track.orchestra.clone(), overrides.orchestra.as_ref()),
        singer: override_text(track.singer.clone(), overrides.singer.as_ref()),
        year: match overrides.year {
            Some(year) => year.year(),
            None => track.year,
        },
        genre: override_text(track.genre.clone(), overrides.genre.as_ref()),
        ..track.clone()
    }
}

/// The overrides that change what the DJ sees: one the file now matches
/// (its tags written, then a change undone back to it) is no edit, so it
/// isn't marked (the owner's rule, 2026-12-16).
pub fn effective_overrides(track: &Track, overrides: &TrackOverrides) -> TrackOverrides {
    let shown = apply_track_overrides(track, overrides);
    TrackOverrides {
        title: overrides
            .title
            .clone()
            .filter(|_| shown.title != track.title),
        orchestra: (overrides.orchestra.clone()).filter(|_| shown.orchestra != track.orchestra),
        singer: overrides
            .singer
            .clone()
            .filter(|_| shown.singer != track.singer),
        year: overrides.year.filter(|_| shown.year != track.year),
        genre: overrides
            .genre
            .clone()
            .filter(|_| shown.genre != track.genre),
    }
}

/// Derives a tanda's header from its tracks (with track overrides already applied).
pub fn derive_tanda(tracks: &[Track]) -> TandaInfo {
    TandaInfo {
        orchestra: most_common(tracks.iter().map(|t| t.orchestra.as_deref())),
        singer: shared(tracks.iter().map(|t| t.singer.as_deref())),
        years: year_range(tracks.iter().filter_map(|t| t.year)),
        genre: most_common(tracks.iter().map(|t| t.genre.as_deref())),
        style: Some(DEFAULT_STYLE.to_owned()),
    }
}

/// The tanda header the DJ sees: derived values with the tanda's overrides on top.
pub fn apply_tanda_overrides(derived: TandaInfo, overrides: &TandaOverrides) -> TandaInfo {
    TandaInfo {
        orchestra: override_text(derived.orchestra, overrides.orchestra.as_ref()),
        singer: override_text(derived.singer, overrides.singer.as_ref()),
        years: override_text(derived.years, overrides.years.as_ref()),
        genre: override_text(derived.genre, overrides.genre.as_ref()),
        style: override_text(derived.style, overrides.style.as_ref()),
    }
}

/// How long some tracks take to play: their known lengths plus their gaps. `unknown` counts the tracks whose length isn't known (a
/// missing or unreadable file); `ms` then falls short of the real time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunningTime {
    pub ms: u32,
    pub unknown: u32,
}

impl RunningTime {
    fn known(ms: u32) -> Self {
        Self { ms, unknown: 0 }
    }

    const UNKNOWN: Self = Self { ms: 0, unknown: 1 };
}

/// Adding saturates: a sum too large for `u32` stops at its maximum (about
/// 49 days) instead of wrapping around like a Java `int` would.
impl Add for RunningTime {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            ms: self.ms.saturating_add(other.ms),
            unknown: self.unknown.saturating_add(other.unknown),
        }
    }
}

/// Lets an iterator of times `.sum()`, like a ready-made Java `Collector`.
impl Sum for RunningTime {
    fn sum<I: Iterator<Item = Self>>(times: I) -> Self {
        times.fold(Self::default(), Add::add)
    }
}

/// What a tanda's running time needs to know of one of its tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackTime {
    /// The track's length, if known.
    pub ms: Option<u32>,
    /// The file isn't there: playback skips it.
    pub missing: bool,
}

/// A tanda's running time: its tracks, plus the gap setting's time after
/// each track that plays (the last one too: every track gets the gap, the
/// owner's rule; a missing file is skipped, gap and all).
/// "Minimum gap" counts like "Fixed gap" of the same length (the owner's
/// call), ignoring the silence already in the files. A missing track still
/// counts as unknown: its length will count once the file is found.
pub fn tanda_time(tracks: impl IntoIterator<Item = TrackTime>, gap: TrackGap) -> RunningTime {
    let gap_ms = match gap {
        TrackGap::None => 0,
        TrackGap::Fixed { ms } | TrackGap::Minimum { ms } => ms,
    };
    let mut time = RunningTime::default();
    let mut playing: u32 = 0;
    for track in tracks {
        time = time
            + match track {
                TrackTime {
                    ms: Some(ms),
                    missing: false,
                } => RunningTime::known(ms),
                _ => RunningTime::UNKNOWN,
            };
        if !track.missing {
            playing = playing.saturating_add(1);
        }
    }
    time + RunningTime::known(gap_ms.saturating_mul(playing))
}

/// The silence after a cortina's fade, before the next tanda (playback's
/// `SILENCE_AFTER_FADE`; a test there keeps the two equal).
pub const SILENCE_AFTER_FADE_MS: u32 = 1000;

/// A cortina's running time in a milonga whose cortinas fade by themselves
/// at `fade_at_ms` (the owner's, 2026-12-27): up to the fade's end
/// (`fade_ms` later) and the second of silence after it; or its length, if
/// its music ends first (no silence then: the next tanda follows, as after
/// any cortina). A missing file's, or one of unknown length, is unknown
/// (as a tanda's missing track is: its time counts once it's found).
pub fn cortina_time(cortina: TrackTime, fade_at_ms: u32, fade_ms: u32) -> RunningTime {
    let faded = fade_at_ms.saturating_add(fade_ms);
    match cortina {
        TrackTime { missing: true, .. } | TrackTime { ms: None, .. } => RunningTime::UNKNOWN,
        TrackTime { ms: Some(ms), .. } if ms <= faded => RunningTime::known(ms),
        TrackTime { .. } => RunningTime::known(faded.saturating_add(SILENCE_AFTER_FADE_MS)),
    }
}

/// The milonga's running time: its tandas', back to back. Cortinas count
/// only when they fade by themselves (`cortina_time`, added by the caller):
/// otherwise their length depends on when the DJ fades them (the owner's
/// call).
/// It's the sum of the tandas' times, so it includes the gap after the last
/// tanda's last track, which never plays (nothing follows it): a few
/// seconds, kept so the total matches the headers.
pub fn milonga_time(tandas: impl IntoIterator<Item = RunningTime>) -> RunningTime {
    tandas.into_iter().sum()
}

/// Whether a tanda of `genre` (as the DJ sees it, overrides included) with
/// `tracks` tracks is incomplete, by the milonga's `sizes` ("Highlight
/// Incomplete", the owner's rule, 2026-12-27): its genre's number, the
/// genre compared as the derivation compares values; a genre not listed,
/// or none, fewer than 3 or more than 4. An empty tanda always is.
pub fn tanda_incomplete(genre: Option<&str>, tracks: usize, sizes: &[TandaSize]) -> bool {
    match genre.and_then(|genre| sizes.iter().find(|size| same_genre(&size.genre, genre))) {
        Some(size) => tracks != usize::from(size.tracks),
        None => !(3..=4).contains(&tracks),
    }
}

/// Tags differ in letter case ("tango" vs "Tango") more often than in content,
/// so values are compared ignoring case and surrounding spaces.
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The most frequent non-empty value. On a tie, the one that appears first in
/// the tanda wins. The first spelling seen is the one returned.
fn most_common<'a>(values: impl Iterator<Item = Option<&'a str>>) -> Option<String> {
    // (value as first seen, count) in order of first appearance.
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for value in values.flatten().map(str::trim).filter(|v| !v.is_empty()) {
        match counts.iter_mut().find(|(seen, _)| same(seen, value)) {
            Some((_, count)) => *count += 1,
            None => counts.push((value, 1)),
        }
    }
    // `max_by_key` returns the *last* maximum, so compare counts and prefer the
    // earlier entry by reversing the iteration.
    counts
        .iter()
        .rev()
        .max_by_key(|(_, count)| *count)
        .map(|(value, _)| (*value).to_owned())
}

/// The value if every track has the same non-empty one, otherwise `None`.
/// A tanda where one track has no singer has no shared singer.
fn shared<'a>(mut values: impl Iterator<Item = Option<&'a str>>) -> Option<String> {
    let first = values.next()??.trim();
    if first.is_empty() {
        return None;
    }
    values
        .all(|value| value.is_some_and(|v| same(v, first)))
        .then(|| first.to_owned())
}

/// "1939 – 1943" (with an en dash), or "1944" if all years are equal.
fn year_range(years: impl Iterator<Item = i32>) -> Option<String> {
    let (min, max) = years.fold(None, |range, year| match range {
        None => Some((year, year)),
        Some((min, max)) => Some((i32::min(min, year), i32::max(max, year))),
    })?;
    Some(if min == max {
        min.to_string()
    } else {
        format!("{min} – {max}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::YearOverride;

    #[test]
    fn a_cortina_fading_by_itself_lasts_to_its_fades_end_and_a_second_or_its_own_length() {
        let time = |ms, missing| cortina_time(TrackTime { ms, missing }, 40_000, 3000);
        assert_eq!(time(Some(180_000), false), RunningTime::known(44_000));
        // Its music ends first: as long as it is.
        assert_eq!(time(Some(30_000), false), RunningTime::known(30_000));
        assert_eq!(time(Some(42_000), false), RunningTime::known(42_000));
        assert_eq!(time(None, false), RunningTime::UNKNOWN);
        assert_eq!(
            time(Some(180_000), true),
            RunningTime::UNKNOWN,
            "as a missing track"
        );
    }

    #[test]
    fn a_tanda_is_incomplete_without_its_genres_number_or_else_3_or_4() {
        let sizes = [
            TandaSize {
                genre: "Tango".into(),
                tracks: 4,
            },
            TandaSize {
                genre: "Chacarera".into(),
                tracks: 1,
            },
        ];
        let incomplete = |genre, tracks| tanda_incomplete(genre, tracks, &sizes);
        assert!(!incomplete(Some("Tango"), 4));
        assert!(
            incomplete(Some(" tango "), 3),
            "the genre compared case aside"
        );
        assert!(!incomplete(Some("Chacarera"), 1));
        // A genre not listed, or none: 3 or 4.
        for (genre, tracks, wanted) in [
            (Some("Vals"), 2, true),
            (Some("Vals"), 3, false),
            (None, 4, false),
            (None, 5, true),
            (None, 0, true),
        ] {
            assert_eq!(incomplete(genre, tracks), wanted, "{genre:?} {tracks}");
        }
    }
    use crate::tracks::tags::TagSources;

    #[test]
    fn an_override_the_file_matches_is_no_edit() {
        let file = track("Di Sarli", Some("Rufino"), Some(1941));
        let overrides = TrackOverrides {
            title: Some("Title".into()),
            orchestra: Some("Di Sarli".into()),
            singer: Some("Podestá".into()),
            year: Some(YearOverride::Year(1941)),
            genre: Some("Vals".into()),
        };
        let effective = effective_overrides(&file, &overrides);
        assert_eq!(
            effective,
            TrackOverrides {
                singer: Some("Podestá".into()),
                genre: Some("Vals".into()),
                ..TrackOverrides::default()
            }
        );
        // Hiding a value the file doesn't have changes nothing either.
        let none = track("", None, None);
        let hide = TrackOverrides {
            singer: Some(String::new()),
            year: Some(YearOverride::Hidden),
            ..TrackOverrides::default()
        };
        assert_eq!(effective_overrides(&none, &hide), TrackOverrides::default());
        assert_eq!(effective_overrides(&file, &hide), hide);
    }

    fn track(orchestra: &str, singer: Option<&str>, year: Option<i32>) -> Track {
        Track {
            path: format!("/m/{orchestra}.mp3"),
            title: "Title".into(),
            orchestra: Some(orchestra.into()).filter(|o: &String| !o.is_empty()),
            singer: singer.map(Into::into),
            album: None,
            year,
            genre: Some("Tango".into()),
            duration_ms: Some(180_000),
            bitrate_kbps: None,
            bpm: None,
            tag_error: None,
            sources: TagSources::default(),
        }
    }

    // --- running times ---

    fn lasting(ms: Option<u32>) -> TrackTime {
        TrackTime { ms, missing: false }
    }

    const MISSING: TrackTime = TrackTime {
        ms: None,
        missing: true,
    };

    #[test]
    fn a_tanda_lasts_its_tracks_back_to_back_without_a_gap() {
        let tracks = [lasting(Some(180_000)), lasting(Some(150_500))];
        assert_eq!(
            tanda_time(tracks, TrackGap::None),
            RunningTime {
                ms: 330_500,
                unknown: 0
            }
        );
    }

    #[test]
    fn a_tanda_adds_a_gap_after_each_track() {
        let tracks = [lasting(Some(1_000)); 3];
        let fixed = tanda_time(tracks, TrackGap::Fixed { ms: 2_000 });
        assert_eq!(fixed.ms, 3_000 + 3 * 2_000);
        // The owner's call: a minimum gap counts as a fixed one.
        assert_eq!(tanda_time(tracks, TrackGap::Minimum { ms: 2_000 }), fixed);
    }

    #[test]
    fn a_tanda_of_one_track_has_its_gap_and_none_has_nothing() {
        let gap = TrackGap::Fixed { ms: 2_000 };
        assert_eq!(tanda_time([lasting(Some(1_000))], gap).ms, 3_000);
        assert_eq!(tanda_time([], gap), RunningTime::default());
    }

    #[test]
    fn a_track_of_unknown_length_is_counted_apart_but_keeps_its_gaps() {
        // An unreadable file may still play, so the gaps around it stay.
        let tracks = [lasting(Some(1_000)), lasting(None), lasting(None)];
        assert_eq!(
            tanda_time(tracks, TrackGap::Fixed { ms: 500 }),
            RunningTime {
                ms: 1_000 + 3 * 500,
                unknown: 2
            }
        );
    }

    #[test]
    fn a_missing_track_is_counted_apart_and_skipped_with_its_gap() {
        let tracks = [lasting(Some(1_000)), MISSING, lasting(Some(1_000))];
        assert_eq!(
            tanda_time(tracks, TrackGap::Fixed { ms: 500 }),
            RunningTime {
                ms: 2_000 + 2 * 500,
                unknown: 1
            }
        );
        // Even with a length known from before, a missing file doesn't play.
        let gone = TrackTime {
            ms: Some(9_000),
            missing: true,
        };
        assert_eq!(
            tanda_time([gone, gone], TrackGap::Fixed { ms: 500 }),
            RunningTime { ms: 0, unknown: 2 }
        );
    }

    #[test]
    fn the_milonga_lasts_its_tandas_back_to_back() {
        let tandas = [
            RunningTime {
                ms: 600_000,
                unknown: 0,
            },
            RunningTime {
                ms: 700_000,
                unknown: 1,
            },
        ];
        assert_eq!(
            milonga_time(tandas),
            RunningTime {
                ms: 1_300_000,
                unknown: 1
            }
        );
        assert_eq!(milonga_time([]), RunningTime::default());
    }

    #[test]
    fn a_huge_total_saturates_instead_of_overflowing() {
        let max = Some(u32::MAX);
        assert_eq!(
            tanda_time([lasting(max), lasting(Some(1))], TrackGap::None).ms,
            u32::MAX
        );
        let huge_gap = TrackGap::Fixed { ms: u32::MAX };
        assert_eq!(tanda_time([lasting(Some(1)); 3], huge_gap).ms, u32::MAX);
        let full = RunningTime {
            ms: u32::MAX,
            unknown: u32::MAX,
        };
        assert_eq!(milonga_time([full, full]), full);
    }

    const PUGLIESE: &str = "Osvaldo Pugliese";
    const DI_SARLI: &str = "Carlos Di Sarli";
    const MORAN: &str = "Alberto Morán";

    // --- singer ---

    #[test]
    fn a_singer_shared_by_every_track_is_shown() {
        let tracks = [
            track(PUGLIESE, Some(MORAN), None),
            track(PUGLIESE, Some(MORAN), None),
            track(PUGLIESE, Some("alberto morán "), None),
        ];
        assert_eq!(derive_tanda(&tracks).singer.as_deref(), Some(MORAN));
    }

    #[test]
    fn mixed_singers_are_hidden() {
        let tracks = [
            track(PUGLIESE, Some(MORAN), None),
            track(PUGLIESE, Some("Roberto Chanel"), None),
        ];
        assert_eq!(derive_tanda(&tracks).singer, None);
    }

    #[test]
    fn a_track_without_a_singer_hides_the_tanda_singer() {
        let tracks = [
            track(PUGLIESE, Some(MORAN), None),
            track(PUGLIESE, None, None),
        ];
        assert_eq!(derive_tanda(&tracks).singer, None);
        let instrumental = [track(PUGLIESE, None, None), track(PUGLIESE, None, None)];
        assert_eq!(derive_tanda(&instrumental).singer, None);
    }

    // --- years ---

    #[test]
    fn years_span_the_earliest_to_the_latest_track() {
        let tracks = [
            track(PUGLIESE, None, Some(1943)),
            track(PUGLIESE, None, Some(1939)),
            track(PUGLIESE, None, None),
            track(PUGLIESE, None, Some(1941)),
        ];
        assert_eq!(derive_tanda(&tracks).years.as_deref(), Some("1939 – 1943"));
    }

    #[test]
    fn a_single_year_is_shown_once() {
        let tracks = [
            track(PUGLIESE, None, Some(1944)),
            track(PUGLIESE, None, Some(1944)),
        ];
        assert_eq!(derive_tanda(&tracks).years.as_deref(), Some("1944"));
    }

    #[test]
    fn no_years_means_no_range() {
        assert_eq!(derive_tanda(&[track(PUGLIESE, None, None)]).years, None);
    }

    // --- most common: orchestra, genre ---

    #[test]
    fn the_most_common_orchestra_wins() {
        let tracks = [
            track(DI_SARLI, None, None),
            track(PUGLIESE, None, None),
            track(PUGLIESE, None, None),
        ];
        assert_eq!(derive_tanda(&tracks).orchestra.as_deref(), Some(PUGLIESE));
    }

    #[test]
    fn a_tie_goes_to_the_value_that_comes_first() {
        let tracks = [
            track(DI_SARLI, None, None),
            track(PUGLIESE, None, None),
            track(PUGLIESE, None, None),
            track(DI_SARLI, None, None),
        ];
        assert_eq!(derive_tanda(&tracks).orchestra.as_deref(), Some(DI_SARLI));
    }

    #[test]
    fn values_differing_only_in_case_count_together() {
        let mut tracks = [
            track(PUGLIESE, None, None),
            track(PUGLIESE, None, None),
            track(PUGLIESE, None, None),
        ];
        tracks[0].genre = Some("Vals".into());
        tracks[1].genre = Some("tango".into());
        tracks[2].genre = Some("Tango".into());
        assert_eq!(derive_tanda(&tracks).genre.as_deref(), Some("tango"));
    }

    #[test]
    fn missing_values_do_not_count() {
        let tracks = [
            track("", None, None),
            track("", None, None),
            track(PUGLIESE, None, None),
        ];
        assert_eq!(derive_tanda(&tracks).orchestra.as_deref(), Some(PUGLIESE));
    }

    #[test]
    fn an_empty_tanda_has_only_the_default_style() {
        assert_eq!(
            derive_tanda(&[]),
            TandaInfo {
                style: Some("Traditional".into()),
                ..TandaInfo::default()
            }
        );
    }

    // --- style ---

    #[test]
    fn style_is_traditional_unless_the_dj_sets_it_on_the_tanda() {
        let derived = derive_tanda(&[track(PUGLIESE, None, None)]);
        assert_eq!(derived.style.as_deref(), Some("Traditional"));
        let nuevo = TandaOverrides {
            style: Some("Nuevo".into()),
            ..TandaOverrides::default()
        };
        let none = TandaOverrides {
            style: Some(String::new()),
            ..TandaOverrides::default()
        };
        assert_eq!(
            apply_tanda_overrides(derived.clone(), &none).style,
            None,
            "an empty style means none"
        );
        assert_eq!(
            apply_tanda_overrides(derived, &nuevo).style.as_deref(),
            Some("Nuevo")
        );
    }

    // --- year overrides ---

    #[test]
    fn a_hidden_year_override_removes_the_year() {
        let tags = track(PUGLIESE, None, Some(1944));
        let hidden = TrackOverrides {
            year: Some(YearOverride::Hidden),
            ..TrackOverrides::default()
        };
        assert_eq!(apply_track_overrides(&tags, &hidden).year, None);
        assert_eq!(
            derive_tanda(&[apply_track_overrides(&tags, &hidden)]).years,
            None
        );
    }

    // --- overrides ---

    #[test]
    fn track_overrides_replace_tags() {
        let tags = track(PUGLIESE, None, Some(1944));
        let overrides = TrackOverrides {
            title: Some("La yumba".into()),
            singer: Some(MORAN.into()),
            year: Some(YearOverride::Year(1946)),
            ..TrackOverrides::default()
        };
        let effective = apply_track_overrides(&tags, &overrides);
        assert_eq!(effective.title, "La yumba");
        assert_eq!(effective.singer.as_deref(), Some(MORAN));
        assert_eq!(effective.year, Some(1946));
        assert_eq!(
            effective.orchestra.as_deref(),
            Some(PUGLIESE),
            "not overridden"
        );
        assert_eq!(effective.path, tags.path);
    }

    #[test]
    fn a_blank_track_override_hides_the_tag_but_never_the_title() {
        let tags = track(PUGLIESE, Some(MORAN), None);
        let overrides = TrackOverrides {
            title: Some("  ".into()),
            singer: Some(String::new()),
            ..TrackOverrides::default()
        };
        let effective = apply_track_overrides(&tags, &overrides);
        assert_eq!(effective.singer, None);
        assert_eq!(effective.title, "Title");
    }

    #[test]
    fn track_overrides_feed_the_tanda_derivation() {
        // The tags disagree on the singer, but the DJ fixed the odd one out.
        let tags = [
            track(PUGLIESE, Some(MORAN), None),
            track(PUGLIESE, Some("Moran"), None),
        ];
        let fix = TrackOverrides {
            singer: Some(MORAN.into()),
            ..TrackOverrides::default()
        };
        let effective = [
            apply_track_overrides(&tags[0], &TrackOverrides::default()),
            apply_track_overrides(&tags[1], &fix),
        ];
        assert_eq!(derive_tanda(&effective).singer.as_deref(), Some(MORAN));
    }

    #[test]
    fn tanda_overrides_win_over_derived_values() {
        let derived = derive_tanda(&[track(PUGLIESE, Some(MORAN), Some(1944))]);
        let overrides = TandaOverrides {
            orchestra: Some("Pugliese".into()),
            singer: Some(String::new()),
            years: Some("1940s".into()),
            ..TandaOverrides::default()
        };
        let info = apply_tanda_overrides(derived, &overrides);
        assert_eq!(info.orchestra.as_deref(), Some("Pugliese"));
        assert_eq!(
            info.singer, None,
            "an empty override hides the derived singer"
        );
        assert_eq!(info.years.as_deref(), Some("1940s"));
        assert_eq!(info.genre.as_deref(), Some("Tango"), "not overridden");
    }

    #[test]
    fn a_tanda_override_can_fill_a_value_that_cannot_be_derived() {
        let derived = derive_tanda(&[track(PUGLIESE, None, None)]);
        let overrides = TandaOverrides {
            singer: Some(MORAN.into()),
            ..TandaOverrides::default()
        };
        assert_eq!(
            apply_tanda_overrides(derived, &overrides).singer.as_deref(),
            Some(MORAN)
        );
    }
}
