//! "Find BpM"'s write (milestone 21): a track's measured BPM into its
//! file's tags, a whole number, where its format keeps it: ID3v2's `TBPM`
//! (an MP3, an AAC, a WAV), Vorbis comments' `BPM` (FLAC, Ogg), an MP4's
//! `tmpo` atom (`custom.rs`). Any other BPM it had goes (iTunes'
//! `----:com.apple.iTunes:BPM`, read before `tmpo`): one BPM, the new one,
//! whichever an app reads. Everything else kept. Only ever after the DJ's
//! question.

use std::path::Path;

use lofty::tag::{ItemKey, MergeTag, SplitTag, TagType};

use super::WriteError;
use super::custom::CustomFields;
use super::file::{TagEditor, rewrite, writable};

/// Writes `bpm` as the BPM of the file at `path`, in place of any it had.
pub fn write_bpm(path: &Path, bpm: u16) -> Result<(), WriteError> {
    let path = writable(path)?;
    rewrite(&path, &Tempo(bpm))
}

/// The BPM to write.
struct Tempo(u16);

impl TagEditor for Tempo {
    fn edit<T>(&self, native: T) -> Result<T, WriteError>
    where
        T: SplitTag + CustomFields,
        T::Remainder: MergeTag<Merged = T>,
    {
        let (remainder, mut generic) = native.split_tag();
        let tag_type = generic.tag_type();
        generic.retain(|item| !matches!(item.key(), ItemKey::Bpm | ItemKey::IntegerBpm));
        let text = self.0.to_string();
        let written = match tag_type {
            // Its own atom, below.
            TagType::Mp4Ilst => true,
            TagType::VorbisComments => generic.insert_text(ItemKey::Bpm, text),
            _ => generic.insert_text(ItemKey::IntegerBpm, text),
        };
        if !written {
            return Err(WriteError::UnsupportedTag("BPM".into()));
        }
        let mut native = remainder.merge_tag(generic);
        if tag_type == TagType::Mp4Ilst {
            native.set_tempo(Some(self.0));
        }
        Ok(native)
    }

    /// An MP3's ID3v1 tag and a WAV's RIFF INFO list have no BPM.
    fn in_step<T>(&self, tag: T) -> T
    where
        T: SplitTag,
        T::Remainder: MergeTag<Merged = T>,
    {
        tag
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{FORMATS, copy_of};
    use super::*;
    use crate::tracks::metadata::{MetadataKey, key_name, read_metadata};
    use crate::tracks::tags::{TagMapping, read_track};
    use lofty::config::{ParseOptions, WriteOptions};
    use lofty::file::AudioFile;
    use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
    use lofty::tag::TagExt;

    /// The MP4 file's own atoms (lofty's generic view leaves out numbers).
    fn atoms(path: &Path) -> Ilst {
        let mut reader = std::fs::File::open(path).unwrap();
        let file = Mp4File::read_from(&mut reader, ParseOptions::new()).unwrap();
        file.ilst().cloned().unwrap()
    }

    #[test]
    fn a_bpm_is_written_where_each_format_keeps_it_the_rest_kept() {
        for name in FORMATS.iter().chain(&["riff.wav"]) {
            let (_dir, path) = copy_of(name);
            let before = read_track(&path, &TagMapping::default());
            write_bpm(&path, 126).unwrap_or_else(|err| panic!("{name}: {err}"));
            let after = read_track(&path, &TagMapping::default());
            assert_eq!(after.bpm, Some(126), "{name}");
            assert_eq!(after.title, before.title, "{name}");
            assert_eq!(after.orchestra, before.orchestra, "{name}");
            assert_eq!(after.singer, before.singer, "{name}");
            // And written again: replaced, not added.
            write_bpm(&path, 64).unwrap();
            let metadata = read_metadata(&path, &TagMapping::default()).unwrap();
            let bpms: Vec<&str> = metadata
                .tags
                .iter()
                .filter(|tag| tag.label.starts_with("BPM"))
                .flat_map(|tag| tag.values.iter().map(String::as_str))
                .collect();
            assert_eq!(bpms, ["64"], "{name}");
        }
    }

    #[test]
    fn an_m4as_tempo_is_one_two_byte_whole_number_and_itunes_decimal_one_goes() {
        let (_dir, path) = copy_of("tagged.m4a");
        // An iTunes decimal BPM, which the app reads before `tmpo`.
        let mut ilst = atoms(&path);
        ilst.insert(Atom::new(
            AtomIdent::Freeform {
                mean: "com.apple.iTunes".into(),
                name: "BPM".into(),
            },
            AtomData::UTF8("98.5".into()),
        ));
        ilst.save_to_path(&path, WriteOptions::default()).unwrap();
        assert_eq!(read_track(&path, &TagMapping::default()).bpm, Some(99));

        write_bpm(&path, 126).unwrap();
        assert_eq!(read_track(&path, &TagMapping::default()).bpm, Some(126));
        let tempos: Vec<_> = atoms(&path)
            .get(&AtomIdent::Fourcc(*b"tmpo"))
            .unwrap()
            .data()
            .cloned()
            .collect();
        assert_eq!(tempos.len(), 1);
        assert!(
            matches!(&tempos[0], AtomData::SignedInteger(126))
                || matches!(&tempos[0], AtomData::Unknown { data, .. } if data == &[0, 126]),
            "{tempos:?}"
        );
        let decimal = MetadataKey::Standard(key_name(ItemKey::Bpm));
        let metadata = read_metadata(&path, &TagMapping::default()).unwrap();
        assert!(!metadata.tags.iter().any(|tag| tag.key == decimal));
    }
}
