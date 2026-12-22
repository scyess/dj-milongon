//! The DJ's preferences, in the app's settings (`super`): how the app
//! behaves (the Settings window), and the sizes and orders the DJ set by
//! dragging (the side panel, the cortina list, the tanda columns). Each
//! field that can't be read takes its default, keeping the others, and
//! `tidy` keeps them all within the app's limits.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use super::or_default;
use crate::milonga::model::{DEFAULT_FADE_MS, clamp_fade_ms};

/// How the DJ likes the app to behave, set in the Settings window (and the
/// side panel's width and the cortina list's height, set by dragging).
///
/// A field missing from the file takes its value from
/// `Preferences::default()` (`#[serde(default)]` on the struct).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Preferences {
    /// Double-clicking a track plays the milonga from it, like its "Play
    /// from here" button. On unless the DJ turns it off.
    pub double_click_to_play: bool,
    /// The cortina fade time a new milonga (or one opened from a file
    /// without one) starts with, in ms: 500 to 30000. Changing it changes no
    /// milonga.
    pub default_fade_ms: u32,
    /// Where the DJ keeps cortinas: a cortina slot's panel lists the audio
    /// files in it (and its subfolders) to pick from. `None`: not set.
    #[ts(optional = nullable)]
    pub cortina_folder: Option<String>,
    /// Light or dark: the system's (the default), or always one of them.
    /// A value this version doesn't know (a later version's, a hand edit)
    /// is the default, without losing the other preferences.
    #[serde(deserialize_with = "or_default")]
    pub appearance: Appearance,
    /// The side panel's width in the main window, in CSS pixels. The page
    /// keeps it between its limits for the window's width; here it's only
    /// kept sensible (`tidy`). A value that can't be read is the default,
    /// without losing the other preferences.
    #[serde(deserialize_with = "width_or_default")]
    pub side_panel_width: u32,
    /// The library panel's width, on the milonga's left, in CSS pixels:
    /// kept as the side panel's is. A value that can't be read is the
    /// default, without losing the other preferences.
    #[serde(deserialize_with = "library_width_or_default")]
    pub library_width: u32,
    /// The library panel is folded away, to give the milonga room.
    #[serde(deserialize_with = "or_default")]
    pub library_collapsed: bool,
    /// The height of a cortina slot's list of the cortina folder's files,
    /// in CSS pixels, once the DJ has dragged it (`None`: the page's own,
    /// up to 40% of the window). Kept between 150 and 2000 (`tidy`).
    #[serde(deserialize_with = "or_default")]
    #[ts(optional = nullable)]
    pub cortina_list_height: Option<u32>,
    /// How that list is sorted (`None`: the folder's own order). Cleared
    /// when the cortina folder changes (owner's rule, 2026-12-15).
    #[serde(deserialize_with = "or_default")]
    #[ts(optional = nullable)]
    pub cortina_sort: Option<CortinaSort>,
    /// The order of the tandas' track columns, after the track number (which
    /// stays first), the same in every tanda and every milonga (owner's call,
    /// 2026-12-15: an app preference for now). Always each column once
    /// (`tidy`).
    #[serde(deserialize_with = "or_default")]
    pub track_columns: Vec<TrackColumn>,
    /// The widths the DJ gave the track columns, in CSS pixels, the same in
    /// every tanda; a column without one has its usual width. Not the
    /// title's: it takes the room left (`tidy` drops it, and keeps the rest
    /// between 30 and 800).
    #[serde(deserialize_with = "widths_or_drop")]
    pub track_column_widths: BTreeMap<TrackColumn, u32>,
}

/// The track columns' widths a settings file can ask for.
const MIN_COLUMN_WIDTH: u32 = 30;
const MAX_COLUMN_WIDTH: u32 = 800;

/// A tanda's track column the DJ can move (the track number can't).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TrackColumn {
    Title,
    Orchestra,
    Singer,
    Year,
    Genre,
    Time,
    /// The 🎧 button.
    Preview,
}

impl TrackColumn {
    /// Whether the column keeps a width of its own: not the title (it takes
    /// the room left, so the table fills the pane), nor 🎧 (its button's).
    pub fn has_own_width(self) -> bool {
        !matches!(self, Self::Title | Self::Preview)
    }

    /// Every column, in the usual order ("Reset columns").
    pub const DEFAULT_ORDER: [TrackColumn; 7] = [
        TrackColumn::Title,
        TrackColumn::Orchestra,
        TrackColumn::Singer,
        TrackColumn::Year,
        TrackColumn::Genre,
        TrackColumn::Time,
        TrackColumn::Preview,
    ];
}

