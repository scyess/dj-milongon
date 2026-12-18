//! Measuring the silence at the start and end of a file, for the "Minimum
//! gap" setting: only the silence that's missing is added after a track.
//!
//! Nothing is ever trimmed, so a wrong measurement can only make a gap a
//! little longer or shorter than asked; it can't cut into the music. The
//! threshold is deliberately low: surface noise on transfers from 78s counts
//! as sound, so such tracks get the full gap added.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rodio::{Decoder, Source};

/// A window quieter than this (RMS, in dB below full scale) is silence.
const SILENCE_DB: f32 = -50.0;
/// Loudness is measured over windows this long.
const WINDOW: Duration = Duration::from_millis(20);
/// How far into each end of the file to look. Longer silences count as this long.
pub const MAX_SCAN: Duration = Duration::from_secs(10);

/// The silence at each end of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub leading: Duration,
    pub trailing: Duration,
}

/// Measures the silence at a file's ends. A trait so the player can be
/// tested without audio files.
pub trait SilenceMeter: Send + Sync {
    /// `None` if the file can't be measured (then a minimum gap adds all of
    /// its silence).
    fn measure(&self, path: &str) -> Option<Edges>;
}

/// Measures files on disk.
pub struct FileSilence;

impl SilenceMeter for FileSilence {
    fn measure(&self, path: &str) -> Option<Edges> {
        measure(path).ok()
    }
}

/// What's known of each file's silence (`None`: it couldn't be measured).
type Known = HashMap<String, Option<Edges>>;

/// Each file's silence, measured once, ahead of time where it can be: a
/// thread of its own measures the files it's given (`prefetch`), so the
/// player, which asks at each track change while holding the locks the
/// controls also need, finds the answer waiting instead of reading the file
/// then (owner's request, 2026-12-18). Its own small lock is held only to
/// look up or note a result, never while a file is read, and never while
/// taking another.
pub struct SilenceCache {
    meter: Arc<dyn SilenceMeter>,
    known: Arc<Mutex<Known>>,
    /// Files already given to the thread (not to ask twice).
    asked: HashSet<String>,
    /// To the measuring thread; it ends when this goes (with the player),
    /// once it has measured what it was given.
    ahead: Sender<String>,
}

impl SilenceCache {
    pub fn new(meter: Box<dyn SilenceMeter>) -> Self {
        let meter: Arc<dyn SilenceMeter> = Arc::from(meter);
        let known = Arc::new(Mutex::new(Known::new()));
        let (ahead, files) = channel::<String>();
        let (worker_meter, worker_known) = (Arc::clone(&meter), Arc::clone(&known));
        // If the thread can't start, the sends fail and `edges` measures
        // each file when it's needed, as before.
        let _ = std::thread::Builder::new()
            .name("silence".into())
            .spawn(move || {
                for path in files {
                    if lock(&worker_known).contains_key(&path) {
                        continue;
                    }
                    // Read with no lock held. Only a success is kept: a file
                    // not there yet (a drive plugged in later) is measured
                    // again when it's played (`edges`).
                    if let Some(edges) = worker_meter.measure(&path) {
                        lock(&worker_known).insert(path, Some(edges));
                    }
                }
            });
        Self {
            meter,
            known,
            asked: HashSet::new(),
            ahead,
        }
    }

    /// Measures these files ahead of time, on the cache's thread (those not
    /// known or asked for already).
    pub fn prefetch<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        for path in paths {
            if !self.asked.contains(path) && !lock(&self.known).contains_key(path) {
                self.asked.insert(path.to_owned());
                // Fails only if the thread is gone: `edges` measures then.
                let _ = self.ahead.send(path.to_owned());
            }
        }
    }

    /// A file's silence: as measured ahead of time, or now if it wasn't yet
    /// (a file played as soon as it was added, say).
    pub fn edges(&mut self, path: &str) -> Option<Edges> {
        if let Some(known) = lock(&self.known).get(path) {
            return *known;
        }
        let measured = self.meter.measure(path);
        lock(&self.known).insert(path.to_owned(), measured);
        measured
    }
}

