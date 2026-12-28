//! The milonga as saved in a `.milonga` file: an ordered list of items
//! (tandas of track references, cortina slots), and the DJ's overrides.
//!
//! Only references and overrides are stored. Tag values are read from the
//! audio files when the milonga is opened, and the tanda header (orchestra,
//! singer, years...) is derived from them every time (see `metadata/derive.rs`),
//! so the file never holds stale copies of tags.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::look::DisplayLook;
use super::sizes::{MilongaDefaults, TandaSize, deserialize_sizes, tidy_sizes};

// The tandas' layout: adding, moving and removing tandas with the cortina
// slots between them (more of `Milonga`'s methods, in their own file).
mod layout;
// The tracks' edits: removing and moving them (more of `Milonga`'s methods).
mod tracks;
pub use tracks::{MoveTo, PathMove};

/// An edit that refers to something that isn't there. The UI only sends
/// positions it got from the current view, so this means it's out of date.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    #[error("there is no tanda {}", .0 + 1)]
    NoSuchTanda(usize),
    #[error("tanda {} has no track {}", .tanda + 1, .index + 1)]
    NoSuchTrack { tanda: usize, index: usize },
    #[error("there is no cortina slot {}", .0 + 1)]
    NoSuchSlot(usize),
    #[error("cortina slot {} is empty", .0 + 1)]
    EmptySlot(usize),
    #[error("that tanda isn't in the milonga any more")]
    NoSuchTandaId,
    #[error("a tanda saved to the library needs a name")]
    BlankName,
    #[error("an empty tanda can't be saved to the library")]
    EmptyTanda,
}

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
    /// The name the DJ gave it; without one, it's named after its file.
    /// Always tidy (see [`tidy_title`]), even when read from a hand-edited file.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_title"
    )]
    title: Option<String>,
    /// How long "Fade cortina" takes in this milonga, in ms. In the file
    /// `cortinaFadeMs`; formats 1 to 7 called it `fadeMs` (still read).
    /// Kept within [`FADE_RANGE_MS`], even when read from a hand-edited file.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        alias = "fadeMs",
        deserialize_with = "deserialize_fade_ms"
    )]
    cortina_fade_ms: Option<u32>,
    /// When a cortina fades by itself, in ms from its start (the fade then
    /// takes the fade time, as "Fade cortina"); `None`: never (milestone 20,
    /// the owner's, 2026-12-27: off unless turned on in each milonga). Kept
    /// within [`CORTINA_FADE_AT_RANGE_MS`], even from a hand-edited file.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_fade_at_ms"
    )]
    cortina_fade_at_ms: Option<u32>,
    /// How many tracks each genre's tandas should have; `None`: not set
    /// yet (a new milonga, a file from before: filled from Settings, as
    /// the fade time, see [`Milonga::fill_defaults`]).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_sizes"
    )]
    tanda_sizes: Option<Vec<TandaSize>>,
    /// The silence after each track of a tanda.
    #[serde(default, skip_serializing_if = "TrackGap::is_none")]
    track_gap: TrackGap,
    /// How the display window looks for this milonga.
    #[serde(default, skip_serializing_if = "DisplayLook::is_default")]
    display: DisplayLook,
    #[serde(default)]
    items: Vec<Item>,
}

/// A title as kept: trimmed, and `None` if blank.
fn tidy_title(title: Option<&str>) -> Option<String> {
    title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
}

/// Reads `title` from a file through [`tidy_title`], so a hand-edited one
/// keeps the same rule as one typed in the app. (Like doing the check in a
/// Java constructor rather than in every getter.)
fn deserialize_title<'de, D: Deserializer<'de>>(reader: D) -> Result<Option<String>, D::Error> {
    let title = Option::<String>::deserialize(reader)?;
    Ok(tidy_title(title.as_deref()))
}

/// The silence after each track of a tanda, whatever follows (the next
/// track, a cortina, the next tanda); never after a cortina, which gets only
/// the second after a manual fade. (The owner's rule since 2026-12-14; until
/// then only between two tracks of the same tanda.)
///
/// In the file: `trackGap: {mode: fixed, ms: 2000}`; no `trackGap` means none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "camelCase")]
#[ts(export)]
pub enum TrackGap {
    /// Back to back, like a music player.
    #[default]
    None,
    /// Add `ms` of silence after each track.
    Fixed { ms: u32 },
    /// At least `ms` of silence after each track, counting the silence
    /// already at the end of the track and the start of what follows (a
    /// track or a cortina). Only the difference is added; nothing is trimmed.
    Minimum { ms: u32 },
}

impl TrackGap {
    pub fn is_none(&self) -> bool {
        *self == TrackGap::None
    }
}

/// Identifies one tanda, track or cortina slot while the app runs, so
/// playback, and the page's selection, can follow an item through edits
/// (moved, or its neighbours removed). The page gets them in the view, as
/// numbers.
///
/// Every new `Tanda`, `TrackRef` or `CortinaSlot` gets a fresh id, including
/// those read from a file. Ids aren't saved in it, and two items are equal
/// regardless of their ids, like a Java `transient` field left out of
/// `equals()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct ItemId(#[ts(type = "number")] u64);

