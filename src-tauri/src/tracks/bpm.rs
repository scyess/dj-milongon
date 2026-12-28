//! "Find BpM" (milestone 21): a track's tempo, in beats per minute, worked
//! out from its audio, as Mixxx's default analyser (Queen Mary's tempo
//! tracker) counts it: every beat, its choice leaning towards about 120
//! BPM, so a tango comes out at about 120–130 whichever app wrote its tag.
//! A vals is counted on its 1-2-3 (about 160–220 BPM) instead: the audio
//! alone can't tell it from a tango's or a milonga's beat, so its genre
//! says so (the owner's, 2026-12-28: the only genre used as a clue).
//!
//! How: the audio decoded as it's played (`decode.rs`), mixed to mono; its
//! spectrum every 512 samples (in a 1024-sample window); how strongly new
//! sound begins in each (the spectral flux: each frequency's rise in
//! loudness, summed), less its local mean; how well that curve repeats at
//! each lag (its autocorrelation), summed over the lag's multiples (a comb:
//! a beat repeats every 2, 3 and 4 beats too), weighted towards the usual
//! pulse; the best lag refined between frames. Tested on the owner's files
//! against Mixxx's tags (2026-12-28): tangos within about 2 BPM, milongas
//! at 90–120, valses at 160–220, as the owner counts them.
//! `examples/bpm.rs` measures files and folders, to compare.

use std::f32::consts::PI;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rodio::Source;
use thiserror::Error;

use super::decode;

/// Samples per spectrum, and between spectra (at 44.1 kHz: 23 ms windows,
/// every 11.6 ms), as Queen Mary's tempo tracker uses.
const WINDOW: usize = 1024;
const HOP: usize = 512;

/// The slowest and fastest beats looked for (BPM; the fastest, a vals's
/// 1-2-3).
const SLOWEST: f32 = 40.0;
const FASTEST: f32 = 225.0;

/// Where the weighting peaks (BPM): Mixxx's 120.
const USUAL_PULSE: f32 = 120.0;

/// A beat found faster than this (BPM: a milonga's, counted at another
/// level) looks for a slower pulse, at ½ or ⅔ of it, to report…
const FOLD_ABOVE: f32 = 145.0;
/// …if that scores nearly as well (of the faster one's score).
const FOLD_SCORE: f32 = 0.8;

/// A vals's 1-2-3: from 150 BPM to [`FASTEST`], leaning towards 190.
const VALS_SLOWEST: f32 = 150.0;
const VALS_PULSE: f32 = 190.0;

/// The shortest track measured (seconds): its beat needs to repeat often.
const SHORTEST_S: f32 = 10.0;

/// How long the local mean subtracted from the onsets spans, either side
/// (seconds).
const MEAN_SPAN_S: f32 = 0.26;

/// How often (in spectra) measuring looks at Cancel: about every 3 s of
/// audio.
const STOP_EVERY: usize = 256;

/// How a track's beat is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counting {
    /// Every beat, leaning towards 120 BPM: a tango's, a milonga's.
    Beats,
    /// A vals's 1-2-3 (about 160–220 BPM), not its bar.
    Vals,
}

impl Counting {
    /// How a track of `genre` is counted: a vals ("Vals", "VALS", "Valses",
    /// "Vals criollo", "Valse", "Waltz", "Walzer") on its 1-2-3; any other
    /// genre, or none, by its beat.
    pub fn for_genre(genre: Option<&str>) -> Self {
        let vals = genre.is_some_and(|genre| {
            genre
                .split(|c: char| !c.is_alphanumeric())
                .map(str::to_lowercase)
                .any(|word| {
                    ["vals", "valz", "walz", "waltz"]
                        .iter()
                        .any(|start| word.starts_with(start))
                })
        });
        if vals { Self::Vals } else { Self::Beats }
    }
}

