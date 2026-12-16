//! App settings that persist between launches, in `settings.json` in the
//! app's config folder: the audio devices, the display monitor, and the
//! DJ's preferences and tag mapping (the Settings window).
//!
//! These belong to the app, whatever milonga is open; a milonga's own
//! settings are in its file.

use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::milonga::model::{DEFAULT_FADE_MS, clamp_fade_ms};
use crate::playback::control::FULL_VOLUME;
use crate::tracks::tags::TagMapping;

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
}

/// A tanda's track column the DJ can move (the track number can't).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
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
            cortina_list_height: None,
            cortina_sort: None,
            track_columns: TrackColumn::DEFAULT_ORDER.to_vec(),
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
            track_columns: every_column_once(&self.track_columns),
            cortina_list_height: self
                .cortina_list_height
                .map(|h| h.clamp(MIN_CORTINA_LIST_HEIGHT, MAX_CORTINA_LIST_HEIGHT)),
            ..self
        }
    }
}

/// Each output's volume, 0 to 100 (%), set with the sliders in the player
/// bar and remembered between launches. Full unless the DJ turns it down.
///
/// A field missing from the file takes its value from `Volumes::default()`
/// (`#[serde(default)]` on the struct).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Volumes {
    pub main: u8,
    pub preview: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            main: FULL_VOLUME,
            preview: FULL_VOLUME,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Output device ids (`None` = the system default).
    #[serde(default)]
    pub main_device: Option<String>,
    #[serde(default)]
    pub preview_device: Option<String>,
    /// The monitor the display window last went full screen on, by name
    /// (`None`: it was last opened in a window, or never).
    #[serde(default)]
    pub display_screen: Option<String>,
    #[serde(default, deserialize_with = "or_default")]
    pub preferences: Preferences,
    #[serde(default, deserialize_with = "or_default")]
    pub volumes: Volumes,
    /// Which tags each track field is read from (and written back to).
    #[serde(default, deserialize_with = "or_default")]
    pub tag_mapping: TagMapping,
}

/// A part of the settings that can't be read (hand-edited, or from a later
/// version, e.g. a tag kind this one doesn't know) takes its defaults,
/// rather than failing the whole file and losing every other setting.
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// The side panel's width, or its default (not `u32`'s 0) if it can't be read.
fn width_or_default<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or(DEFAULT_SIDE_PANEL_WIDTH))
}

impl Settings {
    /// Reads the settings, or the defaults if there are none yet or they
    /// can't be read. (Losing a device choice isn't worth stopping for.)
    pub fn load(path: &Path) -> Self {
        Self::read(path).0
    }

    /// As [`Settings::load`], and why the file couldn't be read, if it's
    /// there but couldn't be (for the problem log: the DJ's devices and
    /// preferences went back to the defaults).
    pub fn read(path: &Path) -> (Self, Option<String>) {
        let (settings, problem): (Self, _) = match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(settings) => (settings, None),
                Err(err) => (Self::default(), Some(err.to_string())),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(err) => (Self::default(), Some(err.to_string())),
        };
        let settings = Self {
            preferences: settings.preferences.tidy(),
            tag_mapping: settings.tag_mapping.tidy(),
            ..settings
        };
        (settings, problem)
    }

    /// Saves atomically: to a temporary file next to it, then renamed over
    /// it. If the app dies mid-save (a volume drag saves often), the old file
    /// is still whole, so no other setting is lost.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, text)?;
        fs::rename(&temp, path)
    }
}

/// The settings, and the file they're kept in (none in tests, or if the
/// app has no config folder: then they last until it quits).
#[derive(Debug, Default)]
pub struct SettingsStore {
    settings: Settings,
    path: Option<PathBuf>,
    /// Why the file couldn't be read when opened, if it couldn't.
    read_problem: Option<String>,
}

impl SettingsStore {
    /// Reads the settings at `path`, and keeps them there from now on.
    pub fn open(path: PathBuf) -> Self {
        let (settings, read_problem) = Settings::read(&path);
        Self {
            settings,
            path: Some(path),
            read_problem,
        }
    }

    /// Why the settings file couldn't be read when opened (its defaults are
    /// in use), if it couldn't.
    pub fn read_problem(&self) -> Option<&str> {
        self.read_problem.as_deref()
    }

