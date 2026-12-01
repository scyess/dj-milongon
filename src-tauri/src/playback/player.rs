//! The main output's controller: what's playing, what's next, and the
//! transport (play, pause, stop, fade cortina).
//!
//! It runs on ordinary threads (Tauri commands, and the thread that receives
//! deck events). It never touches samples: it opens files and sends them to
//! the deck, always keeping the deck's next item queued, so the switch from
//! one track to the next happens on the audio thread with no delay.
//!
//! After every change to the milonga, [`Player::refresh`] re-checks what
//! should come next and re-queues if needed, so edits made during playback
//! take effect.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use ts_rs::TS;

use super::deck::{DeckCommand, DeckEvent, Format, Queued, Token};
use super::loader::Loader;
use super::order::{Cursor, Entry, Gap, PlayPos, find, gap_between, play_order};
use super::silence::Edges;
use crate::milonga::model::Milonga;

/// The fade time when the milonga doesn't set one. (An app setting in
/// milestone 7.)
pub const DEFAULT_FADE_MS: u32 = 3000;

/// The silence after a manual fade, before the next tanda.
pub const SILENCE_AFTER_FADE: Duration = Duration::from_secs(1);

/// The deck this controller drives: where commands go, and its format.
pub struct DeckLink {
    pub commands: Sender<DeckCommand>,
    pub format: Format,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PlaybackError {
    #[error("no audio output is available")]
    NoOutput,
    #[error("there's nothing to play there")]
    NothingThere,
    #[error("can't play “{name}”: {reason}")]
    Load { name: String, reason: String },
    #[error("only a cortina can be faded")]
    NotACortina,
    #[error("pause the music before changing the main output")]
    Playing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
}

/// Everything the UI shows about the main output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaybackView {
    pub state: PlayState,
    /// A cortina is fading out (then 1 s of silence, then the next tanda).
    pub fading: bool,
    /// The fade time this milonga uses.
    pub fade_ms: u32,
    /// `None` during the silence between two tracks.
    pub current: Option<NowPlaying>,
    pub next: Option<NowPlaying>,
    /// Something the DJ should know, e.g. a track that was skipped.
    pub notice: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NowPlaying {
    /// Where it is in the milonga, or `None` if it's no longer there.
    pub at: Option<PlayPos>,
    pub path: String,
    pub position_ms: u32,
    pub duration_ms: Option<u32>,
}

/// Something sent to the deck.
#[derive(Debug, Clone)]
struct Item {
    token: Token,
    entry: Entry,
    duration_ms: Option<u32>,
    position_ms: u32,
    /// The silence before it (for a queued item).
    gap: Gap,
}

pub struct Player {
    loader: Box<dyn Loader>,
    deck: Option<DeckLink>,
    state: PlayState,
    current: Option<Item>,
    queued: Option<Item>,
    /// The item that was queued before `queued` replaced it. The deck may
    /// have started it just before the replacement arrived (it checks for
    /// commands every few milliseconds), so its "started" event still counts.
    superseded: Option<Item>,
    /// The playing item, or the last one during a gap: what "next" follows.
    cursor: Option<Cursor>,
    /// The entry the cursor points at, as it was when it started.
    last: Option<Entry>,
    fading: bool,
    /// The milonga was replaced (New, Open): finish the current item, then stop.
    detached: bool,
    next_token: Token,
    notice: Option<String>,
    /// Each file's silence, measured once (for "Minimum gap").
    silences: HashMap<String, Option<Edges>>,
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

impl Player {
    pub fn new(loader: Box<dyn Loader>) -> Self {
        Self {
            loader,
            deck: None,
            state: PlayState::Stopped,
            current: None,
            queued: None,
            superseded: None,
            cursor: None,
            last: None,
            fading: false,
            detached: false,
            next_token: 1,
            notice: None,
            silences: HashMap::new(),
        }
    }

    pub fn has_deck(&self) -> bool {
        self.deck.is_some()
    }

    /// Connects to a (new) deck. Only while stopped: the old deck's audio is
    /// lost with it.
    pub fn attach(&mut self, deck: DeckLink) {
        self.stop();
        self.deck = Some(deck);
    }

    pub fn state(&self) -> PlayState {
        self.state
    }

    fn send(&self, command: DeckCommand) {
        if let Some(deck) = &self.deck {
            // The deck is gone only if its output was closed; nothing to do.
            let _ = deck.commands.send(command);
        }
    }

