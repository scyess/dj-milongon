//! The equalizer (milestone 13): ten bands, an octave apart (32 Hz to
//! 16 kHz), and a pre-amp, each from −15 to +15 dB, for one output.
//!
//! [`EqLevels`] is what the DJ sets (Balance and Mono too: `mix.rs` is
//! their sound); [`EqState`] adds whether it's on.
//! [`EqFilter`] is the sound: the stage each deck runs its samples through
//! on the audio thread, after the fade and before the volume. A peaking
//! filter per band (the "Audio EQ Cookbook"'s, as most equalizers use),
//! in 64-bit arithmetic (the lowest bands, at 32 Hz, lose precision in 32).
//!
//! Moving a slider never clicks: the filter glides to new levels, a little
//! at a time ([`DB_PER_SECOND`]). Off, or with every level at 0 dB, it
//! leaves the samples exactly as they were (and costs nothing).
//!
//! Like the deck, it never allocates or locks once made: its levels arrive
//! by the deck's channel, as a plain value.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::mix::BALANCE_LIMIT;

/// The bands' centre frequencies, in Hz.
pub const BANDS_HZ: [f64; BAND_COUNT] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const BAND_COUNT: usize = 10;

/// The furthest a band or the pre-amp goes, up or down, in dB.
pub const LIMIT_DB: f32 = 15.0;

/// How fast a level glides to a new one: the whole range (30 dB) in 0.1 s.
pub const DB_PER_SECOND: f32 = 300.0;

/// The filters are set again every this many frames, as the levels glide
/// (about 0.7 ms at 48 kHz: small steps, inaudible).
const UPDATE_FRAMES: u32 = 32;

/// Each band's width: an octave (the bands are an octave apart).
const Q: f64 = std::f64::consts::SQRT_2;

/// An equalizer's settings, as the DJ sets them (and as the app keeps them
/// between launches): the pre-amp and each band (lowest first) in dB, the
/// balance and mono. All follow the On/Off switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct EqLevels {
    pub preamp: f32,
    pub bands: [f32; BAND_COUNT],
    /// Toward the left (−100) or the right (+100); 0, the center.
    pub balance: f32,
    /// Left and right mixed into one, played on both.
    pub mono: bool,
}

impl EqLevels {
    /// Every level at 0 dB, centered, not mono: the sound as recorded.
    pub const FLAT: Self = Self {
        preamp: 0.0,
        bands: [0.0; BAND_COUNT],
        balance: 0.0,
        mono: false,
    };

    /// Within the range, the levels to a tenth of a dB and the balance to
    /// a whole step (not a number: 0).
    pub fn clamped(self) -> Self {
        let level = |db: f32| {
            if db.is_finite() {
                (db.clamp(-LIMIT_DB, LIMIT_DB) * 10.0).round() / 10.0
            } else {
                0.0
            }
        };
        let balance = if self.balance.is_finite() {
            self.balance.clamp(-BALANCE_LIMIT, BALANCE_LIMIT).round()
        } else {
            0.0
        };
        Self {
            preamp: level(self.preamp),
            bands: self.bands.map(level),
            balance,
            mono: self.mono,
        }
    }

    pub fn is_flat(&self) -> bool {
        *self == Self::FLAT
    }
}

/// An output's equalizer: its levels, and whether it's on. Off, the
/// levels are kept, and the sound is as recorded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EqState {
    pub on: bool,
    pub levels: EqLevels,
}

impl EqState {
    /// What the sound gets: the levels, on; flat, off.
    pub fn heard(&self) -> EqLevels {
        if self.on { self.levels } else { EqLevels::FLAT }
    }
}

/// One band's filter: its coefficients (already divided by `a0`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefficients {
    /// Passes everything as it is.
    const NONE: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// A peaking filter: `db` around its band (`shape`). A band too near
    /// half the rate (where nothing can be heard of it) is left out.
    fn peaking(shape: Option<Shape>, db: f32) -> Self {
        let Some(Shape { cos, alpha }) = shape else {
            return Self::NONE;
        };
        if db == 0.0 {
            return Self::NONE;
        }
        let a = 10f64.powf(f64::from(db) / 40.0);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: -2.0 * cos / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }
}

/// What a band's filter shares whatever its level: worked out once, from
/// its frequency and the rate (None: too near half the rate to be heard).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    cos: f64,
    alpha: f64,
}

impl Shape {
    fn of(hz: f64, rate: f64) -> Option<Self> {
        if hz >= rate * 0.45 {
            return None;
        }
        let w0 = 2.0 * std::f64::consts::PI * hz / rate;
        let (sin, cos) = w0.sin_cos();
        Some(Self {
            cos,
            alpha: sin / (2.0 * Q),
        })
    }
}

