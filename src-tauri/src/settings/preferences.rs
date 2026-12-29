//! The DJ's preferences, in the app's settings (`super`): how the app
//! behaves (the Settings window), and the sizes and orders the DJ set by
//! dragging (the side panel, the cortina list, the tanda columns). Each
//! field that can't be read takes its default, keeping the others, and
//! `tidy` keeps them all within the app's limits.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use super::or_default;
use crate::milonga::model::{
    DEFAULT_CORTINA_FADE_AT_MS, DEFAULT_FADE_MS, clamp_fade_at_ms, clamp_fade_ms,
};
use crate::milonga::sizes::{MilongaDefaults, TandaSize, tidy_sizes};

use super::genre_colors::{GenreColor, tidy_genre_colors};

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
    /// When a cortina fades by itself, in ms from its start, once the DJ
    /// turns that on in a milonga (5 s to 10 minutes; each milonga keeps
    /// its own). Changing it changes no milonga.
    pub default_cortina_fade_at_ms: u32,
    /// How many tracks each genre's tandas should have, for a new milonga
    /// (or one opened without any): copied into it, so changing it changes
    /// no milonga. None listed to start: every tanda 3 or 4. One that can't
    /// be read is none, keeping the other preferences.
    #[serde(deserialize_with = "or_default")]
    pub default_tanda_sizes: Vec<TandaSize>,
    /// Where the DJ keeps cortinas: a cortina slot's panel lists the audio
    /// files in it (and its subfolders) to pick from. `None`: not set.
    #[ts(optional = nullable)]
    pub cortina_folder: Option<String>,
    /// Where the equalizer's presets are kept, if the DJ chose a folder
    /// (`None`: `Documents/DJ Milongón/Equalizer`, made at the first look;
    /// a chosen one is never made).
    #[serde(deserialize_with = "or_default")]
    #[ts(optional = nullable)]
    pub preset_folder: Option<String>,
    /// Light or dark: the system's (the default), or always one of them.
    /// A value this version doesn't know (a later version's, a hand edit)
    /// is the default, without losing the other preferences.
    #[serde(deserialize_with = "or_default")]
    pub appearance: Appearance,
    /// The side panel's width in the main window, in CSS pixels. The page
    /// keeps it between its limits for the window's width; here it's only
    /// kept sensible (`tidy`). A value that can't be read is the default,
    /// without losing the other preferences.
    #[serde(deserialize_with = "width_or::<DEFAULT_SIDE_PANEL_WIDTH, _>")]
    pub side_panel_width: u32,
    /// The library panel's width, on the milonga's left, in CSS pixels:
    /// kept as the side panel's is. A value that can't be read is the
    /// default, without losing the other preferences.
    #[serde(deserialize_with = "width_or::<DEFAULT_LIBRARY_WIDTH, _>")]
    pub library_width: u32,
    /// The library panel is folded away, to give the milonga room.
    #[serde(deserialize_with = "or_default")]
    pub library_collapsed: bool,
    /// The side panel (the details) is folded away, as the library can be.
    #[serde(deserialize_with = "or_default")]
    pub side_panel_collapsed: bool,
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
    #[serde(deserialize_with = "columns_or_drop")]
    pub track_columns: Vec<TrackColumn>,
    /// The widths the DJ gave the track columns, in CSS pixels, the same in
    /// every tanda; a column without one has its usual width. Not the
    /// title's: it takes the room left (`tidy` drops it, and keeps the rest
    /// between 30 and 800).
    #[serde(deserialize_with = "widths_or_drop")]
    pub track_column_widths: BTreeMap<TrackColumn, u32>,
    /// The library's columns, in their order: those shown (the DJ hides
    /// and shows them), its own, the same for every milonga (owner's
    /// call, 2026-12-21). The title is always one (`tidy`).
    #[serde(deserialize_with = "columns_or_drop")]
    pub library_columns: Vec<TrackColumn>,
    /// The widths the DJ gave the library's columns, kept as the tandas'
    /// are (`tidy`).
    #[serde(deserialize_with = "widths_or_drop")]
    pub library_column_widths: BTreeMap<TrackColumn, u32>,
    /// How the library's tracks are sorted (`None`: by their files' paths).
    #[serde(deserialize_with = "or_default")]
    #[ts(optional = nullable)]
    pub library_sort: Option<LibrarySort>,
    /// The library's Tracks tab leaves out tracks whose files are missing
    /// (its "Hide missing" button).
    #[serde(deserialize_with = "or_default")]
    pub library_hide_missing: bool,
    /// The library's tracks colored by their genre (Settings' "Genre
    /// colors"): none to start, every track in the text's color. One that
    /// can't be read is none, keeping the other preferences.
    #[serde(deserialize_with = "or_default")]
    pub genre_colors: Vec<GenreColor>,
}