/// `order` with each column once: repeats dropped, missing ones (a file
/// from before a column existed) added where the usual order has them,
/// after the column they follow there.
fn every_column_once(order: &[TrackColumn]) -> Vec<TrackColumn> {
    let mut kept: Vec<TrackColumn> = Vec::new();
    for column in order {
        if !kept.contains(column) {
            kept.push(*column);
        }
    }
    for (at, column) in TrackColumn::DEFAULT_ORDER.iter().enumerate() {
        if kept.contains(column) {
            continue;
        }
        let after = TrackColumn::DEFAULT_ORDER[..at]
            .iter()
            .rev()
            .find_map(|before| kept.iter().position(|k| k == before));
        kept.insert(after.map_or(0, |i| i + 1), *column);
    }
    kept
}

/// The cortina list's sort: one column, either way (the column headers,
/// clicked: ascending, descending, then the folder's own order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CortinaSort {
    pub by: CortinaColumn,
    pub descending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CortinaColumn {
    Title,
    Time,
}

/// The side panel's width to start with.
const DEFAULT_SIDE_PANEL_WIDTH: u32 = 300;
/// The library panel's width to start with.
const DEFAULT_LIBRARY_WIDTH: u32 = 380;
/// The widths a settings file can ask for (a hand edit); the page narrows
/// it to fit the window anyway.
const MIN_SIDE_PANEL_WIDTH: u32 = 200;
const MAX_SIDE_PANEL_WIDTH: u32 = 4000;
/// The cortina list's heights (owner's minimum, 2026-12-15).
const MIN_CORTINA_LIST_HEIGHT: u32 = 150;
const MAX_CORTINA_LIST_HEIGHT: u32 = 2000;

/// The app's appearance (the Settings window's choice): the main window's
/// colors, and the system's parts of the app (title bars, menus, dialogs:
/// app-wide on macOS, the main window's on Windows). The display window's
/// page keeps the milonga's look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Appearance {
    /// Follows the system's setting, as it changes.
    #[default]
    System,
    Light,
    Dark,
}

/// Written by hand: a derived `Default` would make every `bool` false.
impl Default for Preferences {
    fn default() -> Self {
        Self {
            double_click_to_play: true,
            default_fade_ms: DEFAULT_FADE_MS,
            cortina_folder: None,
            appearance: Appearance::System,
            side_panel_width: DEFAULT_SIDE_PANEL_WIDTH,
            library_width: DEFAULT_LIBRARY_WIDTH,
            library_collapsed: false,
            cortina_list_height: None,
            cortina_sort: None,
            track_columns: TrackColumn::DEFAULT_ORDER.to_vec(),
            track_column_widths: BTreeMap::new(),
        }
    }
}

impl Preferences {
    /// These preferences with another cortina folder (the DJ chose one),
    /// clearing the list's sort if it's a new folder.
    pub fn with_cortina_folder(&self, folder: String) -> Self {
        Self {
            cortina_folder: Some(folder),
            ..self.clone()
        }
        .replacing(self)
    }

    /// These preferences replacing `before`: a new cortina folder (another,
    /// or none) clears the cortina list's sort.
    pub fn replacing(mut self, before: &Preferences) -> Self {
        if self.cortina_folder != before.cortina_folder {
            self.cortina_sort = None;
        }
        self
    }

    /// Within the app's limits: a fade time, panel width or list height
    /// outside them (a hand-edited file, a bad call) is brought to the
    /// nearest one, a blank cortina folder means none, and the track columns
    /// hold each column once.
    pub fn tidy(self) -> Self {
        Self {
            default_fade_ms: clamp_fade_ms(self.default_fade_ms),
            cortina_folder: self.cortina_folder.filter(|f| !f.trim().is_empty()),
            side_panel_width: self
                .side_panel_width
                .clamp(MIN_SIDE_PANEL_WIDTH, MAX_SIDE_PANEL_WIDTH),
            library_width: self
                .library_width
                .clamp(MIN_SIDE_PANEL_WIDTH, MAX_SIDE_PANEL_WIDTH),
            track_columns: every_column_once(&self.track_columns),
            track_column_widths: self
                .track_column_widths
                .into_iter()
                .filter(|(column, _)| column.has_own_width())
                .map(|(column, width)| (column, width.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)))
                .collect(),
            cortina_list_height: self
                .cortina_list_height
                .map(|h| h.clamp(MIN_CORTINA_LIST_HEIGHT, MAX_CORTINA_LIST_HEIGHT)),
            ..self
        }
    }
}

