//! Balance and Mono (milestone 13): part of each output's equalizer, set
//! in its window, so off they're off too (the owner's, 2026-12-24). Run by
//! the deck on each whole frame after the equalizer's bands and before the
//! volume: Mono needs both sides of a frame at once.
//!
//! Balance turns one side down, never the other up (so it never makes the
//! sound louder): +50 plays the right as it was and the left at half.
//! Mono plays the average of left and right on both. Each glides to a new
//! setting ([`MIX_GLIDE`]), so a change never clicks; at the center and
//! not mono, the samples pass untouched. Only the first two channels are
//! left and right; one channel (a mono device) is left alone.
//!
//! Like the equalizer, it never allocates or locks once made.

use std::time::Duration;

/// The furthest Balance goes, left (−) or right (+).
pub const BALANCE_LIMIT: f32 = 100.0;

/// How long Balance takes from the center to either side (end to end:
/// twice that), or Mono from apart to mixed.
pub const MIX_GLIDE: Duration = Duration::from_millis(50);

/// The stage for one output: see the module's notes.
pub struct ChannelMix {
    /// Whether it has a left and a right.
    stereo: bool,
    /// Balance as a fraction (−1 left to +1 right), now and where it's going.
    balance: f32,
    balance_target: f32,
    /// How mixed left and right are (0 apart, 1 mono), now and where it's going.
    mono: f32,
    mono_target: f32,
    /// How far either moves in one frame.
    step: f32,
}

impl ChannelMix {
    /// Centered, not mono, for `channels` channels at `rate` frames a second.
    pub fn new(channels: usize, rate: u32) -> Self {
        let frames = (f64::from(rate) * MIX_GLIDE.as_secs_f64()).max(1.0);
        Self {
            stereo: channels >= 2,
            balance: 0.0,
            balance_target: 0.0,
            mono: 0.0,
            mono_target: 0.0,
            step: (1.0 / frames) as f32,
        }
    }

    /// Where to glide to: `balance` from −100 (left) to +100 (right; more
    /// counts as 100, not a number as the center), and whether mono.
    pub fn set(&mut self, balance: f32, mono: bool) {
        self.balance_target = if balance.is_finite() {
            balance.clamp(-BALANCE_LIMIT, BALANCE_LIMIT) / BALANCE_LIMIT
        } else {
            0.0
        };
        self.mono_target = if mono { 1.0 } else { 0.0 };
    }

    /// Called at the start of every frame: moves both on, a step at a time.
    pub fn begin_frame(&mut self) {
        let step = self.step;
        let toward = |now: f32, target: f32| {
            if (target - now).abs() <= step {
                target // exactly there
            } else {
                now + step.copysign(target - now)
            }
        };
        self.balance = toward(self.balance, self.balance_target);
        self.mono = toward(self.mono, self.mono_target);
    }

    /// One whole frame (each channel's sample), mixed in place.
    pub fn process(&self, frame: &mut [f32]) {
        if !self.stereo || (self.balance == 0.0 && self.mono == 0.0) {
            return;
        }
        let [left, right, ..] = frame else {
            return;
        };
        let middle = (*left + *right) / 2.0;
        let mixed_left = *left + self.mono * (middle - *left);
        let mixed_right = *right + self.mono * (middle - *right);
        // Right of center turns the left down; left of center, the right.
        *left = mixed_left * (1.0 - self.balance).min(1.0);
        *right = mixed_right * (1.0 + self.balance).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 kHz: one frame per millisecond, so the glide is 50 frames (or 51:
    /// rounding).
    const RATE: u32 = 1000;

    /// `frames` frames of (left, right) through `mix`; the last.
    fn run(mix: &mut ChannelMix, frames: usize, left: f32, right: f32) -> (f32, f32) {
        let mut out = (left, right);
        for _ in 0..frames {
            mix.begin_frame();
            let mut frame = [left, right];
            mix.process(&mut frame);
            out = (frame[0], frame[1]);
        }
        out
    }

    #[test]
    fn centered_and_apart_it_leaves_the_sound_untouched() {
        let mut mix = ChannelMix::new(2, RATE);
        assert_eq!(run(&mut mix, 10, 0.3, -0.7), (0.3, -0.7));
    }

    #[test]
    fn balance_turns_one_side_down_never_the_other_up() {
        let mut mix = ChannelMix::new(2, RATE);
        mix.set(50.0, false);
        assert_eq!(run(&mut mix, 50, 0.8, 0.8), (0.4, 0.8));
        mix.set(-100.0, false);
        assert_eq!(run(&mut mix, 200, 0.8, 0.8), (0.8, 0.0));
        // Out of range: held to it; not a number: the center.
        mix.set(250.0, false);
        assert_eq!(run(&mut mix, 200, 0.8, 0.8), (0.0, 0.8));
        mix.set(f32::NAN, false);
        assert_eq!(run(&mut mix, 200, 0.8, 0.8), (0.8, 0.8));
    }

    #[test]
    fn mono_plays_the_middle_on_both_sides() {
        let mut mix = ChannelMix::new(2, RATE);
        mix.set(0.0, true);
        assert_eq!(run(&mut mix, 60, 1.0, 0.0), (0.5, 0.5));
        // Balanced too: the mono sound, toward one side.
        mix.set(-50.0, true);
        assert_eq!(run(&mut mix, 50, 1.0, 0.0), (0.5, 0.25));
    }

    #[test]
    fn a_change_glides_never_jumps() {
        let mut mix = ChannelMix::new(2, RATE);
        mix.set(0.0, true);
        let mut heard = Vec::new();
        for _ in 0..60 {
            heard.push(run(&mut mix, 1, 1.0, 0.0).1);
        }
        assert!(
            (heard[0] - 0.01).abs() < 1e-6,
            "a step at a time: {heard:?}"
        );
        assert!(heard.windows(2).all(|w| w[1] >= w[0]), "{heard:?}");
        assert_eq!(heard[59], 0.5, "there after the glide");
        // Turned back halfway: it turns at once.
        mix.set(0.0, false);
        run(&mut mix, 25, 1.0, 0.0);
        mix.set(0.0, true);
        let back = run(&mut mix, 1, 1.0, 0.0).1;
        assert!(
            (back - 0.26).abs() < 1e-3,
            "from halfway, up a step: {back}"
        );
    }

    #[test]
    fn one_channel_is_left_alone_and_more_than_two_keep_the_rest() {
        let mut mix = ChannelMix::new(1, RATE);
        mix.set(100.0, true);
        mix.begin_frame();
        let mut frame = [0.6];
        mix.process(&mut frame);
        assert_eq!(frame, [0.6]);

        let mut mix = ChannelMix::new(4, RATE);
        mix.set(0.0, true);
        for _ in 0..60 {
            mix.begin_frame();
        }
        let mut frame = [1.0, 0.0, 0.3, 0.4];
        mix.process(&mut frame);
        assert_eq!(frame, [0.5, 0.5, 0.3, 0.4]);
    }
}
