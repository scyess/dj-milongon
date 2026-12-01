//! The open milonga: the model, where it's saved, whether it has unsaved
//! changes, and the tags of every file it refers to.
//!
//! The UI never edits the milonga itself. It sends actions (drop tracks here,
//! save, open...) and renders the [`MilongaView`] it gets back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::file::{self, FileError};
use super::model::{CortinaRef, Milonga, Tanda, TrackRef};
use crate::metadata::derive::{
    TandaInfo, apply_tanda_overrides, apply_track_overrides, derive_tanda,
};
use crate::tracks::Track;
use crate::tracks::tags::{TagMapping, read_track};

/// Where dropped tracks go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DropTarget {
    /// A new tanda at the end of the milonga.
    NewTanda,
    /// The end of an existing tanda.
    Tanda { index: u32 },
    /// A cortina slot (`slot` is between tanda `slot` and `slot + 1`).
    Cortina { slot: u32 },
}

/// Everything the UI shows of the open milonga.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MilongaView {
    /// The file name without extension, or "Untitled milonga".
    pub name: String,
    /// Where it's saved, or `None` if it never was.
    pub path: Option<String>,
    /// Unsaved changes.
    pub dirty: bool,
    pub tandas: Vec<TandaView>,
    /// `cortinas[i]` sits between `tandas[i]` and `tandas[i + 1]`.
    pub cortinas: Vec<Option<TrackView>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TandaView {
    /// The header: derived from the tracks, with the tanda's overrides applied.
    pub info: TandaInfo,
    pub tracks: Vec<TrackView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrackView {
    /// Tag values with this occurrence's overrides applied.
    pub track: Track,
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
    #[error("there is no tanda {0}")]
    NoSuchTanda(u32),
    #[error("there is no cortina slot {0}")]
    NoSuchSlot(u32),
}

/// A file's tags, and whether it existed when last read.
#[derive(Debug, Clone)]
struct FileInfo {
    track: Track,
    missing: bool,
}

#[derive(Debug, Default)]
pub struct Session {
    milonga: Milonga,
    path: Option<PathBuf>,
    dirty: bool,
    /// Tags of every file the milonga refers to, keyed by path.
    files: HashMap<String, FileInfo>,
}

impl Session {
    /// An empty, unsaved milonga.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a milonga file and reads the tags of every file it refers to.
    /// Files that don't exist are kept and flagged as missing.
    pub fn open(path: &Path, mapping: &TagMapping) -> Result<Self, SessionError> {
        let milonga = file::load(path)?;
        let mut files = HashMap::new();
        for track_path in milonga.paths() {
            if !files.contains_key(track_path) {
                files.insert(
                    track_path.to_owned(),
                    read_file(Path::new(track_path), mapping),
                );
            }
        }
        Ok(Self {
            milonga,
            path: Some(path.to_owned()),
            dirty: false,
            files,
        })
    }

    /// Saves to `path` (Save As), or to where it was last saved (Save).
    pub fn save(&mut self, path: Option<&Path>) -> Result<(), SessionError> {
        let path = match path {
            Some(path) => file::with_extension(path),
            None => self.path.clone().ok_or(SessionError::NoPath)?,
        };
        file::save(&path, &self.milonga)?;
        self.path = Some(path);
        self.dirty = false;
        Ok(())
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
            DropTarget::Tanda { index } => {
                let tanda = self
                    .milonga
                    .tanda_mut(index as usize)
                    .ok_or(SessionError::NoSuchTanda(index))?;
                tanda.tracks.extend(refs);
                (count, 0)
            }
            DropTarget::Cortina { slot } => {
                let cortina = CortinaRef {
                    path: refs[0].path.clone(),
                };
                if !self.milonga.set_cortina(slot as usize, Some(cortina)) {
                    return Err(SessionError::NoSuchSlot(slot));
                }
                (1, count - 1)
            }
        };

        for track in tracks {
            let info = FileInfo {
                track,
                missing: false,
            };
            self.files.insert(info.track.path.clone(), info);
        }
        self.dirty = true;
        Ok((added, unused))
    }

    pub fn view(&self) -> MilongaView {
        let tandas = self
            .milonga
            .tandas()
            .iter()
            .map(|tanda| {
                let tracks: Vec<TrackView> = tanda
                    .tracks
                    .iter()
                    .map(|r| {
                        let file = self.file(&r.path);
                        TrackView {
                            track: apply_track_overrides(&file.track, &r.overrides),
                            missing: file.missing,
                        }
                    })
                    .collect();
                let effective: Vec<Track> = tracks.iter().map(|t| t.track.clone()).collect();
                TandaView {
                    info: apply_tanda_overrides(derive_tanda(&effective), &tanda.overrides),
                    tracks,
                }
            })
            .collect();

        let cortinas = self
            .milonga
            .cortinas()
            .iter()
            .map(|slot| {
                slot.as_ref().map(|c| {
                    let file = self.file(&c.path);
                    TrackView {
                        track: file.track,
                        missing: file.missing,
                    }
                })
            })
            .collect();

        MilongaView {
            name: self.path.as_deref().and_then(Path::file_stem).map_or_else(
                || "Untitled milonga".to_owned(),
                |s| s.to_string_lossy().into_owned(),
            ),
            path: self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            dirty: self.dirty,
            tandas,
            cortinas,
        }
    }

    /// The known tags of a file. Every path in the milonga is read when it's
    /// opened or dropped, so the fallback only guards against a logic error.
    fn file(&self, path: &str) -> FileInfo {
        self.files.get(path).cloned().unwrap_or_else(|| FileInfo {
            track: placeholder_track(Path::new(path)),
            missing: true,
        })
    }
}

