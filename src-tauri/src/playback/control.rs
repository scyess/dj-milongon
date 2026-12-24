//! What both controllers (main and preview) share: their end of a deck.

use std::sync::mpsc::Sender;
use std::time::Duration;

use thiserror::Error;

use super::deck::{DeckCommand, Format, Token};
use super::eq::EqState;
use super::loader::{Loaded, Loader};

/// The deck a controller drives: where commands go, and its format.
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

impl PlaybackError {
    /// Why a file couldn't be played, without its name ("the file is missing").
    pub fn reason(&self) -> String {
        match self {
            Self::Load { reason, .. } => reason.clone(),
            other => other.to_string(),
        }
    }
}

/// A controller's connection to its deck. It sends commands, numbers the
/// items it sends (the deck's events carry the number, so they can be
/// matched to items), and opens files in the deck's format.
///
/// Both controllers own one (composition, where Java might use a shared
/// base class).
pub struct DeckDriver {
    loader: Box<dyn Loader>,
    deck: Option<DeckLink>,
    next_token: Token,
    /// The output's volume, 0 to [`FULL_VOLUME`].
    volume: u8,
    /// The output's equalizer.
    eq: EqState,
}

/// An output's volume as the DJ sets it, in percent: 100 plays the files as
/// recorded (there's no boost above that).
pub const FULL_VOLUME: u8 = 100;

/// The gain for a volume: squared, so the slider feels even to the ear
/// (half way is about −12 dB; a straight line would sound barely quieter
/// until near the bottom, the way the fade's curve avoids too).
pub fn gain(volume: u8) -> f32 {
    let fraction = f32::from(volume.min(FULL_VOLUME)) / f32::from(FULL_VOLUME);
    fraction * fraction
}

impl DeckDriver {
    pub fn new(loader: Box<dyn Loader>) -> Self {
        Self {
            loader,
            deck: None,
            next_token: 1,
            volume: FULL_VOLUME,
            eq: EqState::default(),
        }
    }

    pub fn has_deck(&self) -> bool {
        self.deck.is_some()
    }

    /// Replaces the deck. Whatever the old one was playing is lost with it;
    /// the volume and the equalizer carry over (a new deck starts at full,
    /// and flat).
    pub fn connect(&mut self, deck: DeckLink) {
        self.deck = Some(deck);
        if self.volume != FULL_VOLUME {
            self.send(DeckCommand::Volume(gain(self.volume)));
        }
        if !self.eq.heard().is_flat() {
            self.send(DeckCommand::Equalizer(self.eq.heard()));
        }
    }

    /// Lets go of the deck, whose device is gone: nothing is sent to it.
    pub fn disconnect(&mut self) {
        self.deck = None;
    }

    pub fn volume(&self) -> u8 {
        self.volume
    }

    /// Sets the output's volume (above [`FULL_VOLUME`] counts as full). Kept
    /// without a deck too, for when one is connected.
    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(FULL_VOLUME);
        self.send(DeckCommand::Volume(gain(self.volume)));
    }

    pub fn equalizer(&self) -> EqState {
        self.eq
    }

    /// Sets the output's equalizer (its levels kept in range). Kept
    /// without a deck too, for when one is connected.
    pub fn set_equalizer(&mut self, eq: EqState) {
        self.eq = EqState {
            on: eq.on,
            levels: eq.levels.clamped(),
        };
        self.send(DeckCommand::Equalizer(self.eq.heard()));
    }

    pub fn send(&self, command: DeckCommand) {
        if let Some(deck) = &self.deck {
            // The deck is gone only if its output was closed; nothing to do.
            let _ = deck.commands.send(command);
        }
    }

    /// A new number for an item sent to the deck.
    pub fn token(&mut self) -> Token {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    /// Opens a file in the deck's format.
    pub fn load(&self, path: &str) -> Result<Loaded, PlaybackError> {
        let format = self.deck.as_ref().ok_or(PlaybackError::NoOutput)?.format;
        self.loader
            .load(path, format)
            .map_err(|reason| PlaybackError::Load {
                name: file_name(path),
                reason,
            })
    }
}

