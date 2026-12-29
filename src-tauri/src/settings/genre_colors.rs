//! The library's tracks colored by their genre (milestone 21, item 4; the
//! owner's, 2026-12-28): a color for each genre the DJ names in Settings,
//! "Vals", "Cortina"…, any other genre in the text's color. One color for
//! both themes: the page keeps it legible on each (a yellow stays a
//! yellow, darker on white).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::milonga::sizes::genre_key;

/// The library's tracks of `genre` drawn in `color`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GenreColor {
    pub genre: String,
    /// As the DJ chose it, `#rrggbb` (the color picker's).
    pub color: String,
}

/// How many genres the list holds, at most (a hand-edited file aside,
/// never near it).
const MAX_GENRES: usize = 100;

/// `colors` as kept: each genre trimmed, a blank one dropped, each genre
/// once (case aside, as the tanda sizes are; the first kept), each color
/// `#rrggbb` in lower case (another color, a hand edit, drops its genre).
pub fn tidy_genre_colors(colors: Vec<GenreColor>) -> Vec<GenreColor> {
    let mut kept = Vec::new();
    let mut seen = HashSet::new();
    for GenreColor { genre, color } in colors {
        if kept.len() == MAX_GENRES {
            break;
        }
        let genre = genre.trim();
        let Some(color) = hex_color(&color) else {
            continue;
        };
        if genre.is_empty() || !seen.insert(genre_key(genre)) {
            continue;
        }
        kept.push(GenreColor {
            genre: genre.to_owned(),
            color,
        });
    }
    kept
}

/// `color` as `#rrggbb` in lower case, if it is one.
fn hex_color(color: &str) -> Option<String> {
    let color = color.trim();
    let digits = color.strip_prefix('#')?;
    (digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| color.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(genre: &str, color: &str) -> GenreColor {
        GenreColor {
            genre: genre.to_owned(),
            color: color.to_owned(),
        }
    }

    #[test]
    fn keeps_each_genre_once_trimmed_with_its_color_in_lower_case() {
        let kept = tidy_genre_colors(vec![
            colored(" Vals ", "#00AA00"),
            colored("vals", "#ff0000"),
            colored("Cortina", " #ffd700 "),
        ]);
        assert_eq!(
            kept,
            [colored("Vals", "#00aa00"), colored("Cortina", "#ffd700")]
        );
    }

    #[test]
    fn drops_a_blank_genre_and_a_color_that_isnt_rrggbb() {
        let kept = tidy_genre_colors(vec![
            colored("  ", "#00aa00"),
            colored("Tango", "red"),
            colored("Milonga", "#fff"),
            colored("Vals", "#00aa0g"),
            colored("Cortina", "ffd700"),
            colored("Candombe", "#123456"),
        ]);
        assert_eq!(kept, [colored("Candombe", "#123456")]);
    }

    #[test]
    fn keeps_no_more_than_a_hundred() {
        let many = (0..150).map(|n| colored(&format!("Genre {n}"), "#000000"));
        assert_eq!(tidy_genre_colors(many.collect()).len(), MAX_GENRES);
    }
}