/// The lock, even if a panic elsewhere poisoned it: plain data, never left
/// half-changed.
fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Measures a file. Reads only its first and last few seconds when the
/// format can seek, which every supported format does.
pub fn measure(path: &str) -> Result<Edges, String> {
    let open = || -> Result<Decoder<BufReader<File>>, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        Decoder::try_from(file).map_err(|e| e.to_string())
    };

    let start = open()?;
    let (channels, rate) = (start.channels().get(), start.sample_rate().get());
    let duration = start.total_duration();
    let leading = leading_silence(start, channels, rate);

    let mut end = open()?;
    if let Some(duration) = duration {
        let skip = duration.saturating_sub(MAX_SCAN);
        // If seeking fails, the whole file is read: slower, same result.
        if skip > Duration::ZERO {
            let _ = end.try_seek(skip);
        }
    }
    let trailing = trailing_silence(end, channels, rate);
    Ok(Edges { leading, trailing })
}

/// Window loudness as RMS in dB below full scale.
fn rms_db(sum_of_squares: f32, samples: usize) -> f32 {
    if samples == 0 {
        return f32::NEG_INFINITY;
    }
    let rms = (sum_of_squares / samples as f32).sqrt();
    20.0 * rms.max(1e-10).log10()
}

fn window_samples(channels: u16, rate: u32) -> usize {
    ((u64::from(rate) * WINDOW.as_millis() as u64 / 1000) as usize * usize::from(channels)).max(1)
}

fn frames_to_duration(samples: usize, channels: u16, rate: u32) -> Duration {
    let frames = samples as f64 / f64::from(channels.max(1));
    Duration::from_secs_f64(frames / f64::from(rate.max(1)))
}

/// The silence before the first window that isn't silent (up to [`MAX_SCAN`]).
pub fn leading_silence(samples: impl Iterator<Item = f32>, channels: u16, rate: u32) -> Duration {
    let window = window_samples(channels, rate);
    let limit = frames_limit(channels, rate);
    let mut silent = 0usize;
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for sample in samples.take(limit) {
        sum += sample * sample;
        count += 1;
        if count == window {
            if rms_db(sum, count) > SILENCE_DB {
                return frames_to_duration(silent, channels, rate);
            }
            silent += count;
            sum = 0.0;
            count = 0;
        }
    }
    // Silent to the end of what was read (a partial last window counts too,
    // unless it's loud).
    if count > 0 && rms_db(sum, count) <= SILENCE_DB {
        silent += count;
    }
    frames_to_duration(silent, channels, rate)
}

/// The silence after the last window that isn't silent, reading `samples`
/// (the end of a file) to the end. Up to [`MAX_SCAN`].
pub fn trailing_silence(samples: impl Iterator<Item = f32>, channels: u16, rate: u32) -> Duration {
    let window = window_samples(channels, rate);
    let mut silent = 0usize; // since the last loud window
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for sample in samples {
        sum += sample * sample;
        count += 1;
        if count == window {
            if rms_db(sum, count) > SILENCE_DB {
                silent = 0;
            } else {
                silent += count;
            }
            sum = 0.0;
            count = 0;
        }
    }
    if count > 0 {
        if rms_db(sum, count) > SILENCE_DB {
            silent = 0;
        } else {
            silent += count;
        }
    }
    frames_to_duration(silent, channels, rate).min(MAX_SCAN)
}

