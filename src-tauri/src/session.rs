//! The open milonga: the model, where it's saved, whether it has unsaved
//! changes, and the tags of every file it refers to.
//!
//! The UI never edits the milonga itself. It sends actions (drop tracks here,
//! apply an [`Edit`], save...) and renders the [`MilongaView`] it gets back.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use crate::metadata::derive::{
    RunningTime, TandaInfo, TrackTime, apply_tanda_overrides, apply_track_overrides, cortina_time,
    derive_tanda, effective_overrides, milonga_time, tanda_incomplete, tanda_time,
};
use crate::milonga::file::{self, FileError};
use crate::milonga::look::{DisplayLook, LookError};
use crate::milonga::model::{
    EditError, ItemId, Milonga, OwnLook, Tanda, TandaOverrides, TrackGap, TrackOverrides, TrackRef,
};
use crate::milonga::sizes::{MilongaDefaults, TandaSize};
use crate::recovery::Snapshot;
use crate::tracks::tags::{TagMapping, read_track};
use crate::tracks::write::{Field, FieldWrite, WriteError, write_fields};
use crate::tracks::{Stamp, Track};

mod edit;
mod export;
mod focus;
mod history;
mod import;
mod library_send;
mod repair;
mod saved;
pub use edit::{Edit, MoveTarget, TrackChange};
pub use focus::{Focus, Section};
use history::History;
pub use import::ImportCounts;
pub use library_send::{Sent, TandaChoice};
pub use repair::{Repair, ToRepair};
pub use saved::{AsSaved, LibraryLink, UNNAMED_SAVED};

/// Where dropped tracks go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DropTarget {
    /// A new tanda at the end of the milonga.
    NewTanda,
    /// A new tanda just above tanda `index` (its place then), with an empty
    /// cortina slot after it (`Milonga::insert_tanda`).
    NewTandaAt { index: u32 },
    /// The end of an existing tanda.
    Tanda { index: u32 },
    /// Tanda `index`, at position `at` (0: first; past its end: last): a
    /// library track sent after the selected track (`library_send.rs`).
    TandaAt { index: u32, at: u32 },
    /// A cortina slot (`slot` is between tanda `slot` and `slot + 1`).
    Cortina { slot: u32 },
}

/// A track's position: tanda number and position in it, both from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrackPos {
    pub tanda: u32,
    pub index: u32,
}

impl TrackPos {
    fn get(self) -> (usize, usize) {
        (self.tanda as usize, self.index as usize)
    }
}

/// Everything the UI shows of the open milonga.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MilongaView {
    /// The DJ's title for it, else the file name without extension, else
    /// "Untitled milonga".
    pub name: String,
    /// Where it's saved, or `None` if it never was.
    pub path: Option<String>,
    /// Unsaved changes.
    pub dirty: bool,
    /// How long "Fade cortina" takes in this milonga, in ms (saved in its
    /// file; a new milonga starts with the app's default).
    pub fade_ms: u32,
    /// When a cortina fades by itself, in ms from its start, if it does.
    #[ts(optional = nullable)]
    pub cortina_fade_at_ms: Option<u32>,
    /// How many tracks each genre's tandas should have.
    pub tanda_sizes: Vec<TandaSize>,
    pub track_gap: TrackGap,
    /// How the display window looks.
    pub display: DisplayLook,
    pub tandas: Vec<TandaView>,
    /// Each cortina slot's id, in slot order (`cortinas` holds what's in them).
    pub cortina_ids: Vec<ItemId>,
    /// Each cortina slot's own look for the display, in slot order.
    pub cortina_looks: Vec<OwnLook>,
    /// `cortinas[i]` sits between `tandas[i]` and `tandas[i + 1]`.
    pub cortinas: Vec<Option<TrackView>>,
    /// Whether "Clear empty tandas" would remove any.
    pub can_clear_empty_tandas: bool,
    /// How long the tandas take, and the cortinas too when they fade by
    /// themselves (`time_counts_cortinas`; otherwise when the DJ fades
    /// each is unknown).
    pub time: RunningTime,
    /// `time` counts the cortinas (they fade by themselves).
    pub time_counts_cortinas: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TandaView {
    /// The tanda's id while the app runs: the page follows its selection
    /// through edits by it (`ItemId`).
    pub id: ItemId,
    /// The name the DJ gave it, if any: what its rename field opens with.
    #[ts(optional = nullable)]
    pub name: Option<String>,
    /// What the DJ sees it called: its name, or `place_label`.
    pub label: String,
    /// What it's called by its place ("Tanda N"): without a name, and what
    /// an empty name falls back to.
    pub place_label: String,
    /// The header the DJ sees: `derived` with `overrides` applied.
    pub info: TandaInfo,
    /// The header as derived from the tracks, before the tanda's overrides.
    pub derived: TandaInfo,
    pub overrides: TandaOverrides,
    /// Its own look for the display, and whether it's used.
    pub display: OwnLook,
    /// Removing it would lose a cortina (the question before removing says
    /// so only then).
    pub removal_loses_cortina: bool,
    /// Linked to a saved tanda still in the library (the Tandas tab):
    /// whether it's changed since. None: never saved, or its saved one gone.
    #[ts(optional = nullable)]
    pub library_link: Option<LibraryLink>,
    pub tracks: Vec<TrackView>,
    /// How long the tanda takes, with the gap after each of its tracks.
    pub time: RunningTime,
    /// It hasn't the number of tracks its genre should have (the
    /// milonga's `tanda_sizes`; else 3 or 4): "Highlight Incomplete".
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrackView {
    /// The track's id (this occurrence's), or the cortina slot's: the page
    /// follows its selection through edits by it (`ItemId`).
    pub id: ItemId,
    /// What the DJ sees: `tags` with `overrides` applied.
    pub track: Track,
    /// The values in the file's tags.
    pub tags: Track,
    /// This occurrence's overrides (empty for cortinas).
    pub overrides: TrackOverrides,
    /// The file wasn't found. It's kept in the milonga but can't be played.
    pub missing: bool,
}

/// The result of a drop, so the UI can tell the DJ about anything unexpected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DropResult {
    pub view: MilongaView,
    /// Tracks added (or 1 for a filled cortina slot).
    pub added: u32,
    /// Dropped items that weren't audio.
    pub skipped: u32,
    /// Audio files that weren't used: a cortina slot takes only one file.
    pub unused: u32,
}

#[derive(Debug, Error)]
pub enum SessionError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error("this milonga hasn't been saved yet; choose where to save it")]
    NoPath,
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error("could not write the tags: {0}")]
    Write(#[from] WriteError),
    #[error("the file is missing, so its tags can't be written")]
    MissingFile,
    #[error(transparent)]
    Look(#[from] LookError),
    #[error("another milonga was opened while looking, so nothing was repaired")]
    Replaced,
}

/// A file's tags, and whether it existed when last read.
#[derive(Debug, Clone)]
struct FileInfo {
    track: Track,
    missing: bool,
    /// Its stamp just before its tags were read (`None`: not known, as for
    /// a dropped file, read by `tracks::read_dropped`).
    stamp: Option<Stamp>,
}

/// The tags of some files, read with [`read_files`] (the slow part, done
/// without holding the session's lock) and then given to the session.
#[derive(Debug)]
pub struct ReadFiles(HashMap<String, FileInfo>);

impl ReadFiles {
    /// Each file that was there: its path, tags and stamp (in no order).
    pub fn existing(&self) -> impl Iterator<Item = (&str, &Track, Option<Stamp>)> {
        (self.0.iter())
            .filter(|(_, info)| !info.missing)
            .map(|(path, info)| (path.as_str(), &info.track, info.stamp))
    }
}

/// Reads the tags of the files at `paths`, each once. A file that isn't
/// there is flagged as missing.
pub fn read_files<'a>(paths: impl IntoIterator<Item = &'a str>, mapping: &TagMapping) -> ReadFiles {
    let mut files = HashMap::new();
    for path in paths {
        if !files.contains_key(path) {
            files.insert(path.to_owned(), read_file(Path::new(path), mapping));
        }
    }
    ReadFiles(files)
}

/// The files to read again after the tag mapping changed ([`Session::files_to_read`]),
/// and when they were asked for: tags read since then (a write-back, a drop)
/// are newer than what's read for them now, and are kept.
#[derive(Debug)]
pub struct FilesToRead {
    pub paths: Vec<String>,
    session: u64,
    version: u64,
}

/// Numbers every session made, so [`FilesToRead`] from a milonga since
/// replaced is ignored. (An atomic counter, like Java's `AtomicLong`.)
static SESSIONS: AtomicU64 = AtomicU64::new(0);

