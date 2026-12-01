//! Integration tests for the open milonga: real fixture files in a temp
//! folder, dropped, saved, reopened.

use std::fs;
use std::path::{Path, PathBuf};

use dj_milongon_lib::milonga::session::{DropTarget, Session, SessionError};
use dj_milongon_lib::tracks::read_dropped;
use dj_milongon_lib::tracks::tags::TagMapping;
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

fn drop_on(session: &mut Session, paths: &[PathBuf], target: DropTarget) {
    let dropped = read_dropped(paths, &TagMapping::default());
    session.add_tracks(dropped.tracks, target).unwrap();
}

#[test]
fn a_milonga_survives_save_and_reopen() {
    let music = music();
    let file = music.path().join("Saturday.milonga");
    let mut session = Session::new();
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
    let before = session.view();

    session.save(Some(&file)).unwrap();
    let reopened = Session::open(&file, &TagMapping::default()).unwrap().view();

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
    let mut session = Session::new();
    session.save(Some(&file)).unwrap();

    drop_on(
        &mut session,
        &[music.path().join("Pugliese")],
        DropTarget::NewTanda,
    );
    assert!(session.view().dirty);
    session.save(None).unwrap();

    assert!(!session.view().dirty);
    let reopened = Session::open(&file, &TagMapping::default()).unwrap();
    assert_eq!(reopened.view().tandas.len(), 1);
}

#[test]
fn save_as_adds_the_extension() {
    let music = music();
    let mut session = Session::new();
    session.save(Some(&music.path().join("Saturday"))).unwrap();
    assert!(music.path().join("Saturday.milonga").is_file());
    assert_eq!(session.view().name, "Saturday");
}

#[test]
fn files_deleted_since_saving_are_flagged_missing() {
    let music = music();
    let file = music.path().join("Saturday.milonga");
    let mut session = Session::new();
    drop_on(
        &mut session,
        &[music.path().join("Pugliese")],
        DropTarget::NewTanda,
    );
    session.save(Some(&file)).unwrap();

    fs::remove_file(music.path().join("Pugliese/2 Recuerdo.flac")).unwrap();
    let view = Session::open(&file, &TagMapping::default()).unwrap().view();

    let tracks = &view.tandas[0].tracks;
    let missing: Vec<bool> = tracks.iter().map(|t| t.missing).collect();
    assert_eq!(missing, [false, true, false]);
    assert_eq!(tracks[1].track.title, "2 Recuerdo", "named after the file");
}

#[test]
fn opening_a_damaged_file_fails_without_panicking() {
    let music = music();
    let file = music.path().join("Broken.milonga");
    fs::write(&file, "{ not json").unwrap();
    assert!(matches!(
        Session::open(&file, &TagMapping::default()),
        Err(SessionError::File(_))
    ));
}