fn frames_limit(channels: u16, rate: u32) -> usize {
    (MAX_SCAN.as_secs() as usize) * rate as usize * usize::from(channels)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const RATE: u32 = 1000;

    /// `ms` milliseconds of mono samples at `level`.
    fn tone(level: f32, ms: usize) -> Vec<f32> {
        // Alternating signs: a loud signal with no DC offset.
        (0..ms)
            .map(|i| if i % 2 == 0 { level } else { -level })
            .collect()
    }

    fn join(parts: &[Vec<f32>]) -> Vec<f32> {
        parts.concat()
    }

    fn ms(d: Duration) -> u128 {
        d.as_millis()
    }

    #[test]
    fn measures_silence_at_both_ends() {
        let audio = join(&[tone(0.0, 300), tone(0.5, 1000), tone(0.0, 700)]);
        assert_eq!(ms(leading_silence(audio.iter().copied(), 1, RATE)), 300);
        assert_eq!(ms(trailing_silence(audio.iter().copied(), 1, RATE)), 700);
    }

    #[test]
    fn quiet_noise_is_silence_but_surface_noise_is_not() {
        // -60 dB: silence. -40 dB (loud surface noise): sound.
        let hiss = join(&[tone(0.001, 200), tone(0.5, 100)]);
        assert_eq!(ms(leading_silence(hiss.iter().copied(), 1, RATE)), 200);
        let crackle = join(&[tone(0.01, 200), tone(0.5, 100)]);
        assert_eq!(ms(leading_silence(crackle.iter().copied(), 1, RATE)), 0);
    }

    #[test]
    fn music_from_the_first_moment_has_no_silence() {
        let audio = tone(0.5, 500);
        assert_eq!(
            leading_silence(audio.iter().copied(), 1, RATE),
            Duration::ZERO
        );
        assert_eq!(
            trailing_silence(audio.iter().copied(), 1, RATE),
            Duration::ZERO
        );
    }

    #[test]
    fn counts_stereo_frames_not_samples() {
        // 200 ms of stereo silence = 400 samples.
        let audio = join(&[vec![0.0; 400], tone(0.5, 200)]);
        assert_eq!(ms(leading_silence(audio.iter().copied(), 2, RATE)), 200);
    }

    #[test]
    fn long_silences_count_only_up_to_the_scan_limit() {
        let audio = join(&[tone(0.0, 15_000), tone(0.5, 100)]);
        assert_eq!(leading_silence(audio.iter().copied(), 1, RATE), MAX_SCAN);
        let audio = join(&[tone(0.5, 100), tone(0.0, 15_000)]);
        assert_eq!(trailing_silence(audio.iter().copied(), 1, RATE), MAX_SCAN);
    }

    /// Writes a 16-bit mono WAV at 8 kHz.
    fn write_wav(path: &std::path::Path, samples: &[f32]) {
        let rate: u32 = 8000;
        let data: Vec<u8> = samples
            .iter()
            .flat_map(|s| ((s * 32767.0) as i16).to_le_bytes())
            .collect();
        let mut file = File::create(path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data.len() as u32).to_le_bytes())
            .unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16u32.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
        file.write_all(&1u16.to_le_bytes()).unwrap(); // mono
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * 2).to_le_bytes()).unwrap();
        file.write_all(&2u16.to_le_bytes()).unwrap();
        file.write_all(&16u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        file.write_all(&data).unwrap();
    }

    #[test]
    fn measures_a_file_reading_only_its_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.wav");
        // At 8 kHz: 0.5 s silence, 12 s of sound, 1.5 s silence.
        let n = |seconds: f32| (seconds * 8000.0) as usize;
        let samples = join(&[
            vec![0.0; n(0.5)],
            (0..n(12.0))
                .map(|i| if i % 2 == 0 { 0.5 } else { -0.5 })
                .collect(),
            vec![0.0; n(1.5)],
        ]);
        write_wav(&path, &samples);

        let edges = measure(path.to_str().unwrap()).unwrap();
        assert_eq!(ms(edges.leading), 500);
        assert_eq!(ms(edges.trailing), 1500);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        assert!(measure("/no/such/file.wav").is_err());
        assert_eq!(FileSilence.measure("/no/such/file.wav"), None);
    }

    /// Counts how often each file is measured.
    struct CountingMeter(std::sync::Arc<std::sync::atomic::AtomicUsize>);

    impl SilenceMeter for CountingMeter {
        fn measure(&self, path: &str) -> Option<Edges> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            (!path.contains("missing")).then_some(Edges {
                leading: Duration::from_millis(100),
                trailing: Duration::ZERO,
            })
        }
    }

    #[test]
    fn the_cache_measures_each_file_once_even_when_it_fails() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut cache = SilenceCache::new(Box::new(CountingMeter(count.clone())));
        for _ in 0..3 {
            assert_eq!(ms(cache.edges("a.flac").unwrap().leading), 100);
            assert_eq!(cache.edges("missing.flac"), None);
        }
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn a_file_that_fails_ahead_is_measured_again_when_needed() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut cache = SilenceCache::new(Box::new(CountingMeter(count.clone())));
        cache.prefetch(["missing.flac"]);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while count.load(std::sync::atomic::Ordering::SeqCst) < 1
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Not kept: tried again (and then kept, as played files are).
        assert_eq!(cache.edges("missing.flac"), None);
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(cache.edges("missing.flac"), None);
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn files_are_measured_ahead_on_the_caches_thread_and_found_waiting() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut cache = SilenceCache::new(Box::new(CountingMeter(count.clone())));
        cache.prefetch(["a.flac", "b.flac", "a.flac"]);
        // Measured by the cache's thread, each once.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while lock(&cache.known).len() < 2 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
        // Found waiting: not measured again.
        assert_eq!(ms(cache.edges("b.flac").unwrap().leading), 100);
        cache.prefetch(["a.flac", "b.flac"]);
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
    }
}
