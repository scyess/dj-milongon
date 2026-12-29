//! The metadata dialog's rules (milestone 15, step 9), without Tauri, with
//! unit tests: `metadata.rs` wires them to the page. Only a file the open
//! milonga or the library has is read or written. No lock is held while a
//! file is read or written (the deck-event loop takes the session's for
//! every report while the music plays); locks in the app's order: session,
//! then library, then settings.

use std::path::Path;

use lofty::tag::ItemKey;

use super::*;
use crate::library::read_paths;
use crate::settings::TrackColumn;
use crate::tracks::metadata::{
    MetadataKey, MetadataTag, TrackMetadata, custom_tag, key_name, read_metadata,
};
use crate::tracks::tags::TagMapping;
use crate::tracks::write::{
    Field, FieldWrite, TagChange, WriteError, clear_bpm, write_bpm, write_fields, write_metadata,
};

/// What a library cell's column writes into its file: a field, where the
/// tag mapping says (as "Write changes back to original file" does), the
/// album's standard tag, or the BPM (as Find BpM writes it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellTag {
    Field(Field),
    Album,
    Bpm,
}

impl CellTag {
    /// The tag behind `column`, if it's one: not the time or bit rate (the
    /// audio's), 🎧, the file's path, nor the app's comments and ratings.
    /// Every column named, so a new one must be decided on here (and in
    /// the page's `CellEditor.tsx`: a test keeps them alike).
    fn of(column: TrackColumn) -> Option<Self> {
        Some(match column {
            TrackColumn::Title => Self::Field(Field::Title),
            TrackColumn::Orchestra => Self::Field(Field::Orchestra),
            TrackColumn::Singer => Self::Field(Field::Singer),
            TrackColumn::Year => Self::Field(Field::Year),
            TrackColumn::Genre => Self::Field(Field::Genre),
            TrackColumn::Album => Self::Album,
            TrackColumn::Bpm => Self::Bpm,
            TrackColumn::Time
            | TrackColumn::Preview
            | TrackColumn::BitRate
            | TrackColumn::Rating
            | TrackColumn::Comments
            | TrackColumn::Path => return None,
        })
    }
}

/// Writes `value` (none: removed) as `tag` of the file at `file`, a field
/// where `mapping` says.
fn write_cell(
    file: &Path,
    tag: CellTag,
    value: Option<&str>,
    mapping: &TagMapping,
) -> Result<(), WriteError> {
    match (tag, value) {
        (CellTag::Album, value) => {
            let key = MetadataKey::Standard(key_name(ItemKey::AlbumTitle));
            // Only its first value: any others kept (the owner's rule for a
            // field written back, 2026-12-26); blank removes them all.
            let values = match value {
                None => Vec::new(),
                Some(value) => {
                    let now = read_metadata(file, mapping)?;
                    let mut values = now
                        .tags
                        .into_iter()
                        .find(|tag| tag.key == key)
                        .map(|tag| tag.values)
                        .unwrap_or_default();
                    match values.first_mut() {
                        Some(first) => value.clone_into(first),
                        None => values.push(value.to_owned()),
                    }
                    values
                }
            };
            write_metadata(file, &[TagChange { key, values }])
        }
        (CellTag::Bpm, None) => clear_bpm(file),
        (CellTag::Bpm, Some(value)) => match whole(value, "BPM")? {
            bpm @ 1..=999 => write_bpm(file, bpm),
            _ => Err(WriteError::BpmRange),
        },
        (CellTag::Field(field), value) => {
            if let (Field::Year, Some(year)) = (field, value) {
                whole(year, "Year")?;
            }
            let write = FieldWrite {
                field,
                value: value.map(str::to_owned),
            };
            write_fields(file, mapping, &[write])
        }
    }
}

/// `value` as a whole number for `what` (a year, a BPM), if it is one.
fn whole(value: &str, what: &str) -> Result<u16, WriteError> {
    value
        .parse::<u16>()
        .map_err(|_| WriteError::NotANumber(what.into()))
}