impl Default for ItemId {
    fn default() -> Self {
        // A global counter: like Java's `AtomicLong.getAndIncrement()`.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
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

/// A tanda's or cortina slot's own look for the display window, used
/// instead of the milonga's while it plays, if the DJ chooses (owner's
/// rules, 2026-12-15). Its look is kept while the milonga's is used, to use
/// again later.
///
/// In the file: `display: {useMilonga: false, look: {…}}`; none means the
/// milonga's look, with no look of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OwnLook {
    /// Use the milonga's look ("Use Milonga Display", on by default).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub use_milonga: bool,
    /// Its own look, once it has one (kept while unused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub look: Option<DisplayLook>,
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

impl Default for OwnLook {
    fn default() -> Self {
        Self {
            use_milonga: true,
            look: None,
        }
    }
}

impl OwnLook {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The look the display uses for it: its own, or the milonga's.
    pub fn effective<'a>(&'a self, milonga: &'a DisplayLook) -> &'a DisplayLook {
        match &self.look {
            Some(own) if !self.use_milonga => own,
            _ => milonga,
        }
    }

    /// Uses its own look (`true`) or the milonga's. Its own starts as a copy
    /// of the milonga's (`milonga`), the first time; after that it's kept.
    pub fn use_own(&mut self, own: bool, milonga: &DisplayLook) {
        self.use_milonga = !own;
        if own && self.look.is_none() {
            self.look = Some(milonga.clone());
        }
    }

    /// Drops its own look if it fails its checks (a hand-edited file: a
    /// milonga's, or the library's saved tandas').
    pub fn drop_invalid(&mut self) {
        if self.look.as_ref().is_some_and(|look| look.check().is_err()) {
            self.look = None;
        }
    }
}

/// A place for a cortina. Empty (`path: None`) until the DJ fills it:
/// cortinas are never filled automatically.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CortinaSlot {
    /// Absolute path to the audio file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The display's look while this slot's cortina plays.
    #[serde(default, skip_serializing_if = "OwnLook::is_default")]
    pub display: OwnLook,
    #[serde(skip)]
    pub id: ItemId,
}

// The equality checks name every field (a destructuring), so a field added
// later won't compile until it's either compared or, like `id`, left out on
// purpose. A field missed here would make edits to it count as no change
// (`Session::apply`: not marked unsaved).
impl PartialEq for CortinaSlot {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            path,
            display,
            id: _,
        } = self;
        *path == other.path && *display == other.display
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tanda {
    /// The name the DJ gave it; without one, it's "Tanda N" by its place
    /// (see [`Tanda::label`]). Always tidy, as the milonga's title is: set
    /// only through [`Tanda::set_name`] (or read from a file the same way).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_title"
    )]
    name: Option<String>,
    #[serde(default)]
    pub tracks: Vec<TrackRef>,
    #[serde(default, skip_serializing_if = "TandaOverrides::is_empty")]
    pub overrides: TandaOverrides,
    /// The display's look while this tanda plays.
    #[serde(default, skip_serializing_if = "OwnLook::is_default")]
    pub display: OwnLook,
    /// The saved tanda (the library's Tandas tab) it was saved as, or
    /// dragged in from: hidden, by id, never by name (milestone 11). Not
    /// part of the tanda itself (`same_content`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    library_id: Option<String>,
    #[serde(skip)]
    pub id: ItemId,
}

impl PartialEq for Tanda {
    fn eq(&self, other: &Self) -> bool {
        self.same_content(other) && self.library_id == other.library_id
    }
}

/// One track in a tanda. The same file may appear more than once in a milonga,
/// so overrides belong to this occurrence, not to the file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRef {
    /// Absolute path to the audio file.
    pub path: String,
    #[serde(default, skip_serializing_if = "TrackOverrides::is_empty")]
    pub overrides: TrackOverrides,
    #[serde(skip)]
    pub id: ItemId,
}

impl PartialEq for TrackRef {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            path,
            overrides,
            id: _,
        } = self;
        *path == other.path && *overrides == other.overrides
    }
}

/// The DJ's edits to one track's tags, kept in the milonga (never written to
/// the file unless the DJ explicitly chooses "Write changes back to original file").
///
/// `None` means "use the tag". For text fields, `Some("")` means "show
/// nothing", even if the tag has a value.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrackOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestra: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub singer: Option<String>,
    /// In the file and over IPC: a number, or `""` to hide the year.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | \"\" | null", optional)]
    pub year: Option<YearOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
}

/// One of a track's fields the DJ can edit (`TrackOverrides`' fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TrackField {
    Title,
    Orchestra,
    Singer,
    Year,
    Genre,
}

impl TrackField {
    /// Sets this field of `to` to what it is in `from` (an edit, or none).
    pub fn copy(self, from: &TrackOverrides, to: &mut TrackOverrides) {
        match self {
            TrackField::Title => to.title.clone_from(&from.title),
            TrackField::Orchestra => to.orchestra.clone_from(&from.orchestra),
            TrackField::Singer => to.singer.clone_from(&from.singer),
            TrackField::Year => to.year = from.year,
            TrackField::Genre => to.genre.clone_from(&from.genre),
        }
    }
}

/// A track's year as the DJ set it: a different year, or none at all (for a
/// year that's known to be wrong when the right one isn't known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YearOverride {
    Year(i32),
    Hidden,
}

impl YearOverride {
    /// The year the DJ sees.
    pub fn year(self) -> Option<i32> {
        match self {
            YearOverride::Year(year) => Some(year),
            YearOverride::Hidden => None,
        }
    }
}

// Written as `1946` or `""`, matching the text fields, where `""` also means
// "show nothing". Hand-written because no derive gives this shape. (Like a
// custom Jackson JsonSerializer/JsonDeserializer pair.)
impl Serialize for YearOverride {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            YearOverride::Year(year) => serializer.serialize_i32(*year),
            YearOverride::Hidden => serializer.serialize_str(""),
        }
    }
}

impl<'de> Deserialize<'de> for YearOverride {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = YearOverride;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a year, or \"\" for no year")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<YearOverride, E> {
                i32::try_from(v).map(YearOverride::Year).map_err(E::custom)
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<YearOverride, E> {
                i32::try_from(v).map(YearOverride::Year).map_err(E::custom)
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<YearOverride, E> {
                match v.trim() {
                    "" => Ok(YearOverride::Hidden),
                    text => text.parse().map(YearOverride::Year).map_err(E::custom),
                }
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// The DJ's edits to a tanda's header. `None` means "derive from the tracks";
/// `Some("")` means "show nothing".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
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
    /// The tanda's style. Not read from tags: `None` means the default,
    /// Traditional (see `metadata::derive::DEFAULT_STYLE`), and `Some("")`
    /// means no style at all.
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
        Self::with_overrides(path, TrackOverrides::default())
    }

    pub fn with_overrides(path: impl Into<String>, overrides: TrackOverrides) -> Self {
        Self {
            path: path.into(),
            overrides,
            id: ItemId::default(),
        }
    }
}

impl Tanda {
    pub fn new(tracks: Vec<TrackRef>) -> Self {
        Self {
            tracks,
            ..Self::default()
        }
    }