    pub fn get(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings and saves them. If saving fails, the change
    /// still holds until the app quits.
    pub fn update(&mut self, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
        change(&mut self.settings);
        match &self.path {
            Some(path) => self.settings.save(path),
            None => Ok(()),
        }
    }
}

/// Where the settings live, given the app's config folder.
pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

/// The app's identifier until 1.0.1, which named its folders. Finder takes
/// a folder ending in `.app` for an application, so it couldn't be opened.
pub const EARLIER_IDENTIFIER: &str = "com.djmilongon.app";

/// Copies the settings from the folder the app used before its identifier
/// changed (a sibling of `config_dir` named [`EARLIER_IDENTIFIER`]), if
/// `config_dir` has none yet. True if it did. The earlier file is left as
/// it was.
pub fn adopt_earlier_settings(config_dir: &Path) -> std::io::Result<bool> {
    let current = settings_path(config_dir);
    let Some(parent) = config_dir.parent() else {
        return Ok(false);
    };
    let earlier = settings_path(&parent.join(EARLIER_IDENTIFIER));
    if current.exists() || !earlier.is_file() {
        return Ok(false);
    }
    // Copied whole or not at all, as `save` does: a half-copied file would
    // count as settings, and the copy would never be tried again.
    std::fs::create_dir_all(config_dir)?;
    let temp = current.with_extension("json.tmp");
    std::fs::copy(&earlier, &temp)?;
    std::fs::rename(&temp, &current)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    mod earlier_settings {
        use super::*;
        use std::fs;

        /// The two folders, side by side as the system has them: the
        /// earlier one, and the current one (`com.djmilongon`).
        fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
            let root = tempfile::tempdir().unwrap();
            let earlier = root.path().join(EARLIER_IDENTIFIER);
            let current = root.path().join("com.djmilongon");
            (root, earlier, current)
        }

        #[test]
        fn are_copied_to_the_new_folder_once() {
            let (_root, earlier, current) = folders();
            fs::create_dir_all(&earlier).unwrap();
            fs::write(earlier.join("settings.json"), r#"{"mainDevice":"usb"}"#).unwrap();

            assert!(adopt_earlier_settings(&current).unwrap());
            assert_eq!(
                fs::read_to_string(settings_path(&current)).unwrap(),
                r#"{"mainDevice":"usb"}"#
            );
            // The earlier file stays, as a backup.
            assert!(earlier.join("settings.json").exists());
            // Copied whole: no temporary file left beside it.
            assert!(!current.join("settings.json.tmp").exists());
            // Once there are settings in the new folder, they're the ones kept.
            fs::write(earlier.join("settings.json"), "{}").unwrap();
            assert!(!adopt_earlier_settings(&current).unwrap());
            assert_eq!(
                fs::read_to_string(settings_path(&current)).unwrap(),
                r#"{"mainDevice":"usb"}"#
            );
        }

        #[test]
        fn are_left_alone_when_there_were_none() {
            let (_root, _earlier, current) = folders();
            assert!(!adopt_earlier_settings(&current).unwrap());
            assert!(!current.exists());
        }
    }
    use crate::tracks::tags::TagField;

    #[test]
    fn round_trips_and_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(&dir.path().join("nested"));
        assert_eq!(Settings::load(&path), Settings::default(), "no file yet");

        let settings = Settings {
            main_device: Some("coreaudio:speakers".into()),
            preview_device: None,
            display_screen: Some("Projector".into()),
            preferences: Preferences {
                double_click_to_play: false,
                default_fade_ms: 5000,
                cortina_folder: Some("/Music/Cortinas".into()),
                appearance: Appearance::Light,
                side_panel_width: 420,
                cortina_list_height: Some(500),
                cortina_sort: Some(CortinaSort {
                    by: CortinaColumn::Time,
                    descending: true,
                }),
                track_columns: vec![
                    TrackColumn::Time,
                    TrackColumn::Title,
                    TrackColumn::Preview,
                    TrackColumn::Orchestra,
                    TrackColumn::Singer,
                    TrackColumn::Year,
                    TrackColumn::Genre,
                ],
            },
            volumes: Volumes {
                main: 80,
                preview: 35,
            },
            tag_mapping: TagMapping {
                singer: vec![TagField::Comment, TagField::Custom("Cantor".into())],
                ..TagMapping::default()
            },
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        fs::write(&path, r#"{"mainDevice": "x"}"#).unwrap();
        assert_eq!(
            Settings::load(&path).display_screen,
            None,
            "a file from before the display window still loads"
        );

        let old = Settings::load(&path);
        assert!(
            old.preferences.double_click_to_play,
            "a file from before the preferences has them on"
        );
        assert_eq!(old.volumes, Volumes::default(), "and the volumes full");
        assert_eq!(
            old.tag_mapping,
            TagMapping::default(),
            "and the default mapping"
        );
        fs::write(&path, r#"{"preferences": {}, "volumes": {"main": 40}}"#).unwrap();
        let partial = Settings::load(&path);
        assert!(partial.preferences.double_click_to_play);
        assert_eq!((partial.volumes.main, partial.volumes.preview), (40, 100));

        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default(), "unreadable");
    }

    #[test]
    fn an_unreadable_settings_file_says_why_the_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        // None yet: nothing to say.
        assert_eq!(Settings::read(&path), (Settings::default(), None));
        fs::write(&path, "not json").unwrap();
        let (settings, problem) = Settings::read(&path);
        assert_eq!(settings, Settings::default());
        assert!(
            problem.unwrap().starts_with("expected"),
            "serde_json's reason"
        );
        // A store opened on it keeps the reason, for the problem log.
        let store = SettingsStore::open(path.clone());
        assert!(store.read_problem().is_some());
        fs::write(&path, "{}").unwrap();
        assert_eq!(SettingsStore::open(path).read_problem(), None);
    }

    #[test]
    fn saving_leaves_no_temporary_file_and_replaces_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        let mut settings = Settings::default();
        settings.save(&path).unwrap();
        settings.volumes.main = 10;
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).volumes.main, 10);
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings.json"]);
    }

    #[test]
    fn the_default_fade_time_is_three_seconds_and_kept_within_limits() {
        assert_eq!(Preferences::default().default_fade_ms, 3000);
        let tidy = |ms| {
            Preferences {
                default_fade_ms: ms,
                ..Preferences::default()
            }
            .tidy()
            .default_fade_ms
        };
        assert_eq!((tidy(0), tidy(4500), tidy(90_000)), (500, 4500, 30_000));

        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        fs::write(&path, r#"{"preferences": {"defaultFadeMs": 99}}"#).unwrap();
        assert_eq!(Settings::load(&path).preferences.default_fade_ms, 500);
    }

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
    fn a_tag_mapping_loads_tidied_and_a_missing_field_takes_its_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        fs::write(
            &path,
            r#"{"tagMapping": {"singer": [
                {"kind": "custom", "name": " Cantor "},
                {"kind": "custom", "name": "CANTOR"},
                {"kind": "custom", "name": "  "},
                {"kind": "grouping"}
            ]}}"#,
        )
        .unwrap();
        let mapping = Settings::load(&path).tag_mapping;
        assert_eq!(
            mapping.singer,
            [TagField::Custom("Cantor".into()), TagField::Grouping]
        );
        assert_eq!(mapping.orchestra, TagMapping::default().orchestra);
    }

    #[test]
    fn a_part_that_cant_be_read_takes_its_defaults_and_the_rest_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        fs::write(
            &path,
            r#"{"mainDevice": "speakers",
                "volumes": {"main": 40},
                "preferences": {"defaultFadeMs": "slow"},
                "tagMapping": {"singer": [{"kind": "fromTheFuture"}]}}"#,
        )
        .unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.main_device.as_deref(), Some("speakers"));
        assert_eq!(settings.volumes.main, 40);
        assert_eq!(settings.preferences, Preferences::default());
        assert_eq!(settings.tag_mapping, TagMapping::default());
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
    fn double_click_to_play_is_on_by_default() {
        assert!(Preferences::default().double_click_to_play);
        assert!(Settings::default().preferences.double_click_to_play);
    }

    #[test]
    fn the_store_saves_every_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        let mut store = SettingsStore::open(path.clone());
        assert_eq!(store.get(), &Settings::default());
        store
            .update(|s| s.preview_device = Some("phones".into()))
            .unwrap();
        assert_eq!(
            SettingsStore::open(path).get().preview_device.as_deref(),
            Some("phones")
        );
    }

    #[test]
    fn a_store_without_a_file_keeps_changes_in_memory() {
        let mut store = SettingsStore::default();
        store.update(|s| s.main_device = Some("x".into())).unwrap();
        assert_eq!(store.get().main_device.as_deref(), Some("x"));
    }

    #[test]
    fn a_failed_save_is_reported_but_the_change_holds() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file should be: writing it fails.
        let path = settings_path(dir.path());
        fs::create_dir(&path).unwrap();
        let mut store = SettingsStore::open(path);
        assert!(store.update(|s| s.main_device = Some("x".into())).is_err());
        assert_eq!(store.get().main_device.as_deref(), Some("x"));
    }
}
