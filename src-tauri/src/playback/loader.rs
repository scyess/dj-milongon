//! Opening audio files for a deck.
//!
//! A trait, so the player's rules can be tested with made-up audio instead
//! of files and sound devices (like an interface with a test double in Java).

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, Decoder, Sample, SampleRate, Source};

use super::deck::{Audio, Format, uniform};
use super::silence::{self, Edges};

/// An opened file, ready to play.
pub struct Loaded {
    pub audio: Audio,
    pub duration: Option<Duration>,
}

pub trait Loader: Send {
    /// Opens `path` and converts it to `format`. The error is a sentence for
    /// the DJ, e.g. "the file is missing".
    fn load(&self, path: &str, format: Format) -> Result<Loaded, String>;

    /// The silence at the file's start and end, or `None` if it can't be
    /// measured (then a minimum gap adds all of its silence).
    fn silence(&self, path: &str) -> Option<Edges>;
}

/// Decodes files from disk (MP3, FLAC, M4A/AAC, WAV, OGG).
pub struct FileLoader;

impl Loader for FileLoader {
    fn silence(&self, path: &str) -> Option<Edges> {
        silence::measure(path).ok()
    }

    fn load(&self, path: &str, format: Format) -> Result<Loaded, String> {
        let file = File::open(path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => "the file is missing".to_owned(),
            _ => format!("the file can't be opened ({err})"),
        })?;
        let len = file
            .metadata()
            .map_err(|err| format!("the file can't be read ({err})"))?
            .len();
        let mut builder = Decoder::builder()
            .with_data(BufReader::new(file))
            .with_byte_len(len)
            .with_seekable(true)
            // Trims encoder padding, so back-to-back tracks have no gap.
            .with_gapless(true);
        if let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) {
            builder = builder.with_hint(ext);
        }
        let decoder = builder
            .build()
            .map_err(|err| format!("the file can't be decoded ({err})"))?;
        let duration = decoder.total_duration();
        Ok(Loaded {
            audio: uniform(OneFormat::new(decoder), format),
            duration,
        })
    }
}

/// Presents a decoder as one continuous stream in a single format.
///
/// rodio's format converter reads a source in "spans" and treats an empty
/// span as the end. With gapless trimming, an MP3's first span can be empty
/// (it held only encoder padding), so the whole file would play as nothing.
/// Audio files don't change format midway, so we report no spans at all.
struct OneFormat<S> {
    inner: S,
    channels: ChannelCount,
    rate: SampleRate,
}

impl<S: Source> OneFormat<S> {
    fn new(inner: S) -> Self {
        Self {
            channels: inner.channels(),
            rate: inner.sample_rate(),
            inner,
        }
    }
}

impl<S: Source> Iterator for OneFormat<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        self.inner.next()
    }
}

impl<S: Source> Source for OneFormat<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;
    use std::path::PathBuf;

    use super::*;

    const FORMAT: Format = Format {
        channels: NonZero::new(2).unwrap(),
        rate: NonZero::new(44_100).unwrap(),
    };

    fn fixture(name: &str) -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn decodes_every_supported_format() {
        for name in [
            "tagged.mp3",
            "tagged.flac",
            "tagged.m4a",
            "tagged.ogg",
            "untagged.wav",
        ] {
            let loaded = FileLoader
                .load(&fixture(name), FORMAT)
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            let duration = loaded.duration.expect(name);
            assert!(
                duration > Duration::from_millis(500),
                "{name}: {duration:?}"
            );
            // 1 s of audio, converted to 44.1 kHz stereo: 88,200 samples.
            // (Before `OneFormat`, the MP3 played as nothing.) symphonia
            // doesn't trim AAC's encoder padding, so the M4A runs ~0.15 s long.
            let samples = loaded.audio.count() as f64;
            let seconds = samples / 88_200.0;
            let expected = if name.ends_with(".m4a") {
                1.0..1.2
            } else {
                0.99..1.01
            };
            assert!(expected.contains(&seconds), "{name}: {seconds} s");
        }
    }

    #[test]
    fn explains_a_missing_file() {
        let err = FileLoader.load("/no/such/file.mp3", FORMAT).err().unwrap();
        assert_eq!(err, "the file is missing");
    }

    #[test]
    fn explains_a_damaged_file() {
        let err = FileLoader
            .load(&fixture("corrupt.mp3"), FORMAT)
            .err()
            .unwrap();
        assert!(err.starts_with("the file can't be decoded"), "{err}");
    }
}