/// A milonga's name: the DJ's title, else its file's name without
/// extension, else "Untitled milonga".
pub fn milonga_name(milonga: &Milonga, path: Option<&Path>) -> String {
    if let Some(title) = milonga.title() {
        return title.to_owned();
    }
    path.and_then(Path::file_stem).map_or_else(
        || "Untitled milonga".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// A save that worked. If the file it replaced couldn't be kept as the
/// previous version, why: for the problem log (the save went ahead).
#[derive(Debug)]
pub struct Saved {
    pub previous_not_kept: Option<std::io::Error>,
}

/// No `Default` and no `new()`: every way to make one decides its fade time
/// (like a Java class with no no-argument constructor).
#[derive(Debug)]
pub struct Session {
    milonga: Milonga,
    path: Option<PathBuf>,
    dirty: bool,
    /// Tags of every file the milonga refers to, keyed by path.
    files: HashMap<String, FileInfo>,
    /// This session's number (see [`SESSIONS`]).
    id: u64,
    /// Counts the files' tags kept since the milonga was opened, and the
    /// count when each file's were: see [`FilesToRead`].
    version: u64,
    file_versions: HashMap<String, u64>,
    /// Undo and redo, while it's open.
    history: History,
    /// The milonga as last opened or saved (None: never, as a recovered
    /// one): undoing back to it, it has no unsaved changes again.
    saved: Option<Milonga>,
    /// The library's saved tandas, by id (`use_saved`): what a linked
    /// tanda is compared with.
    saved_tandas: HashMap<String, Tanda>,
    /// What the main window has selected, if one item (a tanda, a track, a
    /// cortina slot): where ➡ sends library tracks (`library_send.rs`);
    /// and the number of the page's message that said so (a later one
    /// wins). Never saved.
    selected: Option<ItemId>,
    selected_seq: u64,
}

impl Session {
    /// An empty, unsaved milonga whose fade time is `fade_ms`, with no
    /// genres' tracks per tanda (the tests' new milonga).
    pub fn with_fade_ms(fade_ms: u32) -> Self {
        Self::new(&MilongaDefaults::with_fade_ms(fade_ms))
    }

    /// An empty, unsaved milonga with the app's `defaults` (Settings' fade
    /// time and tracks per tanda, when it's made).
    pub fn new(defaults: &MilongaDefaults) -> Self {
        let mut milonga = Milonga::default();
        milonga.fill_defaults(defaults);
        Self {
            saved: Some(milonga.clone()),
            milonga,
            path: None,
            dirty: false,
            files: HashMap::new(),
            id: SESSIONS.fetch_add(1, Ordering::Relaxed),
            version: 0,
            file_versions: HashMap::new(),
            history: History::default(),
            saved_tandas: HashMap::new(),
            selected: None,
            selected_seq: 0,
        }
    }

    /// Opens a milonga file and reads the tags of every file it refers to.
    /// Files that don't exist are kept and flagged as missing. A file
    /// without a fade time (from before every milonga had one), or tracks
    /// per tanda, gets the app's `defaults` now; they're written with the
    /// next save, but don't count as an unsaved change.
    pub fn open(
        path: &Path,
        mapping: &TagMapping,
        defaults: &MilongaDefaults,
    ) -> Result<Self, SessionError> {
        let mut milonga = file::load(path)?;
        milonga.fill_defaults(defaults);
        let files = read_files(milonga.paths(), mapping).0;
        Ok(Self {
            saved: Some(milonga.clone()),
            milonga,
            path: Some(path.to_owned()),
            dirty: false,
            files,
            id: SESSIONS.fetch_add(1, Ordering::Relaxed),
            version: 0,
            file_versions: HashMap::new(),
            history: History::default(),
            saved_tandas: HashMap::new(),
            selected: None,
            selected_seq: 0,
        })
    }

    /// Saves to `path` (Save As), or to where it was last saved (Save). The
    /// file it replaces is kept as `<name>.previous` (Vibe Check REL-02; see
    /// `file::save_keeping_previous`).
    pub fn save(&mut self, path: Option<&Path>) -> Result<Saved, SessionError> {
        let path = match path {
            Some(path) => file::with_extension(path),
            None => self.path.clone().ok_or(SessionError::NoPath)?,
        };
        let previous_not_kept = file::save_keeping_previous(&path, &self.milonga)?;
        self.path = Some(path);
        self.dirty = false;
        self.saved = Some(self.milonga.clone());
        Ok(Saved { previous_not_kept })
    }

    /// Adds tracks (already read from disk) where they were dropped.
    /// Returns how many tracks were added and how many weren't used.
    pub fn add_tracks(
        &mut self,
        tracks: Vec<Track>,
        target: DropTarget,
    ) -> Result<(u32, u32), SessionError> {
        if tracks.is_empty() {
            return Ok((0, 0));
        }
        let before = self.milonga.clone();
        let count = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
        let refs: Vec<TrackRef> = tracks
            .iter()
            .map(|t| TrackRef::new(t.path.clone()))
            .collect();

        let (added, unused) = match target {
            DropTarget::NewTanda => {
                self.milonga.push_tanda(Tanda::new(refs));
                (count, 0)
            }
            DropTarget::NewTandaAt { index } => {
                self.milonga
                    .insert_tanda(index as usize, Tanda::new(refs))?;
                (count, 0)
            }
            DropTarget::Tanda { index } => {
                let tanda = self
                    .milonga
                    .tanda_mut(index as usize)
                    .ok_or(EditError::NoSuchTanda(index as usize))?;
                tanda.tracks.extend(refs);
                (count, 0)
            }
            DropTarget::TandaAt { index, at } => {
                let tanda = self
                    .milonga
                    .tanda_mut(index as usize)
                    .ok_or(EditError::NoSuchTanda(index as usize))?;
                let at = (at as usize).min(tanda.tracks.len());
                tanda.tracks.splice(at..at, refs);
                (count, 0)
            }
            DropTarget::Cortina { slot } => {
                let cortina = refs[0].path.clone();
                if !self.milonga.set_cortina(slot as usize, Some(cortina)) {
                    return Err(EditError::NoSuchSlot(slot as usize).into());
                }
                (1, count - 1)
            }
        };

        for track in tracks {
            let path = track.path.clone();
            let info = FileInfo {
                track,
                missing: false,
                stamp: None,
            };
            self.keep_file(path, info);
        }
        if self.milonga == before {
            return Ok((added, unused));
        }
        self.dirty = self.differs_from_saved();
        let action = match target {
            DropTarget::Cortina { .. } => "Set Cortina",
            _ => "Add Tracks",
        };
        let focus = focus::of_drop(target, &before, &self.milonga);
        self.history
            .record(before, action, focus, None, Instant::now());
        Ok((added, unused))
    }

    /// Every file it has tags for, to read again (the tag mapping changed):
    /// those in the milonga, and those only its history still holds (see
    /// [`Session::use_files`]).
    pub fn files_to_read(&self) -> FilesToRead {
        FilesToRead {
            // Every file it has known, not only those in it now: undo can
            // bring back one that left.
            paths: self.files.keys().cloned().collect(),
            session: self.id,
            version: self.version,
        }
    }

    /// The milonga's files that were there when last read, with their tags
    /// and stamps (each as often as it's used): those the library must have.
    pub fn existing_files(&self) -> impl Iterator<Item = (&str, &Track, Option<Stamp>)> {
        self.milonga.paths().filter_map(|path| {
            let info = self.files.get(path).filter(|info| !info.missing)?;
            Some((path, &info.track, info.stamp))
        })
    }

    /// The tags and stamp of the file at `path`, if the milonga has read it
    /// and it was there.
    pub fn existing_file(&self, path: &str) -> Option<(&Track, Option<Stamp>)> {
        (self.files.get(path))
            .filter(|info| !info.missing)
            .map(|info| (&info.track, info.stamp))
    }

    /// Every file the milonga refers to (its tracks' and cortinas'), each
    /// once, in path order: the library marks them.
    pub fn files(&self) -> Vec<String> {
        let files: BTreeSet<&str> = self.milonga.paths().collect();
        files.into_iter().map(str::to_owned).collect()
    }

    /// Whether the milonga refers to the file at `path`.
    pub fn has_file(&self, path: &str) -> bool {
        self.milonga.paths().any(|p| p == path)
    }

    /// Shows the tags just read for `asked`'s files, unless their tags were
    /// read again since `asked`
    /// (a write-back, a drop: newer than these). Nothing if another milonga
    /// has replaced this one. The DJ's overrides stay as they are and still
    /// apply on top, so it isn't an unsaved change.
    pub fn use_files(&mut self, asked: &FilesToRead, read: ReadFiles) {
        if asked.session != self.id {
            return;
        }
        let ReadFiles(read) = read;
        for (path, info) in read {
            let newer = self.file_versions.get(&path) > Some(&asked.version);
            if self.files.contains_key(&path) && !newer {
                self.keep_file(path, info);
            }
        }
    }

    /// Reads the file at `path` again (its tags just written by the
    /// metadata dialog), if the milonga has it. The DJ's overrides stay and
    /// still apply on top, but for those the file now says exactly (no
    /// longer an edit: `effective_overrides`; a title only if the file has a
    /// title tag, not its name standing in), which go (the owner's,
    /// 2026-12-26): the milonga's file must then save that, unless it's back
    /// as saved (not a step to undo, as "Write changes back"). None go if
    /// the file couldn't be read (gone, or damaged: its tags would seem
    /// blank). Whether it had it.
    pub fn reread_file(&mut self, path: &str, mapping: &TagMapping) -> bool {
        if !self.files.contains_key(path) {
            return false;
        }
        let info = read_file(Path::new(path), mapping);
        if !info.missing && info.track.tag_error.is_none() {
            let file = &info.track;
            let changed: Vec<(usize, usize, TrackOverrides)> = self
                .milonga
                .tandas()
                .enumerate()
                .flat_map(|(t, tanda)| {
                    tanda
                        .tracks
                        .iter()
                        .enumerate()
                        .filter(|(_, track)| track.path == path)
                        .filter_map(move |(i, track)| {
                            let mut left = effective_overrides(file, &track.overrides);
                            if file.sources.title.is_none() {
                                left.title.clone_from(&track.overrides.title);
                            }
                            (left != track.overrides).then_some((t, i, left))
                        })
                })
                .collect();
            if !changed.is_empty() {
                for (tanda, index, left) in changed {
                    // Positions just found: only a logic error could fail.
                    let set = self.milonga.set_track_overrides(tanda, index, left);
                    debug_assert!(set.is_ok(), "{set:?}");
                }
                self.dirty = self.differs_from_saved();
            }
        }
        self.keep_file(path.to_owned(), info);
        true
    }

    /// Keeps a file's tags, noting when (see [`FilesToRead`]).
    fn keep_file(&mut self, path: String, info: FileInfo) {
        self.version += 1;
        self.file_versions.insert(path.clone(), self.version);
        self.files.insert(path, info);
    }

    /// "Write changes back to original file": saves a track's overrides into its audio file's tags.
    ///
    /// Then re-reads the file, and drops every override it wrote: the DJ now
    /// sees what the file says. That can differ from the override: hiding a
    /// singer clears the tags down to the one it was read from, and the
    /// singer may then come from a later tag (see `tracks::write`). A blank
    /// title isn't written, so its override stays.
    ///
    /// The file written, if any (none: no override to write).
    pub fn write_tags(
        &mut self,
        at: TrackPos,
        mapping: &TagMapping,
    ) -> Result<Option<String>, SessionError> {
        let (tanda, index) = at.get();
        let track = self.milonga.track(tanda, index)?.clone();
        let writes = writes_for(&track.overrides);
        if writes.is_empty() {
            return Ok(None);
        }
        let path = Path::new(&track.path);
        if !path.is_file() {
            return Err(SessionError::MissingFile);
        }
        write_fields(path, mapping, &writes)?;

        let reread = read_file(path, mapping);
        let remaining = remaining_overrides(&track.overrides, &writes);
        self.keep_file(track.path.clone(), reread);
        self.milonga.set_track_overrides(tanda, index, remaining)?;
        self.dirty = true;
        Ok(Some(track.path))
    }

    pub fn milonga(&self) -> &Milonga {
        &self.milonga
    }

    fn name(&self) -> String {
        milonga_name(&self.milonga, self.path.as_deref())
    }

    /// A milonga recovered from an earlier run's unsaved changes (Vibe
    /// Check REL-02): its files' tags read, its changes still to save. It
    /// keeps `path` (where it was saved) if that file is still there;
    /// otherwise it's saved as a new one.
    pub fn recovered(milonga: Milonga, path: Option<PathBuf>, mapping: &TagMapping) -> Self {
        let read = read_files(milonga.paths(), mapping);
        Self::unsaved_with(milonga, path.filter(|path| path.is_file()), read)
    }

    /// `milonga`, its files' tags `read`, with changes still to save (where
    /// to: `path`, if anywhere yet).
    fn unsaved_with(milonga: Milonga, path: Option<PathBuf>, read: ReadFiles) -> Self {
        let ReadFiles(files) = read;
        Self {
            milonga,
            path,
            dirty: true,
            files,
            id: SESSIONS.fetch_add(1, Ordering::Relaxed),
            version: 0,
            file_versions: HashMap::new(),
            history: History::default(),
            saved: None,
            saved_tandas: HashMap::new(),
            selected: None,
            selected_seq: 0,
        }
    }

    /// The milonga and where it's saved, if it has unsaved changes: what
    /// the recovery copy keeps.
    pub fn unsaved(&self) -> Option<Snapshot> {
        self.dirty.then(|| Snapshot {
            milonga: self.milonga.clone(),
            path: self.path.clone(),
        })
    }

    pub fn view(&self) -> MilongaView {
        let tandas: Vec<TandaView> = self
            .milonga
            .tandas()
            .enumerate()
            .map(|(index, tanda)| {
                let tracks: Vec<TrackView> = tanda
                    .tracks
                    .iter()
                    .map(|r| self.track_view(r.id, &r.path, &r.overrides))
                    .collect();
                let effective: Vec<Track> = tracks.iter().map(|t| t.track.clone()).collect();
                let derived = derive_tanda(&effective);
                let info = apply_tanda_overrides(derived.clone(), &tanda.overrides);
                let incomplete = tanda_incomplete(
                    info.genre.as_deref(),
                    tracks.len(),
                    self.milonga.tanda_sizes(),
                );
                TandaView {
                    incomplete,
                    id: tanda.id,
                    name: tanda.name().map(str::to_owned),
                    label: tanda.label(index),
                    place_label: Tanda::place_label(index),
                    info,
                    derived,
                    overrides: tanda.overrides.clone(),
                    display: tanda.display.clone(),
                    removal_loses_cortina: self.milonga.removal_loses_cortina(index),
                    library_link: self.library_link(tanda),
                    time: tanda_time(
                        tracks.iter().map(|t| TrackTime {
                            ms: t.track.duration_ms,
                            missing: t.missing,
                        }),
                        self.milonga.track_gap(),
                    ),
                    tracks,
                }
            })
            .collect();

        let cortinas: Vec<Option<TrackView>> = self
            .milonga
            .cortinas()
            .map(|slot| {
                slot.path
                    .as_ref()
                    .map(|path| self.track_view(slot.id, path, &TrackOverrides::default()))
            })
            .collect();
        // Cortinas fading by themselves: their time is known, so counted.
        let fade_at = self.milonga.cortina_fade_at_ms();
        let cortina_times: RunningTime = fade_at
            .map(|at| {
                let filled = cortinas.iter().flatten();
                filled
                    .map(|c| {
                        let time = TrackTime {
                            ms: c.track.duration_ms,
                            missing: c.missing,
                        };
                        cortina_time(time, at, self.milonga.fade_ms())
                    })
                    .sum()
            })
            .unwrap_or_default();

        MilongaView {
            name: self.name(),
            path: self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            dirty: self.dirty,
            fade_ms: self.milonga.fade_ms(),
            cortina_fade_at_ms: self.milonga.cortina_fade_at_ms(),
            tanda_sizes: self.milonga.tanda_sizes().to_vec(),
            track_gap: self.milonga.track_gap(),
            display: self.milonga.display().clone(),
            time: milonga_time(tandas.iter().map(|t| t.time)) + cortina_times,
            time_counts_cortinas: fade_at.is_some(),
            tandas,
            cortina_ids: self.milonga.cortinas().map(|slot| slot.id).collect(),
            can_clear_empty_tandas: self.milonga.has_clearable_tanda(),
            cortina_looks: self
                .milonga
                .cortinas()
                .map(|slot| slot.display.clone())
                .collect(),
            cortinas,
        }
    }

    fn track_view(&self, id: ItemId, path: &str, overrides: &TrackOverrides) -> TrackView {
        let file = self.file(path);
        TrackView {
            id,
            track: apply_track_overrides(&file.track, overrides),
            // Only those the file doesn't match: they're the edits marked.
            overrides: effective_overrides(&file.track, overrides),
            tags: file.track,
            missing: file.missing,
        }
    }

    /// The known tags of a file. Every path in the milonga is read when it's
    /// opened or dropped, so the fallback only guards against a logic error.
    fn file(&self, path: &str) -> FileInfo {
        self.files.get(path).cloned().unwrap_or_else(|| FileInfo {
            track: placeholder_track(Path::new(path)),
            missing: true,
            stamp: None,
        })
    }
}

/// The tag writes that would make the file match the overrides.
/// A blank text override removes the tag; a blank title is ignored (a track
/// always has a title).
fn writes_for(overrides: &TrackOverrides) -> Vec<FieldWrite> {
    let text = |field, value: &Option<String>| {
        value.as_ref().map(|v| FieldWrite {
            field,
            value: Some(v.trim().to_owned()).filter(|v| !v.is_empty()),
        })
    };
    let title = overrides
        .title
        .as_ref()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| FieldWrite {
            field: Field::Title,
            value: Some(t.to_owned()),
        });
    // A hidden year removes the date tag.
    let year = overrides.year.map(|y| FieldWrite {
        field: Field::Year,
        value: y.year().map(|y| y.to_string()),
    });
    [
        title,
        text(Field::Orchestra, &overrides.orchestra),
        text(Field::Singer, &overrides.singer),
        year,
        text(Field::Genre, &overrides.genre),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The overrides still needed after a write: those whose field the DJ would
/// otherwise see differently, because the file's tags don't produce it.
/// The overrides left once `written` is in the file: those not written.
fn remaining_overrides(overrides: &TrackOverrides, written: &[FieldWrite]) -> TrackOverrides {
    let unwritten = |field| !written.iter().any(|w| w.field == field);
    TrackOverrides {
        title: overrides.title.clone().filter(|_| unwritten(Field::Title)),
        orchestra: overrides
            .orchestra
            .clone()
            .filter(|_| unwritten(Field::Orchestra)),
        singer: overrides
            .singer
            .clone()
            .filter(|_| unwritten(Field::Singer)),
        year: overrides.year.filter(|_| unwritten(Field::Year)),
        genre: overrides.genre.clone().filter(|_| unwritten(Field::Genre)),
    }
}

/// A file's tags, its stamp taken first (a change while they're read is
/// then seen as one later).
fn read_file(path: &Path, mapping: &TagMapping) -> FileInfo {
    match Stamp::of(path) {
        Some(stamp) => FileInfo {
            track: read_track(path, mapping),
            missing: false,
            stamp: Some(stamp),
        },
        None => FileInfo {
            track: placeholder_track(path),
            missing: true,
            stamp: None,
        },
    }
}

/// What we know of a file we can't read: its name.
fn placeholder_track(path: &Path) -> Track {
    Track::placeholder(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{DEFAULT_FADE_MS, ItemId, OwnLook, TrackField, YearOverride};
    use crate::tracks::tags::TagField;
    use std::fs;

    fn track(title: &str, singer: Option<&str>) -> Track {
        Track {
            singer: singer.map(Into::into),
            orchestra: Some("Osvaldo Pugliese".into()),
            year: Some(1944),
            ..placeholder_track(Path::new(&format!("/m/{title}.mp3")))
        }
    }

    fn titles(view: &MilongaView) -> Vec<Vec<String>> {
        view.tandas
            .iter()
            .map(|t| t.tracks.iter().map(|t| t.track.title.clone()).collect())
            .collect()
    }

    #[test]
    fn a_new_session_is_an_empty_untitled_clean_milonga() {
        let view = Session::with_fade_ms(DEFAULT_FADE_MS).view();
        assert_eq!(view.name, "Untitled milonga");
        assert_eq!(view.path, None);
        assert!(!view.dirty);
        assert!(view.tandas.is_empty());
    }

    #[test]
    fn its_files_are_its_tracks_and_cortinas_each_once() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new("/m/b.mp3"),
            TrackRef::new("/m/a.mp3"),
        ]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/c.mp3")]));
        milonga.set_cortina(0, Some("/m/a.mp3".into()));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        assert_eq!(session.files(), ["/m/a.mp3", "/m/b.mp3", "/m/c.mp3"]);
    }

    #[test]
    fn drops_create_tandas_and_extend_them() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(
                vec![track("A", None), track("B", None)],
                DropTarget::NewTanda,
            )
            .unwrap();
        session
            .add_tracks(vec![track("C", None)], DropTarget::NewTanda)
            .unwrap();
        let (added, unused) = session
            .add_tracks(vec![track("D", None)], DropTarget::Tanda { index: 0 })
            .unwrap();

        let view = session.view();
        assert_eq!((added, unused), (1, 0));
        assert_eq!(titles(&view), [vec!["A", "B", "D"], vec!["C"]]);
        assert_eq!(view.cortinas, [None], "one empty slot between two tandas");
        session
            .add_tracks(vec![track("A", None)], DropTarget::NewTanda)
            .unwrap();
        assert_eq!(
            session.files(),
            ["/m/A.mp3", "/m/B.mp3", "/m/C.mp3", "/m/D.mp3"],
            "each once, in path order"
        );
        assert!(view.dirty);
    }

    #[test]
    fn the_view_names_each_tanda_track_and_cortina_slot_by_id() {
        // The page follows its selection through edits by these ids.
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        for tanda in [["A", "B"], ["C", "D"]] {
            let tracks = tanda.iter().map(|t| track(t, None)).collect();
            session.add_tracks(tracks, DropTarget::NewTanda).unwrap();
        }
        let before = session.view();
        session.apply(Edit::MoveTanda { from: 0, to: 1 }).unwrap();
        let after = session.view();
        assert_eq!(after.tandas[1].id, before.tandas[0].id);
        assert_eq!(after.tandas[1].tracks[1].id, before.tandas[0].tracks[1].id);
        assert_eq!(after.cortina_ids, before.cortina_ids);
        assert_eq!(after.cortina_ids.len(), 1);
        let mut ids = vec![
            before.tandas[0].id,
            before.tandas[1].id,
            before.cortina_ids[0],
        ];
        ids.extend(
            before
                .tandas
                .iter()
                .flat_map(|t| t.tracks.iter().map(|t| t.id)),
        );
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "every item its own id");

        // A cortina's view carries its slot's id.
        session
            .add_tracks(
                vec![track("Cortina", None)],
                DropTarget::Cortina { slot: 0 },
            )
            .unwrap();
        let view = session.view();
        let filled = view.cortinas[0].as_ref().map(|cortina| cortina.id);
        assert_eq!(filled, Some(view.cortina_ids[0]));
        assert_eq!(view.cortina_ids, before.cortina_ids, "the same slot");
    }

    #[test]
    fn a_tanda_or_slot_gets_its_own_display_look() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        for tanda in [["A"], ["B"]] {
            let tracks = tanda.iter().map(|t| track(t, None)).collect();
            session.add_tracks(tracks, DropTarget::NewTanda).unwrap();
        }
        let milonga_look = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        session
            .apply(Edit::SetDisplayLook {
                look: milonga_look.clone(),
            })
            .unwrap();
        let before = session.view();
        assert_eq!(before.tandas[1].display, OwnLook::default());
        assert_eq!(before.cortina_looks, [OwnLook::default()]);

        // Its own, unchecked the first time: a copy of the milonga's.
        session
            .apply(Edit::SetTandaUsesMilongaLook {
                index: 1,
                use_milonga: false,
            })
            .unwrap();
        let own = &session.view().tandas[1].display;
        assert!(!own.use_milonga);
        assert_eq!(own.look.as_ref(), Some(&milonga_look));

        let red = DisplayLook {
            text_color: "#ff0000".into(),
            ..DisplayLook::default()
        };
        session
            .apply(Edit::SetTandaLook {
                index: 1,
                look: red.clone(),
            })
            .unwrap();
        assert_eq!(session.view().tandas[1].display.look, Some(red.clone()));

        // A slot alike.
        session
            .apply(Edit::SetCortinaLook {
                slot: 0,
                look: red.clone(),
            })
            .unwrap();
        session
            .apply(Edit::SetCortinaUsesMilongaLook {
                slot: 0,
                use_milonga: false,
            })
            .unwrap();
        let slot = &session.view().cortina_looks[0];
        assert_eq!(
            (slot.use_milonga, slot.look.as_ref()),
            (false, Some(&red)),
            "its own look, kept"
        );
        assert!(session.view().dirty);

        // Nothing there, or a look that fails its checks: refused.
        assert!(
            session
                .apply(Edit::SetTandaUsesMilongaLook {
                    index: 9,
                    use_milonga: false
                })
                .is_err()
        );
        let broken = DisplayLook {
            text_color: "red".into(),
            ..DisplayLook::default()
        };
        assert!(
            session
                .apply(Edit::SetCortinaLook {
                    slot: 0,
                    look: broken
                })
                .is_err()
        );
    }

    #[test]
    fn the_page_sends_the_look_choice_in_camel_case() {
        let edit: Edit = serde_json::from_str(
            r#"{"kind": "setCortinaUsesMilongaLook", "slot": 2, "useMilonga": false}"#,
        )
        .unwrap();
        assert_eq!(
            edit,
            Edit::SetCortinaUsesMilongaLook {
                slot: 2,
                use_milonga: false
            }
        );
    }

    #[test]
    fn a_new_tanda_without_a_place_goes_at_the_end() {
        // As the "Drop here to start a new tanda" zone sends it.
        for json in [
            r#"{"kind": "moveTrackToNewTanda", "from": {"tanda": 0, "index": 1}}"#,
            r#"{"kind": "moveTrackToNewTanda", "from": {"tanda": 0, "index": 1}, "at": null}"#,
        ] {
            let edit: Edit = serde_json::from_str(json).unwrap();
            assert_eq!(
                edit,
                Edit::MoveTrackToNewTanda {
                    from: pos(0, 1),
                    at: None
                }
            );
        }
    }

    #[test]
    fn a_tandas_own_image_must_be_there_when_chosen() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(vec![track("A", None)], DropTarget::NewTanda)
            .unwrap();
        let missing = std::env::temp_dir().join("no-such-image-for-a-tanda.jpg");
        let look = DisplayLook {
            image: Some(missing.to_string_lossy().into_owned()),
            ..DisplayLook::default()
        };
        assert!(
            session
                .apply(Edit::SetTandaLook { index: 0, look })
                .is_err()
        );
    }

    #[test]
    fn the_tanda_header_is_derived_from_its_tracks() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(
                vec![
                    track("A", Some("Alberto Morán")),
                    track("B", Some("Alberto Morán")),
                ],
                DropTarget::NewTanda,
            )
            .unwrap();
        let info = &session.view().tandas[0].info;
        assert_eq!(info.orchestra.as_deref(), Some("Osvaldo Pugliese"));
        assert_eq!(info.singer.as_deref(), Some("Alberto Morán"));
        assert_eq!(info.years.as_deref(), Some("1944"));
    }

    #[test]
    fn a_cortina_slot_takes_the_first_dropped_file() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(vec![track("A", None)], DropTarget::NewTanda)
            .unwrap();
        session
            .add_tracks(vec![track("B", None)], DropTarget::NewTanda)
            .unwrap();

        let (added, unused) = session
            .add_tracks(
                vec![track("Cortina 1", None), track("Cortina 2", None)],
                DropTarget::Cortina { slot: 0 },
            )
            .unwrap();

        assert_eq!((added, unused), (1, 1));
        let view = session.view();
        let cortina = view.cortinas[0].as_ref().unwrap();
        assert_eq!(cortina.track.title, "Cortina 1");
        assert_eq!(titles(&view), [vec!["A"], vec!["B"]], "tandas unchanged");
    }

    #[test]
    fn drops_on_targets_that_do_not_exist_are_refused() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(vec![track("A", None)], DropTarget::NewTanda)
            .unwrap();
        assert!(matches!(
            session.add_tracks(vec![track("B", None)], DropTarget::Tanda { index: 1 }),
            Err(SessionError::Edit(EditError::NoSuchTanda(1)))
        ));
        assert!(matches!(
            session.add_tracks(vec![track("B", None)], DropTarget::Cortina { slot: 0 }),
            Err(SessionError::Edit(EditError::NoSuchSlot(0)))
        ));
    }

    #[test]
    fn an_empty_drop_changes_nothing() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        assert_eq!(
            session.add_tracks(vec![], DropTarget::NewTanda).unwrap(),
            (0, 0)
        );
        let view = session.view();
        assert!(view.tandas.is_empty());
        assert!(!view.dirty);
    }

    fn two_tandas() -> Session {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(
                vec![track("A", None), track("B", None)],
                DropTarget::NewTanda,
            )
            .unwrap();
        session
            .add_tracks(vec![track("C", None)], DropTarget::NewTanda)
            .unwrap();
        session.dirty = false;
        session
    }

    fn pos(tanda: u32, index: u32) -> TrackPos {
        TrackPos { tanda, index }
    }

    #[test]
    fn undo_and_redo_take_back_and_make_again_each_change() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        assert_eq!(session.undo_redo(), (None, None));
        assert_eq!(session.undo(), None);
        session
            .add_tracks(
                vec![track("A", None), track("B", None)],
                DropTarget::NewTanda,
            )
            .unwrap();
        session
            .apply(Edit::MoveTrack {
                from: pos(0, 0),
                to: pos(0, 1),
            })
            .unwrap();
        // A change that changes nothing, or a refused one: no step.
        session.apply(Edit::MoveTanda { from: 0, to: 0 }).unwrap();
        assert!(session.apply(Edit::RemoveTanda { index: 5 }).is_err());
        assert_eq!(session.undo_redo(), (Some("Move Track"), None));

        assert_eq!(session.undo().map(|(action, _)| action), Some("Move Track"));
        assert_eq!(titles(&session.view()), [vec!["A", "B"]]);
        assert_eq!(
            session.undo_redo(),
            (Some("Add Tracks"), Some("Move Track"))
        );
        assert_eq!(session.undo().map(|(action, _)| action), Some("Add Tracks"));
        assert!(session.view().tandas.is_empty());
        assert!(!session.view().dirty, "back as it started: nothing to save");

        assert_eq!(session.redo().map(|(action, _)| action), Some("Add Tracks"));
        assert!(session.view().dirty);
        assert_eq!(session.redo().map(|(action, _)| action), Some("Move Track"));
        assert_eq!(titles(&session.view()), [vec!["B", "A"]]);
        assert_eq!(session.redo(), None);
    }

    #[test]
    fn several_rows_go_in_one_step_and_empty_tandas_are_cleared_on_request() {
        let mut session = two_tandas();
        let view = session.view();
        let ids = [view.tandas[1].tracks[0].id];
        let json = format!(
            r#"{{"kind": "removeItems", "ids": [{}]}}"#,
            serde_json::to_string(&ids[0]).unwrap()
        );
        session.apply(serde_json::from_str(&json).unwrap()).unwrap();
        let view = session.view();
        assert_eq!(
            titles(&view),
            [vec!["A", "B"], vec![]],
            "the emptied tanda stays"
        );
        assert!(view.can_clear_empty_tandas);
        let clear: Edit = serde_json::from_str(r#"{"kind": "clearEmptyTandas"}"#).unwrap();
        session.apply(clear).unwrap();
        let view = session.view();
        assert_eq!(titles(&view), [vec!["A", "B"]]);
        assert!(!view.can_clear_empty_tandas);
        assert_eq!(
            session.undo().map(|(action, _)| action),
            Some("Clear Empty Tandas")
        );
        assert_eq!(
            session.undo().map(|(action, _)| action),
            Some("Remove Tracks")
        );
        assert_eq!(titles(&session.view()), [vec!["A", "B"], vec!["C"]]);
    }

    #[test]
    fn several_rows_move_in_one_step_from_the_pages_json() {
        let mut session = two_tandas();
        let view = session.view();
        let (a, c) = (view.tandas[0].tracks[0].id, view.tandas[1].tracks[0].id);
        let json = format!(
            r#"{{"kind": "moveItems", "ids": [{}, {}], "to": {{"kind": "newTanda"}}}}"#,
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&c).unwrap()
        );
        session.apply(serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(titles(&session.view()), [vec!["B"], vec![], vec!["A", "C"]]);
        let (action, focus) = session.undo().unwrap();
        assert_eq!(action, "Move Tracks");
        assert_eq!(
            focus,
            Focus::Item {
                id: a,
                section: None
            }
        );
        assert_eq!(titles(&session.view()), [vec!["A", "B"], vec!["C"]]);
        let into: MoveTarget =
            serde_json::from_str(r#"{"kind": "tanda", "tanda": 1, "index": 1}"#).unwrap();
        session
            .apply(Edit::MoveItems {
                ids: vec![a],
                to: into,
            })
            .unwrap();
        assert_eq!(titles(&session.view()), [vec!["B"], vec!["C", "A"]]);
    }

    #[test]
    fn one_field_is_edited_for_several_tracks_by_id_keeping_their_other_edits() {
        let mut session = two_tandas();
        let view = session.view();
        let (a, c) = (view.tandas[0].tracks[0].id, view.tandas[1].tracks[0].id);
        session
            .apply(Edit::SetTrackOverrides {
                at: pos(0, 0),
                overrides: TrackOverrides {
                    genre: Some("Vals".into()),
                    ..TrackOverrides::default()
                },
            })
            .unwrap();
        // A was moved meanwhile: found by id all the same.
        session
            .apply(Edit::MoveTrack {
                from: pos(0, 0),
                to: pos(0, 1),
            })
            .unwrap();
        let singer = TrackOverrides {
            singer: Some("Podestá".into()),
            // Not the edited field: ignored.
            title: Some("Not this".into()),
            ..TrackOverrides::default()
        };
        let change = |id| TrackChange {
            id,
            overrides: singer.clone(),
        };
        let gone = ItemId::default();
        let edit = Edit::SetTracksField {
            field: TrackField::Singer,
            changes: vec![change(a), change(c), change(gone)],
        };
        session.apply(edit).unwrap();
        let view = session.view();
        let a_now = &view.tandas[0].tracks[1];
        assert_eq!(a_now.id, a);
        assert_eq!(a_now.track.singer.as_deref(), Some("Podestá"));
        assert_eq!(
            a_now.overrides.genre.as_deref(),
            Some("Vals"),
            "its other edit kept"
        );
        assert_eq!(a_now.track.title, "A", "not the edited field");
        assert_eq!(
            view.tandas[1].tracks[0].track.singer.as_deref(),
            Some("Podestá")
        );
        let (action, focus) = session.undo().unwrap();
        assert_eq!(action, "Edit Tracks");
        assert_eq!(
            focus,
            Focus::Item {
                id: a,
                section: None
            },
            "the first in play order"
        );
        assert!(
            session.view().tandas[1].tracks[0]
                .overrides
                .singer
                .is_none(),
            "all undone"
        );
    }

    #[test]
    fn undoing_back_to_the_saved_milonga_leaves_nothing_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_tandas();
        session
            .save(Some(&dir.path().join("Saturday.milonga")))
            .unwrap();
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        assert!(session.view().dirty);
        session.undo();
        assert!(!session.view().dirty, "as saved");
        // Before the save: changed again.
        session.undo();
        assert!(session.view().dirty);
        assert_eq!(titles(&session.view()), [vec!["A", "B"]]);
        session.redo();
        assert!(!session.view().dirty);
        // A recovered milonga was never saved here: always something to save.
        let mut recovered =
            Session::recovered(session.milonga().clone(), None, &TagMapping::default());
        recovered.apply(Edit::SetFadeMs { ms: 4000 }).unwrap();
        recovered.undo();
        assert!(recovered.view().dirty);
    }

    #[test]
    fn edits_change_the_milonga_and_flag_unsaved_changes() {
        let mut session = two_tandas();
        session
            .apply(Edit::MoveTrack {
                from: pos(0, 0),
                to: pos(1, 1),
            })
            .unwrap();
        assert_eq!(titles(&session.view()), [vec!["B"], vec!["C", "A"]]);
        assert!(session.view().dirty);

        session.apply(Edit::MoveTanda { from: 1, to: 0 }).unwrap();
        assert_eq!(titles(&session.view()), [vec!["C", "A"], vec!["B"]]);

        session.apply(Edit::RemoveTrack { at: pos(0, 0) }).unwrap();
        session.apply(Edit::RemoveTanda { index: 1 }).unwrap();
        assert_eq!(titles(&session.view()), [vec!["A"]]);
    }

    #[test]
    fn a_tanda_is_named_and_keeps_its_name_as_it_moves_others_keeping_their_numbers() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        for title in ["A", "B", "C"] {
            session
                .add_tracks(vec![track(title, None)], DropTarget::NewTanda)
                .unwrap();
        }
        session
            .apply(Edit::SetTandaName {
                index: 1,
                name: Some("My Tanda".into()),
            })
            .unwrap();
        let labels = |session: &Session| -> Vec<String> {
            session.view().tandas.into_iter().map(|t| t.label).collect()
        };
        assert_eq!(labels(&session), ["Tanda 1", "My Tanda", "Tanda 3"]);
        assert!(session.view().dirty);
        // Moved first: its name goes with it; the others are numbered by place.
        session.apply(Edit::MoveTanda { from: 1, to: 0 }).unwrap();
        assert_eq!(labels(&session), ["My Tanda", "Tanda 2", "Tanda 3"]);
        assert_eq!(session.view().tandas[0].name.as_deref(), Some("My Tanda"));
        // Blank: back to its place.
        session
            .apply(Edit::SetTandaName {
                index: 0,
                name: Some(" ".into()),
            })
            .unwrap();
        assert_eq!(labels(&session), ["Tanda 1", "Tanda 2", "Tanda 3"]);
        assert!(
            session
                .apply(Edit::SetTandaName {
                    index: 9,
                    name: None
                })
                .is_err()
        );
    }

    #[test]
    fn each_tanda_says_whether_removing_it_would_lose_a_cortina() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        for title in ["A", "B", "C"] {
            session
                .add_tracks(vec![track(title, None)], DropTarget::NewTanda)
                .unwrap();
        }
        let loses = |session: &Session| -> Vec<bool> {
            let view = session.view();
            view.tandas
                .iter()
                .map(|t| t.removal_loses_cortina)
                .collect()
        };
        assert_eq!(loses(&session), [false, false, false]);
        // Only the second slot filled: only the last tanda would lose it.
        session
            .add_tracks(vec![track("c2", None)], DropTarget::Cortina { slot: 1 })
            .unwrap();
        assert_eq!(loses(&session), [false, false, true]);
        session
            .add_tracks(vec![track("c1", None)], DropTarget::Cortina { slot: 0 })
            .unwrap();
        assert_eq!(loses(&session), [true, true, true]);
    }

    #[test]
    fn a_track_moves_into_a_cortina_slot_and_a_cortina_into_a_tanda() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        for tanda in [vec!["A", "B"], vec!["C"]] {
            let tracks = tanda.iter().map(|t| track(t, None)).collect();
            session.add_tracks(tracks, DropTarget::NewTanda).unwrap();
        }
        session
            .apply(Edit::MoveTrackToCortina {
                from: pos(0, 1),
                slot: 0,
            })
            .unwrap();
        let view = session.view();
        assert_eq!(titles(&view), [vec!["A"], vec!["C"]]);
        assert_eq!(
            view.cortinas[0].as_ref().map(|c| c.track.title.as_str()),
            Some("B")
        );
        assert!(view.dirty);

        session
            .apply(Edit::MoveCortinaToTrack {
                slot: 0,
                to: pos(1, 0),
            })
            .unwrap();
        let view = session.view();
        assert_eq!(titles(&view), [vec!["A"], vec!["B", "C"]]);
        assert!(view.cortinas[0].is_none());
        // An empty slot has nothing to move.
        assert!(
            session
                .apply(Edit::MoveCortinaToTrack {
                    slot: 0,
                    to: pos(0, 0)
                })
                .is_err()
        );
    }

    #[test]
    fn a_track_moved_to_a_new_tanda_starts_one_at_the_end() {
        let mut session = two_tandas();
        session
            .apply(Edit::MoveTrackToNewTanda {
                from: pos(1, 0),
                at: None,
            })
            .unwrap();
        assert_eq!(titles(&session.view()), [vec!["A", "B"], vec![], vec!["C"]]);
        assert_eq!(
            session.view().cortinas.len(),
            2,
            "a slot before the new tanda"
        );
        assert!(session.view().dirty);
    }

    #[test]
    fn a_tanda_can_start_above_another_with_a_track_with_files_or_empty() {
        let mut session = two_tandas();
        session
            .apply(Edit::SetTandaName {
                index: 1,
                name: Some("Late".into()),
            })
            .unwrap();
        session
            .apply(Edit::MoveTrackToNewTanda {
                from: pos(0, 1),
                at: Some(1),
            })
            .unwrap();
        assert_eq!(titles(&session.view()), [vec!["A"], vec!["B"], vec!["C"]]);
        session.apply(Edit::InsertTanda { index: 0 }).unwrap();
        assert_eq!(
            titles(&session.view()),
            [vec![], vec!["A"], vec!["B"], vec!["C"]]
        );
        session
            .add_tracks(vec![track("D", None)], DropTarget::NewTandaAt { index: 3 })
            .unwrap();
        let view = session.view();
        assert_eq!(
            titles(&view),
            [vec![], vec!["A"], vec!["B"], vec!["D"], vec!["C"]]
        );
        assert_eq!(view.cortinas.len(), 4, "a slot for each new tanda");
        // Numbered by place, named tandas keep their names.
        let labels: Vec<&str> = view.tandas.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["Tanda 1", "Tanda 2", "Tanda 3", "Tanda 4", "Late"]);
        assert!(matches!(
            session.add_tracks(vec![track("E", None)], DropTarget::NewTandaAt { index: 9 }),
            Err(SessionError::Edit(EditError::NoSuchTanda(9)))
        ));
        // Nowhere to go: nothing changes.
        session.dirty = false;
        let before = session.view();
        assert!(session.apply(Edit::InsertTanda { index: 9 }).is_err());
        assert_eq!(titles(&session.view()), titles(&before));
        assert!(!session.view().dirty);
    }

    #[test]
    fn an_edit_that_changes_nothing_leaves_the_milonga_clean() {
        let mut session = two_tandas();
        session.apply(Edit::MoveTanda { from: 0, to: 0 }).unwrap();
        session.apply(Edit::ClearCortina { slot: 0 }).unwrap();
        assert!(!session.view().dirty);
    }

    #[test]
    fn a_bad_edit_is_refused_and_changes_nothing() {
        let mut session = two_tandas();
        let before = session.view();
        let err = session
            .apply(Edit::RemoveTrack { at: pos(1, 5) })
            .unwrap_err();
        assert_eq!(err.to_string(), "tanda 2 has no track 6");
        assert_eq!(session.view(), before);
    }

    #[test]
    fn a_cortina_fading_by_itself_is_a_milonga_setting_off_to_start_and_undone() {
        let mut session = two_tandas();
        assert_eq!(session.view().cortina_fade_at_ms, None);
        session
            .apply(Edit::SetCortinaFadeAt { ms: Some(45_000) })
            .unwrap();
        assert_eq!(session.view().cortina_fade_at_ms, Some(45_000));
        assert!(session.view().dirty);
        assert_eq!(session.undo().map(|(name, _)| name), Some("Cortina Fade"));
        assert_eq!(session.view().cortina_fade_at_ms, None);
        // Kept within limits.
        session
            .apply(Edit::SetCortinaFadeAt { ms: Some(1) })
            .unwrap();
        assert_eq!(session.view().cortina_fade_at_ms, Some(5_000));
    }

    #[test]
    fn the_fade_time_and_track_gap_are_milonga_settings() {
        let mut session = two_tandas();
        let view = session.view();
        assert_eq!(view.fade_ms, DEFAULT_FADE_MS);
        assert_eq!(view.track_gap, TrackGap::None);

        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        session
            .apply(Edit::SetTrackGap {
                gap: TrackGap::Fixed { ms: 2000 },
            })
            .unwrap();
        let view = session.view();
        assert_eq!(view.fade_ms, 5000);
        assert_eq!(view.track_gap, TrackGap::Fixed { ms: 2000 });
        assert!(view.dirty);
    }

    #[test]
    fn the_view_times_each_tanda_with_its_gaps_and_the_milonga_without_cortinas() {
        let timed = |title, ms| Track {
            duration_ms: Some(ms),
            bitrate_kbps: None,
            bpm: None,
            ..track(title, None)
        };
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session
            .add_tracks(
                vec![timed("A", 180_000), timed("B", 170_000)],
                DropTarget::NewTanda,
            )
            .unwrap();
        session
            .add_tracks(vec![timed("C", 200_000)], DropTarget::NewTanda)
            .unwrap();
        session
            .add_tracks(
                vec![timed("Cortina", 60_000)],
                DropTarget::Cortina { slot: 0 },
            )
            .unwrap();
        session
            .apply(Edit::SetTrackGap {
                gap: TrackGap::Fixed { ms: 2000 },
            })
            .unwrap();

        let view = session.view();
        let times: Vec<u32> = view.tandas.iter().map(|t| t.time.ms).collect();
        // A gap after every track, the last ones too.
        assert_eq!(times, [180_000 + 2000 + 170_000 + 2000, 200_000 + 2000]);
        assert_eq!(
            view.time,
            RunningTime {
                ms: 556_000,
                unknown: 0
            },
            "the tandas with their gaps; never the cortina"
        );
    }

    #[test]
    fn a_tanda_is_incomplete_by_its_genres_tracks_per_tanda_set_in_the_milonga() {
        let mut session = two_tandas();
        // No genre, none listed: 3 or 4 (two tracks, then one).
        let incomplete =
            |s: &Session| -> Vec<bool> { s.view().tandas.iter().map(|t| t.incomplete).collect() };
        assert_eq!(incomplete(&session), [true, true]);
        // The first tanda a Chacarera (its genre overridden), of two tracks.
        session
            .apply(Edit::SetTandaOverrides {
                index: 0,
                overrides: TandaOverrides {
                    genre: Some("Chacarera".into()),
                    ..TandaOverrides::default()
                },
            })
            .unwrap();
        let sizes = vec![TandaSize {
            genre: "chacarera".into(),
            tracks: 2,
        }];
        session
            .apply(Edit::SetTandaSizes {
                sizes: sizes.clone(),
            })
            .unwrap();
        assert_eq!(incomplete(&session), [false, true]);
        assert_eq!(session.view().tanda_sizes, sizes);
        assert_eq!(session.undo().map(|(name, _)| name), Some("Tanda Size"));
        assert_eq!(incomplete(&session), [true, true]);
    }

    #[test]
    fn the_milongas_time_counts_cortinas_once_they_fade_by_themselves() {
        let mut session = two_tandas();
        let before = session.view();
        let mut cortina = track("Fly me", None);
        cortina.duration_ms = Some(180_000);
        session
            .add_tracks(vec![cortina], DropTarget::Cortina { slot: 0 })
            .unwrap();
        let without = session.view();
        assert_eq!(without.time, before.time, "the DJ fades it: unknown");
        assert!(!without.time_counts_cortinas);

        session
            .apply(Edit::SetCortinaFadeAt { ms: Some(40_000) })
            .unwrap();
        let with = session.view();
        assert!(with.time_counts_cortinas);
        // 40 s, the fade (the default, 3 s), and the second after it.
        assert_eq!(with.time.ms, before.time.ms + 44_000);
        assert_eq!(with.time.unknown, before.time.unknown);
    }

    #[test]
    fn a_milonga_gets_settings_tracks_per_tanda_when_made_or_opened_without_them() {
        let defaults = MilongaDefaults {
            fade_ms: 3000,
            tanda_sizes: vec![TandaSize {
                genre: "Tango".into(),
                tracks: 4,
            }],
        };
        assert_eq!(
            Session::new(&defaults).view().tanda_sizes,
            defaults.tanda_sizes
        );

        let dir = tempfile::tempdir().unwrap();
        let old_file = dir.path().join("Old.milonga");
        fs::write(&old_file, "schemaVersion: 12\nitems: []\n").unwrap();
        let opened = Session::open(&old_file, &TagMapping::default(), &defaults).unwrap();
        assert_eq!(opened.view().tanda_sizes, defaults.tanda_sizes);
        assert!(!opened.view().dirty);
        // A milonga's own list, even an empty one, is kept.
        fs::write(&old_file, "schemaVersion: 13\ntandaSizes: []\nitems: []\n").unwrap();
        let own = Session::open(&old_file, &TagMapping::default(), &defaults).unwrap();
        assert!(own.view().tanda_sizes.is_empty());
    }

    #[test]
    fn every_milonga_has_its_own_fade_time_from_the_default_when_it_began() {
        let new = Session::with_fade_ms(4500);
        assert_eq!(new.view().fade_ms, 4500);
        assert!(!new.view().dirty);

        let dir = tempfile::tempdir().unwrap();
        let old_file = dir.path().join("Old.milonga");
        fs::write(&old_file, "schemaVersion: 7\nitems: []\n").unwrap();
        let mut opened = Session::open(
            &old_file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(6000),
        )
        .unwrap();
        assert_eq!(
            opened.view().fade_ms,
            6000,
            "a file without one gets the default"
        );
        assert!(!opened.view().dirty);
        opened.save(None).unwrap();
        assert!(
            fs::read_to_string(&old_file)
                .unwrap()
                .contains("cortinaFadeMs: 6000")
        );

        // Its own fade time stays, whatever the default is now.
        let reopened = Session::open(
            &old_file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(2000),
        )
        .unwrap();
        assert_eq!(reopened.view().fade_ms, 6000);
    }

    #[test]
    fn the_fade_time_stays_within_limits() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        session.apply(Edit::SetFadeMs { ms: 10 }).unwrap();
        assert_eq!(session.view().fade_ms, 500);
        session.apply(Edit::SetFadeMs { ms: 99_000 }).unwrap();
        assert_eq!(session.view().fade_ms, 30_000);
    }

    #[test]
    fn renaming_names_the_milonga_until_the_title_is_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_tandas();
        session.save(Some(&dir.path().join("Saturday"))).unwrap();
        assert_eq!(session.view().name, "Saturday");

        let rename = |title: Option<&str>| Edit::SetTitle {
            title: title.map(Into::into),
        };
        session
            .apply(rename(Some("  Milonga del Sábado ")))
            .unwrap();
        let view = session.view();
        assert_eq!(view.name, "Milonga del Sábado");
        assert!(view.dirty);
        assert!(
            view.path.unwrap().ends_with("Saturday.milonga"),
            "the file keeps its name"
        );

        session.apply(rename(Some("   "))).unwrap();
        assert_eq!(session.view().name, "Saturday", "back to the file's name");
        session.apply(rename(Some("Domingo"))).unwrap();
        session.apply(rename(None)).unwrap();
        assert_eq!(session.view().name, "Saturday");

        let mut untitled = Session::with_fade_ms(DEFAULT_FADE_MS);
        untitled.apply(rename(Some("Domingo"))).unwrap();
        assert_eq!(untitled.view().name, "Domingo");
    }

    #[test]
    fn the_display_look_is_a_milonga_setting_and_is_checked() {
        let mut session = two_tandas();
        assert!(session.view().display.is_default());
        let cinzel = DisplayLook {
            font: "Cinzel".into(),
            ..DisplayLook::default()
        };
        session
            .apply(Edit::SetDisplayLook {
                look: cinzel.clone(),
            })
            .unwrap();
        assert_eq!(session.view().display, cinzel);
        assert!(session.view().dirty);

        let err = session
            .apply(Edit::SetDisplayLook {
                look: DisplayLook {
                    text_color: "red".into(),
                    ..cinzel.clone()
                },
            })
            .unwrap_err();
        assert!(matches!(err, SessionError::Look(LookError::Color(_))));
        assert_eq!(session.view().display, cinzel);
    }

    #[test]
    fn only_a_newly_chosen_image_has_to_be_there() {
        let dir = tempfile::tempdir().unwrap();
        let salon = dir.path().join("salon.jpg");
        fs::write(&salon, b"jpeg").unwrap();
        let with_image = |path: &Path| DisplayLook {
            image: Some(path.to_string_lossy().into_owned()),
            ..DisplayLook::default()
        };

        let mut session = two_tandas();
        let gone = dir.path().join("gone.jpg");
        let err = session
            .apply(Edit::SetDisplayLook {
                look: with_image(&gone),
            })
            .unwrap_err();
        assert!(matches!(
            err,
            SessionError::Look(LookError::ImageNotFound(_))
        ));

        session
            .apply(Edit::SetDisplayLook {
                look: with_image(&salon),
            })
            .unwrap();
        // The image disappears (or the milonga moved to another machine):
        // the rest of the look can still change.
        fs::remove_file(&salon).unwrap();
        let cinzel = DisplayLook {
            font: "Cinzel".into(),
            ..with_image(&salon)
        };
        session
            .apply(Edit::SetDisplayLook {
                look: cinzel.clone(),
            })
            .unwrap();
        assert_eq!(session.view().display, cinzel);
    }

    #[test]
    fn overrides_show_in_the_view_next_to_the_tags() {
        let mut session = two_tandas();
        let overrides = TrackOverrides {
            singer: Some("Alberto Morán".into()),
            ..TrackOverrides::default()
        };
        session
            .apply(Edit::SetTrackOverrides {
                at: pos(0, 1),
                overrides: overrides.clone(),
            })
            .unwrap();
        session
            .apply(Edit::SetTandaOverrides {
                index: 0,
                overrides: TandaOverrides {
                    years: Some("1940s".into()),
                    ..TandaOverrides::default()
                },
            })
            .unwrap();

        let view = session.view();
        let b = &view.tandas[0].tracks[1];
        assert_eq!(b.track.singer.as_deref(), Some("Alberto Morán"));
        assert_eq!(b.tags.singer, None);
        assert_eq!(b.overrides, overrides);
        let tanda = &view.tandas[0];
        assert_eq!(tanda.info.years.as_deref(), Some("1940s"));
        assert_eq!(tanda.derived.years.as_deref(), Some("1944"));
    }

    #[test]
    fn tags_read_again_show_under_the_overrides_without_a_change_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recuerdo.flac");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.flac"),
            &file,
        )
        .unwrap();
        let path = file.to_string_lossy().into_owned();
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        let read = || read_track(&file, &TagMapping::default());
        session
            .add_tracks(vec![read(), read()], DropTarget::NewTanda)
            .unwrap();
        session
            .add_tracks(vec![read()], DropTarget::NewTanda)
            .unwrap();
        session
            .add_tracks(vec![read()], DropTarget::Cortina { slot: 0 })
            .unwrap();
        assert_eq!(session.files_to_read().paths, [path], "each file once");
        session
            .apply(Edit::SetTrackOverrides {
                at: pos(0, 0),
                overrides: TrackOverrides {
                    title: Some("Mine".into()),
                    ..TrackOverrides::default()
                },
            })
            .unwrap();
        session.save(Some(&dir.path().join("m.milonga"))).unwrap();

        let grouping = TagMapping {
            title: vec![TagField::Album],
            singer: vec![TagField::Grouping],
            ..TagMapping::default()
        };
        let asked = session.files_to_read();
        session.use_files(
            &asked,
            read_files(asked.paths.iter().map(String::as_str), &grouping),
        );
        let view = session.view();
        let first = &view.tandas[0].tracks[0];
        assert_eq!(first.tags.singer.as_deref(), Some("Traditional"));
        assert_eq!(first.tags.title, "Ausencia");
        assert_eq!(first.track.title, "Mine", "the override still applies");
        assert_eq!(view.tandas[0].tracks[1].track.title, "Ausencia");
        assert_eq!(view.cortinas[0].as_ref().unwrap().track.title, "Ausencia");
        assert!(!view.dirty);

        let asked = session.files_to_read();
        session.use_files(&asked, read_files(["/not/in/the/milonga.mp3"], &grouping));
        assert!(!session.files.contains_key("/not/in/the/milonga.mp3"));
        assert!(session.has_file(&file.to_string_lossy()));
        assert!(!session.has_file("/not/in/the/milonga.mp3"));

        // Tags read after the files were asked for (a drop, a write-back)
        // are newer than the late re-read, which leaves them be.
        let asked = session.files_to_read();
        let late = read_files(
            asked.paths.iter().map(String::as_str),
            &TagMapping::default(),
        );
        session
            .add_tracks(vec![read_track(&file, &grouping)], DropTarget::NewTanda)
            .unwrap();
        session.use_files(&asked, late);
        assert_eq!(session.view().tandas[0].tracks[1].tags.title, "Ausencia");

        // From a milonga since replaced: ignored.
        let other = Session::with_fade_ms(DEFAULT_FADE_MS);
        let asked = other.files_to_read();
        session.use_files(
            &asked,
            read_files([&*file.to_string_lossy()], &TagMapping::default()),
        );
        assert_eq!(session.view().tandas[0].tracks[0].tags.title, "Ausencia");
    }

    #[test]
    fn a_file_that_cant_be_read_again_or_a_title_from_its_name_keeps_the_djs_edits() {
        use crate::tracks::metadata::{MetadataKey, key_name};
        use crate::tracks::write::{TagChange, write_metadata};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recuerdo.mp3");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.mp3"),
            &file,
        )
        .unwrap();
        let path = file.to_string_lossy().into_owned();
        let edits = TrackOverrides {
            title: Some("recuerdo".into()),
            singer: Some("".into()),
            ..TrackOverrides::default()
        };
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::with_overrides(
            &path,
            edits.clone(),
        )]));
        let mut session = Session::recovered(milonga, None, &TagMapping::default());
        // As kept in the milonga (the view leaves out one matching what shows).
        let overrides = |session: &Session| {
            session.milonga().tandas().next().unwrap().tracks[0]
                .overrides
                .clone()
        };

        // Its title tag removed: its name ("recuerdo") stands in, which the
        // file doesn't say.
        let no_title = TagChange {
            key: MetadataKey::Standard(key_name(lofty::tag::ItemKey::TrackTitle)),
            values: vec![],
        };
        write_metadata(&file, &[no_title]).unwrap();
        assert!(session.reread_file(&path, &TagMapping::default()));
        assert_eq!(overrides(&session), edits);
        // Gone: its tags would seem blank (the hidden singer "matching"), so
        // nothing goes.
        fs::remove_file(&file).unwrap();
        assert!(session.reread_file(&path, &TagMapping::default()));
        assert_eq!(overrides(&session), edits);
    }

    #[test]
    fn a_file_read_again_after_a_metadata_write_wins_over_an_older_reading() {
        use crate::tracks::metadata::{MetadataKey, key_name};
        use crate::tracks::write::{TagChange, write_metadata};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recuerdo.mp3");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.mp3"),
            &file,
        )
        .unwrap();
        let path = file.to_string_lossy().into_owned();
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new(&path)]));
        let mut session = Session::recovered(milonga, None, &TagMapping::default());
        // A reading begun before the write (a new tag mapping's, say).
        let asked = session.files_to_read();
        let late = read_files(
            asked.paths.iter().map(String::as_str),
            &TagMapping::default(),
        );

        let title = TagChange {
            key: MetadataKey::Standard(key_name(lofty::tag::ItemKey::TrackTitle)),
            values: vec!["Gallo ciego".into()],
        };
        write_metadata(&file, &[title]).unwrap();
        assert!(session.reread_file(&path, &TagMapping::default()));
        assert!(!session.reread_file("/not/in/the/milonga.mp3", &TagMapping::default()));
        session.use_files(&asked, late);
        assert_eq!(
            session.view().tandas[0].tracks[0].track.title,
            "Gallo ciego"
        );
    }

    #[test]
    fn a_track_undo_brings_back_shows_the_tags_read_since() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recuerdo.flac");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagged.flac"),
            &file,
        )
        .unwrap();
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        let track = read_track(&file, &TagMapping::default());
        session
            .add_tracks(vec![track], DropTarget::NewTanda)
            .unwrap();
        session.apply(Edit::RemoveTanda { index: 0 }).unwrap();
        // The mapping changes while it's only in the history.
        let album = TagMapping {
            title: vec![TagField::Album],
            ..TagMapping::default()
        };
        let asked = session.files_to_read();
        assert_eq!(asked.paths, [file.to_string_lossy().into_owned()]);
        session.use_files(
            &asked,
            read_files(asked.paths.iter().map(String::as_str), &album),
        );
        session.undo();
        assert_eq!(session.view().tandas[0].tracks[0].tags.title, "Ausencia");
    }

    #[test]
    fn undo_brings_back_the_same_items_for_the_selection_and_playback() {
        let mut session = two_tandas();
        let ids = |session: &Session| {
            let view = session.view();
            let tanda = view.tandas[1].id;
            (tanda, view.tandas[1].tracks[0].id, view.cortina_ids.clone())
        };
        let before = ids(&session);
        session.apply(Edit::RemoveTanda { index: 1 }).unwrap();
        session.undo();
        assert_eq!(ids(&session), before);
    }

    #[test]
    fn a_drop_that_changes_nothing_is_no_step() {
        let mut session = two_tandas();
        session
            .add_tracks(vec![track("K", None)], DropTarget::Cortina { slot: 0 })
            .unwrap();
        let steps = session.undo_redo();
        session
            .add_tracks(vec![track("K", None)], DropTarget::Cortina { slot: 0 })
            .unwrap();
        assert_eq!(session.undo_redo(), steps);
        session.undo();
        assert!(
            session.view().cortinas[0].is_none(),
            "the first drop undone"
        );
    }

    #[test]
    fn writes_cover_every_overridden_field() {
        let overrides = TrackOverrides {
            title: Some("  ".into()),
            orchestra: Some(" Pugliese ".into()),
            singer: Some(String::new()),
            year: Some(YearOverride::Year(1946)),
            genre: Some("Milonga".into()),
        };
        let writes = writes_for(&overrides);
        let set = |field, value: &str| FieldWrite {
            field,
            value: Some(value.to_owned()),
        };
        assert_eq!(
            writes,
            [
                set(Field::Orchestra, "Pugliese"),
                FieldWrite {
                    field: Field::Singer,
                    value: None
                },
                set(Field::Year, "1946"),
                set(Field::Genre, "Milonga"),
            ],
            "a blank title is skipped, a blank singer removes the tag"
        );
        assert!(writes_for(&TrackOverrides::default()).is_empty());

        let hidden_year = TrackOverrides {
            year: Some(YearOverride::Hidden),
            ..TrackOverrides::default()
        };
        assert_eq!(
            writes_for(&hidden_year),
            [FieldWrite {
                field: Field::Year,
                value: None
            }],
            "a hidden year removes the date tag"
        );
    }

    #[test]
    fn the_overrides_written_are_dropped_after_a_write() {
        let overrides = TrackOverrides {
            title: Some("  ".into()),
            orchestra: Some("Pugliese".into()),
            singer: Some(String::new()),
            year: Some(YearOverride::Year(1946)),
            genre: None,
        };
        // A blank title isn't written, so it stays.
        assert_eq!(
            remaining_overrides(&overrides, &writes_for(&overrides)),
            TrackOverrides {
                title: Some("  ".into()),
                ..TrackOverrides::default()
            }
        );
        assert_eq!(remaining_overrides(&overrides, &[]), overrides);
    }

    #[test]
    fn saving_again_keeps_the_previous_version_beside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut session = Session::with_fade_ms(3000);
        session.save(Some(&path)).unwrap();
        let first = std::fs::read_to_string(&path).unwrap();
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        session.save(None).unwrap();

        let previous = file::previous_path(&path);
        assert_eq!(std::fs::read_to_string(&previous).unwrap(), first);
        assert_ne!(std::fs::read_to_string(&path).unwrap(), first);
        // It's a milonga file like any other: renamed, it opens.
        assert_eq!(file::load(&previous).unwrap().fade_ms(), 3000);
        // One version back only: saving again replaces it.
        session.apply(Edit::SetFadeMs { ms: 7000 }).unwrap();
        session.save(None).unwrap();
        assert_eq!(file::load(&previous).unwrap().fade_ms(), 5000);
        // The first save had nothing to keep; no stray files either way.
        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["Saturday.milonga", "Saturday.milonga.previous"]);
    }

    #[test]
    fn saving_without_changes_keeps_the_previous_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut session = Session::with_fade_ms(3000);
        session.save(Some(&path)).unwrap();
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        session.save(None).unwrap();
        // ⌘S again, out of habit: the previous version (3000) stays.
        session.save(None).unwrap();
        assert_eq!(
            file::load(&file::previous_path(&path)).unwrap().fade_ms(),
            3000
        );
    }

    #[test]
    fn a_failed_save_keeps_the_previous_version_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut session = Session::with_fade_ms(3000);
        session.save(Some(&path)).unwrap();
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        session.save(None).unwrap();
        // The save itself fails (something in its temporary file's place).
        std::fs::create_dir(dir.path().join(".Saturday.milonga.tmp")).unwrap();
        session.apply(Edit::SetFadeMs { ms: 7000 }).unwrap();
        assert!(session.save(None).is_err());
        assert_eq!(file::load(&path).unwrap().fade_ms(), 5000);
        assert_eq!(
            file::load(&file::previous_path(&path)).unwrap().fade_ms(),
            3000
        );
        assert!(!dir.path().join(".Saturday.milonga.previous.tmp").exists());
    }

    #[test]
    fn a_previous_version_that_cant_be_kept_doesnt_stop_the_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut session = Session::with_fade_ms(3000);
        assert!(
            session
                .save(Some(&path))
                .unwrap()
                .previous_not_kept
                .is_none()
        );
        // Something in the previous version's place.
        std::fs::create_dir(file::previous_path(&path)).unwrap();
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        let saved = session.save(None).unwrap();
        assert!(
            saved.previous_not_kept.is_some(),
            "the reason, for the problem log"
        );
        assert_eq!(
            file::load(&path).unwrap().fade_ms(),
            5000,
            "saved all the same"
        );
        assert!(!session.view().dirty);
        assert!(!dir.path().join(".Saturday.milonga.previous.tmp").exists());
    }

    #[test]
    fn only_unsaved_changes_are_kept_for_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut session = Session::with_fade_ms(3000);
        assert_eq!(session.unsaved(), None, "nothing to lose");
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        let unsaved = session.unsaved().unwrap();
        assert_eq!((unsaved.milonga.fade_ms(), unsaved.path), (5000, None));
        session.save(Some(&path)).unwrap();
        assert_eq!(session.unsaved(), None);
        session.apply(Edit::SetFadeMs { ms: 6000 }).unwrap();
        assert_eq!(session.unsaved().unwrap().path, Some(path));
    }

    #[test]
    fn a_recovered_milonga_has_its_changes_still_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        let mut milonga = Milonga::default();
        milonga.set_fade_ms(4500);
        // Its file is gone (moved, deleted): it's saved as a new one.
        let mut gone =
            Session::recovered(milonga.clone(), Some(path.clone()), &TagMapping::default());
        assert!(gone.view().dirty);
        assert_eq!(gone.view().name, "Untitled milonga");
        assert!(matches!(gone.save(None), Err(SessionError::NoPath)));
        // Its file is there: Save writes to it.
        std::fs::write(&path, "").unwrap();
        let mut there = Session::recovered(milonga, Some(path.clone()), &TagMapping::default());
        assert_eq!(there.view().name, "Saturday");
        assert_eq!(there.view().fade_ms, 4500);
        there.save(None).unwrap();
        assert_eq!(file::load(&path).unwrap().fade_ms(), 4500);
    }

    #[test]
    fn the_files_the_library_must_have_are_those_there_when_read() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().join("there.mp3").to_string_lossy().into_owned();
        std::fs::write(&there, b"").unwrap();
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new(there.clone()),
            TrackRef::new("/gone/Vals.mp3"),
            TrackRef::new(there.clone()),
        ]));
        let session = Session::recovered(milonga, None, &TagMapping::default());
        let files: Vec<&str> = session.existing_files().map(|(path, ..)| path).collect();
        assert_eq!(files, [there.as_str(), there.as_str()]);
        let (track, stamp) = session.existing_file(&there).unwrap();
        assert_eq!(track.title, "there");
        assert_eq!(stamp, Stamp::of(Path::new(&there)));
        assert!(session.existing_file("/gone/Vals.mp3").is_none());
    }

    #[test]
    fn files_leaving_the_library_leave_every_row_as_one_step_undone_only_while_last() {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new("/m/a.mp3"),
            TrackRef::new("/m/b.mp3"),
            TrackRef::new("/m/a.mp3"),
        ]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/m/c.mp3")]));
        milonga.set_cortina(0, Some("/m/a.mp3".into()));
        let mut session = Session::recovered(milonga, None, &TagMapping::default());
        let gone = std::collections::HashSet::from(["/m/a.mp3", "/m/x.mp3"]);
        let step = session.remove_files(&gone).unwrap().unwrap();
        let left: Vec<&str> = session.milonga().paths().collect();
        assert_eq!(left, ["/m/b.mp3", "/m/c.mp3"], "both rows and the cortina");
        assert!(session.remove_files(&gone).unwrap().is_none(), "none left");

        // Not the last change: neither undone nor redone by its number.
        session.apply(Edit::SetFadeMs { ms: 5000 }).unwrap();
        assert!(session.undo_if_last(step).is_none());
        session.undo().unwrap();
        assert!(session.redo_if_last(step).is_none());
        assert_eq!(session.undo_if_last(step).unwrap().0, "Remove Tracks");
        assert_eq!(session.milonga().paths().count(), 5);
        assert!(session.redo_if_last(step).is_some());
        assert_eq!(session.milonga().paths().count(), 2);
    }

    #[test]
    fn saving_an_unsaved_milonga_needs_a_path() {
        let mut session = Session::with_fade_ms(DEFAULT_FADE_MS);
        assert!(matches!(session.save(None), Err(SessionError::NoPath)));
    }
}
