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

use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

use super::control::{DeckDriver, file_name, millis};
pub use super::control::{DeckLink, PlaybackError};
use super::deck::{DeckCommand, DeckEvent, Queued, Token};
use super::eq::EqState;
use super::loader::Loader;
use super::order::{
    Cursor, Entry, Gap, PlayPos, as_it_is_now, find, gap_after, place_of, play_order,
};
use super::silence::{SilenceCache, SilenceMeter};
use crate::milonga::model::{Milonga, TrackGap};

/// How many items, from the playing one, have their silence measured ahead
/// with "Minimum gap": about a tanda, a cortina and the next tanda.
const MEASURE_AHEAD: usize = 10;

/// The silence after a manual fade, before the next tanda.
pub const SILENCE_AFTER_FADE: Duration = Duration::from_secs(1);

/// What the player bar says when the main output's device disappears.
pub const DEVICE_LOST: &str =
    "The output device was disconnected. Reconnect it and press ▶, or choose another device.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
}

/// Where in a cortina its fade is: from where Fade cortina was pressed (as
/// last reported: up to a quarter second early) to where its music ends.
/// A seek moves it with the playhead (the deck counts the fade in what it
/// plays); the fade time changed meanwhile doesn't change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FadeSpan {
    pub from_ms: u32,
    pub to_ms: u32,
}

/// Everything the UI shows about the main output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaybackView {
    pub state: PlayState,
    /// A cortina is fading out (then 1 s of silence, then the next tanda).
    pub fading: bool,
    /// Fading: where in the cortina the fade is, for the waveform.
    #[ts(optional = nullable)]
    pub fade: Option<FadeSpan>,
    /// The fade time this milonga uses.
    pub fade_ms: u32,
    /// When a cortina fades by itself in this milonga, in ms from its
    /// start, if it does: the waveform shows the fade there.
    #[ts(optional = nullable)]
    pub fade_at_ms: Option<u32>,
    /// `None` between two items: during a track's gap, and the second of
    /// silence after a fade.
    pub current: Option<NowPlaying>,
    pub next: Option<NowPlaying>,
    /// Something the DJ should know, e.g. a track that was skipped.
    pub notice: Option<String>,
    /// The app couldn't handle an event from the audio (see the problem
    /// log): what it shows may no longer follow what plays.
    pub behind: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NowPlaying {
    /// Where it is in the milonga, or `None` if it's no longer there.
    pub at: Option<PlayPos>,
    /// It's a cortina ("Fade cortina" applies): as it is now (dragged
    /// between a tanda and a slot, it changes), or as it started if it's no
    /// longer in the milonga.
    pub cortina: bool,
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
    driver: DeckDriver,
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
    /// Fading: where in the cortina the fade is.
    fade: Option<FadeSpan>,
    notice: Option<String>,
    /// The output's device was lost: the notice says so, until it's back.
    device_lost: bool,
    /// Each file's silence (for "Minimum gap").
    silences: SilenceCache,
}

impl Player {
    pub fn new(loader: Box<dyn Loader>, silence: Box<dyn SilenceMeter>) -> Self {
        Self {
            driver: DeckDriver::new(loader),
            state: PlayState::Stopped,
            current: None,
            queued: None,
            superseded: None,
            cursor: None,
            last: None,
            fade: None,
            notice: None,
            device_lost: false,
            silences: SilenceCache::new(silence),
        }
    }

    pub fn has_deck(&self) -> bool {
        self.driver.has_deck()
    }

    /// Connects to a (new) deck. Only while stopped: the old deck's audio is
    /// lost with it.
    pub fn attach(&mut self, deck: DeckLink) {
        self.stop();
        self.driver.connect(deck);
    }

    pub fn state(&self) -> PlayState {
        self.state
    }

    /// The main output's volume (0 to 100).
    pub fn volume(&self) -> u8 {
        self.driver.volume()
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.driver.set_volume(volume);
    }

    /// The output's equalizer.
    pub fn equalizer(&self) -> EqState {
        self.driver.equalizer()
    }

    pub fn set_equalizer(&mut self, eq: EqState) {
        self.driver.set_equalizer(eq);
    }

    fn send(&self, command: DeckCommand) {
        self.driver.send(command);
    }

    fn token(&mut self) -> Token {
        self.driver.token()
    }

