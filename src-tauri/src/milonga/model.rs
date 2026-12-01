//! The milonga as saved in a `.milonga` file: tandas of track references, the
//! cortina slots between them, and the DJ's overrides.
//!
//! Only references and overrides are stored. Tag values are read from the
//! audio files when the milonga is opened, and the tanda header (orchestra,
//! singer, years...) is derived from them every time (see `metadata/derive.rs`),
//! so the file never holds stale copies of tags.

use serde::{Deserialize, Serialize};

/// A milonga: an ordered list of tandas with a cortina slot between each pair.
///
/// The fields are private so the slot invariant can't be broken from outside:
/// there is always exactly one slot per gap, `tandas.len() - 1` slots in all.
/// (In Java terms: private fields, with mutators that keep the invariant.)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Milonga {
    /// Fade time for "Fade cortina", overriding the app-wide default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fade_ms: Option<u32>,
    tandas: Vec<Tanda>,
    /// `cortinas[i]` plays between `tandas[i]` and `tandas[i + 1]`.
    /// `None` is an empty slot: cortinas are never filled automatically.
    cortinas: Vec<Option<CortinaRef>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tanda {
    pub tracks: Vec<TrackRef>,
    #[serde(default, skip_serializing_if = "TandaOverrides::is_empty")]
    pub overrides: TandaOverrides,
}

/// One track in a tanda. The same file may appear more than once in a milonga,
/// so overrides belong to this occurrence, not to the file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRef {
    /// Absolute path to the audio file.
    pub path: String,
    #[serde(default, skip_serializing_if = "TrackOverrides::is_empty")]
    pub overrides: TrackOverrides,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CortinaRef {
    /// Absolute path to the audio file.
    pub path: String,
}

/// The DJ's edits to one track's tags, kept in the milonga (never written to
/// the file unless the DJ explicitly chooses "Write to file").
///
/// `None` means "use the tag". For text fields, `Some("")` means "show
/// nothing", even if the tag has a value.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestra: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub singer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

/// The DJ's edits to a tanda's header. `None` means "derive from the tracks";
/// `Some("")` means "show nothing".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TandaOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestra: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub singer: Option<String>,
    /// Free text, so the DJ can write "1939 – 1943" or "1940s".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub years: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

impl TrackOverrides {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl TandaOverrides {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl TrackRef {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            overrides: TrackOverrides::default(),
        }
    }
}

impl Tanda {
    pub fn new(tracks: Vec<TrackRef>) -> Self {
        Self {
            tracks,
            overrides: TandaOverrides::default(),
        }
    }
}

impl Milonga {
    pub fn tandas(&self) -> &[Tanda] {
        &self.tandas
    }

    pub fn cortinas(&self) -> &[Option<CortinaRef>] {
        &self.cortinas
    }

    pub fn fade_ms(&self) -> Option<u32> {
        self.fade_ms
    }

    /// Appends a tanda, with an empty cortina slot before it if it isn't the first.
    pub fn push_tanda(&mut self, tanda: Tanda) {
        if !self.tandas.is_empty() {
            self.cortinas.push(None);
        }
        self.tandas.push(tanda);
    }

    pub fn tanda_mut(&mut self, index: usize) -> Option<&mut Tanda> {
        self.tandas.get_mut(index)
    }

    /// Fills or empties a cortina slot. Returns `false` if there is no such slot.
    pub fn set_cortina(&mut self, slot: usize, cortina: Option<CortinaRef>) -> bool {
        match self.cortinas.get_mut(slot) {
            Some(existing) => {
                *existing = cortina;
                true
            }
            None => false,
        }
    }

    /// Every audio file the milonga refers to: tracks, then cortinas.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        let tracks = self
            .tandas
            .iter()
            .flat_map(|tanda| tanda.tracks.iter().map(|t| t.path.as_str()));
        let cortinas = self.cortinas.iter().flatten().map(|c| c.path.as_str());
        tracks.chain(cortinas)
    }

    /// Checks the slot invariant. Deserializing bypasses the mutators, so a
    /// loaded file must be checked (see `milonga/file.rs`).
    pub fn check(&self) -> Result<(), String> {
        let expected = self.tandas.len().saturating_sub(1);
        if self.cortinas.len() == expected {
            Ok(())
        } else {
            Err(format!(
                "{} tandas need {expected} cortina slots, but the file has {}",
                self.tandas.len(),
                self.cortinas.len()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tanda(paths: &[&str]) -> Tanda {
        Tanda::new(paths.iter().map(|p| TrackRef::new(*p)).collect())
    }

    #[test]
    fn a_new_milonga_is_empty_and_valid() {
        let milonga = Milonga::default();
        assert!(milonga.tandas().is_empty());
        assert!(milonga.cortinas().is_empty());
        assert_eq!(milonga.check(), Ok(()));
    }

    #[test]
    fn each_new_tanda_after_the_first_adds_an_empty_cortina_slot() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3"]));
        assert_eq!(milonga.cortinas().len(), 0);
        milonga.push_tanda(tanda(&["/b.mp3"]));
        milonga.push_tanda(tanda(&["/c.mp3"]));
        assert_eq!(milonga.cortinas(), &[None, None]);
        assert_eq!(milonga.check(), Ok(()));
    }

    #[test]
    fn cortina_slots_can_be_filled_and_emptied() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3"]));
        milonga.push_tanda(tanda(&["/b.mp3"]));
        let cortina = CortinaRef {
            path: "/cortina.mp3".into(),
        };

        assert!(milonga.set_cortina(0, Some(cortina.clone())));
        assert_eq!(milonga.cortinas(), &[Some(cortina)]);
        assert!(milonga.set_cortina(0, None));
        assert_eq!(milonga.cortinas(), &[None]);
        assert!(
            !milonga.set_cortina(1, None),
            "there is no slot after the last tanda"
        );
    }

    #[test]
    fn paths_lists_tracks_then_cortinas() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3", "/b.mp3"]));
        milonga.push_tanda(tanda(&["/c.mp3"]));
        milonga.set_cortina(
            0,
            Some(CortinaRef {
                path: "/cortina.mp3".into(),
            }),
        );
        let paths: Vec<&str> = milonga.paths().collect();
        assert_eq!(paths, ["/a.mp3", "/b.mp3", "/c.mp3", "/cortina.mp3"]);
    }
}