    fn token(&mut self) -> Token {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    /// Starts playing at `at`, replacing whatever is playing.
    pub fn play_from(&mut self, milonga: &Milonga, at: PlayPos) -> Result<(), PlaybackError> {
        let format = self.deck.as_ref().ok_or(PlaybackError::NoOutput)?.format;
        let order = play_order(milonga);
        let index = find(&order, at).ok_or(PlaybackError::NothingThere)?;
        let entry = order[index].clone();
        let loaded =
            self.loader
                .load(&entry.path, format)
                .map_err(|reason| PlaybackError::Load {
                    name: file_name(&entry.path),
                    reason,
                })?;

        let token = self.token();
        self.send(DeckCommand::Play {
            token,
            audio: loaded.audio,
        });
        self.current = Some(Item {
            token,
            entry: entry.clone(),
            duration_ms: loaded.duration.map(millis),
            position_ms: 0,
            gap: Gap::None,
        });
        self.queued = None;
        self.superseded = None;
        self.cursor = Cursor::new(&order, index);
        self.last = Some(entry);
        self.state = PlayState::Playing;
        self.fading = false;
        self.detached = false;
        self.notice = None;
        self.queue_next(milonga);
        Ok(())
    }

    pub fn pause(&mut self) {
        if self.state == PlayState::Playing {
            self.send(DeckCommand::Pause);
            self.state = PlayState::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.state == PlayState::Paused {
            self.send(DeckCommand::Resume);
            self.state = PlayState::Playing;
        }
    }

    /// Moves to another deck (a different output device). Not while music
    /// plays: switching would cut it. While paused, the paused item is
    /// reloaded on the new deck at the same position, still paused.
    pub fn switch_deck(&mut self, milonga: &Milonga, deck: DeckLink) -> Result<(), PlaybackError> {
        if self.state == PlayState::Playing {
            return Err(PlaybackError::Playing);
        }
        let paused = match (&self.current, self.state) {
            (Some(item), PlayState::Paused) => Some(item.clone()),
            _ => None,
        };
        let Some(mut item) = paused else {
            // Stopped, or paused between two items: start fresh there.
            self.attach(deck);
            return Ok(());
        };

        let format = deck.format;
        self.deck = Some(deck);
        match self.loader.load(&item.entry.path, format) {
            Ok(loaded) => {
                item.token = self.token();
                self.send(DeckCommand::Play {
                    token: item.token,
                    audio: loaded.audio,
                });
                self.send(DeckCommand::Seek(Duration::from_millis(
                    item.position_ms.into(),
                )));
                self.send(DeckCommand::Pause);
                self.current = Some(item);
                self.queued = None;
                self.superseded = None;
                self.queue_next(milonga);
            }
            Err(reason) => {
                self.stop();
                self.notice = Some(format!(
                    "Couldn't continue “{}” on the new output: {reason}",
                    file_name(&item.entry.path)
                ));
            }
        }
        Ok(())
    }

    /// Moves within the playing item (not during the silence between items).
    pub fn seek(&mut self, ms: u32) {
        let Some(current) = &mut self.current else {
            return;
        };
        let ms = current.duration_ms.map_or(ms, |d| ms.min(d));
        current.position_ms = ms;
        self.send(DeckCommand::Seek(Duration::from_millis(ms.into())));
    }

    pub fn stop(&mut self) {
        self.send(DeckCommand::Stop);
        self.state = PlayState::Stopped;
        self.current = None;
        self.queued = None;
        self.superseded = None;
        self.cursor = None;
        self.last = None;
        self.fading = false;
        self.detached = false;
    }

    /// "Fade cortina": fades the playing cortina over the milonga's fade
    /// time, then 1 s of silence, then the next tanda.
    pub fn fade(&mut self, milonga: &Milonga) -> Result<(), PlaybackError> {
        let is_cortina = self.current.as_ref().is_some_and(|c| c.entry.is_cortina());
        if self.state != PlayState::Playing || !is_cortina {
            return Err(PlaybackError::NotACortina);
        }
        if !self.fading {
            self.send(DeckCommand::Fade {
                over: Duration::from_millis(fade_ms(milonga).into()),
                then_silence: SILENCE_AFTER_FADE,
            });
            self.fading = true;
        }
        Ok(())
    }

    /// The milonga changed: re-queue if what's next is different now.
    pub fn refresh(&mut self, milonga: &Milonga) {
        self.queue_next(milonga);
    }

    /// A different milonga was opened (or a new one started): let the
    /// current item finish, then stop.
    pub fn detach(&mut self) {
        if self.state == PlayState::Stopped {
            return;
        }
        self.detached = true;
        self.unqueue();
    }

    /// Handles an event from the deck. Returns whether the view changed.
    pub fn on_event(&mut self, milonga: &Milonga, event: DeckEvent) -> bool {
        match event {
            DeckEvent::Position { token, ms } => match &mut self.current {
                Some(current) if current.token == token => {
                    current.position_ms = u32::try_from(ms).unwrap_or(u32::MAX);
                    true
                }
                _ => false,
            },
            DeckEvent::Started { token } => {
                let next = match self.queued.take_if(|q| q.token == token) {
                    Some(next) => next,
                    None => match self.superseded.take_if(|q| q.token == token) {
                        Some(next) => next,
                        None => return false,
                    },
                };
                let order = play_order(milonga);
                self.cursor = Some(Cursor {
                    id: next.entry.id,
                    index: 0,
                });
                if let Some(cursor) = &mut self.cursor {
                    cursor.locate(&order);
                }
                self.last = Some(next.entry.clone());
                self.current = Some(next);
                self.queue_next(milonga);
                true
            }
            DeckEvent::Finished { token } => {
                if self.current.as_ref().is_none_or(|c| c.token != token) {
                    return false;
                }
                self.current = None;
                self.fading = false;
                if self.queued.is_none() {
                    // The end of the milonga (or of the last item before it
                    // was replaced).
                    self.stop();
                }
                true
            }
        }
    }

    /// Makes sure the deck has the right next item queued.
    fn queue_next(&mut self, milonga: &Milonga) {
        if self.state == PlayState::Stopped || self.detached {
            return;
        }
        let Some(format) = self.deck.as_ref().map(|d| d.format) else {
            return;
        };
        let (Some(cursor), Some(last)) = (&mut self.cursor, &self.last) else {
            return;
        };
        let order = play_order(milonga);
        let mut index = cursor.next_index(&order);
        // What the gap is measured from: the playing item, where it is now.
        let before = cursor
            .locate(&order)
            .map_or_else(|| last.clone(), |i| order[i].clone());

        while let Some(candidate) = order.get(index) {
            let gap = gap_between(&before, candidate, milonga.track_gap());
            if let Some(queued) = &self.queued
                && queued.entry.id == candidate.id
                && queued.entry.path == candidate.path
                && queued.gap == gap
            {
                return; // Already queued.
            }
            match self.loader.load(&candidate.path, format) {
                Ok(loaded) => {
                    let token = self.token();
                    // Measured before `send`, which borrows `self` for the call.
                    let silence = self.gap_duration(gap, &before, candidate);
                    self.send(DeckCommand::Queue(Some(Queued {
                        token,
                        audio: loaded.audio,
                        gap: silence,
                    })));
                    self.superseded = self.queued.take();
                    self.queued = Some(Item {
                        token,
                        entry: candidate.clone(),
                        duration_ms: loaded.duration.map(millis),
                        position_ms: 0,
                        gap,
                    });
                    return;
                }
                Err(reason) => {
                    self.notice = Some(format!(
                        "Skipped “{}”: {reason}",
                        file_name(&candidate.path)
                    ));
                    index += 1;
                }
            }
        }
        // Nothing playable after this: stop at the end.
        self.unqueue();
    }

    /// Tells the deck there's nothing next.
    fn unqueue(&mut self) {
        if let Some(old) = self.queued.take() {
            self.superseded = Some(old);
            self.send(DeckCommand::Queue(None));
        }
    }

    /// The silence to add between `before` and `after`. For a minimum gap,
    /// the silence already at the end of one and the start of the other
    /// counts toward it; nothing is ever trimmed.
    fn gap_duration(&mut self, gap: Gap, before: &Entry, after: &Entry) -> Duration {
        match gap {
            Gap::None => Duration::ZERO,
            Gap::Fixed(duration) => duration,
            Gap::AtLeast(minimum) => {
                let trailing = self
                    .silence(&before.path)
                    .map_or(Duration::ZERO, |e| e.trailing);
                let leading = self
                    .silence(&after.path)
                    .map_or(Duration::ZERO, |e| e.leading);
                minimum.saturating_sub(trailing + leading)
            }
        }
    }

    fn silence(&mut self, path: &str) -> Option<Edges> {
        if let Some(known) = self.silences.get(path) {
            return *known;
        }
        let measured = self.loader.silence(path);
        self.silences.insert(path.to_owned(), measured);
        measured
    }

    pub fn view(&self, milonga: &Milonga) -> PlaybackView {
        let order = play_order(milonga);
        let now_playing = |item: &Item| NowPlaying {
            at: order.iter().find(|e| e.id == item.entry.id).map(|e| e.at),
            path: item.entry.path.clone(),
            position_ms: item.position_ms,
            duration_ms: item.duration_ms,
        };
        PlaybackView {
            state: self.state,
            fading: self.fading,
            fade_ms: fade_ms(milonga),
            current: self.current.as_ref().map(now_playing),
            next: self.queued.as_ref().map(now_playing),
            notice: self.notice.clone(),
        }
    }
}

pub fn fade_ms(milonga: &Milonga) -> u32 {
    milonga.fade_ms().unwrap_or(DEFAULT_FADE_MS)
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;
    use std::sync::mpsc::{Receiver, channel};

    use rodio::buffer::SamplesBuffer;

    use super::*;
    use crate::milonga::model::{Tanda, TrackGap, TrackRef};
    use crate::playback::loader::Loaded;

    const FORMAT: Format = Format {
        channels: NonZero::new(1).unwrap(),
        rate: NonZero::new(1000).unwrap(),
    };

    /// "Opens" any path, except those containing "missing". Every file has
    /// 0.3 s of silence at the start and 0.5 s at the end.
    struct FakeLoader;

    impl Loader for FakeLoader {
        fn silence(&self, _: &str) -> Option<Edges> {
            Some(Edges {
                leading: Duration::from_millis(300),
                trailing: Duration::from_millis(500),
            })
        }

        fn load(&self, path: &str, _: Format) -> Result<Loaded, String> {
            if path.contains("missing") {
                return Err("the file is missing".into());
            }
            Ok(Loaded {
                audio: Box::new(SamplesBuffer::new(
                    FORMAT.channels,
                    FORMAT.rate,
                    vec![0.5; 10],
                )),
                duration: Some(Duration::from_millis(180_000)),
            })
        }
    }

    /// A player on a fake deck, and the deck's end of the command channel.
    fn player() -> (Player, Receiver<DeckCommand>) {
        let (commands, deck) = channel();
        let mut player = Player::new(Box::new(FakeLoader));
        player.attach(DeckLink {
            commands,
            format: FORMAT,
        });
        deck.try_iter().for_each(drop);
        (player, deck)
    }

    fn milonga(tandas: &[&[&str]], cortinas: &[&str]) -> Milonga {
        let mut milonga = Milonga::default();
        for tracks in tandas {
            milonga.push_tanda(Tanda::new(
                tracks.iter().map(|p| TrackRef::new(*p)).collect(),
            ));
        }
        for (slot, path) in cortinas.iter().enumerate() {
            milonga.set_cortina(slot, Some((*path).to_owned()).filter(|p| !p.is_empty()));
        }
        milonga
    }

    /// The commands sent to the deck, in short form.
    fn sent(deck: &Receiver<DeckCommand>) -> Vec<String> {
        deck.try_iter()
            .map(|command| match command {
                DeckCommand::Play { token, .. } => format!("play {token}"),
                DeckCommand::Queue(Some(q)) => {
                    format!("queue {} gap {}", q.token, q.gap.as_millis())
                }
                DeckCommand::Queue(None) => "queue none".into(),
                DeckCommand::Pause => "pause".into(),
                DeckCommand::Resume => "resume".into(),
                DeckCommand::Stop => "stop".into(),
                DeckCommand::Seek(to) => format!("seek {}", to.as_millis()),
                DeckCommand::Fade { over, then_silence } => {
                    format!(
                        "fade {} then {}",
                        over.as_millis(),
                        then_silence.as_millis()
                    )
                }
            })
            .collect()
    }

    fn track(tanda: u32, index: u32) -> PlayPos {
        PlayPos::Track { tanda, index }
    }

    fn next_path(player: &Player, m: &Milonga) -> Option<String> {
        player.view(m).next.map(|n| n.path)
    }

    #[test]
    fn plays_from_a_track_and_queues_the_next_one() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 0"]);

        let view = player.view(&m);
        assert_eq!(view.state, PlayState::Playing);
        assert_eq!(view.current.unwrap().at, Some(track(0, 0)));
        assert_eq!(view.next.unwrap().at, Some(track(0, 1)));
    }

    #[test]
    fn moves_on_when_the_deck_starts_the_queued_item() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1", "a2"], &["b1"]], &["cortina"]);
        player.play_from(&m, track(0, 1)).unwrap();
        sent(&deck);

        assert!(player.on_event(&m, DeckEvent::Finished { token: 1 }));
        assert!(player.view(&m).current.is_none(), "between items");
        assert!(player.on_event(&m, DeckEvent::Started { token: 2 }));
        let view = player.view(&m);
        assert_eq!(view.current.unwrap().path, "cortina");
        assert_eq!(view.next.unwrap().path, "b1");
        assert_eq!(sent(&deck), ["queue 3 gap 0"]);
    }