/// The track columns' widths, entry by entry: one that can't be read (a
/// column this version doesn't know, a value that isn't a number) is
/// dropped, keeping the others. A fraction is rounded (`tidy` then keeps
/// them within the limits).
fn widths_or_drop<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<TrackColumn, u32>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(entries) = value.as_object() else {
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .iter()
        .filter_map(|(name, width)| {
            let column = serde_json::from_value(serde_json::Value::String(name.clone())).ok()?;
            let width = width.as_f64().filter(|w| w.is_finite() && *w >= 0.0)?;
            // Within u32 (a huge number saturates), before `tidy` clamps.
            Some((column, width.round() as u32))
        })
        .collect())
}

/// The side panel's width, or its default (not `u32`'s 0) if it can't be read.
fn width_or_default<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or(DEFAULT_SIDE_PANEL_WIDTH))
}

/// The library panel's width, or its default if it can't be read.
fn library_width_or_default<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or(DEFAULT_LIBRARY_WIDTH))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cortina_folder_is_unset_by_default_and_blank_means_unset() {
        assert_eq!(Preferences::default().cortina_folder, None);
        let blank = Preferences {
            cortina_folder: Some("  ".into()),
            ..Preferences::default()
        };
        assert_eq!(blank.tidy().cortina_folder, None);
    }

    #[test]
    fn the_appearance_follows_the_system_by_default_and_round_trips() {
        assert_eq!(Preferences::default().appearance, Appearance::System);
        // A file from before the choice existed.
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 3000}"#).unwrap();
        assert_eq!(older.appearance, Appearance::System);
        let dark = Preferences {
            appearance: Appearance::Dark,
            ..Preferences::default()
        };
        let text = serde_json::to_string(&dark).unwrap();
        assert!(text.contains(r#""appearance":"dark""#), "{text}");
        assert_eq!(serde_json::from_str::<Preferences>(&text).unwrap(), dark);
    }

    #[test]
    fn an_unknown_appearance_is_the_default_and_the_rest_is_kept() {
        let later: Preferences = serde_json::from_str(
            r#"{"appearance": "sepia", "defaultFadeMs": 5000, "doubleClickToPlay": false}"#,
        )
        .unwrap();
        assert_eq!(later.appearance, Appearance::System);
        assert_eq!(later.default_fade_ms, 5000);
        assert!(!later.double_click_to_play);
    }

    #[test]
    fn the_side_panel_is_300_wide_to_start_with_and_kept_sensible() {
        assert_eq!(Preferences::default().side_panel_width, 300);
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 3000}"#).unwrap();
        assert_eq!(older.side_panel_width, 300);
        let width = |side_panel_width| {
            Preferences {
                side_panel_width,
                ..Preferences::default()
            }
            .tidy()
            .side_panel_width
        };
        assert_eq!(width(450), 450);
        assert_eq!(width(10), 200);
        assert_eq!(width(90_000), 4000);
    }

    #[test]
    fn the_library_panel_is_380_wide_and_open_to_start_with_and_kept_sensible() {
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 3000}"#).unwrap();
        assert_eq!(older.library_width, 380);
        assert!(!older.library_collapsed);
        let width = |library_width| {
            Preferences {
                library_width,
                ..Preferences::default()
            }
            .tidy()
            .library_width
        };
        assert_eq!(width(450), 450);
        assert_eq!(width(10), 200);
        assert_eq!(width(90_000), 4000);
        let edited: Preferences =
            serde_json::from_str(r#"{"libraryWidth": "wide", "libraryCollapsed": 3}"#).unwrap();
        assert_eq!(edited.library_width, 380);
        assert!(!edited.library_collapsed);
    }

    #[test]
    fn the_cortina_list_has_the_pages_height_until_dragged_then_150_to_2000() {
        assert_eq!(Preferences::default().cortina_list_height, None);
        let height = |cortina_list_height| {
            Preferences {
                cortina_list_height,
                ..Preferences::default()
            }
            .tidy()
            .cortina_list_height
        };
        assert_eq!(height(None), None);
        assert_eq!(height(Some(450)), Some(450));
        assert_eq!(height(Some(100)), Some(150));
        assert_eq!(height(Some(9000)), Some(2000));
    }

    #[test]
    fn a_size_that_cant_be_read_is_the_default_and_the_rest_is_kept() {
        let edited: Preferences = serde_json::from_str(
            r#"{"sidePanelWidth": "wide", "cortinaListHeight": -5, "defaultFadeMs": 5000}"#,
        )
        .unwrap();
        assert_eq!(edited.side_panel_width, 300);
        assert_eq!(edited.cortina_list_height, None);
        assert_eq!(edited.default_fade_ms, 5000);
    }

    #[test]
    fn a_new_cortina_folder_clears_the_lists_sort() {
        let sorted = Preferences {
            cortina_folder: Some("/Cortinas".into()),
            cortina_sort: Some(CortinaSort {
                by: CortinaColumn::Title,
                descending: false,
            }),
            ..Preferences::default()
        };
        // Anything else changed: the sort stays.
        let faster = Preferences {
            default_fade_ms: 5000,
            ..sorted.clone()
        };
        assert_eq!(faster.replacing(&sorted).cortina_sort, sorted.cortina_sort);
        // Another folder, or none: it goes.
        for folder in [Some("/Other".to_owned()), None] {
            let moved = Preferences {
                cortina_folder: folder,
                ..sorted.clone()
            };
            assert_eq!(moved.replacing(&sorted).cortina_sort, None);
        }
        // Chosen in the folder dialog: the same folder keeps it, another not.
        assert_eq!(
            sorted.with_cortina_folder("/Cortinas".into()).cortina_sort,
            sorted.cortina_sort
        );
        let other = sorted.with_cortina_folder("/Other".into());
        assert_eq!(
            (other.cortina_folder.as_deref(), other.cortina_sort),
            (Some("/Other"), None)
        );
        // An unreadable sort in the file is none, keeping the rest.
        let edited: Preferences =
            serde_json::from_str(r#"{"cortinaSort": {"by": "bpm"}, "defaultFadeMs": 5000}"#)
                .unwrap();
        assert_eq!((edited.cortina_sort, edited.default_fade_ms), (None, 5000));
    }

    #[test]
    fn the_track_columns_are_in_the_usual_order_until_moved_and_always_each_once() {
        use TrackColumn::*;
        assert_eq!(
            Preferences::default().track_columns,
            [Title, Orchestra, Singer, Year, Genre, Time, Preview]
        );
        let columns = |track_columns: Vec<TrackColumn>| {
            Preferences {
                track_columns,
                ..Preferences::default()
            }
            .tidy()
            .track_columns
        };
        let moved = vec![Time, Title, Preview, Orchestra, Singer, Year, Genre];
        assert_eq!(columns(moved.clone()), moved);
        // Repeats go; missing ones come back after the column they follow.
        assert_eq!(
            columns(vec![Time, Title, Time, Genre]),
            [Time, Preview, Title, Orchestra, Singer, Year, Genre]
        );
        assert_eq!(columns(vec![]), TrackColumn::DEFAULT_ORDER);
        assert_eq!(
            columns(vec![Genre, Year]),
            [Title, Orchestra, Singer, Genre, Time, Preview, Year],
            "Title first: nothing before it in the usual order"
        );
        // A file from before: the usual order. An unknown column: the
        // usual order, keeping the other preferences.
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 5000}"#).unwrap();
        assert_eq!(older.track_columns, TrackColumn::DEFAULT_ORDER);
        let later: Preferences =
            serde_json::from_str(r#"{"trackColumns": ["bpm"], "defaultFadeMs": 5000}"#).unwrap();
        let later = later.tidy();
        assert_eq!(
            (later.track_columns, later.default_fade_ms),
            (TrackColumn::DEFAULT_ORDER.to_vec(), 5000)
        );
    }

    #[test]
    fn the_track_columns_have_their_usual_widths_until_resized_but_the_title_none() {
        use TrackColumn::*;
        assert!(Preferences::default().track_column_widths.is_empty());
        let widths = |set: &[(TrackColumn, u32)]| {
            Preferences {
                track_column_widths: set.iter().copied().collect(),
                ..Preferences::default()
            }
            .tidy()
            .track_column_widths
        };
        assert_eq!(
            widths(&[
                (Orchestra, 240),
                (Year, 5),
                (Genre, 5000),
                (Title, 400),
                (Preview, 90)
            ]),
            BTreeMap::from([(Orchestra, 240), (Year, 30), (Genre, 800)]),
            "kept within the limits; the title takes the room left, 🎧 its button's"
        );
        // As the page sends them, and a file with a column this version
        // doesn't know: the widths go, the rest is kept.
        let sent: Preferences =
            serde_json::from_str(r#"{"trackColumnWidths": {"singer": 120}}"#).unwrap();
        assert_eq!(sent.track_column_widths, BTreeMap::from([(Singer, 120)]));
        // One entry that can't be read: dropped, the others kept (a column
        // from a later version, text, a negative); a fraction rounded.
        let later: Preferences = serde_json::from_str(
            r#"{"trackColumnWidths": {"bpm": 40, "year": "wide", "genre": -3, "singer": 120.6, "time": 70}, "defaultFadeMs": 5000}"#,
        )
        .unwrap();
        assert_eq!(
            (later.track_column_widths, later.default_fade_ms),
            (BTreeMap::from([(Singer, 121), (Time, 70)]), 5000)
        );
    }
}
