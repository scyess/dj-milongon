//! What the display window shows the dancers, worked out from the milonga and
//! what the main output is playing. Pure: the commands call it and send the
//! result to the display window as the `display` event.
//!
//! - During a tanda: its header, its tracks with the playing one marked (a
//!   track's orchestra only when it differs from the tanda's), and the
//!   previous and next tandas' headers.
//! - During a cortina: its title and artist, and the next tanda's header.
//! - Otherwise (stopped): nothing.
//!
//! Every header field shows only when the tanda has it. Empty tandas are
//! skipped when looking for the previous or next one, as playback skips them.
//!
//! How it looks (background image, font, colors) is a [`DisplayLook`], kept
//! in the app settings.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use crate::metadata::derive::TandaInfo;
use crate::playback::order::PlayPos;
use crate::playback::player::{PlayState, PlaybackView};
use crate::session::{MilongaView, TandaView};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DisplayView {
    /// Nothing is playing.
    Idle,
    #[serde(rename_all = "camelCase")]
    Tanda {
        info: TandaInfo,
        tracks: Vec<DisplayTrack>,
        /// The playing track's position in `tracks`.
        current: Option<u32>,
        // Boxed (a pointer, like any Java object field) to keep the enum small.
        previous: Option<Box<TandaInfo>>,
        next: Option<Box<TandaInfo>>,
    },
    #[serde(rename_all = "camelCase")]
    Cortina {
        title: String,
        artist: Option<String>,
        next: Option<Box<TandaInfo>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DisplayTrack {
    pub title: String,
    /// Only when it differs from the tanda's orchestra.
    pub orchestra: Option<String>,
}

/// The display for the item at `at` (`None`: nothing playing). A position
/// that's no longer in the milonga shows nothing.
pub fn display_view(milonga: &MilongaView, at: Option<PlayPos>) -> DisplayView {
    match at {
        None => DisplayView::Idle,
        Some(PlayPos::Track { tanda, index }) => {
            let t = tanda as usize;
            let Some(view) = milonga.tandas.get(t) else {
                return DisplayView::Idle;
            };
            DisplayView::Tanda {
                info: view.info.clone(),
                tracks: tracks(view),
                current: (index < count(view.tracks.len())).then_some(index),
                previous: header(milonga.tandas[..t].iter().rev()),
                next: header(milonga.tandas[t + 1..].iter()),
            }
        }
        Some(PlayPos::Cortina { slot }) => {
            let s = slot as usize;
            let Some(Some(cortina)) = milonga.cortinas.get(s) else {
                return DisplayView::Idle;
            };
            DisplayView::Cortina {
                title: cortina.track.title.clone(),
                // The cortina's artist, read from the tag mapped to orchestra.
                artist: cortina.track.orchestra.clone(),
                next: header(milonga.tandas.iter().skip(s + 1)),
            }
        }
    }
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn tracks(tanda: &TandaView) -> Vec<DisplayTrack> {
    let orchestra = tanda.info.orchestra.as_deref();
    tanda
        .tracks
        .iter()
        .map(|view| DisplayTrack {
            title: view.track.title.clone(),
            orchestra: view
                .track
                .orchestra
                .clone()
                .filter(|o| Some(o.as_str()) != orchestra),
        })
        .collect()
}

/// The header of the first tanda with tracks, in the order given.
fn header<'a>(mut tandas: impl Iterator<Item = &'a TandaView>) -> Option<Box<TandaInfo>> {
    tandas
        .find(|tanda| !tanda.tracks.is_empty())
        .map(|tanda| Box::new(tanda.info.clone()))
}

/// Keeps the display in step with playback. Between two items (a gap
/// between tracks, the second of silence after a fade) nothing is playing,
/// so the display stays where it was instead of going blank. It also holds
/// while a track that's no longer in the milonga plays on (it was removed,
/// or another milonga was opened): the index it played at may now be
/// another tanda's.
#[derive(Debug, Default)]
pub struct DisplayFeed {
    at: Option<PlayPos>,
    shown: Option<DisplayView>,
}

impl DisplayFeed {
    /// Where the display belongs for this playback state.
    fn position(&self, playback: &PlaybackView) -> Option<PlayPos> {
        if playback.state == PlayState::Stopped {
            return None;
        }
        match playback.current.as_ref().and_then(|current| current.at) {
            Some(at) => Some(at),
            None => self.at,
        }
    }

    /// Playback is between items, or plays a track the milonga no longer has.
    fn holding(playback: &PlaybackView) -> bool {
        playback.state != PlayState::Stopped
            && playback.current.as_ref().and_then(|c| c.at).is_none()
    }

    /// Whether `playback` moves the display to another item (cheap: lets
    /// callers skip building the milonga view on every position tick).
    pub fn moves(&self, playback: &PlaybackView) -> bool {
        self.shown.is_none() || self.position(playback) != self.at
    }

    /// Follows `playback` in `milonga`. Returns the new view if it changed.
    pub fn update(
        &mut self,
        milonga: &MilongaView,
        playback: &PlaybackView,
    ) -> Option<DisplayView> {
        if Self::holding(playback) && self.shown.is_some() {
            // Keep what's shown, even if the milonga changed: the next item
            // to start brings the right view.
            return None;
        }
        self.at = self.position(playback);
        let view = display_view(milonga, self.at);
        if self.shown.as_ref() == Some(&view) {
            return None;
        }
        self.shown = Some(view.clone());
        Some(view)
    }

    /// What the display shows now.
    pub fn shown(&self) -> DisplayView {
        self.shown.clone().unwrap_or(DisplayView::Idle)
    }
}

/// How the display looks, the same for every milonga. Missing fields (a
/// settings file from before they existed) take their defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DisplayLook {
    /// An image file shown behind everything (`None`: plain dark).
    pub background: Option<String>,
    /// A font family name; the UI falls back to the default for one it
    /// doesn't know.
    pub font: String,
    /// The text color, as `#rrggbb`. The UI derives the dimmer shades from it.
    pub main_color: String,
    /// The playing track and the labels, as `#rrggbb`.
    pub highlight_color: String,
}

impl Default for DisplayLook {
    fn default() -> Self {
        Self {
            background: None,
            font: "Lobster".to_owned(),
            main_color: "#f4f1ea".to_owned(),
            highlight_color: "#e8b65c".to_owned(),
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LookError {
    #[error("“{0}” is not a color (expected #rrggbb)")]
    Color(String),
    #[error("choose a font")]
    NoFont,
    #[error("“{0}” is not an image file")]
    Background(String),
}

/// The image types the display can show as its background (the file dialog
/// offers the same).
pub const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "heic"];

impl DisplayLook {
    /// Checks a look before it's used: colors are `#rrggbb` (they go
    /// straight into the display's styles), there is a font, and the
    /// background is an absolute path to an image (the display window is
    /// allowed to read that one file, so it mustn't be just any file).
    pub fn checked(self) -> Result<Self, LookError> {
        for color in [&self.main_color, &self.highlight_color] {
            let hex = color.strip_prefix('#').unwrap_or("");
            if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(LookError::Color(color.clone()));
            }
        }
        if self.font.trim().is_empty() {
            return Err(LookError::NoFont);
        }
        if let Some(path) = &self.background {
            let file = std::path::Path::new(path);
            let image = file
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()));
            if !file.is_absolute() || !image {
                return Err(LookError::Background(path.clone()));
            }
        }
        Ok(self)
    }
}