/// A list's sort: one column, either way (its header clicked: ascending,
/// descending, then the list's own order again). The cortina list's and
/// the library's (in Java terms, a generic `record Sort<C>(C by, boolean
/// descending)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Sort<C> {
    pub by: C,
    pub descending: bool,
}

/// The cortina list's sort.
pub type CortinaSort = Sort<CortinaColumn>;
/// The library's sort: not by 🎧, nor a column it doesn't show (`tidy`).
pub type LibrarySort = Sort<TrackColumn>;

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
    /// From the file's tags.
    Album,
    /// The audio's kbps, from the file.
    BitRate,
    /// Beats per minute, from the file's BPM tag (milestone 21).
    Bpm,
    /// The DJ's stars, 1 to 5 (the app's, by path).
    Rating,
    /// 📄: the DJ's comments (the app's, by path).
    Comments,
    /// Where the file is: read only.
    Path,
}

impl TrackColumn {
    /// Whether the column keeps a width of its own: not the title (it takes
    /// the room left, so the table fills the pane), nor 🎧 (its button's).
    pub fn has_own_width(self) -> bool {
        !matches!(self, Self::Title | Self::Preview)
    }

    /// Whether a list can be sorted by it: not 🎧, nor the comments.
    pub fn sortable(self) -> bool {
        !matches!(self, Self::Preview | Self::Comments)
    }

    /// Every column, in the usual order: the list to show them from, and
    /// where one shown goes among the others (the page's `showColumn`).
    pub const ALL: [TrackColumn; 13] = [
        TrackColumn::Title,
        TrackColumn::Orchestra,
        TrackColumn::Singer,
        TrackColumn::Album,
        TrackColumn::Year,
        TrackColumn::Genre,
        TrackColumn::Time,
        TrackColumn::BitRate,
        TrackColumn::Bpm,
        TrackColumn::Rating,
        TrackColumn::Comments,
        TrackColumn::Path,
        TrackColumn::Preview,
    ];

    /// The columns shown to start with, and after "Reset columns": those
    /// before the new ones (milestone 11), which start hidden.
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

/// `columns` with each one once, the first kept (in Java terms, `new
/// ArrayList<>(new LinkedHashSet<>(columns))`).
fn each_once(mut columns: Vec<TrackColumn>) -> Vec<TrackColumn> {
    let mut seen = std::collections::BTreeSet::new();
    columns.retain(|column| seen.insert(*column));
    columns
}

/// A table's columns shown (a tanda's, the library's): each once, the
/// title always (first, if it was left out); none at all (a hand edit) is
/// the usual ones. Others are hidden (the new columns, to start with).
fn shown_once(shown: Vec<TrackColumn>) -> Vec<TrackColumn> {
    if shown.is_empty() {
        return TrackColumn::DEFAULT_ORDER.to_vec();
    }
    let mut kept = each_once(shown);
    if !kept.contains(&TrackColumn::Title) {
        kept.insert(0, TrackColumn::Title);
    }
    kept
}

/// Widths kept for the columns that have their own, within the limits.
fn own_widths(widths: BTreeMap<TrackColumn, u32>) -> BTreeMap<TrackColumn, u32> {
    widths
        .into_iter()
        .filter(|(column, _)| column.has_own_width())
        .map(|(column, width)| (column, width.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)))
        .collect()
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
            default_cortina_fade_at_ms: DEFAULT_CORTINA_FADE_AT_MS,
            default_tanda_sizes: Vec::new(),
            cortina_folder: None,
            preset_folder: None,
            appearance: Appearance::System,
            side_panel_width: DEFAULT_SIDE_PANEL_WIDTH,
            library_width: DEFAULT_LIBRARY_WIDTH,
            library_collapsed: false,
            side_panel_collapsed: false,
            cortina_list_height: None,
            cortina_sort: None,
            track_columns: TrackColumn::DEFAULT_ORDER.to_vec(),
            track_column_widths: BTreeMap::new(),
            library_columns: TrackColumn::DEFAULT_ORDER.to_vec(),
            library_column_widths: BTreeMap::new(),
            library_sort: None,
            library_hide_missing: false,
            genre_colors: Vec::new(),
        }
    }
}