    /// The name the DJ gave it, if any.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// What it's called by its place (`index`, from 0): "Tanda N", whatever
    /// the other tandas are called (owner's rule, 2026-12-16).
    pub fn place_label(index: usize) -> String {
        format!("Tanda {}", index + 1)
    }

    /// What the DJ sees it called: its name, or its place's label.
    pub fn label(&self, index: usize) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| Self::place_label(index))
    }

    /// Names it; a blank name (or `None`) goes back to "Tanda N".
    /// Surrounding spaces are dropped.
    pub fn set_name(&mut self, name: Option<&str>) {
        self.name = tidy_title(name);
    }

    /// Whether it's the same tanda as `other`: its name, its tracks in
    /// their order with their edits, its overrides and its look (not its
    /// ids, nor what it's linked to). A saved tanda and a milonga's linked
    /// to it are compared so.
    pub fn same_content(&self, other: &Self) -> bool {
        let Self {
            name,
            tracks,
            overrides,
            display,
            library_id: _,
            id: _,
        } = self;
        *name == other.name
            && *tracks == other.tracks
            && *overrides == other.overrides
            && *display == other.display
    }

    /// The saved tanda it's linked to, if any.
    pub fn library_id(&self) -> Option<&str> {
        self.library_id.as_deref()
    }

    /// Links it to the saved tanda `id` (or unlinks it).
    pub fn link(&mut self, id: Option<String>) {
        self.library_id = id;
    }

    /// A copy with ids of its own (a saved tanda put in a milonga, maybe
    /// more than once): the same content, new tanda and track ids.
    pub fn fresh_copy(&self) -> Tanda {
        let mut copy = self.clone();
        copy.id = ItemId::default();
        for track in &mut copy.tracks {
            track.id = ItemId::default();
        }
        copy
    }
}

/// The app's default fade time until the DJ sets another (in Settings).
pub const DEFAULT_FADE_MS: u32 = 3000;

/// The shortest and longest fade times the app takes, in ms. The UI's
/// fields allow the same (0.5 to 30 seconds: `MAX_SECONDS` and `min` in
/// `src/shared/SecondsField.tsx` and its users must match).
pub const FADE_RANGE_MS: std::ops::RangeInclusive<u32> = 500..=30_000;

/// A fade time brought within [`FADE_RANGE_MS`]: 0 would cut the music at
/// once, and a huge one would never end.
pub fn clamp_fade_ms(ms: u32) -> u32 {
    ms.clamp(*FADE_RANGE_MS.start(), *FADE_RANGE_MS.end())
}

/// The app's default for when a cortina fades by itself, once turned on in
/// a milonga, until the DJ sets another in Settings.
pub const DEFAULT_CORTINA_FADE_AT_MS: u32 = 40_000;

/// The earliest and latest a cortina may fade by itself, in ms (5 s to 10
/// minutes). The UI's fields allow the same (`src/shared/fadeTimes.ts`).
pub const CORTINA_FADE_AT_RANGE_MS: std::ops::RangeInclusive<u32> = 5_000..=600_000;

/// When a cortina fades by itself, brought within [`CORTINA_FADE_AT_RANGE_MS`].
pub fn clamp_fade_at_ms(ms: u32) -> u32 {
    ms.clamp(
        *CORTINA_FADE_AT_RANGE_MS.start(),
        *CORTINA_FADE_AT_RANGE_MS.end(),
    )
}

/// Reads when a cortina fades by itself through [`clamp_fade_at_ms`].
fn deserialize_fade_at_ms<'de, D: Deserializer<'de>>(reader: D) -> Result<Option<u32>, D::Error> {
    Ok(Option::<u32>::deserialize(reader)?.map(clamp_fade_at_ms))
}

/// Reads a fade time from a file through [`clamp_fade_ms`]: serde fills the
/// field directly, without the setter (like Jackson's field access).
fn deserialize_fade_ms<'de, D: Deserializer<'de>>(reader: D) -> Result<Option<u32>, D::Error> {
    Ok(Option::<u32>::deserialize(reader)?.map(clamp_fade_ms))
}