/// Where a file the dialog wrote was read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rewritten {
    /// The open milonga has it: its rows show what the file says now (their
    /// overrides on top, but for those the file now says exactly, which go).
    pub in_milonga: bool,
    /// The library has it: its entry was read again.
    pub in_library: bool,
}

impl AppState {
    /// Where the file at `path` is (the open milonga, the library), if
    /// either has it; the dialog may read or write no other.
    fn known_file(&self, path: &str) -> Result<Rewritten, CommandError> {
        let in_milonga = self.session()?.has_file(path);
        let in_library = self.library_locked()?.contains(path);
        if !in_milonga && !in_library {
            return Err(CommandError::UnknownFile);
        }
        Ok(Rewritten {
            in_milonga,
            in_library,
        })
    }

    /// The metadata of the file at `path`, which the open milonga or the
    /// library must have.
    pub(super) fn track_metadata(&self, path: &str) -> Result<TrackMetadata, CommandError> {
        self.known_file(path)?;
        let mapping = self.tag_mapping()?;
        Ok(read_metadata(Path::new(path), &mapping)?)
    }

    /// A custom tag named `name` for the dialog to add, for the file at
    /// `path` (the open milonga's or the library's): its own, or a new one,
    /// or why the file can't have that name (`tracks::metadata::custom_tag`).
    pub(super) fn track_metadata_custom(
        &self,
        path: &str,
        name: &str,
    ) -> Result<MetadataTag, CommandError> {
        self.known_file(path)?;
        let mapping = self.tag_mapping()?;
        Ok(custom_tag(Path::new(path), name, &mapping)?)
    }

    /// Writes `changes` into the file at `path` (the open milonga's or the
    /// library's), then reads it again where it's shown: the milonga's rows
    /// (`Session::reread_file`: an override the file now says exactly goes),
    /// then the library's entry. Never as a side effect: only the DJ's "Write
    /// changes back to original file", after the question.
    pub(super) fn track_metadata_write(
        &self,
        path: &str,
        changes: &[TagChange],
    ) -> Result<Rewritten, CommandError> {
        let Rewritten { in_library, .. } = self.known_file(path)?;
        write_metadata(Path::new(path), changes).map_err(SessionError::Write)?;
        self.reread_written(path, in_library)
    }

    /// A library cell edited (its double-click, milestone 21, item 5): the
    /// tag behind `column` in the file at `path` (the library's or the
    /// open milonga's) set to `value`, trimmed (blank: removed), then read
    /// again where it's shown. A year and a BPM are whole numbers (a BPM
    /// from 1 to 999). Never as a side effect: only after the DJ's question.
    pub(super) fn track_write_cell(
        &self,
        path: &str,
        column: TrackColumn,
        value: &str,
    ) -> Result<Rewritten, CommandError> {
        let tag = CellTag::of(column).ok_or(CommandError::NotATag)?;
        let Rewritten { in_library, .. } = self.known_file(path)?;
        let value = Some(value.trim()).filter(|v| !v.is_empty());
        write_cell(Path::new(path), tag, value, &self.tag_mapping()?)
            .map_err(SessionError::Write)?;
        self.reread_written(path, in_library)
    }