/// The last part of a path, for messages.
pub fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// A duration in whole milliseconds, as the UI gets it.
pub fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::testing::{FakeLoader, fake_deck, sent};

    #[test]
    fn numbers_items_and_sends_commands_to_its_deck() {
        let mut driver = DeckDriver::new(Box::new(FakeLoader));
        assert!(!driver.has_deck());
        driver.send(DeckCommand::Pause); // no deck yet: nowhere to go, no error

        let (link, deck) = fake_deck();
        driver.connect(link);
        assert!(driver.has_deck());
        assert_eq!((driver.token(), driver.token()), (1, 2));
        driver.send(DeckCommand::Pause);
        assert_eq!(sent(&deck), ["pause"]);
    }

    #[test]
    fn the_volume_reaches_the_deck_now_and_any_deck_connected_later() {
        let mut driver = DeckDriver::new(Box::new(FakeLoader));
        let (link, deck) = fake_deck();
        driver.connect(link);
        assert!(sent(&deck).is_empty(), "a new deck starts at full");
        driver.set_volume(50);
        assert_eq!(sent(&deck), ["volume 0.25"]);

        // Another output device: its deck gets the volume too.
        let (link, other) = fake_deck();
        driver.connect(link);
        assert_eq!(sent(&other), ["volume 0.25"]);
        driver.set_volume(250);
        assert_eq!(driver.volume(), FULL_VOLUME);
        assert_eq!(sent(&other), ["volume 1"]);
    }

    #[test]
    fn the_equalizer_reaches_the_deck_as_heard_and_any_deck_connected_later() {
        use crate::playback::eq::EqLevels;
        let mut driver = DeckDriver::new(Box::new(FakeLoader));
        let (link, deck) = fake_deck();
        driver.connect(link);
        let mut levels = EqLevels::FLAT;
        levels.bands[0] = 20.0; // kept within the range
        driver.set_equalizer(EqState { on: false, levels });
        // Off: flat, but its levels kept.
        assert_eq!(
            sent(&deck),
            ["equalizer 0 [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]"]
        );
        assert_eq!(driver.equalizer().levels.bands[0], 15.0);
        // Another device, off: nothing to send.
        let (link, other) = fake_deck();
        driver.connect(link);
        assert!(sent(&other).is_empty());
        driver.set_equalizer(EqState { on: true, levels });
        let (link, third) = fake_deck();
        driver.connect(link);
        assert_eq!(
            sent(&third),
            ["equalizer 0 [15.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]"]
        );
    }

    #[test]
    fn a_balance_or_mono_alone_reaches_a_deck_connected_later() {
        use crate::playback::eq::EqLevels;
        let mut driver = DeckDriver::new(Box::new(FakeLoader));
        let levels = EqLevels {
            balance: -40.0,
            mono: true,
            ..EqLevels::FLAT
        };
        driver.set_equalizer(EqState { on: true, levels });
        let (link, deck) = fake_deck();
        driver.connect(link);
        assert_eq!(
            sent(&deck),
            ["equalizer 0 [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] balance -40 mono"]
        );
    }

    #[test]
    fn the_volume_curve_is_squared() {
        assert_eq!(gain(0), 0.0);
        assert_eq!(gain(50), 0.25);
        assert_eq!(gain(100), 1.0);
        assert_eq!(gain(u8::MAX), 1.0);
    }

    #[test]
    fn loading_needs_a_deck_and_names_the_file_on_failure() {
        let mut driver = DeckDriver::new(Box::new(FakeLoader));
        assert_eq!(
            driver.load("/Music/a.mp3").err(),
            Some(PlaybackError::NoOutput)
        );
        driver.connect(fake_deck().0);
        assert!(driver.load("/Music/a.mp3").is_ok());
        let err = driver.load("/Music/missing.mp3").err().unwrap();
        assert_eq!(
            err.to_string(),
            "can't play “missing.mp3”: the file is missing"
        );
        assert_eq!(err.reason(), "the file is missing");
        assert_eq!(
            PlaybackError::NoOutput.reason(),
            "no audio output is available"
        );
    }

    #[test]
    fn names_files_and_converts_durations() {
        assert_eq!(file_name("/Music/Di Sarli/a.flac"), "a.flac");
        assert_eq!(file_name("/"), "/");
        assert_eq!(millis(Duration::from_secs(2)), 2000);
        assert_eq!(millis(Duration::MAX), u32::MAX);
    }
}
