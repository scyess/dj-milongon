//! Integration tests for the open milonga: real fixture files in a temp
//! folder, dropped, saved, reopened.

use std::fs;
use std::path::{Path, PathBuf};

use dj_milongon_lib::milonga::model::ItemId;
use dj_milongon_lib::milonga::sizes::MilongaDefaults;
use dj_milongon_lib::session::{DropTarget, MilongaView, Session, SessionError};
use dj_milongon_lib::tracks::read_dropped;
use dj_milongon_lib::tracks::tags::{TagField, TagMapping};
use tempfile::TempDir;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A temp folder with a Pugliese tanda folder and a cortina.
fn music() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let copy = |from: &str, to: &str| {
        let dest = dir.path().join(to);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(fixture(from), dest).unwrap();
    };
    copy("tagged.mp3", "Pugliese/1 Recuerdo.mp3");
    copy("tagged.flac", "Pugliese/2 Recuerdo.flac");
    copy("tagged.ogg", "Pugliese/3 Recuerdo.ogg");
    copy("untagged.wav", "Cortinas/cortina.wav");
    dir
}

/// `view` with every id set to `id`: a reopened file's items get new ones
/// (ids last while the app runs, and aren't saved).
fn with_ids(id: ItemId, mut view: MilongaView) -> MilongaView {
    for tanda in &mut view.tandas {
        tanda.id = id;
        for track in &mut tanda.tracks {
            track.id = id;
        }
    }
    for cortina in view.cortinas.iter_mut().flatten() {
        cortina.id = id;
    }
    view.cortina_ids.fill(id);
    view
}

fn drop_on(session: &mut Session, paths: &[PathBuf], target: DropTarget) {
    let dropped = read_dropped(paths, &TagMapping::default());
    session.add_tracks(dropped.tracks, target).unwrap();
}

#[test]
fn a_milonga_survives_save_and_reopen() {
    let music = music();
    let file = music.path().join("Saturday.milonga");
    let mut session = Session::with_fade_ms(3000);
    drop_on(
        &mut session,
        &[music.path().join("Pugliese")],
        DropTarget::NewTanda,
    );
    drop_on(
        &mut session,
        &[music.path().join("Pugliese/1 Recuerdo.mp3")],
        DropTarget::NewTanda,
    );
    drop_on(
        &mut session,
        &[music.path().join("Cortinas")],
        DropTarget::Cortina { slot: 0 },
    );
    let id = ItemId::default();
    let before = with_ids(id, session.view());

    session.save(Some(&file)).unwrap();
    let reopened = with_ids(
        id,
        Session::open(
            &file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(3000),
        )
        .unwrap()
        .view(),
    );

    assert_eq!(reopened.name, "Saturday");
    assert!(!reopened.dirty);
    assert_eq!(reopened.tandas, before.tandas);
    assert_eq!(reopened.cortinas, before.cortinas);
    let header = &reopened.tandas[0].info;
    assert_eq!(header.orchestra.as_deref(), Some("Osvaldo Pugliese"));
    assert_eq!(header.singer.as_deref(), Some("Alberto Morán"));
    assert_eq!(header.years.as_deref(), Some("1944"));
}

#[test]
fn save_without_a_path_reuses_the_last_one() {
    let music = music();
    let file = music.path().join("Saturday.milonga");
    let mut session = Session::with_fade_ms(3000);
    session.save(Some(&file)).unwrap();

    drop_on(
        &mut session,
        &[music.path().join("Pugliese")],
        DropTarget::NewTanda,
    );
    assert!(session.view().dirty);
    session.save(None).unwrap();

    assert!(!session.view().dirty);
    let reopened = Session::open(
        &file,
        &TagMapping::default(),
        &MilongaDefaults::with_fade_ms(3000),
    )
    .unwrap();
    assert_eq!(reopened.view().tandas.len(), 1);
}

#[test]
fn save_as_adds_the_extension() {
    let music = music();
    let mut session = Session::with_fade_ms(3000);
    session.save(Some(&music.path().join("Saturday"))).unwrap();
    assert!(music.path().join("Saturday.milonga").is_file());
    assert_eq!(session.view().name, "Saturday");
}

