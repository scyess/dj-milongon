//! What the display window shows the dancers, worked out from the milonga and
//! what the main output is playing. Pure: the commands call it and send the
//! result to the display window as the `display` event.
//!
//! - During a tanda: its header, its tracks with the playing one marked (a
//!   track's orchestra only when it differs from the tanda's), and the
//!   previous and next tandas' headers.
//! - During a cortina: its title and artist, and the previous and next
//!   tandas' headers.
//! - Otherwise (stopped): nothing.
//!
//! Every header field shows only when the tanda has it. Empty tandas are
//! skipped when looking for the previous or next one, as playback skips them.
//!
//! How it looks (background, font, colors) is the milonga's
//! [`DisplayLook`]; [`DisplayFeed`] also tracks which look the display has.

use serde::Serialize;
use ts_rs::TS;

use crate::metadata::derive::TandaInfo;
use crate::milonga::look::DisplayLook;
use crate::milonga::model::Milonga;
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
        previous: Option<Box<TandaInfo>>,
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

/// The display's look at `at` (`None`: nothing playing): the tanda's or
/// cortina slot's own, if it uses its own, otherwise the milonga's (also for
/// a place the milonga no longer has).
pub fn look_at(milonga: &Milonga, at: Option<PlayPos>) -> &DisplayLook {
    let own = match at {
        Some(PlayPos::Track { tanda, .. }) => {
            milonga.tanda(tanda as usize).ok().map(|t| &t.display)
        }
        Some(PlayPos::Cortina { slot }) => {
            milonga.cortinas().nth(slot as usize).map(|s| &s.display)
        }
        None => None,
    };
    match own {
        Some(own) => own.effective(milonga.display()),
        None => milonga.display(),
    }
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
                // Slot `s` sits between tandas `s` and `s + 1`.
                previous: header(milonga.tandas.iter().take(s + 1).rev()),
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

/// Keeps the display in step with playback. Between two items (a track's
/// gap, the second of silence after a fade) nothing is playing,
/// so the display stays where it was instead of going blank. It also holds
/// while a track that's no longer in the milonga plays on (it was removed,
/// or another milonga was opened): the index it played at may now be
/// another tanda's.
#[derive(Debug, Default)]
pub struct DisplayFeed {
    at: Option<PlayPos>,
    shown: Option<DisplayView>,
    /// The look last sent to the display.
    look: Option<DisplayLook>,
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

    /// What the display needs after playback or the milonga changed: a new
    /// view, and a new look. The milonga's view is built (`milonga`) only
    /// when the display may move: while the same item plays (position
    /// ticks), unless the milonga itself changed, it isn't. The look
    /// (`look_at` the display's position) is looked at only when the
    /// display moves to another item or the milonga changed, and not while
    /// it holds between items: its position may then be out of date (the
    /// tandas moved, or the playing one was removed), so it keeps its look
    /// until the next item starts.
    pub fn follow(
        &mut self,
        milonga: impl FnOnce() -> MilongaView,
        look_at: impl FnOnce(Option<PlayPos>) -> DisplayLook,
        playback: &PlaybackView,
        milonga_changed: bool,
    ) -> (Option<DisplayView>, Option<DisplayLook>) {
        let before = self.at;
        let view = if milonga_changed || self.moves(playback) {
            self.update(&milonga(), playback)
        } else {
            None
        };
        // The look of what's shown: it changes with the item (a tanda or
        // cortina slot may have its own), and holds between items as the
        // view does.
        let held = Self::holding(playback) && self.look.is_some();
        let look = if !held && (milonga_changed || self.at != before || self.look.is_none()) {
            self.update_look(&look_at(self.at))
        } else {
            None
        };
        (view, look)
    }

    /// Where in the milonga the display is (`None`: nothing playing), for
    /// its look ([`look_at`]).
    pub fn at(&self) -> Option<PlayPos> {
        self.at
    }

    /// Whether a look has been worked out yet.
    pub fn has_look(&self) -> bool {
        self.look.is_some()
    }

    /// The look the display has (the default before any was sent).
    pub fn look(&self) -> DisplayLook {
        self.look.clone().unwrap_or_default()
    }

    /// Follows the look of what's shown ([`look_at`]). Returns it if the
    /// display doesn't have it yet. A look that fails its checks (a hand-edited file) is shown
    /// as the default.
    pub fn update_look(&mut self, look: &DisplayLook) -> Option<DisplayLook> {
        let look = match look.check() {
            Ok(()) => look.clone(),
            Err(_) => DisplayLook::default(),
        };
        if self.look.as_ref() == Some(&look) {
            return None;
        }
        self.look = Some(look.clone());
        Some(look)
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

/// The monitors' names as the system shows them (`monitor_names.rs` asks
/// it): for each monitor's key (on macOS its top-left corner in points, on
/// Windows its device), the name the system gives that key; `None` where
/// it gives none, or where monitors share a key (mirrored ones: the one name
/// would fit only one of them). Then the name Tauri gives is used.
pub fn names_by<K: PartialEq>(keys: &[K], named: &[(K, String)]) -> Vec<Option<String>> {
    keys.iter()
        .map(|key| {
            if keys.iter().filter(|other| *other == key).count() > 1 {
                return None;
            }
            named
                .iter()
                .find(|(other, _)| other == key)
                .map(|(_, name)| name.clone())
        })
        .collect()
}

/// A screen's top edge, measured down from the main screen's top (as Tauri
/// places monitors), from AppKit's frame, measured up from the main screen's
/// bottom: its bottom edge `y` and its `height`, in points.
pub fn top_down_y(main_height: f64, y: f64, height: f64) -> i64 {
    (main_height - y - height).round() as i64
}

/// Whether a Windows monitor is a laptop's own panel, by its output
/// technology (`DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY`): internal, embedded
/// DisplayPort or UDI, or LVDS. Its numbers are fixed in Windows' API.
pub fn windows_internal(technology: i32) -> bool {
    const INTERNAL: i32 = i32::MIN; // 0x8000_0000
    const LVDS: i32 = 6;
    const DISPLAYPORT_EMBEDDED: i32 = 11;
    const UDI_EMBEDDED: i32 = 13;
    [INTERNAL, LVDS, DISPLAYPORT_EMBEDDED, UDI_EMBEDDED].contains(&technology)
}

/// A Windows monitor's name as Windows shows it: its own name, or "Internal
/// Display" for a laptop's own panel (which has none, or a generic one);
/// `None` without either (then the name Tauri gives is used).
pub fn windows_name(friendly: &str, internal: bool) -> Option<String> {
    if internal {
        return Some("Internal Display".to_owned());
    }
    let friendly = friendly.trim();
    (!friendly.is_empty()).then(|| friendly.to_owned())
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
    use crate::metadata::derive::RunningTime;
    use crate::milonga::model::{
        ItemId, Milonga, OwnLook, Tanda, TandaOverrides, TrackGap, TrackOverrides, TrackRef,
    };
    use crate::playback::player::NowPlaying;
    use crate::session::TrackView;
    use crate::tracks::Track;
    use crate::tracks::tags::TagSources;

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
            bitrate_kbps: None,
            bpm: None,
            tag_error: None,
            sources: TagSources::default(),
        };
        TrackView {
            id: ItemId::default(),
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
            id: ItemId::default(),
            name: None,
            label: "Tanda".to_owned(),
            place_label: "Tanda".to_owned(),
            info: info(orchestra),
            derived: info(orchestra),
            overrides: TandaOverrides::default(),
            display: OwnLook::default(),
            removal_loses_cortina: false,
            library_link: None,
            tracks,
            time: RunningTime::default(),
            incomplete: false,
        }
    }

    /// Di Sarli | Fly me to the moon | (empty tanda) | empty slot | Pugliese
    fn milonga() -> MilongaView {
        MilongaView {
            name: "Saturday".to_owned(),
            path: None,
            dirty: false,
            fade_ms: 3000,
            cortina_fade_at_ms: None,
            tanda_sizes: Vec::new(),
            track_gap: TrackGap::None,
            display: DisplayLook::default(),
            time: RunningTime::default(),
            time_counts_cortinas: false,
            can_clear_empty_tandas: false,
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
            cortina_ids: vec![ItemId::default(), ItemId::default()],
            cortina_looks: vec![OwnLook::default(), OwnLook::default()],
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
    fn a_cortina_shows_its_title_and_artist_and_the_tandas_around_it() {
        assert_eq!(
            display_view(&milonga(), Some(PlayPos::Cortina { slot: 0 })),
            DisplayView::Cortina {
                title: "Fly me to the moon".to_owned(),
                artist: Some("Frank Sinatra".to_owned()),
                previous: Some(Box::new(info("Carlos Di Sarli"))),
                next: Some(Box::new(info("Osvaldo Pugliese"))),
            }
        );

        // In slot 1 the tanda just before is empty: the one before that shows.
        let mut milonga = milonga();
        milonga.cortinas[1] = milonga.cortinas[0].clone();
        let DisplayView::Cortina { previous, next, .. } =
            display_view(&milonga, Some(PlayPos::Cortina { slot: 1 }))
        else {
            panic!("expected a cortina");
        };
        assert_eq!(previous.as_deref(), Some(&info("Carlos Di Sarli")));
        assert_eq!(next.as_deref(), Some(&info("Osvaldo Pugliese")));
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
            fade: None,
            fade_ms: 3000,
            fade_at_ms: None,
            current: playing.then(|| NowPlaying {
                at,
                cortina: false,
                path: String::new(),
                position_ms: 0,
                duration_ms: None,
            }),
            next: None,
            notice: None,
            behind: false,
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

    #[test]
    fn following_builds_the_milonga_view_only_when_the_display_may_move() {
        let mut feed = DisplayFeed::default();
        let look = DisplayLook::default();
        let first = playback(PlayState::Playing, at_track(0, 0), true);
        let (view, sent_look) = feed.follow(milonga, |_| look.clone(), &first, true);
        assert!(matches!(view, Some(DisplayView::Tanda { .. })));
        assert_eq!(sent_look, Some(look.clone()));
        // A position tick: neither the milonga's view nor the look is built.
        let tick = feed.follow(
            || unreachable!("not built"),
            |_| unreachable!("not looked at"),
            &first,
            false,
        );
        assert_eq!(tick, (None, None));
        // The milonga changed (an edit): built, and the look checked again.
        let cinzel = DisplayLook {
            font: "Cinzel".into(),
            ..look.clone()
        };
        let (view, sent_look) = feed.follow(milonga, |_| cinzel.clone(), &first, true);
        assert_eq!(view, None, "the same tanda: nothing new to show");
        assert_eq!(sent_look, Some(cinzel));
    }

    #[test]
    fn the_display_takes_the_look_of_what_plays_and_holds_it_between_items() {
        let mut feed = DisplayFeed::default();
        let milonga_look = DisplayLook::default();
        let tanda_look = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        // The first tanda has its own look; everything else the milonga's.
        let look_at = |at: Option<PlayPos>| match at {
            Some(PlayPos::Track { tanda: 0, .. }) => tanda_look.clone(),
            _ => milonga_look.clone(),
        };
        let tanda = playback(PlayState::Playing, at_track(0, 0), true);
        let (_, sent) = feed.follow(milonga, look_at, &tanda, false);
        assert_eq!(sent, Some(tanda_look.clone()));
        // The next track of the same tanda: the same look, not sent again.
        let next = playback(PlayState::Playing, at_track(0, 1), true);
        assert_eq!(feed.follow(milonga, look_at, &next, false).1, None);
        // Between items (a gap): the tanda's look stays.
        let between = playback(PlayState::Playing, None, true);
        assert_eq!(feed.follow(milonga, look_at, &between, false).1, None);
        assert_eq!(feed.look(), tanda_look);
        // The cortina: the milonga's.
        let cortina = playback(PlayState::Playing, Some(PlayPos::Cortina { slot: 0 }), true);
        assert_eq!(
            feed.follow(milonga, look_at, &cortina, false).1,
            Some(milonga_look.clone())
        );
        // Stopped: the milonga's (asked for with no position).
        let stopped = playback(PlayState::Stopped, None, false);
        feed.follow(milonga, look_at, &tanda, false);
        let (_, sent) = feed.follow(
            milonga,
            |at| {
                assert_eq!(at, None);
                milonga_look.clone()
            },
            &stopped,
            false,
        );
        assert_eq!(sent, Some(milonga_look));
        assert_eq!(feed.at(), None);
    }

    #[test]
    fn the_look_holds_between_items_even_if_the_milonga_changes() {
        let mut feed = DisplayFeed::default();
        let tanda_look = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        let tanda = playback(PlayState::Playing, at_track(0, 0), true);
        feed.follow(milonga, |_| tanda_look.clone(), &tanda, false);
        // In the gap, the tandas are moved (or the playing one removed): the
        // position it had now names another tanda, with another look.
        let between = playback(PlayState::Playing, None, true);
        let (_, sent) = feed.follow(
            milonga,
            |_| unreachable!("not looked at while holding"),
            &between,
            true,
        );
        assert_eq!(sent, None);
        assert_eq!(feed.look(), tanda_look);
    }

    #[test]
    fn each_place_in_the_milonga_has_its_look() {
        let mut milonga = Milonga::default();
        for path in ["/a.mp3", "/b.mp3"] {
            milonga.push_tanda(Tanda::new(vec![TrackRef::new(path)]));
        }
        let cinzel = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        let red = DisplayLook {
            text_color: "#ff0000".into(),
            ..DisplayLook::default()
        };
        milonga.set_display(cinzel.clone());
        let tanda = milonga.tanda_look_mut(1).unwrap();
        tanda.use_milonga = false;
        tanda.look = Some(red.clone());
        // A slot with its own look, not used.
        milonga.cortina_look_mut(0).unwrap().look = Some(red.clone());

        assert_eq!(look_at(&milonga, None), &cinzel);
        assert_eq!(look_at(&milonga, at_track(0, 0)), &cinzel);
        assert_eq!(look_at(&milonga, at_track(1, 0)), &red);
        assert_eq!(
            look_at(&milonga, Some(PlayPos::Cortina { slot: 0 })),
            &cinzel
        );
        // A place the milonga no longer has (just removed): the milonga's.
        assert_eq!(look_at(&milonga, at_track(5, 0)), &cinzel);
        assert_eq!(
            look_at(&milonga, Some(PlayPos::Cortina { slot: 5 })),
            &cinzel
        );
    }

    #[test]
    fn the_feed_sends_a_look_only_when_it_changes() {
        let mut feed = DisplayFeed::default();
        let look = DisplayLook::default();
        assert_eq!(feed.update_look(&look), Some(look.clone()));
        assert_eq!(feed.update_look(&look), None);
        assert_eq!(feed.look(), look);

        let cinzel = DisplayLook {
            font: "Cinzel".into(),
            ..look.clone()
        };
        assert_eq!(feed.update_look(&cinzel), Some(cinzel.clone()));
        let broken = DisplayLook {
            text_color: "red".into(),
            ..cinzel
        };
        assert_eq!(
            feed.update_look(&broken),
            Some(look),
            "shown as the default"
        );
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
    fn the_systems_names_are_matched_to_monitors_by_what_identifies_them() {
        // macOS: monitors by their top-left corners, in points; the
        // system's screens likewise, in its own order.
        let monitors = [(0, 0), (1728, -200), (-1440, 0)];
        let screens = [
            ((-1440, 0), "DELL S2721QS".to_owned()),
            ((0, 0), "Built-in Retina Display".to_owned()),
            ((1728, -200), "LG Ultra HD".to_owned()),
        ];
        assert_eq!(
            names_by(&monitors, &screens),
            [
                Some("Built-in Retina Display".to_owned()),
                Some("LG Ultra HD".to_owned()),
                Some("DELL S2721QS".to_owned()),
            ]
        );
        // One the system doesn't list keeps no name (Tauri's is used).
        assert_eq!(names_by(&[(5000, 0)], &screens), [None]);
        // Windows: by device.
        let devices = [r"\\.\DISPLAY5".to_owned()];
        let named = [(r"\\.\DISPLAY5".to_owned(), "LG ULTRA HD".to_owned())];
        assert_eq!(names_by(&devices, &named), [Some("LG ULTRA HD".to_owned())]);
    }

    #[test]
    fn mirrored_monitors_keep_their_own_names() {
        // Two monitors at the same place (mirroring): the system lists one
        // screen for both, whose name would fit only one of them.
        let screens = [((0, 0), "Built-in Retina Display".to_owned())];
        assert_eq!(names_by(&[(0, 0), (0, 0)], &screens), [None, None]);
    }

    #[test]
    fn appkits_bottom_up_frames_become_top_down_positions() {
        // A 1117-point-high main screen; a 1080-high one above it, whose
        // bottom edge is 1117 up (AppKit's y): its top is 1080 above the
        // main screen's top.
        assert_eq!(top_down_y(1117.0, 1117.0, 1080.0), -1080);
        assert_eq!(top_down_y(1117.0, 0.0, 1117.0), 0, "the main screen");
        // One below it, its bottom 1440 down.
        assert_eq!(top_down_y(1117.0, -1440.0, 1440.0), 1117);
    }

    #[test]
    fn a_windows_monitor_is_named_as_windows_shows_it() {
        assert_eq!(
            windows_name("LG ULTRA HD", false).as_deref(),
            Some("LG ULTRA HD")
        );
        // A laptop's own panel: usually no name, or a generic one.
        assert_eq!(windows_name("", true).as_deref(), Some("Internal Display"));
        assert_eq!(
            windows_name("Generic PnP Monitor", true).as_deref(),
            Some("Internal Display")
        );
        assert_eq!(windows_name("", false), None, "Tauri's name, then");
    }

    #[test]
    fn a_laptops_own_panel_is_known_however_it_is_connected() {
        // Windows' output technologies: internal, embedded DisplayPort,
        // embedded UDI, LVDS.
        for internal in [i32::MIN, 11, 13, 6] {
            assert!(windows_internal(internal), "{internal}");
        }
        // HDMI (5), DisplayPort (10), DVI (4): external.
        for external in [5, 10, 4] {
            assert!(!windows_internal(external), "{external}");
        }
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
