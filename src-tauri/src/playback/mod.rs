//! Playback: the main output plays the milonga, the preview output plays
//! single tracks on headphones.
//!
//! - [`deck`]: the audio source each output plays (gapless switching, gaps, fades).
//! - [`control`]: what both controllers share (their link to a deck, errors).
//! - [`player`]: the main output's controller (transport, queueing, fade).
//! - [`preview`]: the preview output's controller (one file, seek).
//! - [`order`]: the play order and what comes next (pure).
//! - [`loader`]: opens audio files for a deck.
//! - [`silence`]: measures the silence at a file's ends (for "Minimum gap").
//! - [`outputs`]: which device each output uses; opening and switching them.
//! - [`device`]: the real audio devices (cpal).

pub mod control;
pub mod deck;
pub mod device;
pub mod eq;
pub mod loader;
pub mod mix;
pub mod order;
pub mod outputs;
pub mod player;
pub mod preview;
pub mod sharing;
pub mod silence;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
