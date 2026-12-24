//! Opening an audio file to decode it: the one way the app does it, for
//! playing (`playback/loader.rs`), measuring silences (`playback/silence.rs`)
//! and drawing waveforms (`waveform.rs`), so a file one of them can decode
//! the others can too.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rodio::Decoder;

/// A decoder reading a file from disk.
pub type FileDecoder = Decoder<BufReader<File>>;

/// Opens the file at `path` to decode it: seekable, with its extension as a
/// hint to the format, and its encoder padding trimmed (gapless), so what's
/// decoded is what's played. The error is a sentence for the DJ, e.g. "the
/// file is missing" (never naming the file).
pub fn open(path: &Path) -> Result<FileDecoder, String> {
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
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        builder = builder.with_hint(ext);
    }
    builder
        .build()
        .map_err(|err| format!("the file can't be decoded ({err})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn opens_an_audio_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.flac");
        let decoder = open(&path).expect("decodes");
        assert!(decoder.total_duration().is_some());
    }

    #[test]
    fn says_why_a_file_cant_be_decoded() {
        let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/none.flac");
        assert_eq!(open(&missing).err().as_deref(), Some("the file is missing"));
        let not_audio = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let err = open(&not_audio).err().unwrap_or_default();
        assert!(err.starts_with("the file can't be decoded"), "{err}");
    }
}