impl Milonga {
    /// An empty milonga with a fade time (`None`: filled in when opened).
    pub fn with_fade_ms(fade_ms: Option<u32>) -> Self {
        Self {
            cortina_fade_ms: fade_ms.map(clamp_fade_ms),
            ..Self::default()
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

    /// The DJ's name for the milonga, if any: never blank, and without
    /// surrounding spaces.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Names the milonga; a blank title (or `None`) goes back to naming it
    /// after its file. Surrounding spaces are dropped.
    pub fn set_title(&mut self, title: Option<&str>) {
        self.title = tidy_title(title);
    }

    /// How long "Fade cortina" takes in this milonga, in ms. Every milonga
    /// has its own, saved in its file: a new one starts with the app's
    /// default, and so does one opened from a file without it (see
    /// [`Milonga::fill_fade_ms`]). [`DEFAULT_FADE_MS`] only if neither happened.
    pub fn fade_ms(&self) -> u32 {
        self.cortina_fade_ms.unwrap_or(DEFAULT_FADE_MS)
    }

    /// Sets the fade time, brought within [`FADE_RANGE_MS`].
    pub fn set_fade_ms(&mut self, ms: u32) {
        self.cortina_fade_ms = Some(clamp_fade_ms(ms));
    }

    /// Gives the milonga `ms` as its fade time if it has none yet (a new
    /// milonga, or a file from before every milonga had one).
    pub fn fill_fade_ms(&mut self, ms: u32) {
        if self.cortina_fade_ms.is_none() {
            self.set_fade_ms(ms);
        }
    }

    /// Gives the milonga Settings' fade time and tracks per tanda where it
    /// has none yet (a new milonga, or a file from before it had them).
    pub fn fill_defaults(&mut self, defaults: &MilongaDefaults) {
        self.fill_fade_ms(defaults.fade_ms);
        if self.tanda_sizes.is_none() {
            self.set_tanda_sizes(defaults.tanda_sizes.clone());
        }
    }

    /// How many tracks each genre's tandas should have (none listed: every
    /// tanda 3 or 4).
    pub fn tanda_sizes(&self) -> &[TandaSize] {
        self.tanda_sizes.as_deref().unwrap_or_default()
    }

    /// Sets how many tracks each genre's tandas should have, tidied
    /// ([`tidy_sizes`]).
    pub fn set_tanda_sizes(&mut self, sizes: Vec<TandaSize>) {
        self.tanda_sizes = Some(tidy_sizes(sizes));
    }

    /// When a cortina fades by itself, in ms from its start, if it does.
    pub fn cortina_fade_at_ms(&self) -> Option<u32> {
        self.cortina_fade_at_ms
    }

    /// Sets when a cortina fades by itself (`None`: never), brought within
    /// [`CORTINA_FADE_AT_RANGE_MS`].
    pub fn set_cortina_fade_at_ms(&mut self, ms: Option<u32>) {
        self.cortina_fade_at_ms = ms.map(clamp_fade_at_ms);
    }

    pub fn track_gap(&self) -> TrackGap {
        self.track_gap
    }

    pub fn set_track_gap(&mut self, gap: TrackGap) {
        self.track_gap = gap;
    }

    pub fn display(&self) -> &DisplayLook {
        &self.display
    }

    pub fn set_display(&mut self, look: DisplayLook) {
        self.display = look;
    }

    /// Every look in the milonga: its own, then the tandas' and cortina
    /// slots' (kept, used or not).
    pub fn looks(&self) -> impl Iterator<Item = &DisplayLook> {
        let own = self.items.iter().filter_map(|item| match item {
            Item::Tanda(tanda) => tanda.display.look.as_ref(),
            Item::Cortina(slot) => slot.display.look.as_ref(),
        });
        std::iter::once(&self.display).chain(own)
    }

    /// The `index`-th tanda's own look for the display.
    pub fn tanda_look_mut(&mut self, index: usize) -> Option<&mut OwnLook> {
        self.tanda_mut(index).map(|tanda| &mut tanda.display)
    }

    /// Cortina slot `slot`'s own look for the display.
    pub fn cortina_look_mut(&mut self, slot: usize) -> Option<&mut OwnLook> {
        self.slot_mut(slot).map(|slot| &mut slot.display)
    }

    /// Cortina slot `slot`.
    fn slot_mut(&mut self, slot: usize) -> Option<&mut CortinaSlot> {
        self.items
            .iter_mut()
            .filter_map(|item| match item {
                Item::Cortina(slot) => Some(slot),
                Item::Tanda(_) => None,
            })
            .nth(slot)
    }

    /// Drops the tandas' and slots' own looks that fail their checks (a
    /// hand-edited file): they use the milonga's.
    pub fn drop_invalid_looks(&mut self) {
        for item in &mut self.items {
            match item {
                Item::Tanda(tanda) => tanda.display.drop_invalid(),
                Item::Cortina(slot) => slot.display.drop_invalid(),
            }
        }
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
        match self.slot_mut(slot) {
            Some(existing) => {
                existing.path = path;
                true
            }
            None => false,
        }
    }

    /// Every row's id (each track's, and each cortina slot's, filled or
    /// not), in play order.
    pub fn row_ids(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.items
            .iter()
            .flat_map(|item| -> Box<dyn Iterator<Item = ItemId> + '_> {
                match item {
                    Item::Tanda(tanda) => Box::new(tanda.tracks.iter().map(|t| t.id)),
                    Item::Cortina(slot) => Box::new(std::iter::once(slot.id)),
                }
            })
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

    /// The `index`-th tanda (counting tandas only).
    pub fn tanda(&self, index: usize) -> Result<&Tanda, EditError> {
        self.tandas()
            .nth(index)
            .ok_or(EditError::NoSuchTanda(index))
    }

    /// A track by tanda and position.
    pub fn track(&self, tanda: usize, index: usize) -> Result<&TrackRef, EditError> {
        self.tanda(tanda)?
            .tracks
            .get(index)
            .ok_or(EditError::NoSuchTrack { tanda, index })
    }

    fn track_mut(&mut self, tanda: usize, index: usize) -> Result<&mut TrackRef, EditError> {
        self.tanda_mut(tanda)
            .ok_or(EditError::NoSuchTanda(tanda))?
            .tracks
            .get_mut(index)
            .ok_or(EditError::NoSuchTrack { tanda, index })
    }

    pub fn set_track_overrides(
        &mut self,
        tanda: usize,
        index: usize,
        overrides: TrackOverrides,
    ) -> Result<(), EditError> {
        self.track_mut(tanda, index)?.overrides = overrides;
        Ok(())
    }

    pub fn set_tanda_overrides(
        &mut self,
        index: usize,
        overrides: TandaOverrides,
    ) -> Result<(), EditError> {
        self.tanda_mut(index)
            .ok_or(EditError::NoSuchTanda(index))?
            .overrides = overrides;
        Ok(())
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
            items,
            ..Milonga::default()
        }
    }

    #[test]
    fn items_keep_their_ids_through_edits_but_ids_do_not_affect_equality() {
        let mut milonga = layout(&["A", "B"], &["c"]);
        let id_of_a = milonga.track(0, 0).unwrap().id;
        milonga.move_tanda(0, 1).unwrap();
        assert_eq!(milonga.track(1, 0).unwrap().id, id_of_a);

        let same_content = layout(&["B", "A"], &["c"]);
        assert_ne!(same_content.track(1, 0).unwrap().id, id_of_a, "fresh ids");
        assert_eq!(same_content, milonga, "ids are not part of equality");
    }

    #[test]
    fn tandas_keep_their_ids_through_edits_too() {
        let mut milonga = layout(&["A", "B", "C"], &["c1", "c2"]);
        let id_of = |milonga: &Milonga, index| milonga.tanda(index).unwrap().id;
        let (a, c) = (id_of(&milonga, 0), id_of(&milonga, 2));
        assert_ne!(a, c);
        milonga.move_tanda(0, 2).unwrap();
        assert_eq!(id_of(&milonga, 2), a);
        milonga.remove_tanda(0).unwrap();
        assert_eq!(id_of(&milonga, 0), c);
        milonga.move_track_to_new_tanda((0, 0), None).unwrap();
        assert!(
            ![a, c].contains(&id_of(&milonga, 2)),
            "a new tanda, a new id"
        );
        let (one, other) = (layout(&["B"], &[]), layout(&["B"], &[]));
        assert_ne!(id_of(&one, 0), id_of(&other, 0), "fresh ids");
        assert_eq!(one, other, "ids are not part of equality");
    }

    #[test]
    fn a_cortina_slot_keeps_its_id_when_filled_or_emptied() {
        // The page's selection stays on the slot (a cortina picked or dropped
        // there, or Clear).
        let mut milonga = layout(&["A", "B"], &[]);
        let id = milonga.cortinas().next().unwrap().id;
        assert!(milonga.set_cortina(0, Some("c".into())));
        assert_eq!(milonga.cortinas().next().unwrap().id, id);
        assert!(milonga.set_cortina(0, None));
        assert_eq!(milonga.cortinas().next().unwrap().id, id);
    }

    #[test]
    fn a_track_moves_into_a_cortina_slot_replacing_its_cortina_and_leaving_its_edits() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["A", "A2"]));
        milonga.push_tanda(tanda(&["B"]));
        milonga.set_cortina(0, Some("c".into()));
        let track = milonga.track(0, 1).unwrap().id;
        milonga
            .set_track_overrides(
                0,
                1,
                TrackOverrides {
                    title: Some("Mine".into()),
                    ..TrackOverrides::default()
                },
            )
            .unwrap();
        milonga.move_track_to_cortina((0, 1), 0).unwrap();
        assert_eq!(describe(&milonga), "A |A2| B");
        // The slot takes the track's id: playback and the selection follow it.
        assert_eq!(milonga.cortinas().next().unwrap().id, track);

        // Nothing there: nothing changes.
        // A refused move changes nothing, ids included (equality skips them).
        let ids = |m: &Milonga| m.cortinas().map(|s| s.id).collect::<Vec<_>>();
        let (before, before_ids) = (milonga.clone(), ids(&milonga));
        assert_eq!(
            milonga.move_track_to_cortina((0, 5), 0),
            Err(EditError::NoSuchTrack { tanda: 0, index: 5 })
        );
        assert_eq!(
            milonga.move_track_to_cortina((0, 0), 3),
            Err(EditError::NoSuchSlot(3))
        );
        assert_eq!((&milonga, ids(&milonga)), (&before, before_ids));
    }

    #[test]
    fn a_cortina_moves_into_a_tanda_leaving_its_slot_empty() {
        let mut milonga = layout(&["A", "B"], &["c"]);
        let cortina = milonga.cortinas().next().unwrap().id;
        milonga.move_cortina_to_track(0, (1, 0)).unwrap();
        assert_eq!(describe(&milonga), "A || c+B");
        // The cortina's id goes with it; the slot gets a new one.
        assert_eq!(milonga.track(1, 0).unwrap().id, cortina);
        assert_ne!(milonga.cortinas().next().unwrap().id, cortina);
        // Past the end: last.
        milonga.move_track_to_cortina((1, 0), 0).unwrap();
        milonga.move_cortina_to_track(0, (0, 9)).unwrap();
        assert_eq!(describe(&milonga), "A+c || B");

        // A refused move changes nothing, ids included (equality skips them).
        let ids = |m: &Milonga| m.cortinas().map(|s| s.id).collect::<Vec<_>>();
        let (before, before_ids) = (milonga.clone(), ids(&milonga));
        assert_eq!(
            milonga.move_cortina_to_track(0, (0, 0)),
            Err(EditError::EmptySlot(0))
        );
        assert_eq!(
            milonga.move_cortina_to_track(4, (0, 0)),
            Err(EditError::NoSuchSlot(4))
        );
        assert_eq!((&milonga, ids(&milonga)), (&before, before_ids));
        milonga.set_cortina(0, Some("c".into()));
        let (before, before_ids) = (milonga.clone(), ids(&milonga));
        assert_eq!(
            milonga.move_cortina_to_track(0, (7, 0)),
            Err(EditError::NoSuchTanda(7))
        );
        assert_eq!((&milonga, ids(&milonga)), (&before, before_ids));
    }

    #[test]
    fn removing_a_tanda_says_whether_it_loses_a_cortina_as_it_does() {
        /// Tandas, cortinas, the tanda removed, and whether a cortina goes.
        type Case<'a> = (&'a [&'a str], &'a [&'a str], usize, bool);
        // Each layout: the question warns exactly when the removal drops a
        // cortina (`remove_tanda` never fills a slot, so a lost cortina is
        // one filled slot fewer, even with the same file in both).
        let cases: [Case; 14] = [
            (&["A"], &[], 0, false),
            (&["A", "B"], &["c1"], 0, true),
            (&["A", "B"], &["c1"], 1, true),
            (&["A", "B"], &[""], 0, false),
            (&["A", "B"], &[""], 1, false),
            (&["A", "B", "C"], &["c1", ""], 0, true),
            (&["A", "B", "C"], &["", "c2"], 0, false),
            (&["A", "B", "C"], &["c1", "c2"], 1, true),
            (&["A", "B", "C"], &["c", "c"], 1, true),
            (&["A", "B", "C"], &["", "c2"], 1, false),
            (&["A", "B", "C"], &["c1", ""], 1, false),
            (&["A", "B", "C"], &["", ""], 1, false),
            (&["A", "B", "C"], &["", "c2"], 2, true),
            (&["A", "B", "C"], &["c1", ""], 2, false),
        ];
        let filled = |m: &Milonga| m.cortinas().filter(|s| s.path.is_some()).count();
        for (tandas, cortinas, index, loses) in cases {
            let mut milonga = layout(tandas, cortinas);
            let before = filled(&milonga);
            assert_eq!(
                milonga.removal_loses_cortina(index),
                loses,
                "{cortinas:?} {index}"
            );
            milonga.remove_tanda(index).unwrap();
            assert_eq!(
                before - filled(&milonga),
                usize::from(loses),
                "{cortinas:?} {index}"
            );
        }
        assert!(!layout(&["A"], &[]).removal_loses_cortina(5));
    }

    #[test]
    fn a_removed_tandas_two_slots_become_the_one_whose_cortina_stays() {
        // Its id goes with the cortina, so playback and the page's selection
        // follow it.
        let slot_ids = |milonga: &Milonga| milonga.cortinas().map(|s| s.id).collect::<Vec<_>>();
        let mut milonga = layout(&["A", "B", "C"], &["", "c2"]);
        let before = slot_ids(&milonga);
        milonga.remove_tanda(1).unwrap();
        assert_eq!(
            slot_ids(&milonga),
            [before[1]],
            "only the later one had a cortina"
        );

        for cortinas in [["c1", "c2"], ["c1", ""], ["", ""]] {
            let mut milonga = layout(&["A", "B", "C"], &cortinas);
            let before = slot_ids(&milonga);
            milonga.remove_tanda(1).unwrap();
            assert_eq!(
                slot_ids(&milonga),
                [before[0]],
                "{cortinas:?}: the earlier one"
            );
        }
    }

    fn colored(color: &str) -> DisplayLook {
        DisplayLook {
            background_color: color.into(),
            ..DisplayLook::default()
        }
    }

    #[test]
    fn a_tanda_or_slot_uses_the_milongas_look_until_given_its_own() {
        let mut milonga = layout(&["A", "B"], &["c"]);
        milonga.set_display(colored("#111111"));
        let tanda = milonga.tanda(0).unwrap();
        assert_eq!(tanda.display, OwnLook::default());
        assert!(tanda.display.use_milonga);
        assert_eq!(
            tanda.display.effective(milonga.display()),
            milonga.display()
        );

        // Its own, the first time: a copy of the milonga's, to change from.
        let milonga_look = milonga.display().clone();
        let own = milonga.tanda_look_mut(0).unwrap();
        own.use_own(true, &milonga_look);
        assert_eq!(own.look.as_ref(), Some(&milonga_look));
        own.look = Some(colored("#222222"));
        let own = milonga.tanda(0).unwrap().display.clone();
        assert_eq!(own.effective(milonga.display()), &colored("#222222"));

        // Back to the milonga's: its own is kept, just not used; and used
        // again as it was.
        let own = milonga.tanda_look_mut(0).unwrap();
        own.use_own(false, &milonga_look);
        assert_eq!(own.look, Some(colored("#222222")));
        assert_eq!(own.effective(&milonga_look), &milonga_look);
        own.use_own(true, &milonga_look);
        assert_eq!(own.effective(&milonga_look), &colored("#222222"));

        // A cortina slot alike.
        let slot = milonga.cortina_look_mut(0).unwrap();
        slot.use_own(true, &milonga_look);
        assert_eq!(slot.look.as_ref(), Some(&milonga_look));
        assert!(milonga.cortina_look_mut(1).is_none(), "one slot only");
        assert_eq!(
            milonga.looks().count(),
            3,
            "the milonga's, the tanda's, the slot's"
        );
    }

    #[test]
    fn an_own_look_is_part_of_the_milonga() {
        // Changing it is a change (to save): equality compares it.
        let before = layout(&["A", "B"], &["c"]);
        let mut milonga = before.clone();
        milonga.tanda_look_mut(0).unwrap().use_milonga = false;
        assert_ne!(milonga, before);
        let mut milonga = before.clone();
        milonga.cortina_look_mut(0).unwrap().look = Some(colored("#222222"));
        assert_ne!(milonga, before);
    }

    #[test]
    fn an_invalid_own_look_is_dropped() {
        let mut milonga = layout(&["A", "B"], &["c"]);
        milonga.tanda_look_mut(0).unwrap().look = Some(colored("not a color"));
        milonga.cortina_look_mut(0).unwrap().look = Some(colored("#222222"));
        milonga.drop_invalid_looks();
        assert_eq!(milonga.tanda(0).unwrap().display.look, None);
        assert_eq!(
            milonga.cortinas().next().unwrap().display.look,
            Some(colored("#222222"))
        );
    }

    #[test]
    fn a_tanda_is_called_by_its_name_or_its_place() {
        let mut tanda = Tanda::new(vec![]);
        assert_eq!(tanda.label(2), "Tanda 3");
        tanda.set_name(Some("  Di Sarli set "));
        assert_eq!(tanda.label(2), "Di Sarli set");
        // Blank: back to its place, and nothing to save.
        tanda.set_name(Some("   "));
        assert_eq!((tanda.name(), tanda.label(0)), (None, "Tanda 1".into()));
        // A name is part of the milonga (an edit to save).
        let named = Tanda {
            name: Some("Mine".into()),
            ..Tanda::default()
        };
        assert_ne!(named, Tanda::default());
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

    /// A milonga of tandas named by their single track, e.g. ["A", "B", "C"],
    /// with cortina slots filled as given ("" = empty).
    fn layout(tandas: &[&str], cortinas: &[&str]) -> Milonga {
        let mut milonga = Milonga::default();
        for name in tandas {
            milonga.push_tanda(tanda(&[name]));
        }
        for (slot, path) in cortinas.iter().enumerate() {
            milonga.set_cortina(slot, Some((*path).to_owned()).filter(|p| !p.is_empty()));
        }
        milonga
    }

    /// The milonga in play order: tanda tracks joined by "+", cortinas as
    /// "|name|", empty slots as "||".
    fn describe(milonga: &Milonga) -> String {
        milonga
            .items()
            .iter()
            .map(|item| match item {
                Item::Tanda(t) => t
                    .tracks
                    .iter()
                    .map(|t| t.path.as_str())
                    .collect::<Vec<_>>()
                    .join("+"),
                Item::Cortina(c) => format!("|{}|", c.path.as_deref().unwrap_or("")),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn several_rows_move_together_in_play_order() {
        // a1 a2 | k | b1 | (empty) | c1
        let mut milonga = layout(&["a1", "b1", "c1"], &["k", ""]);
        milonga
            .tanda_mut(0)
            .unwrap()
            .tracks
            .push(TrackRef::new("a2"));
        let id = |m: &Milonga, t, i| m.track(t, i).unwrap().id;
        let (a1, a2, b1) = (id(&milonga, 0, 0), id(&milonga, 0, 1), id(&milonga, 1, 0));
        let k = milonga.cortinas().next().unwrap().id;
        let empty = milonga.cortinas().nth(1).unwrap().id;

        // Into tanda 3 before c1, given in any order: play order kept; the
        // cortina leaves its slot, its id with it; the empty slot is no row.
        let mut moved = milonga.clone();
        let to = MoveTo::Tanda { tanda: 2, index: 0 };
        moved.move_items(&[b1, k, a1, empty], to).unwrap();
        assert_eq!(
            describe(&moved),
            "a2 ||  || a1+k+b1+c1",
            "tandas stay, emptied"
        );
        assert_eq!(moved.track(2, 1).unwrap().id, k);
        assert_ne!(moved.cortinas().next().unwrap().id, k, "the slot, a new id");

        // Rows not next to each other, dropped between them: a b c d with
        // a and c dropped before c (index 2) gives b a c d.
        let mut spread = layout(&["a"], &[]);
        for path in ["b", "c", "d"] {
            spread
                .tanda_mut(0)
                .unwrap()
                .tracks
                .push(TrackRef::new(path));
        }
        let (a, c) = (id(&spread, 0, 0), id(&spread, 0, 2));
        let to = MoveTo::Tanda { tanda: 0, index: 2 };
        spread.move_items(&[a, c], to).unwrap();
        assert_eq!(describe(&spread), "b+a+c+d");

        // Within their own tanda: counted as before the move.
        let mut within = milonga.clone();
        let to = MoveTo::Tanda { tanda: 0, index: 2 };
        within.move_items(&[a1], to).unwrap();
        assert_eq!(describe(&within), "a2+a1 |k| b1 || c1");

        // Into a new tanda above tanda 2, or at the end.
        let mut new = milonga.clone();
        new.move_items(&[a2, b1], MoveTo::NewTanda { at: Some(1) })
            .unwrap();
        assert_eq!(describe(&new), "a1 |k| a2+b1 ||  || c1");
        let mut end = milonga.clone();
        end.move_items(&[a2], MoveTo::NewTanda { at: None })
            .unwrap();
        assert_eq!(describe(&end), "a1 |k| b1 || c1 || a2");

        // Nowhere to go, or nothing to move: nothing changes.
        let before = milonga.clone();
        let far = MoveTo::Tanda { tanda: 9, index: 0 };
        assert_eq!(
            milonga.move_items(&[a1], far),
            Err(EditError::NoSuchTanda(9))
        );
        let past = MoveTo::NewTanda { at: Some(9) };
        assert_eq!(
            milonga.move_items(&[a1], past),
            Err(EditError::NoSuchTanda(9))
        );
        milonga
            .move_items(&[empty], MoveTo::NewTanda { at: None })
            .unwrap();
        assert_eq!(milonga, before);
    }

    #[test]
    fn several_rows_are_removed_at_once_leaving_their_tandas() {
        let mut milonga = layout(&["a", "b"], &["k"]);
        milonga
            .tanda_mut(0)
            .unwrap()
            .tracks
            .push(TrackRef::new("a2"));
        let a = milonga.track(0, 0).unwrap().id;
        let a2 = milonga.track(0, 1).unwrap().id;
        let b = milonga.track(1, 0).unwrap().id;
        let slot = milonga.cortinas().next().unwrap().id;
        let tanda = milonga.tanda(0).unwrap().id;
        milonga.remove_items(&[a, b, slot, tanda]);
        assert_eq!(
            describe(&milonga),
            "a2 || ",
            "tandas stay, emptied, or named"
        );
        milonga.remove_items(&[a2]);
        assert_eq!(describe(&milonga), " || ");
        let before = milonga.clone();
        milonga.remove_items(&[a, slot]);
        assert_eq!(milonga, before, "gone already: nothing");
    }

    #[test]
    fn clearing_empty_tandas_keeps_those_between_cortinas() {
        // Empty: 1 (kept: a cortina on its one side, after it), 3 and 4
        // (an empty slot beside each: they go, merging their slots, k3
        // kept), and 6 (last, an empty slot before it: goes).
        let mut milonga = layout(&["", "b", "", "", "e", ""], &["k1", "", "k3", "", ""]);
        for index in [0, 2, 3, 5] {
            milonga.tanda_mut(index).unwrap().tracks.clear();
        }
        assert_eq!(describe(&milonga), " |k1| b ||  |k3|  || e || ");
        assert!(milonga.has_clearable_tanda());
        assert_eq!(milonga.clear_empty_tandas(), 3);
        assert_eq!(describe(&milonga), " |k1| b |k3| e");
        assert!(!milonga.has_clearable_tanda());
        assert_eq!(milonga.clear_empty_tandas(), 0);

        // An empty tanda with no slots: gone.
        let mut alone = layout(&["x"], &[]);
        alone.tanda_mut(0).unwrap().tracks.clear();
        assert_eq!(alone.clear_empty_tandas(), 1);
        assert_eq!(alone.tandas().count(), 0);
    }

    #[test]
    fn moving_a_track_within_a_tanda() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(tanda(&["a", "b", "c"]));
        milonga.move_track((0, 0), (0, 2)).unwrap();
        assert_eq!(describe(&milonga), "b+c+a");
        milonga.move_track((0, 2), (0, 0)).unwrap();
        assert_eq!(describe(&milonga), "a+b+c");
    }

    #[test]
    fn moving_a_track_to_another_tanda() {
        let mut milonga = layout(&["a", "x"], &["c1"]);
        milonga.move_track((0, 0), (1, 0)).unwrap();
        assert_eq!(describe(&milonga), " |c1| a+x", "the emptied tanda stays");
        milonga.move_track((1, 1), (0, 99)).unwrap();
        assert_eq!(describe(&milonga), "x |c1| a", "past the end means last");
    }

    #[test]
    fn moving_a_track_to_a_new_tanda() {
        let mut milonga = layout(&["a", "b"], &["c1"]);
        milonga.move_track_to_new_tanda((0, 0), None).unwrap();
        assert_eq!(
            describe(&milonga),
            " |c1| b || a",
            "the emptied tanda stays; the new one comes after a new empty slot"
        );
        let before = milonga.clone();
        assert_eq!(
            milonga.move_track_to_new_tanda((0, 0), None),
            Err(EditError::NoSuchTrack { tanda: 0, index: 0 })
        );
        assert_eq!(milonga, before);
    }

    #[test]
    fn moving_a_track_to_a_new_tanda_above_another() {
        let mut milonga = layout(&["a", "c"], &["c1"]);
        milonga
            .tanda_mut(0)
            .unwrap()
            .tracks
            .push(TrackRef::new("b"));
        milonga.move_track_to_new_tanda((0, 1), Some(1)).unwrap();
        assert_eq!(describe(&milonga), "a |c1| b || c");
        // Nowhere to go: nothing changes.
        let before = milonga.clone();
        assert_eq!(
            milonga.move_track_to_new_tanda((0, 0), Some(4)),
            Err(EditError::NoSuchTanda(4))
        );
        assert_eq!(milonga, before);
    }

    #[test]
    fn a_new_tanda_goes_above_another_with_an_empty_slot_after_it() {
        let mut milonga = layout(&["A", "B"], &["c1"]);
        milonga.insert_tanda(1, tanda(&["N"])).unwrap();
        assert_eq!(describe(&milonga), "A |c1| N || B", "c1 stays where it was");
        milonga.insert_tanda(0, tanda(&["F"])).unwrap();
        assert_eq!(describe(&milonga), "F || A |c1| N || B");
        milonga.insert_tanda(4, tanda(&["L"])).unwrap();
        assert_eq!(
            describe(&milonga),
            "F || A |c1| N || B || L",
            "last: the slot before it"
        );
        let before = milonga.clone();
        assert_eq!(
            milonga.insert_tanda(6, Tanda::default()),
            Err(EditError::NoSuchTanda(6))
        );
        assert_eq!(milonga, before);
        let mut empty = Milonga::default();
        empty.insert_tanda(0, Tanda::default()).unwrap();
        assert_eq!(describe(&empty), "", "one empty tanda, no slot");
        assert_eq!(empty.tandas().count(), 1);
        assert!(milonga.check().is_ok() && empty.check().is_ok());
    }

    #[test]
    fn a_bad_move_changes_nothing() {
        let mut milonga = layout(&["a", "b"], &[]);
        let before = milonga.clone();
        assert_eq!(
            milonga.move_track((0, 5), (1, 0)),
            Err(EditError::NoSuchTrack { tanda: 0, index: 5 })
        );
        assert_eq!(
            milonga.move_track((0, 0), (7, 0)),
            Err(EditError::NoSuchTanda(7))
        );
        assert_eq!(milonga, before);
    }

    #[test]
    fn moving_a_tanda_leaves_the_cortinas_in_place() {
        let mut milonga = layout(&["A", "B", "C"], &["c1", "c2"]);
        milonga.move_tanda(0, 2).unwrap();
        assert_eq!(describe(&milonga), "B |c1| C |c2| A");
        milonga.move_tanda(2, 0).unwrap();
        assert_eq!(describe(&milonga), "A |c1| B |c2| C");
        assert_eq!(milonga.move_tanda(3, 0), Err(EditError::NoSuchTanda(3)));
    }

    #[test]
    fn removing_a_tanda_merges_the_gaps_around_it() {
        // First and last tandas take their only neighbouring slot with them.
        let mut milonga = layout(&["A", "B", "C"], &["c1", "c2"]);
        milonga.remove_tanda(0).unwrap();
        assert_eq!(describe(&milonga), "B |c2| C");
        let mut milonga = layout(&["A", "B", "C"], &["c1", "c2"]);
        milonga.remove_tanda(2).unwrap();
        assert_eq!(describe(&milonga), "A |c1| B");

        // A middle tanda: the merged slot keeps whichever cortina there was.
        let mut milonga = layout(&["A", "B", "C"], &["c1", "c2"]);
        milonga.remove_tanda(1).unwrap();
        assert_eq!(
            describe(&milonga),
            "A |c1| C",
            "both filled: the earlier one stays"
        );
        let mut milonga = layout(&["A", "B", "C"], &["", "c2"]);
        milonga.remove_tanda(1).unwrap();
        assert_eq!(
            describe(&milonga),
            "A |c2| C",
            "an empty slot doesn't win over a cortina"
        );

        let mut milonga = layout(&["A"], &[]);
        milonga.remove_tanda(0).unwrap();
        assert_eq!(describe(&milonga), "");
        assert_eq!(milonga.check(), Ok(()));
    }

    #[test]
    fn removing_a_track_keeps_its_tanda() {
        let mut milonga = layout(&["a"], &[]);
        assert_eq!(milonga.remove_track(0, 0).unwrap().path, "a");
        assert_eq!(milonga.tandas().count(), 1);
        assert_eq!(
            milonga.remove_track(0, 0),
            Err(EditError::NoSuchTrack { tanda: 0, index: 0 })
        );
    }

    #[test]
    fn overrides_can_be_set_on_tracks_and_tandas() {
        let mut milonga = layout(&["a", "b"], &[]);
        let singer = TrackOverrides {
            singer: Some("Morán".into()),
            ..TrackOverrides::default()
        };
        milonga.set_track_overrides(1, 0, singer.clone()).unwrap();
        assert_eq!(milonga.track(1, 0).unwrap().overrides, singer);
        let years = TandaOverrides {
            years: Some("1940s".into()),
            ..TandaOverrides::default()
        };
        milonga.set_tanda_overrides(0, years.clone()).unwrap();
        assert_eq!(milonga.tanda(0).unwrap().overrides, years);
        assert!(
            milonga
                .set_tanda_overrides(2, TandaOverrides::default())
                .is_err()
        );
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