    #[test]
    fn tracks_of_a_tanda_get_the_milongas_gap_but_cortinas_do_not() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2"], &["b1"]], &["cortina"]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 2000"]);

        player.on_event(&m, DeckEvent::Started { token: 2 });
        assert_eq!(sent(&deck), ["queue 3 gap 0"], "a2 → cortina");
    }

    #[test]
    fn a_minimum_gap_adds_only_the_silence_the_files_lack() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        // a1 ends with 0.5 s of silence and a2 starts with 0.3 s: 0.8 s already.
        m.set_track_gap(TrackGap::Minimum { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 1200"]);

        m.set_track_gap(TrackGap::Minimum { ms: 500 });
        player.refresh(&m);
        assert_eq!(sent(&deck), ["queue 3 gap 0"], "the files have enough");
    }

    #[test]
    fn changing_the_gap_re_queues_the_next_track() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        sent(&deck);
        m.set_track_gap(TrackGap::Fixed { ms: 1500 });
        player.refresh(&m);
        assert_eq!(sent(&deck), ["queue 3 gap 1500"]);
    }

    #[test]
    fn edits_during_playback_change_what_comes_next() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        sent(&deck);

        // The DJ drags a3 to just after the playing track.
        m.move_track((0, 2), (0, 1)).unwrap();
        player.refresh(&m);
        assert_eq!(next_path(&player, &m).as_deref(), Some("a3"));
        assert_eq!(sent(&deck), ["queue 3 gap 0"]);

        // An edit that doesn't change what's next re-queues nothing.
        m.move_track((0, 2), (0, 2)).unwrap();
        player.refresh(&m);
        assert!(sent(&deck).is_empty());
    }

    #[test]
    fn an_item_the_deck_started_just_before_it_was_replaced_still_counts() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap(); // a2 is queued as token 2
        m.move_track((0, 2), (0, 1)).unwrap(); // a3 is next now
        player.refresh(&m);
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 0", "queue 3 gap 0"]);

        // But the deck had already moved on to a2.
        player.on_event(&m, DeckEvent::Finished { token: 1 });
        assert!(player.on_event(&m, DeckEvent::Started { token: 2 }));
        let view = player.view(&m);
        assert_eq!(view.current.unwrap().path, "a2");
        assert_eq!(view.state, PlayState::Playing);
        // a2 is last in the order now (a1, a3, a2), so nothing follows it.
        assert!(view.next.is_none());
        assert_eq!(sent(&deck), ["queue none"]);
    }

    #[test]
    fn the_playing_track_keeps_its_place_when_moved() {
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2"], &["b1", "b2"]], &[""]);
        player.play_from(&m, track(0, 0)).unwrap();
        m.move_tanda(0, 1).unwrap();
        player.refresh(&m);
        let view = player.view(&m);
        assert_eq!(view.current.unwrap().at, Some(track(1, 0)));
        assert_eq!(view.next.unwrap().at, Some(track(1, 1)));
    }

    #[test]
    fn removing_the_playing_track_lets_it_finish_then_plays_what_took_its_place() {
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        player.play_from(&m, track(0, 1)).unwrap();
        m.remove_track(0, 1).unwrap();
        player.refresh(&m);
        let view = player.view(&m);
        assert_eq!(view.current.unwrap().at, None, "no longer in the milonga");
        assert_eq!(view.next.unwrap().path, "a3");
    }

    #[test]
    fn skips_files_that_cannot_be_played_and_says_so() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1", "/x/missing.mp3", "a3"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        let view = player.view(&m);
        assert_eq!(view.next.unwrap().path, "a3");
        assert_eq!(
            view.notice.as_deref(),
            Some("Skipped “missing.mp3”: the file is missing")
        );
    }

    #[test]
    fn a_file_that_cannot_be_played_is_an_error_when_chosen() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["/x/missing.mp3"]], &[]);
        assert_eq!(
            player.play_from(&m, track(0, 0)),
            Err(PlaybackError::Load {
                name: "missing.mp3".into(),
                reason: "the file is missing".into()
            })
        );
        assert_eq!(player.state(), PlayState::Stopped);
    }

    #[test]
    fn stops_after_the_last_item() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1"], "nothing to queue");
        player.on_event(&m, DeckEvent::Finished { token: 1 });
        assert_eq!(player.state(), PlayState::Stopped);
    }

    #[test]
    fn only_a_playing_cortina_can_be_faded() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        m.set_fade_ms(Some(4000));
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(player.fade(&m), Err(PlaybackError::NotACortina));

        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        sent(&deck);
        player.fade(&m).unwrap();
        assert!(player.view(&m).fading);
        assert_eq!(sent(&deck), ["fade 4000 then 1000"]);

        player.fade(&m).unwrap();
        assert!(sent(&deck).is_empty(), "a second press does nothing");
    }

    #[test]
    fn pause_resume_and_stop() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.resume();
        player.pause();
        assert!(sent(&deck).is_empty(), "nothing playing");

        player.play_from(&m, track(0, 0)).unwrap();
        sent(&deck);
        player.pause();
        assert_eq!(player.state(), PlayState::Paused);
        player.resume();
        player.stop();
        assert_eq!(sent(&deck), ["pause", "resume", "stop"]);
        let view = player.view(&m);
        assert_eq!(view.state, PlayState::Stopped);
        assert!(view.current.is_none() && view.next.is_none());
    }

    #[test]
    fn a_replaced_milonga_lets_the_current_item_finish_then_stops() {
        let (mut player, deck) = player();
        let old = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&old, track(0, 0)).unwrap();
        sent(&deck);

        let new = milonga(&[&["x1", "x2"]], &[]);
        player.detach();
        player.refresh(&new);
        assert_eq!(sent(&deck), ["queue none"]);
        assert_eq!(player.view(&new).current.unwrap().at, None);

        player.on_event(&new, DeckEvent::Finished { token: 1 });
        assert_eq!(player.state(), PlayState::Stopped);
    }

    #[test]
    fn a_paused_track_moves_to_a_new_output_at_the_same_place() {
        let (mut player, old_deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 1,
                ms: 60_000,
            },
        );

        let (commands, new_deck) = channel();
        let link = || DeckLink {
            commands: commands.clone(),
            format: FORMAT,
        };
        assert_eq!(
            player.switch_deck(&m, link()),
            Err(PlaybackError::Playing),
            "not while the music plays"
        );

        player.pause();
        sent(&old_deck);
        player.switch_deck(&m, link()).unwrap();
        assert!(
            sent(&old_deck).is_empty(),
            "the old output is simply closed"
        );
        assert_eq!(
            sent(&new_deck),
            ["play 3", "seek 60000", "pause", "queue 4 gap 0"]
        );
        let view = player.view(&m);
        assert_eq!(view.state, PlayState::Paused);
        assert_eq!(view.current.unwrap().position_ms, 60_000);

        player.resume();
        assert_eq!(sent(&new_deck), ["resume"]);
    }

    #[test]
    fn seeks_within_the_playing_item() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.seek(1000);
        assert!(sent(&deck).is_empty(), "nothing playing");

        player.play_from(&m, track(0, 0)).unwrap();
        sent(&deck);
        player.seek(60_000);
        player.seek(999_999);
        assert_eq!(
            sent(&deck),
            ["seek 60000", "seek 180000"],
            "not past the end"
        );
        assert_eq!(player.view(&m).current.unwrap().position_ms, 180_000);
    }

    #[test]
    fn tracks_the_position_of_the_current_item_only() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert!(player.on_event(&m, DeckEvent::Position { token: 1, ms: 1500 }));
        assert!(!player.on_event(&m, DeckEvent::Position { token: 99, ms: 5 }));
        let current = player.view(&m).current.unwrap();
        assert_eq!(current.position_ms, 1500);
        assert_eq!(current.duration_ms, Some(180_000));
    }

    #[test]
    fn needs_an_output() {
        let mut player = Player::new(Box::new(FakeLoader));
        let m = milonga(&[&["a1"]], &[]);
        assert_eq!(
            player.play_from(&m, track(0, 0)),
            Err(PlaybackError::NoOutput)
        );
    }
}
