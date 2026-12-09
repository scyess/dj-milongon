//! App settings that persist between launches, in `settings.json` in the
//! app's config folder: the audio devices, the display monitor, and the
//! DJ's preferences (the Settings window). Milestone 7 adds the rest
//! (cortina folder, default fade time, tag mapping).
//!
//! These belong to the app, whatever milonga is open; a milonga's own
//! settings are in its file.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How the DJ likes the app to behave, set in the Settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Preferences {
    /// Double-clicking a track plays the milonga from it, like its "Play
    /// from here" button. On unless the DJ turns it off.
    #[serde(default = "on")]
    pub double_click_to_play: bool,
}

/// Written by hand: a derived `Default` would make every `bool` false.
impl Default for Preferences {
    fn default() -> Self {
        Self {
            double_click_to_play: true,
        }
    }
}

fn on() -> bool {
    true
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
    #[serde(default)]
    pub preferences: Preferences,
}

impl Settings {
    /// Reads the settings, or the defaults if there are none yet or they
    /// can't be read. (Losing a device choice isn't worth stopping for.)
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(path, text)
    }
}

/// The settings, and the file they're kept in (none in tests, or if the
/// app has no config folder: then they last until it quits).
#[derive(Debug, Default)]
pub struct SettingsStore {
    settings: Settings,
    path: Option<PathBuf>,
}

impl SettingsStore {
    /// Reads the settings at `path`, and keeps them there from now on.
    pub fn open(path: PathBuf) -> Self {
        Self {
            settings: Settings::load(&path),
            path: Some(path),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
        fs::write(&path, r#"{"preferences": {}}"#).unwrap();
        assert!(Settings::load(&path).preferences.double_click_to_play);

        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default(), "unreadable");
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
