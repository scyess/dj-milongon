//! Playback: the main output plays the milonga, the preview output plays
//! single tracks on headphones.
//!
//! - [`deck`]: the audio source each output plays (gapless switching, gaps, fades).
//! - [`loader`]: opens audio files for a deck.
//! - [`order`]: the play order and what comes next (pure).
//! - [`output`]: audio devices.
//! - [`player`]: the main output's controller (transport, queueing, fade).
//! - [`preview`]: the preview output's controller (one file, seek).
//! - [`silence`]: measures the silence at a file's ends (for "Minimum gap").

pub mod deck;
pub mod loader;
pub mod order;
pub mod output;
pub mod player;
pub mod preview;
pub mod silence;