/// One band's memory, for one channel (transposed direct form II).
#[derive(Debug, Clone, Copy, Default)]
struct Memory {
    z1: f64,
    z2: f64,
}

impl Memory {
    fn run(&mut self, c: &Coefficients, x: f64) -> f64 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }

    /// Values too small to hear set to 0: kept, they slow some processors
    /// down (denormal numbers) as the sound dies away.
    fn settle(&mut self) {
        for z in [&mut self.z1, &mut self.z2] {
            if z.abs() < 1e-20 {
                *z = 0.0;
            }
        }
    }
}

/// The equalizer's sound for one output: see the module's notes.
pub struct EqFilter {
    /// Each band's shape, at this rate.
    shapes: [Option<Shape>; BAND_COUNT],
    /// Where the levels are going, and where they are now.
    target: EqLevels,
    now: EqLevels,
    coefficients: [Coefficients; BAND_COUNT],
    /// The pre-amp's gain now, and how much it moves each frame (gliding
    /// frame by frame, not in steps: a step in loudness can be heard).
    preamp: f64,
    preamp_delta: f64,
    /// Each channel's memory of each band.
    memory: Vec<[Memory; BAND_COUNT]>,
    /// The most a level moves in one update.
    step: f32,
    until_update: u32,
    /// Whether it changes the sound at all.
    active: bool,
}

impl EqFilter {
    /// A flat equalizer for `channels` channels at `rate` frames a second
    /// (made off the audio thread: it allocates).
    pub fn new(channels: usize, rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        Self {
            shapes: BANDS_HZ.map(|hz| Shape::of(hz, rate)),
            target: EqLevels::FLAT,
            now: EqLevels::FLAT,
            coefficients: [Coefficients::NONE; BAND_COUNT],
            preamp: 1.0,
            preamp_delta: 0.0,
            memory: vec![[Memory::default(); BAND_COUNT]; channels.max(1)],
            step: (f64::from(DB_PER_SECOND) * f64::from(UPDATE_FRAMES) / rate) as f32,
            until_update: 0,
            active: false,
        }
    }

    /// The levels to glide to (as heard: flat when off). Only the pre-amp
    /// and the bands: the balance and mono are the mix's (`mix.rs`).
    pub fn set(&mut self, levels: EqLevels) {
        self.target = EqLevels {
            balance: 0.0,
            mono: false,
            ..levels.clamped()
        };
        if !self.active && self.target != self.now {
            // From rest: no memory of sound it didn't filter.
            for channel in &mut self.memory {
                *channel = [Memory::default(); BAND_COUNT];
            }
            self.active = true;
        }
        // Toward the new levels from the next frame: the pre-amp stops
        // where it is rather than finish a glide the other way.
        self.preamp_delta = 0.0;
        self.until_update = 0;
    }

    /// Whether it changes the sound at all (for the tests).
    #[cfg(test)]
    fn is_active(&self) -> bool {
        self.active
    }

    /// Called at the start of every frame: moves the levels on, now and then.
    pub fn begin_frame(&mut self) {
        if !self.active {
            return;
        }
        self.preamp += self.preamp_delta;
        if self.until_update > 0 {
            self.until_update -= 1;
            return;
        }
        self.until_update = UPDATE_FRAMES - 1;
        let step = self.step;
        let toward = |now: f32, target: f32| {
            if (target - now).abs() <= step {
                target
            } else {
                now + step.copysign(target - now)
            }
        };
        let moved = self.now != self.target;
        if moved {
            self.now.preamp = toward(self.now.preamp, self.target.preamp);
            for (now, target) in self.now.bands.iter_mut().zip(self.target.bands) {
                *now = toward(*now, target);
            }
            let preamp = 10f64.powf(f64::from(self.now.preamp) / 20.0);
            self.preamp_delta = (preamp - self.preamp) / f64::from(UPDATE_FRAMES);
            for ((c, shape), db) in (self.coefficients.iter_mut())
                .zip(self.shapes)
                .zip(self.now.bands)
            {
                *c = Coefficients::peaking(shape, db);
            }
        }
        for channel in &mut self.memory {
            channel.iter_mut().for_each(Memory::settle);
        }
        if !moved {
            self.preamp_delta = 0.0;
            // There, and flat: nothing more to do until the levels change.
            if self.now.is_flat() {
                self.preamp = 1.0;
                self.active = false;
            }
        }
    }