/// Why a track's BPM wasn't found.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum BpmError {
    /// The file couldn't be decoded: why (`decode::open`'s sentence).
    #[error("{0}")]
    Decode(String),
    #[error("it's too short to find its beat")]
    TooShort,
    #[error("no beat was found in it")]
    NoBeat,
    /// Cancel was pressed while it was measured.
    #[error("stopped")]
    Stopped,
}

/// The tempo of the file at `path`, in BPM (with decimals), counted as
/// `counting` says. `stop`, once set, stops it within a moment (Cancel).
pub fn measure(path: &Path, counting: Counting, stop: &AtomicBool) -> Result<f32, BpmError> {
    let decoder = decode::open(path).map_err(BpmError::Decode)?;
    let channels = usize::from(decoder.channels().get());
    let fps = decoder.sample_rate().get() as f32 / HOP as f32;
    let flux = spectral_flux(decoder, channels, stop)?;
    tempo(&onsets(&flux, fps), fps, counting)
}

/// A BPM as a tag keeps it: rounded, from 1 to 999 (as `tags.rs` reads one).
pub fn whole_bpm(bpm: f32) -> u16 {
    // Clamped first: the cast can't truncate (like a checked Java `(int)`).
    bpm.round().clamp(1.0, 999.0) as u16
}