    /// The file at `path`, just written, read again where it's shown: the
    /// milonga's rows (`Session::reread_file`: an override the file now
    /// says exactly goes), then the library's entry (`in_library`: it has
    /// the file). Also Find BpM's (`bpm_state.rs`).
    pub(super) fn reread_written(
        &self,
        path: &str,
        in_library: bool,
    ) -> Result<Rewritten, CommandError> {
        let mapping = self.tag_mapping()?;
        let in_milonga = {
            let mut session = self.session()?;
            let reread = session.reread_file(path, &mapping);
            if reread {
                // The library takes the milonga's reading (if it has the file).
                self.library_renews(&session, path)?;
            }
            reread
        };
        if !in_milonga && in_library {
            let read = read_paths(&[path], false, &mapping);
            if let Some(entry) = read.entries.first() {
                let renewed =
                    self.library_locked()?
                        .renew(path, &entry.track, entry.stamp, &mapping);
                if renewed {
                    self.library().changed();
                }
            }
        }
        Ok(Rewritten {
            in_milonga,
            in_library,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackOverrides, TrackRef};
    use crate::milonga::sizes::MilongaDefaults;
    use crate::tracks::metadata::{MetadataKey, key_name};
    use lofty::tag::ItemKey;

    /// A copy of the tagged MP3 fixture in `dir`, named `name`: its path.
    fn tagged(dir: &tempfile::TempDir, name: &str) -> String {
        let path = dir.path().join(name);
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join("tagged.mp3"),
            &path,
        )
        .unwrap();
        path.to_string_lossy().into_owned()
    }

    /// The app with a saved milonga of one tanda of `paths` open, nothing
    /// unsaved.
    fn with_milonga(dir: &tempfile::TempDir, paths: &[&str]) -> AppState {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(
            paths.iter().map(|p| TrackRef::new(*p)).collect(),
        ));
        let file = dir.path().join("Saved.milonga");
        crate::milonga::file::save(&file, &milonga).unwrap();
        let state = AppState::for_tests();
        *state.session().unwrap() = Session::open(
            &file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(3000),
        )
        .unwrap();
        state
    }

    fn title(value: &str) -> TagChange {
        TagChange {
            key: MetadataKey::Standard(key_name(ItemKey::TrackTitle)),
            values: vec![value.to_owned()],
        }
    }

    #[test]
    fn only_a_file_the_milonga_or_the_library_has_is_read_or_written() {
        let dir = tempfile::tempdir().unwrap();
        let stranger = tagged(&dir, "stranger.mp3");
        let state = AppState::for_tests();
        assert!(matches!(
            state.track_metadata(&stranger),
            Err(CommandError::UnknownFile)
        ));
        let before = std::fs::read(&stranger).unwrap();
        assert!(matches!(
            state.track_metadata_write(&stranger, &[title("X")]),
            Err(CommandError::UnknownFile)
        ));
        assert_eq!(std::fs::read(&stranger).unwrap(), before);
    }

    #[test]
    fn a_write_is_read_again_by_the_milonga_and_the_library_nothing_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = with_milonga(&dir, &[&path]);
        state
            .library_add(std::slice::from_ref(&path), true)
            .unwrap();
        assert!(state.track_metadata(&path).unwrap().tags[0].label == "Title");

