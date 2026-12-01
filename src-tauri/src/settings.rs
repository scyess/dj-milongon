//! App settings that persist between launches, in `settings.json` in the
//! app's config folder. For now only the audio devices; milestone 7 adds the
//! rest (cortina folder, default fade time, tag mapping).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Output device ids (`None` = the system default).
    #[serde(default)]
    pub main_device: Option<String>,
    #[serde(default)]
    pub preview_device: Option<String>,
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
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default(), "unreadable");
    }
}