/// How strongly new sound begins in each window of `samples` (interleaved,
/// `channels` to a frame), every [`HOP`] frames: each frequency's rise in
/// loudness since the window before, summed. Looks at `stop` as it goes.
fn spectral_flux(
    samples: impl Iterator<Item = f32>,
    channels: usize,
    stop: &AtomicBool,
) -> Result<Vec<f32>, BpmError> {
    let channels = channels.max(1);
    let mut spectrum = Spectrum::new();
    let mut window: Vec<f32> = Vec::with_capacity(WINDOW);
    let mut flux = Vec::new();
    let (mut sum, mut taken) = (0.0, 0);
    for sample in samples {
        sum += sample;
        taken += 1;
        if taken < channels {
            continue;
        }
        // Mono: the frame's channels averaged.
        window.push(sum / channels as f32);
        (sum, taken) = (0.0, 0);
        if window.len() == WINDOW {
            flux.push(spectrum.rise(&window));
            window.drain(..HOP);
            if flux.len() % STOP_EVERY == 0 && stop.load(Ordering::Relaxed) {
                return Err(BpmError::Stopped);
            }
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err(BpmError::Stopped);
    }
    Ok(flux)
}

/// `flux` less its local mean (about half a second around each frame, at
/// `fps` frames a second): what rises above it, the onsets.
fn onsets(flux: &[f32], fps: f32) -> Vec<f32> {
    let half = (fps * MEAN_SPAN_S).round() as usize;
    // Running sums, so each mean is quick (`sums[i]`: the first i frames').
    // `scan` carries the total along, as a loop's variable would.
    let sums: Vec<f64> = std::iter::once(0.0)
        .chain(flux.iter().scan(0.0, |total, value| {
            *total += f64::from(*value);
            Some(*total)
        }))
        .collect();
    (0..flux.len())
        .map(|i| {
            let (from, to) = (i.saturating_sub(half), (i + half + 1).min(flux.len()));
            let mean = (sums[to] - sums[from]) / (to - from) as f64;
            (flux[i] - mean as f32).max(0.0)
        })
        .collect()
}

/// The tempo `onsets` repeat at (`fps`: frames a second), in BPM: their
/// autocorrelation, summed over each lag's multiples, weighted towards the
/// usual pulse (a Rayleigh curve, as Queen Mary's tracker and Mixxx lean);
/// a fast beat folded to a slower pulse that scores nearly as well; a vals
/// on its 1-2-3; the best lag refined between frames.
fn tempo(onsets: &[f32], fps: f32, counting: Counting) -> Result<f32, BpmError> {
    let lag_of = |bpm: f32| fps * 60.0 / bpm;
    let max_lag = lag_of(SLOWEST) as usize;
    // Rounded up: no faster than FASTEST (and one lag below it to refine from).
    let min_lag = (lag_of(FASTEST).ceil() as usize).max(2);
    if (onsets.len() as f32) < SHORTEST_S * fps || max_lag < min_lag + 2 {
        return Err(BpmError::TooShort);
    }
    // Enough for the comb's fourth multiple of the slowest beat.
    let acf: Vec<f32> = (0..=max_lag * 5)
        .map(|lag| {
            if lag >= onsets.len() {
                return 0.0;
            }
            let sum: f32 = onsets.iter().zip(&onsets[lag..]).map(|(a, b)| a * b).sum();
            sum / (onsets.len() - lag) as f32
        })
        .collect();
    let comb = |lag: usize| -> f32 {
        let mut total = 0.0;
        for a in 1..=4usize {
            // The a-th multiple, give or take a frame for each beat in it.
            let spread = a as isize - 1;
            for b in -spread..=spread {
                let at = (a * lag) as isize + b;
                if let Some(value) = usize::try_from(at).ok().and_then(|at| acf.get(at)) {
                    total += value / (2 * a - 1) as f32;
                }
            }
        }
        total
    };
    let usual = rayleigh(lag_of(USUAL_PULSE));
    // Below `min_lag` too, which isn't chosen: the fastest beat refines from it.
    let combs: Vec<f32> = (0..=max_lag)
        .map(|lag| if lag == 0 { 0.0 } else { comb(lag) })
        .collect();
    let scores: Vec<f32> = combs
        .iter()
        .enumerate()
        .map(|(lag, comb)| comb * usual(lag as f32))
        .collect();
    let best_of = |lags: std::ops::Range<usize>, score: &dyn Fn(usize) -> f32| {
        lags.max_by(|a, b| score(*a).total_cmp(&score(*b)))
    };
    let first = best_of(min_lag..max_lag, &|lag| scores[lag]).unwrap_or(min_lag);
    let best = match counting {
        // The 1-2-3: the strongest pulse from 150 BPM to FASTEST, leaning
        // towards 190.
        Counting::Vals => {
            let vals = rayleigh(lag_of(VALS_PULSE));
            let slowest = (lag_of(VALS_SLOWEST) as usize).min(max_lag - 1);
            best_of(min_lag..slowest + 1, &|lag| combs[lag] * vals(lag as f32)).unwrap_or(first)
        }
        // A milonga's (or a tango's) rhythm counted at a faster level: the
        // slower pulse at ½ or ⅔ of it, if it scores nearly as well (the
        // best of the lags around it).
        Counting::Beats if 60.0 * fps / first as f32 > FOLD_ABOVE => {
            let near = |lag: f32| {
                let at = lag.round() as usize;
                best_of(at.saturating_sub(2)..(at + 3).min(max_lag), &|l| scores[l]).unwrap_or(at)
            };
            [near(first as f32 * 2.0), near(first as f32 * 1.5)]
                .into_iter()
                .filter(|&lag| lag < max_lag && scores[lag] >= FOLD_SCORE * scores[first])
                .max_by(|a, b| scores[*a].total_cmp(&scores[*b]))
                .unwrap_or(first)
        }
        Counting::Beats => first,
    };
    // Nothing repeats: silence. (False for a NaN too.)
    let repeats = combs[best] > 1e-6;
    if !repeats {
        return Err(BpmError::NoBeat);
    }
    // Between frames: the parabola through the best and its neighbours.
    let (l, c, r) = (combs[best - 1], combs[best], combs[best + 1]);
    let curve = l - 2.0 * c + r;
    let shift = if curve < 0.0 {
        0.5 * (l - r) / curve
    } else {
        0.0
    };
    Ok(60.0 * fps / (best as f32 + shift.clamp(-0.5, 0.5)))
}

/// A Rayleigh curve peaking at `peak` (a lag): how much a lag's score
/// counts.
fn rayleigh(peak: f32) -> impl Fn(f32) -> f32 {
    move |lag| lag / (peak * peak) * (-(lag * lag) / (2.0 * peak * peak)).exp()
}

/// A window's spectrum, made again for each window (its tables made once).
struct Spectrum {
    hann: Vec<f32>,
    /// cos and sin of 2πk/WINDOW, for the FFT's twiddles.
    cos: Vec<f32>,
    sin: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Each frequency's loudness in the window before.
    previous: Vec<f32>,
}

impl Spectrum {
    fn new() -> Self {
        let turn = |i: usize| 2.0 * PI * i as f32 / WINDOW as f32;
        Self {
            hann: (0..WINDOW).map(|i| 0.5 - 0.5 * turn(i).cos()).collect(),
            cos: (0..WINDOW / 2).map(|k| turn(k).cos()).collect(),
            sin: (0..WINDOW / 2).map(|k| turn(k).sin()).collect(),
            re: vec![0.0; WINDOW],
            im: vec![0.0; WINDOW],
            previous: vec![0.0; WINDOW / 2],
        }
    }

    /// How much louder each frequency of `window` (mono, [`WINDOW`]
    /// samples) is than in the window before, summed (log loudness, so a
    /// quiet passage's onsets count too).
    fn rise(&mut self, window: &[f32]) -> f32 {
        // `zip` walks the lists side by side, as one index would.
        for ((re, sample), hann) in self.re.iter_mut().zip(window).zip(&self.hann) {
            *re = sample * hann;
        }
        self.im.fill(0.0);
        self.fft();
        let mut rise = 0.0;
        for bin in 0..WINDOW / 2 {
            let magnitude = self.re[bin].hypot(self.im[bin]);
            let level = (1.0 + 100.0 * magnitude).ln();
            rise += (level - self.previous[bin]).max(0.0);
            self.previous[bin] = level;
        }
        rise
    }

    /// The window's FFT, in place (radix 2).
    fn fft(&mut self) {
        let (re, im) = (&mut self.re, &mut self.im);
        let n = re.len();
        // Bit-reversed order.
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    // e^(-2πik/len)
                    let (c, s) = (self.cos[k * step], -self.sin[k * step]);
                    let (a, b) = (start + k, start + k + len / 2);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len <<= 1;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// `seconds` of clicks (short bursts of noise, fading) at `bpm`, mono,
    /// at [`RATE`]: each `accent`-th one (from the first) louder, the rest
    /// at `soft` of its loudness.
    pub(crate) fn clicks(bpm: f32, seconds: f32, accent: usize, soft: f32) -> Vec<f32> {
        let mut samples = vec![0.0f32; (seconds * RATE as f32) as usize];
        let every = 60.0 * RATE as f32 / bpm;
        let length = RATE as usize / 50; // 20 ms
        // A fixed pseudo-random noise (the same every run).
        let mut seed: u32 = 12_345;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        let mut beat = 0;
        loop {
            let start = (beat as f32 * every) as usize;
            if start >= samples.len() {
                break;
            }
            let loud = if beat % accent == 0 { 0.8 } else { 0.8 * soft };
            for i in 0..length.min(samples.len() - start) {
                let fade = 1.0 - i as f32 / length as f32;
                samples[start + i] = loud * fade * noise();
            }
            beat += 1;
        }
        samples
    }

    fn bpm_of(samples: &[f32], counting: Counting) -> Result<f32, BpmError> {
        let flux = spectral_flux(samples.iter().copied(), 1, &AtomicBool::new(false))?;
        let fps = RATE as f32 / HOP as f32;
        tempo(&onsets(&flux, fps), fps, counting)
    }

    fn near(found: f32, bpm: f32) -> bool {
        (found - bpm).abs() <= 1.0
    }

    #[test]
    fn a_steady_beat_is_found() {
        for bpm in [64.0, 120.0, 128.0] {
            let found = bpm_of(&clicks(bpm, 20.0, 1, 1.0), Counting::Beats).unwrap();
            assert!(near(found, bpm), "{bpm}: found {found}");
        }
    }

    #[test]
    fn a_fast_beat_with_a_strong_slower_pulse_is_counted_at_the_pulse() {
        // A milonga's: every other beat strong.
        let found = bpm_of(&clicks(200.0, 20.0, 2, 0.5), Counting::Beats).unwrap();
        assert!(near(found, 100.0), "found {found}");
    }

    #[test]
    fn a_vals_is_counted_on_its_1_2_3_only_when_its_genre_says_so() {
        let vals = clicks(190.0, 20.0, 3, 0.4);
        let counted = bpm_of(&vals, Counting::Vals).unwrap();
        assert!(near(counted, 190.0), "found {counted}");
        let otherwise = bpm_of(&vals, Counting::Beats).unwrap();
        assert!(otherwise < FOLD_ABOVE, "found {otherwise}");
    }

    #[test]
    fn a_vals_genre_is_told_by_its_name_in_any_language_and_case() {
        for genre in [
            "Vals",
            "VALS",
            "vals criollo",
            "Valses",
            "Valse",
            "Waltz",
            "Walzer",
        ] {
            assert_eq!(Counting::for_genre(Some(genre)), Counting::Vals, "{genre}");
        }
        for genre in [
            None,
            Some(""),
            Some("Tango"),
            Some("Milonga"),
            Some("Canción"),
        ] {
            assert_eq!(Counting::for_genre(genre), Counting::Beats, "{genre:?}");
        }
    }

    #[test]
    fn a_short_track_or_silence_has_no_beat_found() {
        assert_eq!(
            bpm_of(&clicks(120.0, 5.0, 1, 1.0), Counting::Beats),
            Err(BpmError::TooShort)
        );
        let silence = vec![0.0; 20 * RATE as usize];
        assert_eq!(bpm_of(&silence, Counting::Beats), Err(BpmError::NoBeat));
        assert_eq!(bpm_of(&silence, Counting::Vals), Err(BpmError::NoBeat));
    }

    #[test]
    fn cancel_stops_measuring() {
        let samples = clicks(120.0, 20.0, 1, 1.0);
        let stopped = spectral_flux(samples.into_iter(), 1, &AtomicBool::new(true));
        assert_eq!(stopped, Err(BpmError::Stopped));
    }

    #[test]
    fn stereo_is_measured_as_mono() {
        let stereo: Vec<f32> = clicks(120.0, 20.0, 1, 1.0)
            .into_iter()
            .flat_map(|s| [s, s])
            .collect();
        let flux = spectral_flux(stereo.into_iter(), 2, &AtomicBool::new(false)).unwrap();
        let fps = RATE as f32 / HOP as f32;
        let found = tempo(&onsets(&flux, fps), fps, Counting::Beats).unwrap();
        assert!(near(found, 120.0), "found {found}");
    }

    /// A WAV file of `samples` (mono, 16-bit, at [`RATE`]) at `path`.
    pub(crate) fn write_wav(path: &Path, samples: &[f32]) {
        let data = u32::try_from(samples.len() * 2).unwrap();
        let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_files_beat_is_measured_and_a_file_that_cant_be_decoded_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clicks.wav");
        write_wav(&path, &clicks(126.0, 15.0, 1, 1.0));
        let stop = AtomicBool::new(false);
        let found = measure(&path, Counting::Beats, &stop).unwrap();
        assert_eq!(whole_bpm(found), 126, "found {found}");
        let missing = dir.path().join("none.wav");
        assert_eq!(
            measure(&missing, Counting::Beats, &stop),
            Err(BpmError::Decode("the file is missing".into()))
        );
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.mp3");
        assert_eq!(
            measure(&fixture, Counting::Beats, &stop),
            Err(BpmError::TooShort),
            "a second of sound"
        );
    }

    #[test]
    fn a_bpm_is_kept_as_a_whole_number_within_what_tags_hold() {
        assert_eq!(whole_bpm(126.4), 126);
        assert_eq!(whole_bpm(126.5), 127);
        assert_eq!(whole_bpm(0.2), 1);
        assert_eq!(whole_bpm(5000.0), 999);
    }
}