        let rewritten = state
            .track_metadata_write(&path, &[title("Gallo ciego")])
            .unwrap();
        assert_eq!(
            rewritten,
            Rewritten {
                in_milonga: true,
                in_library: true
            }
        );
        let session = state.session().unwrap();
        assert_eq!(
            session.view().tandas[0].tracks[0].track.title,
            "Gallo ciego"
        );
        assert!(session.unsaved().is_none(), "reading a file isn't a change");
        assert_eq!(session.undo_redo(), (None, None), "nor a step to undo");
        drop(session);
        let library = state.library_locked().unwrap();
        assert_eq!(library.entry(&path).unwrap().track.title, "Gallo ciego");
    }

    #[test]
    fn a_rows_own_overrides_stay_on_top_of_what_the_file_says_now() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = with_milonga(&dir, &[&path]);
        let edit = Edit::SetTrackOverrides {
            at: TrackPos { tanda: 0, index: 0 },
            overrides: TrackOverrides {
                singer: Some("Mine".into()),
                ..TrackOverrides::default()
            },
        };
        state.session().unwrap().apply(edit).unwrap();
        let singer = TagChange {
            key: MetadataKey::Custom("SINGER".into()),
            values: vec!["Roberto Chanel".into()],
        };
        state
            .track_metadata_write(&path, &[title("Gallo ciego"), singer])
            .unwrap();
        let view = state.session().unwrap().view();
        let row = &view.tandas[0].tracks[0];
        assert_eq!(row.track.title, "Gallo ciego");
        assert_eq!(
            row.track.singer.as_deref(),
            Some("Mine"),
            "its override stays"
        );
    }

    #[test]
    fn a_milonga_edit_the_file_now_says_exactly_goes_and_the_milonga_must_save_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        // Saved with the DJ's edits, opened: nothing unsaved.
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::with_overrides(
            &path,
            TrackOverrides {
                singer: Some("Roberto Chanel".into()),
                genre: Some("Vals".into()),
                ..TrackOverrides::default()
            },
        )]));
        let file = dir.path().join("Saved.milonga");
        crate::milonga::file::save(&file, &milonga).unwrap();
        let state = AppState::for_tests();
        *state.session().unwrap() = Session::open(
            &file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(3000),
        )
        .unwrap();
        assert!(state.session().unwrap().unsaved().is_none());
        let singer = TagChange {
            key: MetadataKey::Custom("SINGER".into()),
            values: vec!["Roberto Chanel".into()],
        };
        state.track_metadata_write(&path, &[singer]).unwrap();
        let session = state.session().unwrap();
        let row = &session.view().tandas[0].tracks[0];
        assert_eq!(row.overrides.singer, None, "the file says it now");
        assert_eq!(
            row.overrides.genre.as_deref(),
            Some("Vals"),
            "still the milonga's own"
        );
        assert_eq!(row.track.singer.as_deref(), Some("Roberto Chanel"));
        assert!(session.unsaved().is_some(), "its file must save that");
    }

    #[test]
    fn a_milonga_back_as_saved_after_its_edit_went_has_nothing_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = with_milonga(&dir, &[&path]);
        let edit = Edit::SetTrackOverrides {
            at: TrackPos { tanda: 0, index: 0 },
            overrides: TrackOverrides {
                singer: Some("Roberto Chanel".into()),
                ..TrackOverrides::default()
            },
        };
        state.session().unwrap().apply(edit).unwrap();
        assert!(state.session().unwrap().unsaved().is_some());
        let singer = TagChange {
            key: MetadataKey::Custom("SINGER".into()),
            values: vec!["Roberto Chanel".into()],
        };
        state.track_metadata_write(&path, &[singer]).unwrap();
        assert!(
            state.session().unwrap().unsaved().is_none(),
            "the milonga is as saved again"
        );
    }

    #[test]
    fn a_library_track_the_milonga_hasnt_is_written_and_read_again_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = AppState::for_tests();
        state
            .library_add(std::slice::from_ref(&path), true)
            .unwrap();
        let rewritten = state
            .track_metadata_write(&path, &[title("Gallo ciego")])
            .unwrap();
        assert_eq!(
            rewritten,
            Rewritten {
                in_milonga: false,
                in_library: true
            }
        );
        let library = state.library_locked().unwrap();
        assert_eq!(library.entry(&path).unwrap().track.title, "Gallo ciego");
    }

    /// The app with the library holding a copy of the tagged MP3: its path.
    fn with_library(dir: &tempfile::TempDir) -> (AppState, String) {
        let path = tagged(dir, "Recuerdo.mp3");
        let state = AppState::for_tests();
        state
            .library_add(std::slice::from_ref(&path), true)
            .unwrap();
        (state, path)
    }

    #[test]
    fn a_library_cell_writes_its_tag_and_the_library_reads_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let (state, path) = with_library(&dir);
        let track = |state: &AppState| {
            state
                .library_locked()
                .unwrap()
                .entry(&path)
                .unwrap()
                .track
                .clone()
        };
        for (column, value) in [
            (TrackColumn::Genre, " Vals "),
            (TrackColumn::Album, "Grandes éxitos"),
            (TrackColumn::Year, "1944"),
            (TrackColumn::Bpm, "182"),
            (TrackColumn::Orchestra, "Osvaldo Pugliese"),
        ] {
            let rewritten = state.track_write_cell(&path, column, value).unwrap();
            assert_eq!(
                rewritten,
                Rewritten {
                    in_milonga: false,
                    in_library: true
                }
            );
        }
        let written = track(&state);
        assert_eq!(written.genre.as_deref(), Some("Vals"));
        assert_eq!(written.album.as_deref(), Some("Grandes éxitos"));
        assert_eq!(written.year, Some(1944));
        assert_eq!(written.bpm, Some(182));
        assert_eq!(written.orchestra.as_deref(), Some("Osvaldo Pugliese"));

        // Cleared: gone from the file.
        state
            .track_write_cell(&path, TrackColumn::Bpm, " ")
            .unwrap();
        state
            .track_write_cell(&path, TrackColumn::Album, "")
            .unwrap();
        let cleared = track(&state);
        assert_eq!((cleared.bpm, cleared.album), (None, None));
    }

    #[test]
    fn an_album_cell_writes_only_its_first_value_the_others_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (state, path) = with_library(&dir);
        let album = MetadataKey::Standard(key_name(ItemKey::AlbumTitle));
        let two = TagChange {
            key: album.clone(),
            values: vec!["Grandes éxitos".into(), "Remastered".into()],
        };
        state.track_metadata_write(&path, &[two]).unwrap();
        state
            .track_write_cell(&path, TrackColumn::Album, "Grandes Éxitos")
            .unwrap();
        let values = |state: &AppState| {
            state
                .track_metadata(&path)
                .unwrap()
                .tags
                .into_iter()
                .find(|tag| tag.key == album)
                .unwrap()
                .values
        };
        assert_eq!(values(&state), ["Grandes Éxitos", "Remastered"]);
        // Blank: every value goes.
        state
            .track_write_cell(&path, TrackColumn::Album, "")
            .unwrap();
        assert!(values(&state).is_empty());
    }

    #[test]
    fn a_milonga_track_written_from_a_cell_shows_it_in_the_milonga() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = with_milonga(&dir, &[&path]);
        let rewritten = state
            .track_write_cell(&path, TrackColumn::Title, "Gallo ciego")
            .unwrap();
        assert!(rewritten.in_milonga);
        let view = state.session().unwrap().view();
        assert_eq!(view.tandas[0].tracks[0].track.title, "Gallo ciego");
    }

    #[test]
    fn a_cell_refuses_what_isnt_a_tag_a_number_or_a_file_it_knows() {
        let dir = tempfile::tempdir().unwrap();
        let (state, path) = with_library(&dir);
        let track = || {
            state
                .library_locked()
                .unwrap()
                .entry(&path)
                .unwrap()
                .track
                .clone()
        };
        let before = track();
        let refused = |column, value: &str| {
            state
                .track_write_cell(&path, column, value)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            refused(TrackColumn::Time, "3:00"),
            "that column isn't one of the file's tags"
        );
        // As the page shows them.
        let why = |reason: &str| format!("could not write the tags: {reason}");
        assert_eq!(
            refused(TrackColumn::Year, "1944a"),
            why("Year must be a whole number")
        );
        assert_eq!(
            refused(TrackColumn::Bpm, "126.5"),
            why("BPM must be a whole number")
        );
        assert_eq!(
            refused(TrackColumn::Bpm, "0"),
            why("BPM must be from 1 to 999")
        );
        let stranger = tagged(&dir, "stranger.mp3");
        assert!(matches!(
            state.track_write_cell(&stranger, TrackColumn::Genre, "Vals"),
            Err(CommandError::UnknownFile)
        ));
        // Nothing written.
        assert_eq!(track(), before);
    }

    #[test]
    fn a_custom_tag_is_looked_up_only_for_a_file_the_milonga_or_library_has() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let stranger = tagged(&dir, "stranger.mp3");
        let state = with_milonga(&dir, &[&path]);
        let singer = state.track_metadata_custom(&path, "singer").unwrap();
        assert_eq!(singer.values, ["Alberto Morán"]);
        assert!(matches!(
            state.track_metadata_custom(&stranger, "MOOD"),
            Err(CommandError::UnknownFile)
        ));
        let blank = state.track_metadata_custom(&path, " ").unwrap_err();
        assert_eq!(
            blank.to_string(),
            "“” can't name a custom tag in this file: it's blank"
        );
    }

    #[test]
    fn a_refused_write_is_the_files_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = tagged(&dir, "Recuerdo.mp3");
        let state = with_milonga(&dir, &[&path]);
        let not_a_number = TagChange {
            key: MetadataKey::Standard(key_name(ItemKey::TrackNumber)),
            values: vec!["A1".into()],
        };
        let err = state
            .track_metadata_write(&path, &[not_a_number])
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "could not write the tags: Track Number must be a whole number"
        );
    }
}