    /// One sample of `channel`, through the pre-amp and the bands.
    pub fn process(&mut self, channel: usize, sample: f32) -> f32 {
        if !self.active {
            return sample;
        }
        let Some(memory) = self.memory.get_mut(channel) else {
            return sample;
        };
        let mut x = f64::from(sample) * self.preamp;
        for (m, c) in memory.iter_mut().zip(&self.coefficients) {
            x = m.run(c, x);
        }
        x as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A sine of `hz` through `filter` (mono) for a second, then its
    /// loudness over the next tenth of a second, against the sine's own:
    /// the filter's gain at `hz`, in dB.
    fn gain_at(filter: &mut EqFilter, hz: f64) -> f64 {
        gain_at_rate(filter, hz, RATE)
    }

    fn gain_at_rate(filter: &mut EqFilter, hz: f64, rate: u32) -> f64 {
        let sine =
            |n: usize| (2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(rate)).sin() as f32;
        let total = rate as usize + rate as usize / 10;
        let (mut heard, mut played) = (0.0, 0.0);
        for n in 0..total {
            filter.begin_frame();
            let x = sine(n);
            let y = filter.process(0, x);
            if n >= rate as usize {
                heard += f64::from(y) * f64::from(y);
                played += f64::from(x) * f64::from(x);
            }
        }
        10.0 * (heard / played).log10()
    }

    fn with_band(band: usize, db: f32) -> EqLevels {
        let mut levels = EqLevels::FLAT;
        levels.bands[band] = db;
        levels
    }

    #[test]
    fn flat_leaves_the_samples_exactly_as_they_were() {
        let mut filter = EqFilter::new(2, RATE);
        for x in [0.5, -0.25, 0.123_456_79] {
            filter.begin_frame();
            assert_eq!(filter.process(0, x), x);
            assert_eq!(filter.process(1, x), x);
        }
        assert!(!filter.is_active());
    }

    #[test]
    fn a_band_raises_its_own_frequencies_and_leaves_the_far_ones() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(with_band(5, 12.0)); // 1 kHz
        let at_1k = gain_at(&mut filter, 1000.0);
        assert!((at_1k - 12.0).abs() < 0.2, "{at_1k} dB at 1 kHz");
        let at_125 = gain_at(&mut filter, 125.0);
        assert!(at_125.abs() < 0.5, "{at_125} dB at 125 Hz");

        // Down too; and the lowest band, where precision matters most.
        let mut filter = EqFilter::new(1, RATE);
        filter.set(with_band(0, -15.0));
        let at_32 = gain_at(&mut filter, 32.0);
        assert!((at_32 + 15.0).abs() < 0.3, "{at_32} dB at 32 Hz");
    }

