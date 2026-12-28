//! Custom tags (`SINGER`, say): lofty has no key for them, so they live in
//! each format's native tag, each format in its own way.

use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag};
use lofty::mp4::{Atom, AtomData, AtomIdent, DataType, Ilst};
use lofty::ogg::tag::VorbisComments;

use crate::tracks::tags::{ID3V2_SEPARATOR, ITUNES_MEAN};

/// (A trait is Rust's interface; each `impl` below is one implementation.)
pub(super) trait CustomFields {
    /// Sets the custom field `name` to `values` (none: it's removed),
    /// matching an existing field's name ignoring case (and keeping its
    /// spelling).
    fn set_custom(&mut self, name: &str, values: &[&str]);

    /// The custom field `name`'s values (its name's case aside), in order
    /// (ID3v2's blank ones skipped, as the reader skips them).
    fn custom_values(&self, name: &str) -> Vec<String>;

    /// An MP4's tempo, its `tmpo` atom, in place of any it had (none:
    /// removed): like a custom field, kept in the native tag, as lofty's
    /// generic tag would write it as text, which other apps don't read.
    /// Other formats keep their BPM as text, through the generic tag:
    /// nothing to do here.
    fn set_tempo(&mut self, _bpm: Option<u16>) {}
}

impl CustomFields for Id3v2Tag {
    /// ID3v2: a `TXXX` frame whose description is the field name.
    fn set_custom(&mut self, name: &str, values: &[&str]) {
        let existing: Vec<String> = (&*self)
            .into_iter()
            .filter_map(|frame| match frame {
                Frame::UserText(ExtendedTextFrame { description, .. })
                    if description.eq_ignore_ascii_case(name) =>
                {
                    Some(description.to_string())
                }
                _ => None,
            })
            .collect();
        for description in &existing {
            self.remove_user_text(description);
        }
        if !values.is_empty() {
            let description = existing
                .into_iter()
                .next()
                .unwrap_or_else(|| name.to_owned());
            self.insert_user_text(description, values.join(&ID3V2_SEPARATOR.to_string()));
        }
    }

    fn custom_values(&self, name: &str) -> Vec<String> {
        self.into_iter()
            .filter_map(|frame| match frame {
                Frame::UserText(ExtendedTextFrame {
                    description,
                    content,
                    ..
                }) if description.eq_ignore_ascii_case(name) => Some(content),
                _ => None,
            })
            .flat_map(|content| content.split(ID3V2_SEPARATOR))
            // Blank ones skipped, as the reader skips them (`tags.rs`).
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .collect()
    }
}

impl CustomFields for VorbisComments {
    /// Vorbis comments: keys are case-insensitive, conventionally uppercase;
    /// one comment per value.
    fn set_custom(&mut self, name: &str, values: &[&str]) {
        // Every spelling of the name ("singer", "SINGER").
        let existing: Vec<String> = self
            .items()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(key, _)| key.to_owned())
            .collect();
        for key in existing {
            // `remove` is lazy: it only removes as the returned iterator is consumed.
            self.remove(&key).for_each(drop);
        }
        for value in values {
            self.push(name.to_ascii_uppercase(), (*value).to_owned());
        }
    }

    fn custom_values(&self, name: &str) -> Vec<String> {
        self.items()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.to_owned())
            .collect()
    }
}

/// An MP4's tempo atom.
const TEMPO: AtomIdent<'static> = AtomIdent::Fourcc(*b"tmpo");

impl CustomFields for Ilst {
    /// MP4: a freeform `----:com.apple.iTunes:NAME` atom, its values its data.
    fn set_custom(&mut self, name: &str, values: &[&str]) {
        let existing: Vec<String> = (&*self)
            .into_iter()
            .filter_map(|atom| match atom.ident() {
                AtomIdent::Freeform {
                    mean,
                    name: atom_name,
                } if mean == ITUNES_MEAN && atom_name.eq_ignore_ascii_case(name) => {
                    Some(atom_name.to_string())
                }
                _ => None,
            })
            .collect();
        for atom_name in &existing {
            let ident = AtomIdent::Freeform {
                mean: ITUNES_MEAN.into(),
                name: atom_name.as_str().into(),
            };
            self.remove(&ident).for_each(drop);
        }
        let atom_name = existing
            .into_iter()
            .next()
            .unwrap_or_else(|| name.to_owned());
        let data = values
            .iter()
            .map(|value| AtomData::UTF8((*value).to_owned()))
            .collect();
        if let Some(atom) = Atom::from_collection(
            AtomIdent::Freeform {
                mean: ITUNES_MEAN.into(),
                name: atom_name.into(),
            },
            data,
        ) {
            self.insert(atom);
        }
    }

    fn custom_values(&self, name: &str) -> Vec<String> {
        self.into_iter()
            .filter(|atom| {
                matches!(atom.ident(), AtomIdent::Freeform { mean, name: atom_name }
                    if mean == ITUNES_MEAN && atom_name.eq_ignore_ascii_case(name))
            })
            .flat_map(|atom| atom.data())
            .filter_map(|data| match data {
                AtomData::UTF8(value) | AtomData::UTF16(value) => Some(value.clone()),
                _ => None,
            })
            .collect()
    }

    /// A 16-bit whole number, as iTunes writes it (lofty's own integer
    /// atoms take four bytes, of which some apps read only the first two).
    fn set_tempo(&mut self, bpm: Option<u16>) {
        self.remove(&TEMPO).for_each(drop);
        if let Some(bpm) = bpm {
            self.insert(Atom::new(
                TEMPO,
                AtomData::Unknown {
                    code: DataType::BeSignedInteger,
                    data: bpm.to_be_bytes().to_vec(),
                },
            ));
        }
    }
}
