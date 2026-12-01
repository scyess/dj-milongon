//! The milonga as saved in a `.milonga` file: an ordered list of items
//! (tandas of track references, cortina slots), and the DJ's overrides.
//!
//! Only references and overrides are stored. Tag values are read from the
//! audio files when the milonga is opened, and the tanda header (orchestra,
//! singer, years...) is derived from them every time (see `metadata/derive.rs`),
//! so the file never holds stale copies of tags.

use serde::{Deserialize, Serialize};

/// A milonga: items in play order.
///
/// The format allows any sequence of items, so later versions can add other
/// kinds or relax the layout. For now the app keeps the classic layout: tandas
/// with exactly one cortina slot between each pair (`T C T C T`). The items
/// are private so that rule can't be broken from outside; the mutators keep it.
/// (In Java terms: private fields, with mutators that keep the invariant.)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Milonga {
    /// Fade time for "Fade cortina", overriding the app-wide default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fade_ms: Option<u32>,
    #[serde(default)]
    items: Vec<Item>,
}

/// One entry in the milonga's play order.
///
/// `#[serde(tag = "type")]` writes the kind as a field inside each item
/// (`type: tanda`), which reads naturally in the file. It's the serde
/// equivalent of Jackson's `@JsonTypeInfo(use = NAME, property = "type")`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Item {
    Tanda(Tanda),
    Cortina(CortinaSlot),
}