/// A monitor the display can go full screen on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Screen {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// The main window is on it.
    pub main: bool,
}

/// What the main window's Display control shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DisplaySetup {
    pub screens: Vec<Screen>,
    /// The screen to offer first; `None` means "In a window".
    pub choice: Option<String>,
    /// The display window is open.
    pub open: bool,
}

/// Names for the connected monitors, in order: their own names, "Screen N"
/// for any without one, and a number after names that two monitors share
/// (two identical projectors), so each name picks out one monitor.
pub fn screen_names(names: &[Option<String>]) -> Vec<String> {
    let names: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, name)| name.clone().unwrap_or_else(|| format!("Screen {}", i + 1)))
        .collect();
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            if names.iter().filter(|other| *other == name).count() == 1 {
                return name.clone();
            }
            let nth = names[..i].iter().filter(|other| *other == name).count() + 1;
            format!("{name} ({nth})")
        })
        .collect()
}

/// The screen to offer first: the remembered one if it's connected, else the
/// first one the main window isn't on, else none ("In a window").
pub fn screen_choice(screens: &[Screen], remembered: Option<&str>) -> Option<String> {
    remembered
        .and_then(|name| screens.iter().find(|s| s.name == name))
        .or_else(|| screens.iter().find(|s| !s.main))
        .map(|s| s.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{TandaOverrides, TrackGap, TrackOverrides};
    use crate::playback::player::NowPlaying;
    use crate::session::TrackView;
    use crate::tracks::Track;

    fn track(title: &str, orchestra: Option<&str>) -> TrackView {
        let track = Track {
            path: format!("/music/{title}.mp3"),
            title: title.to_owned(),
            orchestra: orchestra.map(str::to_owned),
            singer: None,
            album: None,
            year: None,
            genre: None,
            duration_ms: None,
            tag_error: None,
        };
        TrackView {
            track: track.clone(),
            tags: track,
            overrides: TrackOverrides::default(),
            missing: false,
        }
    }

    fn info(orchestra: &str) -> TandaInfo {
        TandaInfo {
            orchestra: Some(orchestra.to_owned()),
            style: Some("Traditional".to_owned()),
            ..TandaInfo::default()
        }
    }

    fn tanda(orchestra: &str, tracks: Vec<TrackView>) -> TandaView {
        TandaView {
            info: info(orchestra),
            derived: info(orchestra),
            overrides: TandaOverrides::default(),
            tracks,
        }
    }

    /// Di Sarli | Fly me to the moon | (empty tanda) | empty slot | Pugliese
    fn milonga() -> MilongaView {
        MilongaView {
            name: "Saturday".to_owned(),
            path: None,
            dirty: false,
            fade_ms: None,
            default_fade_ms: 3000,
            track_gap: TrackGap::None,
            tandas: vec![
                tanda(
                    "Carlos Di Sarli",
                    vec![
                        track("Bahía Blanca", Some("Carlos Di Sarli")),
                        track("Champagne tango", Some("Juan D'Arienzo")),
                        track("Untagged", None),
                    ],
                ),
                tanda("Nobody", vec![]),
                tanda("Osvaldo Pugliese", vec![track("Recuerdo", None)]),
            ],
            cortinas: vec![
                Some(track("Fly me to the moon", Some("Frank Sinatra"))),
                None,
            ],
        }
    }

    fn at_track(tanda: u32, index: u32) -> Option<PlayPos> {
        Some(PlayPos::Track { tanda, index })
    }

    #[test]
    fn a_tanda_shows_its_tracks_and_the_tandas_around_it() {
        let view = display_view(&milonga(), at_track(0, 1));
        let DisplayView::Tanda {
            info: shown,
            tracks,
            current,
            previous,
            next,
        } = view
        else {
            panic!("expected a tanda, got {view:?}");
        };
        assert_eq!(shown, info("Carlos Di Sarli"));
        assert_eq!(current, Some(1));
        let orchestras: Vec<_> = tracks.iter().map(|t| t.orchestra.as_deref()).collect();
        assert_eq!(
            orchestras,
            [None, Some("Juan D'Arienzo"), None],
            "only an orchestra that differs from the tanda's"
        );
        assert_eq!(previous, None);
        assert_eq!(
            next.as_deref(),
            Some(&info("Osvaldo Pugliese")),
            "the empty tanda is skipped"
        );

        let DisplayView::Tanda { previous, next, .. } = display_view(&milonga(), at_track(2, 0))
        else {
            panic!("expected a tanda");
        };
        assert_eq!(previous.as_deref(), Some(&info("Carlos Di Sarli")));
        assert_eq!(next, None);
    }

    #[test]
    fn a_cortina_shows_its_title_and_artist_and_the_next_tanda() {
        assert_eq!(
            display_view(&milonga(), Some(PlayPos::Cortina { slot: 0 })),
            DisplayView::Cortina {
                title: "Fly me to the moon".to_owned(),
                artist: Some("Frank Sinatra".to_owned()),
                next: Some(Box::new(info("Osvaldo Pugliese"))),
            }
        );
    }

    #[test]
    fn nothing_shows_when_stopped_or_for_a_position_that_is_gone() {
        let milonga = milonga();
        assert_eq!(display_view(&milonga, None), DisplayView::Idle);
        assert_eq!(display_view(&milonga, at_track(9, 0)), DisplayView::Idle);
        let slot = |slot| Some(PlayPos::Cortina { slot });
        assert_eq!(display_view(&milonga, slot(1)), DisplayView::Idle, "empty");
        assert_eq!(display_view(&milonga, slot(9)), DisplayView::Idle);
        let DisplayView::Tanda { current, .. } = display_view(&milonga, at_track(0, 9)) else {
            panic!("expected a tanda");
        };
        assert_eq!(current, None);
    }

    fn playback(state: PlayState, at: Option<PlayPos>, playing: bool) -> PlaybackView {
        PlaybackView {
            state,
            fading: false,
            fade_ms: 3000,
            current: playing.then(|| NowPlaying {
                at,
                path: String::new(),
                position_ms: 0,
                duration_ms: None,
            }),
            next: None,
            notice: None,
        }
    }

    #[test]
    fn the_feed_follows_playback_and_holds_between_items() {
        let milonga = milonga();
        let mut feed = DisplayFeed::default();
        assert_eq!(feed.shown(), DisplayView::Idle);

        let first = playback(PlayState::Playing, at_track(0, 0), true);
        assert!(feed.moves(&first));
        assert!(matches!(
            feed.update(&milonga, &first),
            Some(DisplayView::Tanda {
                current: Some(0),
                ..
            })
        ));
        assert!(!feed.moves(&first), "a position tick doesn't move it");
        assert_eq!(feed.update(&milonga, &first), None, "nothing new to send");

        let gap = playback(PlayState::Playing, None, false);
        assert!(!feed.moves(&gap), "the gap keeps the last track");
        let removed = playback(PlayState::Paused, None, true);
        assert!(
            !feed.moves(&removed),
            "so does a playing track removed from the milonga"
        );

        let mut changed = milonga.clone();
        changed.tandas.remove(0);
        let shown = feed.shown();
        assert_eq!(
            feed.update(&changed, &gap),
            None,
            "a milonga edit while holding doesn't show another tanda"
        );
        assert_eq!(feed.update(&changed, &removed), None);
        assert_eq!(feed.shown(), shown);

        let stopped = playback(PlayState::Stopped, at_track(0, 0), true);
        assert!(feed.moves(&stopped));
        assert_eq!(feed.update(&milonga, &stopped), Some(DisplayView::Idle));
        assert_eq!(feed.shown(), DisplayView::Idle);
    }

    fn screen(name: &str, main: bool) -> Screen {
        Screen {
            name: name.to_owned(),
            width: 1920,
            height: 1080,
            main,
        }
    }

    #[test]
    fn a_look_needs_real_colors_and_a_font() {
        let look = DisplayLook::default();
        assert_eq!(look.clone().checked(), Ok(look.clone()));
        let with = |main: &str, font: &str| DisplayLook {
            main_color: main.to_owned(),
            font: font.to_owned(),
            ..look.clone()
        };
        for bad in ["", "#fff", "f4f1ea", "#f4f1eg", "red;x"] {
            assert_eq!(
                with(bad, "Lobster").checked(),
                Err(LookError::Color(bad.to_owned()))
            );
        }
        assert_eq!(with("#000000", " ").checked(), Err(LookError::NoFont));

        let background = |path: &str| DisplayLook {
            background: Some(path.to_owned()),
            ..look.clone()
        };
        assert!(background("/Users/dj/Pictures/Salon.JPG").checked().is_ok());
        for bad in [
            "/Users/dj/.ssh/id_rsa",
            "Pictures/salon.jpg",
            "/Users/dj/jpg",
        ] {
            assert_eq!(
                background(bad).checked(),
                Err(LookError::Background(bad.to_owned()))
            );
        }
    }

    #[test]
    fn a_look_saved_before_a_field_existed_still_loads() {
        let look: DisplayLook = serde_json::from_str(r#"{"font": "Cinzel"}"#).unwrap();
        assert_eq!(look.font, "Cinzel");
        assert_eq!(look.main_color, DisplayLook::default().main_color);
    }

    #[test]
    fn every_screen_gets_a_name_of_its_own() {
        let names = [
            Some("TV".to_owned()),
            None,
            Some("Built-in".to_owned()),
            Some("TV".to_owned()),
        ];
        assert_eq!(
            screen_names(&names),
            ["TV (1)", "Screen 2", "Built-in", "TV (2)"]
        );
    }

    #[test]
    fn the_screen_offered_first() {
        let screens = [screen("Built-in", true), screen("Projector", false)];
        assert_eq!(
            screen_choice(&screens, Some("Built-in")).as_deref(),
            Some("Built-in"),
            "the remembered one"
        );
        assert_eq!(
            screen_choice(&screens, Some("Gone")).as_deref(),
            Some("Projector"),
            "else one the main window isn't on"
        );
        assert_eq!(screen_choice(&screens[..1], None), None, "else in a window");
    }
}