#[test]
fn files_deleted_since_saving_are_flagged_missing() {
    let music = music();
    let file = music.path().join("Saturday.milonga");
    let mut session = Session::with_fade_ms(3000);
    drop_on(
        &mut session,
        &[music.path().join("Pugliese")],
        DropTarget::NewTanda,
    );
    session.save(Some(&file)).unwrap();

    fs::remove_file(music.path().join("Pugliese/2 Recuerdo.flac")).unwrap();
    let view = Session::open(
        &file,
        &TagMapping::default(),
        &MilongaDefaults::with_fade_ms(3000),
    )
    .unwrap()
    .view();

    let tracks = &view.tandas[0].tracks;
    let missing: Vec<bool> = tracks.iter().map(|t| t.missing).collect();
    assert_eq!(missing, [false, true, false]);
    assert_eq!(tracks[1].track.title, "2 Recuerdo", "named after the file");

    // The tanda's time leaves the missing track out (its gap too) and says so.
    let present: u32 = [&tracks[0], &tracks[2]]
        .iter()
        .map(|t| t.track.duration_ms.unwrap())
        .sum();
    let time = view.tandas[0].time;
    assert_eq!((time.ms, time.unknown), (present, 1));
    assert_eq!(view.time, time);
}

#[test]
fn opening_a_damaged_file_fails_without_panicking() {
    let music = music();
    let file = music.path().join("Broken.milonga");
    fs::write(&file, "{ not json").unwrap();
    assert!(matches!(
        Session::open(
            &file,
            &TagMapping::default(),
            &MilongaDefaults::with_fade_ms(3000)
        ),
        Err(SessionError::File(_))
    ));
}

mod write_to_file {
    use super::*;
    use dj_milongon_lib::milonga::model::{TrackOverrides, YearOverride};
    use dj_milongon_lib::session::{Edit, TrackPos};
    use dj_milongon_lib::tracks::tags::read_track;

    const FIRST: TrackPos = TrackPos { tanda: 0, index: 0 };

    fn session_with(music: &TempDir, overrides: TrackOverrides) -> (Session, PathBuf) {
        let path = music.path().join("Pugliese/1 Recuerdo.mp3");
        let mut session = Session::with_fade_ms(3000);
        drop_on(
            &mut session,
            std::slice::from_ref(&path),
            DropTarget::NewTanda,
        );
        session
            .apply(Edit::SetTrackOverrides {
                at: FIRST,
                overrides,
            })
            .unwrap();
        (session, path)
    }

    #[test]
    fn edits_written_to_the_file_can_still_be_undone_and_redone_unmarked() {
        // The owner's rule (2026-12-16): writing tags isn't undone, but the
        // edits before it still are; an edit the file now matches isn't
        // marked as one.
        let music = music();
        let (mut session, _) = session_with(
            &music,
            TrackOverrides {
                singer: Some("Roberto Chanel".into()),
                ..TrackOverrides::default()
            },
        );
        session.write_tags(FIRST, &TagMapping::default()).unwrap();
        assert_eq!(session.undo_redo().0, Some("Edit Track"), "kept");

        assert_eq!(session.undo().map(|(action, _)| action), Some("Edit Track"));
        let track = &session.view().tandas[0].tracks[0];
        assert_eq!(
            track.track.singer.as_deref(),
            Some("Roberto Chanel"),
            "the file's now"
        );
        assert_eq!(track.overrides, TrackOverrides::default());

        assert_eq!(session.redo().map(|(action, _)| action), Some("Edit Track"));
        let track = &session.view().tandas[0].tracks[0];
        assert_eq!(track.track.singer.as_deref(), Some("Roberto Chanel"));
        assert_eq!(
            track.overrides,
            TrackOverrides::default(),
            "the file matches: no edit"
        );
    }