    #[test]
    fn the_preamp_turns_everything_up_or_down() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(EqLevels {
            preamp: -6.0,
            ..EqLevels::FLAT
        });
        for hz in [64.0, 1000.0, 8000.0] {
            let gain = gain_at(&mut filter, hz);
            assert!((gain + 6.0).abs() < 0.05, "{gain} dB at {hz} Hz");
        }
    }

    #[test]
    fn a_change_glides_never_jumps_and_back_to_flat_it_rests() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(EqLevels {
            preamp: 15.0,
            ..EqLevels::FLAT
        });
        let mut last = 1.0f32;
        // 0.025 s: half the way, in small steps.
        for _ in 0..RATE / 40 {
            filter.begin_frame();
            let y = filter.process(0, 1.0);
            assert!(y >= last && y - last < 0.01, "{last} → {y}");
            last = y;
        }
        let half_way = 10f32.powf(7.5 / 20.0);
        assert!((last - half_way).abs() < 0.1, "{last}");
        // Off again: it glides back, then leaves the sound alone.
        filter.set(EqLevels::FLAT);
        for _ in 0..RATE / 5 {
            filter.begin_frame();
            filter.process(0, 0.5);
        }
        assert!(!filter.is_active());
        assert_eq!(filter.process(0, 0.5), 0.5);
    }

    #[test]
    fn at_44_1_khz_too() {
        let mut filter = EqFilter::new(1, 44_100);
        filter.set(with_band(9, 9.0)); // 16 kHz, near the top
        let gain = gain_at_rate(&mut filter, 16_000.0, 44_100);
        assert!((gain - 9.0).abs() < 0.3, "{gain} dB at 16 kHz");
    }

    #[test]
    fn a_glide_turned_back_halfway_never_overshoots() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(EqLevels {
            preamp: 12.0,
            ..EqLevels::FLAT
        });
        for _ in 0..RATE / 40 {
            filter.begin_frame();
            filter.process(0, 1.0);
        }
        filter.set(EqLevels::FLAT);
        let mut last = filter.process(0, 1.0);
        for _ in 0..RATE / 5 {
            filter.begin_frame();
            let y = filter.process(0, 1.0);
            assert!(y <= last + 1e-6 && y >= 1.0 - 1e-6, "{last} → {y}");
            last = y;
        }
        assert!(!filter.is_active());
    }

    #[test]
    fn the_ring_of_a_boost_dies_away_to_exactly_nothing() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(with_band(0, 15.0));
        gain_at(&mut filter, 32.0);
        // Silence: within two seconds the filter's memory is exactly 0
        // (the lowest band rings longest).
        let mut last = 1.0;
        for _ in 0..2 * RATE {
            filter.begin_frame();
            last = filter.process(0, 0.0);
        }
        assert_eq!(last, 0.0);
        assert!(filter.memory[0].iter().all(|m| m.z1 == 0.0 && m.z2 == 0.0));
    }

    #[test]
    fn each_channel_is_filtered_on_its_own() {
        let mut filter = EqFilter::new(2, RATE);
        filter.set(with_band(3, 10.0));
        for _ in 0..RATE / 5 {
            filter.begin_frame();
            filter.process(0, 0.0);
            filter.process(1, 0.0);
        }
        // An impulse on the left only: the right stays silent.
        filter.begin_frame();
        assert_ne!(filter.process(0, 1.0), 0.0);
        assert_eq!(filter.process(1, 0.0), 0.0);
        // A channel the filter doesn't have passes as it is.
        assert_eq!(filter.process(5, 0.3), 0.3);
    }

    #[test]
    fn a_band_beyond_what_the_rate_can_hold_is_left_out() {
        // 16 kHz at 22,050 frames a second: above half the rate.
        assert_eq!(Shape::of(16_000.0, 22_050.0), None);
        assert_eq!(Coefficients::peaking(None, 10.0), Coefficients::NONE);
        let shape = Shape::of(16_000.0, 48_000.0);
        assert_ne!(Coefficients::peaking(shape, 10.0), Coefficients::NONE);
        assert_eq!(Coefficients::peaking(shape, 0.0), Coefficients::NONE);
    }

    #[test]
    fn levels_are_kept_in_range_to_a_tenth_of_a_db() {
        let wild = EqLevels {
            preamp: f32::NAN,
            bands: [
                20.0,
                -40.0,
                3.16,
                -2.06,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                f32::INFINITY,
            ],
            balance: 140.4,
            mono: true,
        };
        let kept = wild.clamped();
        assert_eq!(kept.preamp, 0.0);
        assert_eq!(&kept.bands[..4], [15.0, -15.0, 3.2, -2.1]);
        assert_eq!(kept.bands[9], 0.0);
        assert_eq!((kept.balance, kept.mono), (100.0, true));
        let balance = |b: f32| {
            EqLevels {
                balance: b,
                ..EqLevels::FLAT
            }
            .clamped()
            .balance
        };
        assert_eq!([balance(-33.6), balance(f32::NAN)], [-34.0, 0.0]);
        assert!(EqLevels::FLAT.is_flat());
        assert!(!kept.is_flat());
    }

    #[test]
    fn off_the_sound_is_as_recorded_and_the_levels_kept() {
        // The balance and mono too (the owner's, 2026-12-24).
        let levels = EqLevels {
            balance: 30.0,
            mono: true,
            ..with_band(2, 4.0)
        };
        let off = EqState { on: false, levels };
        assert_eq!(off.heard(), EqLevels::FLAT);
        assert_eq!(EqState { on: true, ..off }.heard(), levels);
    }

    #[test]
    fn levels_kept_before_the_balance_and_mono_are_read_centered_and_not_mono() {
        let read: EqLevels =
            serde_json::from_str(r#"{"preamp": -2.0, "bands": [0,0,0,0,0,0,0,0,0,3]}"#).unwrap();
        assert_eq!(
            read,
            EqLevels {
                preamp: -2.0,
                ..with_band(9, 3.0)
            }
        );
    }

    #[test]
    fn the_filter_leaves_the_balance_and_mono_to_the_mix() {
        let mut filter = EqFilter::new(1, RATE);
        filter.set(EqLevels {
            balance: 100.0,
            mono: true,
            ..EqLevels::FLAT
        });
        filter.begin_frame();
        assert!(!filter.is_active());
        assert_eq!(filter.process(0, 0.5), 0.5);
    }
}