impl Preferences {
    /// What a new milonga starts with (and one opened without them gets).
    pub fn milonga_defaults(&self) -> MilongaDefaults {
        MilongaDefaults {
            fade_ms: self.default_fade_ms,
            tanda_sizes: self.default_tanda_sizes.clone(),
        }
    }

    /// These preferences with another cortina folder (the DJ chose one),
    /// clearing the list's sort if it's a new folder.
    pub fn with_cortina_folder(&self, folder: String) -> Self {
        Self {
            cortina_folder: Some(folder),
            ..self.clone()
        }
        .replacing(self)
    }

    /// These preferences with another equalizer preset folder (the DJ
    /// chose one).
    pub fn with_preset_folder(&self, folder: String) -> Self {
        Self {
            preset_folder: Some(folder),
            ..self.clone()
        }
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
    /// nearest one, a blank cortina or preset folder means none (the preset
    /// folder's default), and the track columns
    /// hold each column once.
    pub fn tidy(self) -> Self {
        let library_columns = shown_once(self.library_columns);
        Self {
            default_fade_ms: clamp_fade_ms(self.default_fade_ms),
            default_cortina_fade_at_ms: clamp_fade_at_ms(self.default_cortina_fade_at_ms),
            default_tanda_sizes: tidy_sizes(self.default_tanda_sizes),
            genre_colors: tidy_genre_colors(self.genre_colors),
            cortina_folder: self.cortina_folder.filter(|f| !f.trim().is_empty()),
            preset_folder: self.preset_folder.filter(|f| !f.trim().is_empty()),
            side_panel_width: self
                .side_panel_width
                .clamp(MIN_SIDE_PANEL_WIDTH, MAX_SIDE_PANEL_WIDTH),
            library_width: self
                .library_width
                .clamp(MIN_SIDE_PANEL_WIDTH, MAX_SIDE_PANEL_WIDTH),
            track_columns: shown_once(self.track_columns),
            track_column_widths: own_widths(self.track_column_widths),
            library_sort: self
                .library_sort
                .filter(|sort| sort.by.sortable() && library_columns.contains(&sort.by)),
            library_columns,
            library_column_widths: own_widths(self.library_column_widths),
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

/// A list of columns, entry by entry: one that can't be read (a column
/// this version doesn't know, a later version's) is dropped, keeping the
/// others and their order (`tidy` then fills in what's needed).
fn columns_or_drop<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<TrackColumn>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(entries) = value.as_array() else {
        return Ok(Vec::new());
    };
    Ok(entries
        .iter()
        .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
        .collect())
}

/// A width, or `D` (its default, not `u32`'s 0) if it can't be read.
fn width_or<'de, const D: u32, De: Deserializer<'de>>(deserializer: De) -> Result<u32, De::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or(D))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cortina_and_preset_folders_are_unset_by_default_and_blank_means_unset() {
        assert_eq!(Preferences::default().cortina_folder, None);
        assert_eq!(Preferences::default().preset_folder, None);
        let blank = Preferences {
            cortina_folder: Some("  ".into()),
            preset_folder: Some("".into()),
            ..Preferences::default()
        };
        let tidy = blank.tidy();
        assert_eq!((tidy.cortina_folder, tidy.preset_folder), (None, None));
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
    fn genre_colors_are_none_to_start_kept_tidy_and_unreadable_ones_none() {
        assert!(Preferences::default().genre_colors.is_empty());
        let read: Preferences = serde_json::from_str(
            r##"{"genreColors": [{"genre": " Vals ", "color": "#00AA00"}, {"genre": "vals", "color": "#ff0000"}]}"##,
        )
        .unwrap();
        assert_eq!(
            read.tidy().genre_colors,
            [GenreColor {
                genre: "Vals".into(),
                color: "#00aa00".into()
            }]
        );
        let damaged: Preferences =
            serde_json::from_str(r#"{"genreColors": "green", "defaultFadeMs": 5000}"#).unwrap();
        assert!(damaged.genre_colors.is_empty());
        assert_eq!(damaged.default_fade_ms, 5000);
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
        assert!(!older.side_panel_collapsed);
        assert!(!older.library_hide_missing, "missing tracks shown");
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
        let edited: Preferences = serde_json::from_str(
            r#"{"libraryWidth": "wide", "libraryCollapsed": 3, "libraryHideMissing": "yes"}"#,
        )
        .unwrap();
        assert_eq!(edited.library_width, 380);
        assert!(!edited.library_collapsed);
        assert!(!edited.library_hide_missing);
    }

    #[test]
    fn the_librarys_columns_are_its_own_the_title_always_shown() {
        use TrackColumn::*;
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 3000}"#).unwrap();
        assert_eq!(older.library_columns, TrackColumn::DEFAULT_ORDER);
        assert_eq!(older.library_sort, None);
        let tidy = |library_columns: Vec<TrackColumn>| {
            Preferences {
                library_columns,
                ..Preferences::default()
            }
            .tidy()
            .library_columns
        };
        // Some hidden, the order the DJ's: kept.
        assert_eq!(tidy(vec![Year, Title, Orchestra]), [Year, Title, Orchestra]);
        // Repeats dropped; the title put back first; none is the usual.
        assert_eq!(tidy(vec![Year, Year, Genre]), [Title, Year, Genre]);
        assert_eq!(tidy(vec![]), TrackColumn::DEFAULT_ORDER);
        let unreadable: Preferences = serde_json::from_str(r#"{"libraryColumns": 5}"#).unwrap();
        assert_eq!(
            unreadable.tidy().library_columns,
            TrackColumn::DEFAULT_ORDER
        );
        // One a later version added: dropped, the DJ's others kept.
        let later: Preferences = serde_json::from_str(
            r#"{"libraryColumns": ["year", "mood", "rating"], "trackColumns": ["time", "mood"]}"#,
        )
        .unwrap();
        let later = later.tidy();
        assert_eq!(later.library_columns, [Title, Year, Rating]);
        assert_eq!(later.track_columns, [Title, Time]);

        let sorted = Preferences {
            library_column_widths: BTreeMap::from([(Title, 300), (Year, 5), (Singer, 140)]),
            library_sort: Some(LibrarySort {
                by: Year,
                descending: true,
            }),
            ..Preferences::default()
        }
        .tidy();
        assert_eq!(
            sorted.library_column_widths,
            BTreeMap::from([(Singer, 140), (Year, 30)])
        );
        assert_eq!(sorted.library_sort.unwrap().by, Year);
        let by_preview = Preferences {
            library_sort: Some(LibrarySort {
                by: Preview,
                descending: false,
            }),
            ..Preferences::default()
        };
        assert_eq!(by_preview.tidy().library_sort, None);
        // Sorted by a column hidden since: no longer (no header to undo it).
        let hidden = Preferences {
            library_columns: vec![Title, Orchestra],
            library_sort: Some(LibrarySort {
                by: Year,
                descending: false,
            }),
            ..Preferences::default()
        };
        assert_eq!(hidden.tidy().library_sort, None);
        // The same shape as the cortina list's, in the file.
        let text = serde_json::to_string(&sorted.library_sort).unwrap();
        assert_eq!(text, r#"{"by":"year","descending":true}"#);
        assert_eq!(
            serde_json::from_str::<Option<LibrarySort>>(&text).unwrap(),
            sorted.library_sort
        );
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
    fn a_preset_folder_chosen_changes_nothing_else() {
        let before = Preferences {
            cortina_folder: Some("/Cortinas".into()),
            ..Preferences::default()
        };
        assert_eq!(
            before.with_preset_folder("/EQ".into()),
            Preferences {
                preset_folder: Some("/EQ".into()),
                ..before
            }
        );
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
            serde_json::from_str(r#"{"cortinaSort": {"by": "mood"}, "defaultFadeMs": 5000}"#)
                .unwrap();
        assert_eq!((edited.cortina_sort, edited.default_fade_ms), (None, 5000));
    }

    #[test]
    fn the_tandas_columns_are_those_shown_the_new_ones_hidden_to_start_with() {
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
        let moved = vec![Time, Title, Rating, Path, Year];
        assert_eq!(columns(moved.clone()), moved);
        // Repeats go; the title is always shown; none is the usual ones.
        assert_eq!(columns(vec![Time, Time, Genre]), [Title, Time, Genre]);
        assert_eq!(columns(vec![]), TrackColumn::DEFAULT_ORDER);
        // A file from before: the usual ones (the new columns hidden). An
        // unknown column: dropped, keeping the other preferences.
        let older: Preferences = serde_json::from_str(r#"{"defaultFadeMs": 5000}"#).unwrap();
        assert_eq!(older.track_columns, TrackColumn::DEFAULT_ORDER);
        let later: Preferences =
            serde_json::from_str(r#"{"trackColumns": ["mood"], "defaultFadeMs": 5000}"#).unwrap();
        let later = later.tidy();
        assert_eq!(
            (later.track_columns, later.default_fade_ms),
            (TrackColumn::DEFAULT_ORDER.to_vec(), 5000)
        );
        // The new columns: sortable but the comments; their own widths.
        assert!(Rating.sortable() && Path.sortable() && !Comments.sortable());
        assert!(BitRate.has_own_width() && !Preview.has_own_width());
        // Every column is in ALL (a match the compiler checks: a new column
        // not listed here fails to build).
        for column in TrackColumn::ALL {
            match column {
                Title | Orchestra | Singer | Album | Year | Genre | Time | BitRate | Bpm
                | Rating | Comments | Path | Preview => {}
            }
        }
        assert_eq!(TrackColumn::ALL.len(), 13);
        let all: std::collections::BTreeSet<_> = TrackColumn::ALL.into_iter().collect();
        assert_eq!(all.len(), 13, "each once");
        assert!(Bpm.sortable() && Bpm.has_own_width());
        assert!(
            !TrackColumn::DEFAULT_ORDER.contains(&Bpm),
            "offered, not shown"
        );
    }

    /// The page's lists (`src/shared/trackColumns.ts`) are written by hand:
    /// they must be Rust's, in the same order.
    #[test]
    fn the_pages_column_lists_are_rusts() {
        let page = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shared/trackColumns.ts"),
        )
        .unwrap();
        let list = |name: &str| -> Vec<String> {
            let start = page.find(&format!("export const {name}")).unwrap();
            let body = &page[start..];
            let body = &body[body.find("= [").unwrap() + 3..body.find("];").unwrap()];
            body.split(',')
                .map(|item| item.trim().trim_matches('"').to_owned())
                .filter(|item| !item.is_empty())
                .collect()
        };
        let names = |columns: &[TrackColumn]| -> Vec<String> {
            columns
                .iter()
                .map(|c| {
                    serde_json::to_value(c)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect()
        };
        assert_eq!(list("ALL_COLUMNS"), names(&TrackColumn::ALL));
        assert_eq!(list("DEFAULT_COLUMNS"), names(&TrackColumn::DEFAULT_ORDER));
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
            r#"{"trackColumnWidths": {"mood": 40, "year": "wide", "genre": -3, "singer": 120.6, "time": 70}, "defaultFadeMs": 5000}"#,
        )
        .unwrap();
        assert_eq!(
            (later.track_column_widths, later.default_fade_ms),
            (BTreeMap::from([(Singer, 121), (Time, 70)]), 5000)
        );
    }
}