/// A place for a cortina. Empty (`path: None`) until the DJ fills it:
/// cortinas are never filled automatically.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CortinaSlot {
    /// Absolute path to the audio file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tanda {
    #[serde(default)]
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
    /// An empty milonga with a fade time override (`None` = app default).
    pub fn with_fade_ms(fade_ms: Option<u32>) -> Self {
        Self {
            fade_ms,
            items: Vec::new(),
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The tandas, in play order.
    pub fn tandas(&self) -> impl Iterator<Item = &Tanda> {
        self.items.iter().filter_map(|item| match item {
            Item::Tanda(tanda) => Some(tanda),
            Item::Cortina(_) => None,
        })
    }

    /// The cortina slots, in play order. Slot `i` sits after tanda `i`.
    pub fn cortinas(&self) -> impl Iterator<Item = &CortinaSlot> {
        self.items.iter().filter_map(|item| match item {
            Item::Cortina(slot) => Some(slot),
            Item::Tanda(_) => None,
        })
    }

    pub fn fade_ms(&self) -> Option<u32> {
        self.fade_ms
    }

    /// Appends a tanda, with an empty cortina slot before it if it isn't the first.
    pub fn push_tanda(&mut self, tanda: Tanda) {
        if !self.items.is_empty() {
            self.items.push(Item::Cortina(CortinaSlot::default()));
        }
        self.items.push(Item::Tanda(tanda));
    }

    /// The `index`-th tanda (counting tandas only).
    pub fn tanda_mut(&mut self, index: usize) -> Option<&mut Tanda> {
        self.items
            .iter_mut()
            .filter_map(|item| match item {
                Item::Tanda(tanda) => Some(tanda),
                Item::Cortina(_) => None,
            })
            .nth(index)
    }

    /// Fills (`Some(path)`) or empties (`None`) the `slot`-th cortina slot.
    /// Returns `false` if there is no such slot.
    pub fn set_cortina(&mut self, slot: usize, path: Option<String>) -> bool {
        let found = self
            .items
            .iter_mut()
            .filter_map(|item| match item {
                Item::Cortina(slot) => Some(slot),
                Item::Tanda(_) => None,
            })
            .nth(slot);
        match found {
            Some(existing) => {
                existing.path = path;
                true
            }
            None => false,
        }
    }

    /// Every audio file the milonga refers to, in play order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.items
            .iter()
            .flat_map(|item| -> Box<dyn Iterator<Item = &str> + '_> {
                match item {
                    Item::Tanda(tanda) => Box::new(tanda.tracks.iter().map(|t| t.path.as_str())),
                    Item::Cortina(slot) => Box::new(slot.path.as_deref().into_iter()),
                }
            })
    }

    /// Checks the layout rule (`T C T C ... T`, or empty). Deserializing
    /// bypasses the mutators, so a loaded file must be checked (see `file.rs`).
    pub fn check(&self) -> Result<(), String> {
        for (position, item) in self.items.iter().enumerate() {
            let expect_tanda = position % 2 == 0;
            let is_tanda = matches!(item, Item::Tanda(_));
            if is_tanda != expect_tanda {
                let (expected, found) = if expect_tanda {
                    ("a tanda", "a cortina")
                } else {
                    ("a cortina slot", "a tanda")
                };
                return Err(format!(
                    "item {} should be {expected} but is {found}: tandas and cortina slots must alternate",
                    position + 1
                ));
            }
        }
        if matches!(self.items.last(), Some(Item::Cortina(_))) {
            return Err("the milonga ends with a cortina slot instead of a tanda".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tanda(paths: &[&str]) -> Tanda {
        Tanda::new(paths.iter().map(|p| TrackRef::new(*p)).collect())
    }

    fn milonga(items: Vec<Item>) -> Milonga {
        Milonga {
            fade_ms: None,
            items,
        }
    }

    #[test]
    fn a_new_milonga_is_empty_and_valid() {
        let milonga = Milonga::default();
        assert!(milonga.items().is_empty());
        assert_eq!(milonga.check(), Ok(()));
    }

    #[test]
    fn each_new_tanda_after_the_first_adds_an_empty_cortina_slot_before_it() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3"]));
        assert_eq!(milonga.cortinas().count(), 0);
        milonga.push_tanda(tanda(&["/b.mp3"]));
        milonga.push_tanda(tanda(&["/c.mp3"]));

        let kinds: Vec<&str> = milonga
            .items()
            .iter()
            .map(|item| match item {
                Item::Tanda(_) => "T",
                Item::Cortina(_) => "C",
            })
            .collect();
        assert_eq!(kinds, ["T", "C", "T", "C", "T"]);
        assert!(milonga.cortinas().all(|slot| slot.path.is_none()));
        assert_eq!(milonga.check(), Ok(()));
    }

    #[test]
    fn tandas_are_counted_without_the_cortinas_between_them() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3"]));
        milonga.push_tanda(tanda(&["/b.mp3"]));
        milonga
            .tanda_mut(1)
            .unwrap()
            .tracks
            .push(TrackRef::new("/c.mp3"));

        let second: Vec<&str> = milonga
            .tandas()
            .nth(1)
            .unwrap()
            .tracks
            .iter()
            .map(|t| t.path.as_str())
            .collect();
        assert_eq!(second, ["/b.mp3", "/c.mp3"]);
        assert!(milonga.tanda_mut(2).is_none());
    }

    #[test]
    fn cortina_slots_can_be_filled_and_emptied() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3"]));
        milonga.push_tanda(tanda(&["/b.mp3"]));

        assert!(milonga.set_cortina(0, Some("/cortina.mp3".into())));
        assert_eq!(
            milonga.cortinas().next().unwrap().path.as_deref(),
            Some("/cortina.mp3")
        );
        assert!(milonga.set_cortina(0, None));
        assert_eq!(milonga.cortinas().next().unwrap().path, None);
        assert!(
            !milonga.set_cortina(1, None),
            "there is no slot after the last tanda"
        );
    }

    #[test]
    fn paths_follow_play_order() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["/a.mp3", "/b.mp3"]));
        milonga.push_tanda(tanda(&["/c.mp3"]));
        milonga.set_cortina(0, Some("/cortina.mp3".into()));
        let paths: Vec<&str> = milonga.paths().collect();
        assert_eq!(paths, ["/a.mp3", "/b.mp3", "/cortina.mp3", "/c.mp3"]);
    }

    #[test]
    fn check_requires_alternating_tandas_and_cortina_slots() {
        let t = || Item::Tanda(tanda(&["/a.mp3"]));
        let c = || Item::Cortina(CortinaSlot::default());

        assert_eq!(milonga(vec![t(), c(), t()]).check(), Ok(()));
        assert!(
            milonga(vec![t(), t()])
                .check()
                .unwrap_err()
                .contains("item 2")
        );
        assert!(
            milonga(vec![c(), t()])
                .check()
                .unwrap_err()
                .contains("item 1")
        );
        assert!(
            milonga(vec![t(), c()])
                .check()
                .unwrap_err()
                .contains("ends with a cortina")
        );
    }
}
