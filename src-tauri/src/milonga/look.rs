//! How the display window looks for a milonga: its background (a color, and
//! an image fitted inside it), its font and its text colors. Saved in the
//! milonga file, so each event keeps its own look.
//!
//! In the file (only when it isn't the default look; `image` only if there is one):
//! ```yaml
//! display:
//!   image: /Pictures/salon.jpg
//!   imageFade: 40
//!   backgroundColor: '#000000'
//!   font: Cinzel
//!   textColor: '#ffffff'
//!   highlightColor: '#e8b65c'
//! ```

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;
use ts_rs::TS;

/// The image types the display can show (the file dialog offers the same).
pub const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "heic"];

/// Missing fields take their defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DisplayLook {
    /// An image file, fitted to the screen without cropping (`None`: none).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub image: Option<String>,
    /// How far the image fades into the background color, in percent
    /// (0: as it is, 100: gone), so it doesn't wash out the text.
    #[serde(deserialize_with = "any_fade")]
    pub image_fade: u8,
    /// The screen's color, around the image (or everywhere, without one),
    /// as `#rrggbb`.
    pub background_color: String,
    /// A font family name; the UI falls back to the default for one it
    /// doesn't know.
    pub font: String,
    /// The text, as `#rrggbb`. The UI derives quieter shades from it.
    pub text_color: String,
    /// The playing track and the labels, as `#rrggbb`.
    pub highlight_color: String,
}

impl Default for DisplayLook {
    fn default() -> Self {
        Self {
            image: None,
            image_fade: 0,
            background_color: "#0b0b0f".to_owned(),
            font: "Lobster".to_owned(),
            text_color: "#f4f1ea".to_owned(),
            highlight_color: "#e8b65c".to_owned(),
        }
    }
}

/// Reads a fade that isn't a whole number from 0 to 255 (`-5`, `40%`, `300`
/// in a hand-edited file) as 255, which [`DisplayLook::check`] refuses, so
/// the file loads with the default look instead of failing to load.
fn any_fade<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Fade {
        Percent(u8),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Fade::deserialize(deserializer)? {
        Fade::Percent(percent) => percent,
        Fade::Other(_) => u8::MAX,
    })
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LookError {
    #[error("“{0}” is not a color (expected #rrggbb)")]
    Color(String),
    #[error("choose a font")]
    NoFont,
    #[error("“{0}” is not an image file")]
    Image(String),
    #[error("the image “{0}” isn't there")]
    ImageNotFound(String),
    #[error("the image fade is a percentage, not {0}")]
    Fade(u8),
}

impl DisplayLook {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Checks a look before it's used: colors are `#rrggbb` (they go
    /// straight into the display's styles), there is a font, and the image
    /// is an absolute path to an image file (the display window is allowed
    /// to read that one file, so it mustn't be just any file).
    pub fn checked(self) -> Result<Self, LookError> {
        self.check().map(|()| self)
    }

    /// [`checked`](Self::checked), keeping the look.
    pub fn check(&self) -> Result<(), LookError> {
        for color in [
            &self.background_color,
            &self.text_color,
            &self.highlight_color,
        ] {
            let hex = color.strip_prefix('#').unwrap_or("");
            if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(LookError::Color(color.clone()));
            }
        }
        if self.font.trim().is_empty() {
            return Err(LookError::NoFont);
        }
        if self.image_fade > 100 {
            return Err(LookError::Fade(self.image_fade));
        }
        if let Some(path) = &self.image {
            let file = Path::new(path);
            let image = file
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()));
            if !file.is_absolute() || !image {
                return Err(LookError::Image(path.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_needs_real_colors_a_font_and_an_image_file() {
        let look = DisplayLook::default();
        assert!(look.is_default());
        assert_eq!(look.clone().checked(), Ok(look.clone()));

        for bad in ["", "#fff", "f4f1ea", "#f4f1eg", "red;x"] {
            for color in 0..3 {
                let mut with = look.clone();
                let field = match color {
                    0 => &mut with.background_color,
                    1 => &mut with.text_color,
                    _ => &mut with.highlight_color,
                };
                *field = bad.to_owned();
                assert_eq!(with.checked(), Err(LookError::Color(bad.to_owned())));
            }
        }

        let font = DisplayLook {
            font: " ".to_owned(),
            ..look.clone()
        };
        assert_eq!(font.checked(), Err(LookError::NoFont));

        let fade = |image_fade| DisplayLook {
            image_fade,
            ..look.clone()
        };
        assert!(fade(100).checked().is_ok());
        assert_eq!(fade(101).checked(), Err(LookError::Fade(101)));

        let image = |path: &str| DisplayLook {
            image: Some(path.to_owned()),
            ..look.clone()
        };
        // An absolute path on this system (Windows' have a drive letter).
        let salon = std::env::temp_dir().join("Salon.JPG");
        assert!(image(&salon.to_string_lossy()).checked().is_ok());
        for bad in [
            "/Users/dj/.ssh/id_rsa",
            "Pictures/salon.jpg",
            "/Users/dj/jpg",
        ] {
            assert_eq!(image(bad).checked(), Err(LookError::Image(bad.to_owned())));
        }
    }

    #[test]
    fn missing_fields_take_their_defaults() {
        let look: DisplayLook = serde_json::from_str(r#"{"font": "Cinzel"}"#).unwrap();
        assert_eq!(look.font, "Cinzel");
        assert_eq!(look.text_color, DisplayLook::default().text_color);
        assert_eq!(look.image, None);
    }
}