    /// Starts playing at `at`, replacing whatever is playing.
    pub fn play_from(&mut self, milonga: &Milonga, at: PlayPos) -> Result<(), PlaybackError> {
        self.measure_ahead(milonga, |entry| entry.at == at);
        if !self.driver.has_deck() {
            return Err(PlaybackError::NoOutput);
        }
        let order = play_order(milonga);
        let index = find(&order, at).ok_or(PlaybackError::NothingThere)?;
        let entry = order[index].clone();
        let loaded = self.driver.load(&entry.path)?;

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
        self.fade = None;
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
        // Connected again: what the lost device's notice asked for.
        if self.device_lost {
            self.device_lost = false;
            self.notice = None;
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

        self.driver.connect(deck);
        match self.driver.load(&item.entry.path) {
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
                // The new deck plays it unfaded, as when a device is lost.
                self.fade = None;
                self.current = Some(item);
                self.queued = None;
                self.superseded = None;
                self.queue_next(milonga);
            }
            Err(err) => {
                self.stop();
                self.notice = Some(format!(
                    "Couldn't continue “{}” on the new output: {}",
                    file_name(&item.entry.path),
                    err.reason()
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
        // Fading, the fade goes on from the new place: it moves as far.
        if let Some(fade) = &mut self.fade {
            let moved = i64::from(ms) - i64::from(current.position_ms);
            let shift = |at: u32| u32::try_from((i64::from(at) + moved).max(0)).unwrap_or(u32::MAX);
            *fade = FadeSpan {
                from_ms: shift(fade.from_ms),
                to_ms: shift(fade.to_ms),
            };
        }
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
        self.fade = None;
    }

    /// "Fade cortina": fades the playing cortina over the milonga's fade
    /// time, then 1 s of silence, then the next tanda.
    pub fn fade(&mut self, milonga: &Milonga) -> Result<(), PlaybackError> {
        // The same rule as the view's (its Fade button).
        let is_cortina = self
            .current
            .as_ref()
            .is_some_and(|c| is_cortina_now(&c.entry, milonga));
        if self.state != PlayState::Playing || !is_cortina {
            return Err(PlaybackError::NotACortina);
        }
        if self.fade.is_none() {
            self.send(DeckCommand::Fade {
                over: Duration::from_millis(milonga.fade_ms().into()),
                then_silence: SILENCE_AFTER_FADE,
            });
            let at = self.current.as_ref().map_or(0, |c| c.position_ms);
            self.fade = Some(FadeSpan {
                from_ms: at,
                to_ms: at.saturating_add(milonga.fade_ms()),
            });
        }
        Ok(())
    }

    /// A playing cortina, from `before` to `ms`, has just played past the
    /// milonga's time to fade by itself (milestone 20): it fades as "Fade
    /// cortina" makes it (at most a quarter second late, as the deck reports
    /// where it is). Whether it started fading now. Only on playing past it
    /// (Claude's call, 2026-12-28): a cortina sought past it (an intro
    /// skipped; a seek sets where it is), one past it when auto-fade is
    /// turned on or the time lowered, or a track past it moved into a
    /// cortina slot, plays on, as the DJ left it.
    fn fade_by_itself(&mut self, milonga: &Milonga, before: u32, ms: u32) -> bool {
        let due = milonga
            .cortina_fade_at_ms()
            .is_some_and(|at| before < at && ms >= at);
        // Not a cortina (a track past that time): `fade` says no.
        due && self.fade.is_none() && self.fade(milonga).is_ok()
    }

    /// The milonga changed: re-queue if what's next is different now.
    pub fn refresh(&mut self, milonga: &Milonga) {
        let playing = self.current.as_ref().map(|item| item.entry.id);
        self.measure_ahead(milonga, |entry| Some(entry.id) == playing);
        self.queue_next(milonga);
    }

    /// With "Minimum gap", the next few items' files are measured ahead of
    /// time, from the one `from` finds (else the top), off the locks the
    /// controls need: a track change then finds their silence waiting. Only
    /// a window, refreshed as playback moves on: no file read that may never
    /// be played (on a milonga change, on Play, at each track start). Not
    /// for another setting (reads already asked for still finish).
    fn measure_ahead(&mut self, milonga: &Milonga, from: impl Fn(&Entry) -> bool) {
        if !matches!(milonga.track_gap(), TrackGap::Minimum { .. }) {
            return;
        }
        let order = play_order(milonga);
        let start = order.iter().position(from).unwrap_or(0);
        let window = order[start..].iter().take(MEASURE_AHEAD);
        self.silences
            .prefetch(window.map(|entry| entry.path.as_str()));
    }

    /// Another milonga is about to replace the one this plays from (New,
    /// Open). `stop` says the DJ agreed to stop the music. While it plays
    /// without that, refuses and changes nothing: returns false, and the UI
    /// asks the DJ. Otherwise stops, so nothing of the old milonga stays in
    /// the player; a paused item is stopped without asking (Pause is how the
    /// DJ stops).
    #[must_use]
    pub fn replaced(&mut self, stop: bool) -> bool {
        match self.state {
            PlayState::Playing if !stop => false,
            PlayState::Stopped => true,
            PlayState::Playing | PlayState::Paused => {
                self.stop();
                true
            }
        }
    }

    /// Handles an event from the deck. Returns whether the view changed.
    pub fn on_event(&mut self, milonga: &Milonga, event: DeckEvent) -> bool {
        match event {
            // Kept exactly (the deck says it four times a second); the page
            // told only when the second it shows changes (its time reads
            // m:ss, and its slider moves less than a pixel in a quarter of a
            // second): one message a second.
            DeckEvent::Position { token, ms } => {
                let Some(current) = self.current.as_mut().filter(|c| c.token == token) else {
                    return false;
                };
                let ms = u32::try_from(ms).unwrap_or(u32::MAX);
                let before = current.position_ms;
                let shown = ms / 1000 != before / 1000;
                current.position_ms = ms;
                // `|`, not `||`: the fade's time is checked whatever the
                // second shown (like Java's non-short-circuit `|`).
                shown | self.fade_by_itself(milonga, before, ms)
            }
            DeckEvent::Started { token } => {
                let next = match self.queued.take_if(|q| q.token == token) {
                    Some(next) => next,
                    None => match self.superseded.take_if(|q| q.token == token) {
                        Some(next) => next,
                        None => return false,
                    },
                };
                let order = play_order(milonga);
                self.cursor = Some(Cursor::advance(self.cursor.as_ref(), &order, next.entry.id));
                self.last = Some(next.entry.clone());
                let started = next.entry.id;
                self.current = Some(next);
                self.measure_ahead(milonga, |entry| entry.id == started);
                self.queue_next(milonga);
                true
            }
            DeckEvent::Finished { token } => {
                if self.current.as_ref().is_none_or(|c| c.token != token) {
                    return false;
                }
                self.current = None;
                self.fade = None;
                if self.queued.is_none() {
                    // The end of the milonga.
                    self.stop();
                }
                true
            }
            DeckEvent::DeviceLost { .. } => self.lose_device(milonga),
            // For the problem log; playback carries on.
            DeckEvent::OutputTrouble(_) => false,
            // For the equalizer's clip light (`commands/playback.rs`).
            DeckEvent::Clipping | DeckEvent::DevicesChanged => false,
        }
    }

    /// The output's device is gone: the deck with it. Pauses where it was
    /// (the position is the last the deck reported), lets go of the deck,
    /// and says so; ▶, once the output reopens, plays on from there
    /// (`switch_deck`). Between two items (a gap, the silence after a fade),
    /// the next one becomes the paused one, at its start. A cortina being
    /// faded plays on unfaded (the fade went with the deck). Returns whether
    /// the view changed.
    fn lose_device(&mut self, milonga: &Milonga) -> bool {
        if !self.driver.has_deck() {
            return false;
        }
        self.driver.disconnect();
        self.fade = None;
        if self.state == PlayState::Stopped {
            return false;
        }
        if self.current.is_none()
            && let Some(next) = self.queued.take()
        {
            // As if it had started, so "next" follows it.
            let order = play_order(milonga);
            self.cursor = Some(Cursor::advance(self.cursor.as_ref(), &order, next.entry.id));
            self.last = Some(next.entry.clone());
            self.current = Some(next);
        }
        // What was queued went with the deck; it's queued again on the next.
        self.queued = None;
        self.superseded = None;
        self.state = PlayState::Paused;
        self.device_lost = true;
        self.notice = Some(DEVICE_LOST.to_owned());
        true
    }

    /// Makes sure the deck has the right next item queued.
    fn queue_next(&mut self, milonga: &Milonga) {
        if self.state == PlayState::Stopped {
            return;
        }
        if !self.driver.has_deck() {
            return;
        }
        let (Some(cursor), Some(last)) = (&mut self.cursor, &self.last) else {
            return;
        };
        let order = play_order(milonga);
        let mut index = cursor.next_index(&order);
        // What the gap follows: the playing item, as it is now (a track
        // dragged into a cortina slot is a cortina), or as it started if
        // it's gone (a track removed since still gets its gap); its file,
        // for "Minimum gap".
        let before = as_it_is_now(&order, last);
        let gap = gap_after(&before, milonga.track_gap());

        while let Some(candidate) = order.get(index) {
            if let Some(queued) = &self.queued
                && queued.entry.id == candidate.id
                && queued.entry.path == candidate.path
                && queued.gap == gap
            {
                return; // Already queued.
            }
            match self.driver.load(&candidate.path) {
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
                Err(err) => {
                    self.notice = Some(format!(
                        "Skipped “{}”: {}",
                        file_name(&candidate.path),
                        err.reason()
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
                    .silences
                    .edges(&before.path)
                    .map_or(Duration::ZERO, |e| e.trailing);
                let leading = self
                    .silences
                    .edges(&after.path)
                    .map_or(Duration::ZERO, |e| e.leading);
                minimum.saturating_sub(trailing + leading)
            }
        }
    }

    /// What the UI shows. `behind`: the app couldn't handle an event from
    /// the audio (`commands` knows; required, so no caller can forget it).
    pub fn view(&self, milonga: &Milonga, behind: bool) -> PlaybackView {
        // Sent every second while playing: the two items' places only, not
        // the whole play order (which copies every path).
        let now_playing = |item: &Item| {
            let at = place_of(milonga, item.entry.id);
            NowPlaying {
                at,
                cortina: is_cortina_now(&item.entry, milonga),
                path: item.entry.path.clone(),
                position_ms: item.position_ms,
                duration_ms: item.duration_ms,
            }
        };
        PlaybackView {
            state: self.state,
            fading: self.fade.is_some(),
            fade: self.fade,
            fade_ms: milonga.fade_ms(),
            fade_at_ms: milonga.cortina_fade_at_ms(),
            current: self.current.as_ref().map(now_playing),
            next: self.queued.as_ref().map(now_playing),
            notice: self.notice.clone(),
            behind,
        }
    }
}

/// Whether `entry` plays as a cortina now: where it is now (an item
/// dragged between a tanda and a slot changes kind), or where it was if it's
/// gone. Both the view's Fade button and the fade itself ask this.
fn is_cortina_now(entry: &Entry, milonga: &Milonga) -> bool {
    place_of(milonga, entry.id).unwrap_or(entry.at).is_cortina()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::milonga::model::{Tanda, TrackGap, TrackRef};
    use crate::playback::testing::{FORMAT, FakeLoader, FakeSilence, fake_deck, sent};

    fn new_player() -> Player {
        Player::new(Box::new(FakeLoader), Box::new(FakeSilence))
    }

    /// A player on a fake deck, and the deck's end of the command channel.
    fn player() -> (Player, Receiver<DeckCommand>) {
        let (link, deck) = fake_deck();
        let mut player = new_player();
        player.attach(link);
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

    fn track(tanda: u32, index: u32) -> PlayPos {
        PlayPos::Track { tanda, index }
    }

    fn next_path(player: &Player, m: &Milonga) -> Option<String> {
        player.view(m, false).next.map(|n| n.path)
    }

    #[test]
    fn plays_from_a_track_and_queues_the_next_one() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 0"]);

        let view = player.view(&m, false);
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
        assert!(player.view(&m, false).current.is_none(), "between items");
        assert!(player.on_event(&m, DeckEvent::Started { token: 2 }));
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().path, "cortina");
        assert_eq!(view.next.unwrap().path, "b1");
        assert_eq!(sent(&deck), ["queue 3 gap 0"]);
    }

    #[test]
    fn every_track_gets_the_milongas_gap_but_cortinas_do_not() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1", "a2"], &["b1"]], &["cortina"]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 2000"]);

        player.on_event(&m, DeckEvent::Started { token: 2 });
        assert_eq!(
            sent(&deck),
            ["queue 3 gap 2000"],
            "a2 → the cortina: a2 is a track"
        );
        player.on_event(&m, DeckEvent::Started { token: 3 });
        assert_eq!(sent(&deck), ["queue 4 gap 0"], "the cortina → b1");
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
    fn a_minimum_gap_before_a_cortina_counts_the_cortinas_silence_too() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        // a1 ends with 0.5 s, the cortina starts with 0.3 s: 0.8 s already.
        m.set_track_gap(TrackGap::Minimum { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&deck), ["play 1", "queue 2 gap 1200"]);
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
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().path, "a2");
        assert_eq!(view.state, PlayState::Playing);
        // a2 is last in the order now (a1, a3, a2), so nothing follows it.
        assert!(view.next.is_none());
        assert_eq!(sent(&deck), ["queue none"]);
    }

    #[test]
    fn a_lost_device_pauses_where_it_was_and_says_so() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        // a1 is token 1 (a2, queued, is 2).
        player.on_event(&m, DeckEvent::Position { token: 1, ms: 1500 });

        assert!(player.on_event(&m, DeckEvent::DeviceLost { output: 1 }));
        assert!(!player.has_deck(), "the dead deck is let go");
        let view = player.view(&m, false);
        assert_eq!(view.state, PlayState::Paused);
        let current = view.current.unwrap();
        assert_eq!((current.at, current.position_ms), (Some(track(0, 0)), 1500));
        assert_eq!(view.notice.as_deref(), Some(DEVICE_LOST));
        assert!(
            !player.on_event(&m, DeckEvent::DeviceLost { output: 1 }),
            "said once"
        );

        // Reconnected: the same place, paused, then Resume plays on.
        let (link, deck) = fake_deck();
        player.switch_deck(&m, link).unwrap();
        assert_eq!(
            sent(&deck),
            ["play 3", "seek 1500", "pause", "queue 4 gap 0"]
        );
        player.resume();
        let view = player.view(&m, false);
        assert_eq!(view.state, PlayState::Playing);
        assert_eq!(view.notice, None, "no longer needed");
        assert_eq!(sent(&deck), ["resume"]);
    }

    #[test]
    fn a_device_lost_between_two_items_keeps_the_next_as_the_paused_one() {
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        // a1 ended: the gap before a2 (token 2) has begun.
        player.on_event(&m, DeckEvent::Finished { token: 1 });
        assert!(player.on_event(&m, DeckEvent::DeviceLost { output: 1 }));
        let view = player.view(&m, false);
        assert_eq!(view.state, PlayState::Paused);
        let current = view.current.unwrap();
        assert_eq!((current.at, current.position_ms), (Some(track(0, 1)), 0));

        let (link, deck) = fake_deck();
        player.switch_deck(&m, link).unwrap();
        assert_eq!(
            sent(&deck),
            ["play 3", "seek 0", "pause", "queue 4 gap 2000"]
        );
        // a3 follows it, after the gap.
        assert_eq!(player.view(&m, false).next.unwrap().at, Some(track(0, 2)));
    }

    #[test]
    fn a_cortina_lost_while_fading_plays_on_unfaded() {
        // The fade went with the deck: ▶ plays the rest of the cortina.
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        player.fade(&m).unwrap();
        assert!(player.view(&m, false).fading);
        player.on_event(&m, DeckEvent::DeviceLost { output: 1 });
        let (link, deck) = fake_deck();
        player.switch_deck(&m, link).unwrap();
        player.resume();
        let view = player.view(&m, false);
        assert!(!view.fading);
        assert_eq!(view.current.unwrap().at, Some(PlayPos::Cortina { slot: 0 }));
        assert!(!sent(&deck).iter().any(|c| c.starts_with("fade")));
    }

    #[test]
    fn a_cortina_paused_while_fading_plays_on_unfaded_on_another_output() {
        // Its new deck plays it unfaded: Fade cortina is there to press again.
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        player.fade(&m).unwrap();
        player.pause();
        let (link, deck) = fake_deck();
        player.switch_deck(&m, link).unwrap();
        let view = player.view(&m, false);
        assert!(!view.fading);
        assert_eq!(view.fade, None);
        assert!(!sent(&deck).iter().any(|c| c.starts_with("fade")));
        player.resume();
        player.fade(&m).unwrap();
        assert!(sent(&deck).iter().any(|c| c.starts_with("fade")));
    }

    #[test]
    fn a_lost_device_while_stopped_only_lets_the_deck_go() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1"]], &[]);
        assert!(!player.on_event(&m, DeckEvent::DeviceLost { output: 1 }));
        assert!(!player.has_deck());
        assert_eq!(player.view(&m, false).notice, None);
    }