fn read_file(path: &Path, mapping: &TagMapping) -> FileInfo {
    if path.is_file() {
        FileInfo {
            track: read_track(path, mapping),
            missing: false,
        }
    } else {
        FileInfo {
            track: placeholder_track(path),
            missing: true,
        }
    }
}

/// What we know of a file we can't read: its name.
fn placeholder_track(path: &Path) -> Track {
    Track {
        path: path.to_string_lossy().into_owned(),
        title: path.file_stem().map_or_else(
            || path.to_string_lossy().into_owned(),
            |s| s.to_string_lossy().into_owned(),
        ),
        orchestra: None,
        singer: None,
        album: None,
        year: None,
        genre: None,
        style: None,
        duration_ms: None,
        tag_error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let view = Session::new().view();
        assert_eq!(view.name, "Untitled milonga");
        assert_eq!(view.path, None);
        assert!(!view.dirty);
        assert!(view.tandas.is_empty());
    }

    #[test]
    fn drops_create_tandas_and_extend_them() {
        let mut session = Session::new();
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
        assert!(view.dirty);
    }

    #[test]
    fn the_tanda_header_is_derived_from_its_tracks() {
        let mut session = Session::new();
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
        let mut session = Session::new();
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
        let mut session = Session::new();
        session
            .add_tracks(vec![track("A", None)], DropTarget::NewTanda)
            .unwrap();
        assert!(matches!(
            session.add_tracks(vec![track("B", None)], DropTarget::Tanda { index: 1 }),
            Err(SessionError::NoSuchTanda(1))
        ));
        assert!(matches!(
            session.add_tracks(vec![track("B", None)], DropTarget::Cortina { slot: 0 }),
            Err(SessionError::NoSuchSlot(0))
        ));
    }

    #[test]
    fn an_empty_drop_changes_nothing() {
        let mut session = Session::new();
        assert_eq!(
            session.add_tracks(vec![], DropTarget::NewTanda).unwrap(),
            (0, 0)
        );
        let view = session.view();
        assert!(view.tandas.is_empty());
        assert!(!view.dirty);
    }

    #[test]
    fn saving_an_unsaved_milonga_needs_a_path() {
        let mut session = Session::new();
        assert!(matches!(session.save(None), Err(SessionError::NoPath)));
    }
}
