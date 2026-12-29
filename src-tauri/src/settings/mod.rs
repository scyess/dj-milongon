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

use crate::playback::control::FULL_VOLUME;
use crate::playback::eq::EqLevels;
use crate::tracks::tags::TagMapping;

mod genre_colors;
mod preferences;
pub mod recent;
pub use genre_colors::GenreColor;
pub use preferences::{
    Appearance, CortinaColumn, CortinaSort, LibrarySort, Preferences, TrackColumn,
};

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

/// Each output's equalizer levels, remembered between launches (the
/// owner's, 2026-12-23: each equalizer starts off, its levels kept).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Equalizers {
    pub main: EqLevels,
    pub preview: EqLevels,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    #[serde(default, deserialize_with = "or_default")]
    pub equalizers: Equalizers,
    /// Which tags each track field is read from (and written back to).
    #[serde(default, deserialize_with = "or_default")]
    pub tag_mapping: TagMapping,
    /// The milongas opened (or saved to) most recently, newest first: the
    /// File menu's Open Recent (`recent`).
    #[serde(default, deserialize_with = "or_default")]
    pub recent_milongas: Vec<String>,
    /// The folder "Try to find missing files" last searched: where its
    /// folder dialog starts next time, if it's still there.
    #[serde(default)]
    pub repair_folder: Option<String>,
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
    use crate::milonga::sizes::TandaSize;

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
                default_cortina_fade_at_ms: 50_000,
                default_tanda_sizes: vec![TandaSize {
                    genre: "Tango".into(),
                    tracks: 4,
                }],
                cortina_folder: Some("/Music/Cortinas".into()),
                preset_folder: Some("/Music/Presets".into()),
                appearance: Appearance::Light,
                side_panel_width: 420,
                library_width: 500,
                library_collapsed: true,
                side_panel_collapsed: true,
                library_hide_missing: true,
                genre_colors: vec![GenreColor {
                    genre: "Vals".into(),
                    color: "#2e8b57".into(),
                }],
                library_columns: vec![TrackColumn::Title, TrackColumn::Year],
                library_column_widths: std::collections::BTreeMap::from([(TrackColumn::Year, 60)]),
                library_sort: Some(LibrarySort {
                    by: TrackColumn::Year,
                    descending: false,
                }),
                cortina_list_height: Some(500),
                cortina_sort: Some(CortinaSort {
                    by: CortinaColumn::Time,
                    descending: true,
                }),
                track_column_widths: std::collections::BTreeMap::from([(
                    TrackColumn::Orchestra,
                    240,
                )]),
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
            equalizers: Equalizers {
                main: EqLevels {
                    preamp: -2.5,
                    bands: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, -15.0],
                    balance: -20.0,
                    mono: true,
                },
                preview: EqLevels::FLAT,
            },
            tag_mapping: TagMapping {
                singer: vec![TagField::Comment, TagField::Custom("Cantor".into())],
                ..TagMapping::default()
            },
            recent_milongas: vec!["/m/Saturday.milonga".into()],
            repair_folder: Some("/Volumes/Tango".into()),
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
    fn when_a_cortina_fades_by_itself_defaults_to_40_seconds_kept_within_limits() {
        assert_eq!(Preferences::default().default_cortina_fade_at_ms, 40_000);
        let tidy = |ms| {
            Preferences {
                default_cortina_fade_at_ms: ms,
                ..Preferences::default()
            }
            .tidy()
            .default_cortina_fade_at_ms
        };
        assert_eq!(
            (tidy(0), tidy(45_000), tidy(u32::MAX)),
            (5_000, 45_000, 600_000)
        );
    }

    #[test]
    fn default_tanda_sizes_that_cant_be_read_are_none_keeping_the_other_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        fs::write(
            &path,
            r#"{"preferences": {"defaultFadeMs": 4500, "defaultTandaSizes": "Tango: 4"}}"#,
        )
        .unwrap();
        let preferences = Settings::load(&path).preferences;
        assert_eq!(preferences.default_fade_ms, 4500);
        assert!(preferences.default_tanda_sizes.is_empty());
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