    #[test]
    fn the_playing_track_keeps_its_place_when_moved() {
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2"], &["b1", "b2"]], &[""]);
        player.play_from(&m, track(0, 0)).unwrap();
        m.move_tanda(0, 1).unwrap();
        player.refresh(&m);
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().at, Some(track(1, 0)));
        assert_eq!(view.next.unwrap().at, Some(track(1, 1)));
    }

    #[test]
    fn the_playing_cortina_keeps_its_place_when_the_tanda_before_it_is_removed() {
        // Its slot and the empty one before the tanda become one: the
        // cortina's, which it's still playing in.
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"], &["c1"]], &["", "cortina"]);
        player.play_from(&m, PlayPos::Cortina { slot: 1 }).unwrap();
        m.remove_tanda(1).unwrap();
        player.refresh(&m);
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().at, Some(PlayPos::Cortina { slot: 0 }));
        assert_eq!(view.next.unwrap().at, Some(track(1, 0)));
    }

    #[test]
    fn removing_the_playing_tanda_lets_its_track_finish_then_plays_the_next_tanda_from_the_start() {
        // The owner's report: the 2nd track of a tanda playing, the tanda
        // removed: after the gap, the next tanda started at its 2nd track.
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"], &["b1", "b2", "b3"]], &[""]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 1)).unwrap();
        m.remove_tanda(0).unwrap();
        player.refresh(&m);
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().at, None, "no longer in the milonga");
        assert_eq!(view.next.unwrap().at, Some(track(0, 0)), "b1");
    }

    /// The gap queued before the next item.
    fn queued_gap(player: &Player) -> Gap {
        player.queued.as_ref().unwrap().gap
    }

    #[test]
    fn an_item_moved_between_a_tanda_and_a_cortina_slot_is_what_it_is_now() {
        let gap = Gap::Fixed(Duration::from_secs(2));
        let fresh = player;
        // The playing track moved into a slot: a cortina now. It can be
        // faded, and no gap follows it.
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1", "a2"], &["b1"]], &[""]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 0)).unwrap();
        m.move_track_to_cortina((0, 0), 0).unwrap();
        player.refresh(&m);
        let view = player.view(&m, false);
        assert!(view.current.unwrap().cortina);
        assert_eq!(view.next.unwrap().path, "b1");
        assert_eq!(queued_gap(&player), Gap::None);
        player.fade(&m).unwrap();

        // The playing cortina moved into a tanda: a track, with its gap,
        // and no fade.
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1"], &["b1", "b2"]], &["c"]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        m.move_cortina_to_track(0, (1, 1)).unwrap();
        player.refresh(&m);
        assert!(!player.view(&m, false).current.unwrap().cortina);
        assert_eq!(player.view(&m, false).next.unwrap().path, "b2");
        assert_eq!(queued_gap(&player), gap);
        assert_eq!(player.fade(&m), Err(PlaybackError::NotACortina));

        // The playing cortina replaced by a track dropped on its slot: no
        // longer in the milonga, it's still the cortina it started as.
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1", "a2"], &["b1"]], &["c"]);
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        m.move_track_to_cortina((0, 1), 0).unwrap();
        player.refresh(&m);
        let current = player.view(&m, false).current.unwrap();
        assert_eq!((current.at, current.cortina), (None, true));
        player.fade(&m).unwrap();
    }

    #[test]
    fn after_a_removed_item_the_gap_follows_what_it_was() {
        // The owner's rule: every track gets the gap, whatever follows.
        let gap = Gap::Fixed(Duration::from_secs(2));
        let fresh = player;
        // Its tanda removed: the gap, then the next tanda's first track.
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1", "a2"], &["b1", "b2"]], &[""]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(0, 1)).unwrap();
        m.remove_tanda(0).unwrap();
        player.refresh(&m);
        assert_eq!(player.view(&m, false).next.unwrap().path, "b1");
        assert_eq!(queued_gap(&player), gap);

        // A middle tanda removed while playing, both slots filled (the
        // owner's call: the earlier cortina stays, already played): the gap,
        // then the next tanda.
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1"], &["b1", "b2"], &["c1"]], &["c-one", "c-two"]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, track(1, 1)).unwrap();
        m.remove_tanda(1).unwrap();
        player.refresh(&m);
        assert_eq!(player.view(&m, false).next.unwrap().path, "c1");
        assert_eq!(queued_gap(&player), gap);

        // A playing cortina's slot emptied: no gap (it was a cortina).
        let (mut player, _deck) = fresh();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        m.set_cortina(0, None);
        player.refresh(&m);
        assert_eq!(player.view(&m, false).next.unwrap().path, "b1");
        assert_eq!(queued_gap(&player), Gap::None);
    }

    #[test]
    fn a_track_removed_just_as_it_started_is_followed_by_the_next() {
        // a2 was queued; the DJ removes it just as the deck starts it.
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap(); // a1 is 1, a2 queued as 2
        m.remove_track(0, 1).unwrap();
        player.refresh(&m); // a3 queued (3), a2 superseded
        assert!(player.on_event(&m, DeckEvent::Started { token: 2 }));
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().path, "a2");
        assert_eq!(view.next.unwrap().path, "a3");
    }

    #[test]
    fn removing_the_playing_track_lets_it_finish_then_plays_what_took_its_place() {
        let (mut player, _deck) = player();
        let mut m = milonga(&[&["a1", "a2", "a3"]], &[]);
        player.play_from(&m, track(0, 1)).unwrap();
        m.remove_track(0, 1).unwrap();
        player.refresh(&m);
        let view = player.view(&m, false);
        assert_eq!(view.current.unwrap().at, None, "no longer in the milonga");
        assert_eq!(view.next.unwrap().path, "a3");
    }

    #[test]
    fn skips_files_that_cannot_be_played_and_says_so() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1", "/x/missing.mp3", "a3"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        let view = player.view(&m, false);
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
    fn a_cortina_fades_by_itself_at_the_milongas_time_and_a_track_never_does() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        m.set_fade_ms(3000);
        m.set_cortina_fade_at_ms(Some(40_000));
        let at =
            |player: &mut Player, token, ms| player.on_event(&m, DeckEvent::Position { token, ms });

        // A track past that time: no fade.
        player.play_from(&m, track(0, 0)).unwrap();
        at(&mut player, 1, 60_000);
        assert!(!player.view(&m, false).fading);

        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        sent(&deck);
        assert_eq!(player.view(&m, false).fade_at_ms, Some(40_000));
        at(&mut player, 3, 39_750);
        assert!(sent(&deck).is_empty(), "not yet");
        assert!(at(&mut player, 3, 40_000), "the view changed: it's fading");
        assert_eq!(sent(&deck), ["fade 3000 then 1000"]);
        assert_eq!(
            player.view(&m, false).fade,
            Some(FadeSpan {
                from_ms: 40_000,
                to_ms: 43_000
            })
        );
        // Once.
        at(&mut player, 3, 40_250);
        assert!(sent(&deck).is_empty());
    }

    #[test]
    fn the_milongas_running_time_counts_the_second_after_a_fade_as_played() {
        use crate::metadata::derive::SILENCE_AFTER_FADE_MS;
        assert_eq!(
            SILENCE_AFTER_FADE,
            Duration::from_millis(SILENCE_AFTER_FADE_MS.into())
        );
    }

    #[test]
    fn a_cortina_fades_by_itself_only_playing_past_the_time_not_sought_or_set_past_it() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        m.set_cortina_fade_at_ms(Some(40_000));
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        let at = |player: &mut Player, ms| {
            player.on_event(&m, DeckEvent::Position { token: 1, ms });
        };
        // Its intro skipped: sought to a minute, it plays on.
        player.seek(60_000);
        sent(&deck);
        at(&mut player, 60_250);
        assert!(sent(&deck).is_empty());
        // Back before the time, then playing past it: it fades.
        player.seek(39_000);
        sent(&deck);
        at(&mut player, 39_750);
        at(&mut player, 40_000);
        assert_eq!(sent(&deck), ["fade 3000 then 1000"]);

        // Turned on while a cortina is past the time: it plays on.
        let (mut player, deck) = self::player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 1,
                ms: 50_000,
            },
        );
        m.set_cortina_fade_at_ms(Some(40_000));
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 1,
                ms: 50_250,
            },
        );
        sent(&deck);
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 1,
                ms: 50_500,
            },
        );
        assert!(sent(&deck).is_empty());
    }

    #[test]
    fn a_cortina_doesnt_fade_by_itself_unless_the_milonga_says_so() {
        let (mut player, deck) = player();
        let m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        sent(&deck);
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 1,
                ms: 300_000,
            },
        );
        assert!(sent(&deck).is_empty());
        assert_eq!(player.view(&m, false).fade_at_ms, None);
    }

    #[test]
    fn only_a_playing_cortina_can_be_faded() {
        let (mut player, deck) = player();
        let mut m = milonga(&[&["a1"], &["b1"]], &["cortina"]);
        m.set_fade_ms(4000);
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(player.fade(&m), Err(PlaybackError::NotACortina));

        player.play_from(&m, PlayPos::Cortina { slot: 0 }).unwrap();
        sent(&deck);
        assert_eq!(player.view(&m, false).fade, None);
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 3,
                ms: 10_000,
            },
        );
        player.fade(&m).unwrap();
        let view = player.view(&m, false);
        assert!(view.fading);
        let fade = FadeSpan {
            from_ms: 10_000,
            to_ms: 14_000,
        };
        assert_eq!(
            view.fade,
            Some(fade),
            "from the press to where its music ends"
        );
        assert_eq!(sent(&deck), ["fade 4000 then 1000"]);

        m.set_fade_ms(8000);
        player.fade(&m).unwrap();
        assert!(sent(&deck).is_empty(), "a second press does nothing");
        assert_eq!(player.view(&m, false).fade, Some(fade));

        // A seek: the fade goes on from there.
        player.on_event(
            &m,
            DeckEvent::Position {
                token: 3,
                ms: 11_000,
            },
        );
        player.seek(60_000);
        let moved = FadeSpan {
            from_ms: 59_000,
            to_ms: 63_000,
        };
        assert_eq!(player.view(&m, false).fade, Some(moved));
        player.seek(500);
        let back = FadeSpan {
            from_ms: 0,
            to_ms: 3_500,
        };
        assert_eq!(player.view(&m, false).fade, Some(back));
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
        let view = player.view(&m, false);
        assert_eq!(view.state, PlayState::Stopped);
        assert!(view.current.is_none() && view.next.is_none());
    }

    #[test]
    fn a_playing_milonga_is_replaced_only_once_the_dj_agrees_to_stop_it() {
        let (mut player, deck) = player();
        let old = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&old, track(0, 0)).unwrap();
        sent(&deck);

        assert!(!player.replaced(false), "refused: the UI asks first");
        assert!(sent(&deck).is_empty());
        assert_eq!(player.state(), PlayState::Playing);

        assert!(player.replaced(true));
        assert_eq!(sent(&deck), ["stop"]);
        let view = player.view(&milonga(&[&["x1"]], &[]), false);
        assert_eq!(view.state, PlayState::Stopped);
        assert!(view.current.is_none() && view.next.is_none());
    }

    #[test]
    fn a_replaced_milonga_stops_a_paused_item_without_asking() {
        let (mut player, deck) = player();
        let old = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&old, track(0, 0)).unwrap();
        player.pause();
        sent(&deck);

        assert!(player.replaced(false));
        assert_eq!(sent(&deck), ["stop"]);
        assert_eq!(player.state(), PlayState::Stopped);

        assert!(player.replaced(false));
        assert!(sent(&deck).is_empty(), "nothing more to stop");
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
        let view = player.view(&m, false);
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
        assert_eq!(player.view(&m, false).current.unwrap().position_ms, 180_000);
    }

    #[test]
    fn tracks_the_position_of_the_current_item_only() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1", "a2"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert!(player.on_event(&m, DeckEvent::Position { token: 1, ms: 1500 }));
        assert!(!player.on_event(&m, DeckEvent::Position { token: 99, ms: 5 }));
        let current = player.view(&m, false).current.unwrap();
        assert_eq!(current.position_ms, 1500);
        assert_eq!(current.duration_ms, Some(180_000));
    }

    /// Notes each file it measures.
    struct Recording(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl SilenceMeter for Recording {
        fn measure(&self, path: &str) -> Option<crate::playback::silence::Edges> {
            self.0.lock().unwrap().push(path.to_owned());
            FakeSilence.measure(path)
        }
    }

    #[test]
    fn with_minimum_gap_only_the_files_ahead_are_measured_ahead() {
        let measured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (link, deck) = fake_deck();
        let mut player = Player::new(Box::new(FakeLoader), Box::new(Recording(measured.clone())));
        player.attach(link);
        deck.try_iter().for_each(drop);
        let paths: Vec<String> = (1..=12).map(|n| format!("t{n}")).collect();
        let tanda: Vec<&str> = paths.iter().map(String::as_str).collect();
        let mut m = milonga(&[&tanda], &[]);
        let settle = || std::thread::sleep(Duration::from_millis(100));

        // Another setting: no file read.
        m.set_track_gap(TrackGap::Fixed { ms: 2000 });
        player.refresh(&m);
        settle();
        assert!(measured.lock().unwrap().is_empty());

        // Minimum: the first ten, not the rest.
        m.set_track_gap(TrackGap::Minimum { ms: 2000 });
        player.refresh(&m);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while measured.lock().unwrap().len() < 10 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        settle();
        let seen: std::collections::HashSet<String> =
            measured.lock().unwrap().iter().cloned().collect();
        assert_eq!(seen, paths[..10].iter().cloned().collect());
    }

    #[test]
    fn the_page_hears_of_the_position_once_a_second() {
        let (mut player, _deck) = player();
        let m = milonga(&[&["a1"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        let position =
            |player: &mut Player, ms| player.on_event(&m, DeckEvent::Position { token: 1, ms });
        assert!(!position(&mut player, 100), "still 0:00");
        assert!(!position(&mut player, 900));
        assert!(position(&mut player, 1000), "0:01");
        assert!(!position(&mut player, 1900));
        // Kept exactly all the same.
        assert_eq!(player.view(&m, false).current.unwrap().position_ms, 1900);
        assert!(position(&mut player, 2000));
    }

    #[test]
    fn needs_an_output() {
        let mut player = new_player();
        let m = milonga(&[&["a1"]], &[]);
        assert_eq!(
            player.play_from(&m, track(0, 0)),
            Err(PlaybackError::NoOutput)
        );
        assert!(!player.has_deck());
    }

    #[test]
    fn a_stopped_player_simply_moves_to_a_new_output() {
        let (mut player, old_deck) = player();
        let m = milonga(&[&["a1"]], &[]);
        let (link, new_deck) = fake_deck();
        player.switch_deck(&m, link).unwrap();
        assert_eq!(sent(&old_deck), ["stop"]);
        player.play_from(&m, track(0, 0)).unwrap();
        assert_eq!(sent(&new_deck), ["play 1"], "the new deck plays");
    }

    /// Opens files until told the disk is gone.
    struct UnpluggableLoader(std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl Loader for UnpluggableLoader {
        fn load(
            &self,
            path: &str,
            format: crate::playback::deck::Format,
        ) -> Result<crate::playback::loader::Loaded, String> {
            if self.0.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("the file is missing".into());
            }
            FakeLoader.load(path, format)
        }
    }

    #[test]
    fn a_paused_track_that_cannot_be_reopened_stops_with_a_notice() {
        let unplugged = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut player = Player::new(
            Box::new(UnpluggableLoader(unplugged.clone())),
            Box::new(FakeSilence),
        );
        player.attach(fake_deck().0);
        let m = milonga(&[&["/Music/a1.flac"]], &[]);
        player.play_from(&m, track(0, 0)).unwrap();
        player.pause();

        unplugged.store(true, std::sync::atomic::Ordering::SeqCst);
        player.switch_deck(&m, fake_deck().0).unwrap();
        let view = player.view(&m, false);
        assert_eq!(view.state, PlayState::Stopped);
        assert_eq!(
            view.notice.as_deref(),
            Some("Couldn't continue “a1.flac” on the new output: the file is missing")
        );
    }
}