    #[test]
    fn writing_one_copy_of_a_file_leaves_the_other_copys_edits() {
        // Vibe Check INV-03 question 3: the same file twice, with different
        // edits; one is written back. Edits belong to each copy in the
        // milonga, so the other keeps its own; both read the file's new tags.
        let music = music();
        let (mut session, path) = session_with(
            &music,
            TrackOverrides {
                singer: Some("Roberto Chanel".into()),
                ..TrackOverrides::default()
            },
        );
        drop_on(
            &mut session,
            std::slice::from_ref(&path),
            DropTarget::NewTanda,
        );
        let second = TrackPos { tanda: 1, index: 0 };
        session
            .apply(Edit::SetTrackOverrides {
                at: second,
                overrides: TrackOverrides {
                    singer: Some("Jorge Maciel".into()),
                    ..TrackOverrides::default()
                },
            })
            .unwrap();

        session.write_tags(FIRST, &TagMapping::default()).unwrap();

        let view = session.view();
        let (first, other) = (&view.tandas[0].tracks[0], &view.tandas[1].tracks[0]);
        assert_eq!(
            first.tags.singer.as_deref(),
            Some("Roberto Chanel"),
            "written"
        );
        assert_eq!(
            first.overrides,
            TrackOverrides::default(),
            "nothing left to write"
        );
        assert_eq!(
            other.tags.singer.as_deref(),
            Some("Roberto Chanel"),
            "the file's new tag"
        );
        assert_eq!(
            other.track.singer.as_deref(),
            Some("Jorge Maciel"),
            "its own edit shown"
        );
        assert_eq!(other.overrides.singer.as_deref(), Some("Jorge Maciel"));
        assert!(
            view.dirty,
            "the other copy's edit is still the milonga's to save"
        );
    }

    #[test]
    fn writes_the_overrides_to_the_file_and_clears_them() {
        let music = music();
        let (mut session, path) = session_with(
            &music,
            TrackOverrides {
                orchestra: Some("Pugliese".into()),
                genre: Some("Milonga".into()),
                ..TrackOverrides::default()
            },
        );
        let seen_before = session.view().tandas[0].tracks[0].track.clone();

        session.write_tags(FIRST, &TagMapping::default()).unwrap();

        let file = read_track(&path, &TagMapping::default());
        assert_eq!(file.orchestra.as_deref(), Some("Pugliese"));
        assert_eq!(file.genre.as_deref(), Some("Milonga"));
        let after = &session.view().tandas[0].tracks[0];
        assert_eq!(
            after.overrides,
            TrackOverrides::default(),
            "now in the file"
        );
        assert_eq!(after.tags, file);
        assert_eq!(after.track, seen_before, "the DJ sees the same values");
    }

    #[test]
    fn hiding_a_field_clears_it_where_it_was_read_and_shows_what_the_file_says_next() {
        // The singer is read from SINGER; Grouping, later in the list, is
        // left alone, so the singer then comes from there.
        let music = music();
        let (mut session, path) = session_with(
            &music,
            TrackOverrides {
                singer: Some(String::new()),
                ..TrackOverrides::default()
            },
        );

        session.write_tags(FIRST, &TagMapping::default()).unwrap();

        let view = session.view();
        let track = &view.tandas[0].tracks[0];
        assert_eq!(track.overrides, TrackOverrides::default(), "written");
        assert_eq!(track.tags.singer.as_deref(), Some("Traditional"));
        assert_eq!(track.track.singer.as_deref(), Some("Traditional"));
        assert_eq!(track.tags.sources.singer, Some(TagField::Grouping));
        assert_eq!(read_track(&path, &TagMapping::default()).title, "Recuerdo");
    }

    #[test]
    fn a_hidden_year_is_removed_from_the_file() {
        let music = music();
        let (mut session, path) = session_with(
            &music,
            TrackOverrides {
                year: Some(YearOverride::Hidden),
                ..TrackOverrides::default()
            },
        );

        session.write_tags(FIRST, &TagMapping::default()).unwrap();

        assert_eq!(read_track(&path, &TagMapping::default()).year, None);
        let view = session.view();
        let track = &view.tandas[0].tracks[0];
        assert_eq!(
            track.overrides,
            TrackOverrides::default(),
            "now in the file"
        );
        assert_eq!(track.track.year, None);
    }

    #[test]
    fn a_missing_file_is_not_written() {
        let music = music();
        let (mut session, path) = session_with(
            &music,
            TrackOverrides {
                singer: Some("X".into()),
                ..TrackOverrides::default()
            },
        );
        fs::remove_file(&path).unwrap();
        assert!(matches!(
            session.write_tags(FIRST, &TagMapping::default()),
            Err(SessionError::MissingFile)
        ));
    }

    #[test]
    fn nothing_to_write_touches_nothing() {
        let music = music();
        let (mut session, path) = session_with(&music, TrackOverrides::default());
        let before = fs::read(&path).unwrap();
        session.write_tags(FIRST, &TagMapping::default()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}
