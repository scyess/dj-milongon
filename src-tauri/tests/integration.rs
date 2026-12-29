//! Integration tests: the page's calls into Rust, through the real command
//! registration, permissions and events (Tauri's test runtime: no window
//! system, no webview, no sound hardware). Only the key joins between the
//! page and Rust, a happy path and at most an error case each: the business
//! rules are the unit tests' job (the owner's testing pyramid).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, Manager, WebviewWindow, WebviewWindowBuilder};

use dj_milongon_lib::commands::{AppState, Parts};
use dj_milongon_lib::playback::testing::{FakeDevices, FakeLoader, FakeSilence};
use dj_milongon_lib::{Folders, app};

/// The app, on the test runtime, with fake devices and its folders in a
/// temporary one.
struct TestApp {
    app: App<MockRuntime>,
    dir: tempfile::TempDir,
    /// The app's audio devices: they can be unplugged.
    devices: FakeDevices,
}

impl TestApp {
    fn start() -> Self {
        Self::start_in(tempfile::tempdir().unwrap())
    }

    /// Started with its folders in `dir` (a second start: after a crash).
    fn start_in(dir: tempfile::TempDir) -> Self {
        let devices = FakeDevices::default();
        let (state, events) = AppState::with_parts(Parts {
            outputs: Box::new(devices.clone()),
            player_files: Box::new(FakeLoader),
            preview_files: Box::new(FakeLoader),
            silence: Box::new(FakeSilence),
        });
        let folders = Folders {
            logs: dir.path().join("logs"),
            data: dir.path().join("data"),
            config: dir.path().join("config"),
            presets: dir.path().join("presets"),
        };
        let mut app = app(mock_builder(), state, events, Some(folders), |_| Ok(()))
            .build(dj_milongon_lib::context())
            .unwrap();
        // One turn of the event loop runs the app's startup (`setup`: its
        // folders, settings, the main window). Deprecated only for its use
        // in a loop, which would busy-wait.
        #[allow(deprecated)]
        app.run_iteration(|_, _| {});
        Self { app, dir, devices }
    }

    /// The app's state (for what the page can't see: the recovery copy).
    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    /// A copy of a test audio file, in the app's temporary folder.
    fn track(&self, fixture: &str) -> PathBuf {
        let path = self.dir.path().join(fixture);
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture);
        std::fs::copy(source, &path).unwrap();
        path
    }

    /// The main window, as the app opened it at startup.
    fn main(&self) -> WebviewWindow<MockRuntime> {
        self.app
            .get_webview_window("main")
            .expect("the app opens its main window at startup")
    }

    /// The display window (opened here: the app opens it only on a monitor).
    fn display(&self) -> WebviewWindow<MockRuntime> {
        WebviewWindowBuilder::new(&self.app, "display", Default::default())
            .build()
            .unwrap()
    }
}

/// The events named `event` that reach `window`, as the page hears them.
fn events(window: &WebviewWindow<MockRuntime>, event: &str) -> Receiver<Value> {
    let (sent, received) = channel();
    window.listen(event, move |event| {
        let _ = sent.send(serde_json::from_str(event.payload()).unwrap_or(Value::Null));
    });
    received
}

/// The next event `events` gets (waiting briefly: some come from threads).
fn next(events: &Receiver<Value>) -> Value {
    events.recv_timeout(Duration::from_secs(5)).unwrap()
}

/// Calls a command as the page does, from `window`: its answer, or its error.
fn invoke(window: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            // The app's own page, as the system names it (Tauri's own test
            // pattern): what the capabilities allow.
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize::<Value>().unwrap())
}

/// Adds `paths` to the library as the page does, in the background: how
/// it went, once over (the last `library-import` event).
fn add_to_library(window: &WebviewWindow<MockRuntime>, paths: &[&Path]) -> Value {
    let progress = events(window, "library-import");
    invoke(
        window,
        "library_add",
        json!({ "paths": paths, "subfolders": true }),
    )
    .unwrap();
    loop {
        let told = next(&progress);
        if told["finished"] == true {
            break told;
        }
    }
}

/// Drops `paths` into a new tanda, as from Finder; the milonga's view.
fn drop_tracks(main: &WebviewWindow<MockRuntime>, paths: &[&Path]) -> Value {
    let mut dropped = invoke(
        main,
        "milonga_drop",
        json!({ "paths": paths, "target": { "kind": "newTanda" } }),
    )
    .unwrap();
    dropped["view"].take()
}

#[test]
fn a_milonga_is_built_saved_and_opened_again() {
    let app = TestApp::start();
    let main = app.main();
    let changes = events(&main, "playback");
    let track = app.track("tagged.mp3");
    let view = drop_tracks(&main, &[&track]);
    assert_eq!(view["tandas"][0]["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(view["dirty"], true);
    // The milonga changed: the player bar hears about it.
    assert_eq!(next(&changes)["state"], "stopped");

    let edited = invoke(
        &main,
        "milonga_edit",
        json!({ "edit": { "kind": "setFadeMs", "ms": 5000 } }),
    );
    assert_eq!(edited.unwrap()["fadeMs"], 5000);
    // Undone and redone, naming the change.
    let undone = invoke(&main, "milonga_undo", json!({})).unwrap();
    assert_eq!(undone["action"], "Fade Time");
    assert_ne!(undone["view"]["fadeMs"], 5000);
    let redone = invoke(&main, "milonga_redo", json!({})).unwrap();
    assert_eq!(redone["view"]["fadeMs"], 5000);
    let path = app.dir.path().join("Saturday.milonga");
    let saved = invoke(&main, "milonga_save", json!({ "path": path })).unwrap();
    assert_eq!(saved["name"], "Saturday");
    assert_eq!(saved["dirty"], false);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("cortinaFadeMs: 5000")
    );

    invoke(&main, "milonga_new", json!({ "stop": false })).unwrap();
    let opened = invoke(
        &main,
        "milonga_open",
        json!({ "path": path, "stop": false }),
    )
    .unwrap();
    assert_eq!(opened["kind"], "done");
    assert_eq!(opened["view"]["fadeMs"], 5000);
    assert_eq!(
        opened["view"]["tandas"][0]["tracks"][0]["track"]["path"],
        json!(track)
    );
}

#[test]
fn missing_files_are_found_in_a_chosen_folder() {
    let app = TestApp::start();
    let main = app.main();
    let track = app.track("tagged.mp3");
    drop_tracks(&main, &[&track]);
    // Rated where it was: the rating follows it.
    invoke(
        &main,
        "library_set_rating",
        json!({ "path": track, "rating": 5 }),
    )
    .unwrap();
    let path = app.dir.path().join("Saturday.milonga");
    invoke(&main, "milonga_save", json!({ "path": path })).unwrap();
    // The file moves (another computer, a drive renamed) and the milonga is opened again.
    let folder = app.dir.path().join("Music").join("Pugliese");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::rename(&track, folder.join("tagged.mp3")).unwrap();
    let opened = invoke(
        &main,
        "milonga_open",
        json!({ "path": path, "stop": false }),
    )
    .unwrap();
    assert_eq!(opened["view"]["tandas"][0]["tracks"][0]["missing"], true);
    assert_eq!(
        invoke(&main, "repair_folder", json!({})).unwrap(),
        Value::Null
    );

    let music = app.dir.path().join("Music");
    let repaired = invoke(&main, "milonga_repair", json!({ "folder": music })).unwrap();
    assert_eq!(
        (repaired["missing"].clone(), repaired["found"].clone()),
        (json!(1), json!(1))
    );
    let row = &repaired["view"]["tandas"][0]["tracks"][0];
    assert_eq!(row["missing"], false);
    assert_eq!(
        row["track"]["title"], "Recuerdo",
        "its tags read from the file found"
    );
    assert_eq!(repaired["view"]["dirty"], true);
    // Its rating copied to where it was found, kept where it was.
    let notes = invoke(&main, "library_notes", json!({})).unwrap();
    let moved = folder.join("tagged.mp3").to_string_lossy().into_owned();
    assert_eq!(notes[moved.as_str()]["rating"], 5);
    assert_eq!(notes[track.to_string_lossy().as_ref()]["rating"], 5);
    // The folder is offered next time.
    assert_eq!(
        invoke(&main, "repair_folder", json!({})).unwrap(),
        json!(music)
    );

    let gone = app.dir.path().join("Gone");
    let refused = invoke(&main, "milonga_repair", json!({ "folder": gone })).unwrap_err();
    assert_eq!(refused, "that folder isn't there any more");
}

#[test]
fn a_missing_library_track_is_found_in_its_place_and_the_milonga_follows() {
    let app = TestApp::start();
    let main = app.main();
    let track = app.track("tagged.mp3");
    drop_tracks(&main, &[&track]);
    let library = events(&main, "library");
    // The file moves; the library looks at its files again (as at each
    // start, or for a new tag mapping) and finds it gone.
    let folder = app.dir.path().join("Music").join("Pugliese");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::rename(&track, folder.join("tagged.mp3")).unwrap();
    invoke(&main, "tag_mapping_set", json!({ "mapping": null })).unwrap();
    let missing =
        || invoke(&main, "library_view", json!({})).unwrap()["tracks"][0]["missing"] == true;
    while !missing() {
        next(&library);
    }

    let music = app.dir.path().join("Music");
    let repaired = invoke(&main, "library_repair", json!({ "folder": music })).unwrap();
    assert_eq!(
        repaired,
        json!({
            "missing": 1, "found": 1, "notFound": [], "unclear": [],
            "inMilonga": 1, "milongaChanged": true
        })
    );
    // In the missing one's place.
    let moved = folder.join("tagged.mp3").to_string_lossy().into_owned();
    let view = invoke(&main, "library_view", json!({})).unwrap();
    let tracks: Vec<_> = (view["tracks"].as_array().unwrap().iter())
        .map(|t| (t["path"].as_str().unwrap().to_owned(), t["missing"].clone()))
        .collect();
    assert_eq!(tracks, [(moved.clone(), json!(false))]);
    // The milonga's row follows.
    let milonga = invoke(&main, "milonga_view", json!({})).unwrap();
    let row = &milonga["tandas"][0]["tracks"][0];
    assert_eq!(
        (row["track"]["path"].clone(), row["missing"].clone()),
        (json!(moved), json!(false))
    );

    // The library's undo takes both back.
    let undone = invoke(&main, "library_undo", json!({})).unwrap();
    assert_eq!(undone["action"], "Repair Missing Files");
    assert_eq!(undone["milongaChanged"], true);
    let milonga = invoke(&main, "milonga_view", json!({})).unwrap();
    assert_eq!(milonga["tandas"][0]["tracks"][0]["missing"], true);
}

#[test]
fn a_milonga_is_exported_as_a_playlist() {
    let app = TestApp::start();
    let main = app.main();
    let track = app.track("tagged.mp3");
    drop_tracks(&main, &[&track]);
    // Named without its extension: it's added.
    let asked = app.dir.path().join("Saturday");
    let exported = invoke(
        &main,
        "milonga_export",
        json!({ "path": asked, "format": "m3u8", "relative": true }),
    )
    .unwrap();
    let playlist = app.dir.path().join("Saturday.m3u8");
    assert_eq!(
        exported,
        json!({ "path": playlist, "files": 1, "leftOut": 0 })
    );
    let text = std::fs::read_to_string(&playlist).unwrap();
    // Named from the playlist's folder (the same as the track's here).
    assert_eq!(
        text,
        "#EXTM3U\n#PLAYLIST:Untitled milonga\n#EXTINF:2,Osvaldo Pugliese - Recuerdo\ntagged.mp3\n"
    );

    let refused = invoke(
        &main,
        "milonga_export",
        json!({
            "path": app.dir.path().join("Gone").join("x.m3u"),
            "format": "m3u",
            "relative": false
        }),
    );
    assert!(
        refused
            .unwrap_err()
            .as_str()
            .unwrap()
            .starts_with("the playlist couldn't be written")
    );
}

#[test]
fn a_playlist_is_imported_as_a_new_milonga_of_tandas() {
    let app = TestApp::start();
    let main = app.main();
    let (a, b) = (app.track("tagged.mp3"), app.track("tagged.flac"));
    let playlist = app.dir.path().join("Friday.m3u");
    // Relative paths, and a missing file whose orchestra the playlist gives.
    std::fs::write(
        &playlist,
        "#EXTM3U\ntagged.mp3\ntagged.flac\n#EXTINF:-1,The Marcels - Blue Moon\ngone.mp3\n",
    )
    .unwrap();
    let library = events(&main, "library");
    let imported = invoke(
        &main,
        "milonga_import",
        json!({ "path": playlist, "stop": false }),
    )
    .unwrap();
    assert_eq!(
        imported["counts"],
        json!({ "tracks": 3, "tandas": 2, "cortinas": 0, "missing": 1, "skipped": 0 })
    );
    let view = &imported["replaced"]["view"];
    assert_eq!(view["name"], "Friday");
    assert_eq!(view["dirty"], true);
    assert_eq!(view["path"], Value::Null);
    // Both tagged Osvaldo Pugliese: a tanda; the missing file alone at the end.
    assert_eq!(view["tandas"][0]["tracks"][0]["track"]["path"], json!(a));
    assert_eq!(view["tandas"][0]["tracks"][1]["track"]["path"], json!(b));
    assert_eq!(view["tandas"][1]["tracks"][0]["missing"], true);
    // Its files joined the library.
    assert_eq!(next(&library), json!({ "added": 2, "background": false }));

    std::fs::write(&playlist, "#EXTM3U\nhttps://radio.example/stream\n").unwrap();
    let refused = invoke(
        &main,
        "milonga_import",
        json!({ "path": playlist, "stop": false }),
    );
    assert_eq!(refused.unwrap_err(), "that playlist lists no files");
}

#[test]
fn a_file_that_isnt_a_milonga_is_refused_with_a_reason() {
    let app = TestApp::start();
    let main = app.main();
    let not_a_milonga = app.dir.path().join("notes.milonga");
    std::fs::write(&not_a_milonga, "just some notes\n").unwrap();
    let refused = invoke(
        &main,
        "milonga_open",
        json!({ "path": not_a_milonga, "stop": false }),
    );
    let message = refused.unwrap_err();
    assert!(
        message
            .as_str()
            .is_some_and(|m| m.contains("not a valid milonga file")),
        "{message}"
    );
}

#[test]
fn playing_reaches_the_player_bar_and_the_dancers_display() {
    let app = TestApp::start();
    let main = app.main();
    let display = app.display();
    let shown = events(&display, "display");
    // The dancers' screen never hears the player bar's events.
    let leaked = events(&display, "playback");
    drop_tracks(
        &main,
        &[&app.track("tagged.mp3"), &app.track("tagged.flac")],
    );

    let at = json!({ "kind": "track", "tanda": 0, "index": 0 });
    let playing = invoke(&main, "playback_play_from", json!({ "at": at })).unwrap();
    assert_eq!(playing["state"], "playing");
    assert_eq!(playing["current"]["at"], at);
    assert_eq!(
        playing["next"]["at"],
        json!({ "kind": "track", "tanda": 0, "index": 1 })
    );
    // The display shows the tanda (after the milonga's own change, when dropped).
    let mut view = next(&shown);
    while view["kind"] != "tanda" {
        view = next(&shown);
    }
    assert_eq!(view["current"], 0);
    let paused = invoke(&main, "playback_transport", json!({ "action": "pause" })).unwrap();
    assert_eq!(paused["state"], "paused");
    assert!(leaked.try_recv().is_err());
}

#[test]
fn an_unplugged_output_pauses_and_reopens_when_plugged_back_in() {
    let app = TestApp::start();
    let main = app.main();
    let changes = events(&main, "playback");
    let back = events(&main, "output-back");
    invoke(
        &main,
        "audio_set_device",
        json!({ "role": "main", "device": "phones" }),
    )
    .unwrap();
    drop_tracks(&main, &[&app.track("tagged.mp3")]);
    let at = json!({ "kind": "track", "tanda": 0, "index": 0 });
    invoke(&main, "playback_play_from", json!({ "at": at })).unwrap();

    app.devices.pull_out();
    let mut view = next(&changes);
    while view["notice"].is_null() {
        view = next(&changes);
    }
    assert_eq!(view["state"], "paused");
    assert_eq!(view["current"]["at"], at, "where it was");
    // ▶ while unplugged: refused, and nothing opens elsewhere.
    let refused = invoke(&main, "playback_transport", json!({ "action": "resume" })).unwrap_err();
    assert!(refused.to_string().contains("disconnected"), "{refused}");

    // Plugged back in: the app finds it by itself, and says so.
    app.devices.unplug(false);
    assert_eq!(next(&back), "main");
    let playing = invoke(&main, "playback_transport", json!({ "action": "resume" })).unwrap();
    assert_eq!(playing["state"], "playing");
    assert_eq!(playing["notice"], Value::Null);
}

#[test]
fn a_track_is_previewed_on_the_headphones_and_stopped() {
    let app = TestApp::start();
    let main = app.main();
    let track = app.track("tagged.mp3");
    let asked = events(&main, "preview-asked");
    let devices_changed = events(&main, "audio-devices");
    let preview = |allow: bool| {
        invoke(
            &main,
            "preview_play",
            json!({ "path": track, "allowSameAsMain": allow }),
        )
        .unwrap()
    };
    let previewing = preview(false);
    assert_eq!(previewing["kind"], "started");
    assert_eq!(previewing["view"]["path"], json!(track));
    assert_eq!(previewing["view"]["paused"], false);

    // The music playing on the device the preview plays on (both the
    // system default): asked first, then allowed.
    drop_tracks(&main, &[&track]);
    let at = json!({ "kind": "track", "tanda": 0, "index": 0 });
    invoke(&main, "playback_play_from", json!({ "at": at })).unwrap();
    let devices = invoke(&main, "audio_devices", json!({})).unwrap();
    assert_eq!(devices["shared"], "Speakers");
    assert_eq!(preview(false)["kind"], "sameAsMain");
    // The main window hears it, with the devices: its warning shows again.
    assert_eq!(next(&asked)["shared"], "Speakers");
    assert_eq!(preview(true)["kind"], "started");

    // The devices changed (macOS moving an output to a new default): the
    // main window's pickers hear it.
    app.devices.change_devices();
    assert_eq!(next(&devices_changed)["mainOn"], "Speakers");

    // Paused, then ▶ on the preview bar: asked first too, then allowed.
    invoke(
        &main,
        "preview_control",
        json!({ "action": { "kind": "pause" } }),
    )
    .unwrap();
    let resume =
        |allow: bool| invoke(&main, "preview_resume", json!({ "allowSameAsMain": allow })).unwrap();
    assert_eq!(resume(false)["kind"], "sameAsMain");
    let resumed = resume(true);
    assert_eq!(resumed["kind"], "started");
    assert_eq!(resumed["view"]["paused"], false);
    let stopped = invoke(
        &main,
        "preview_control",
        json!({ "action": { "kind": "stop" } }),
    )
    .unwrap();
    assert_eq!(stopped, Value::Null);
}

#[test]
fn the_dancers_display_gets_what_to_show() {
    let app = TestApp::start();
    let display = app.display();
    assert_eq!(
        invoke(&display, "display_view", json!({})).unwrap()["kind"],
        "idle"
    );
    let look = invoke(&display, "display_look", json!({})).unwrap();
    assert!(look["font"].is_string(), "{look}");
}

#[test]
fn a_tracks_metadata_is_read_and_written_and_the_milonga_shows_it() {
    let app = TestApp::start();
    let main = app.main();
    let path = app.track("tagged.mp3");
    drop_tracks(&main, &[&path]);
    let metadata = invoke(&main, "track_metadata", json!({ "path": &path })).unwrap();
    let title = &metadata["tags"][0];
    assert_eq!(title["label"], "Title");
    assert_eq!(title["values"], json!(["Recuerdo"]));
    let changes = json!([{ "key": title["key"], "values": ["Gallo ciego"] }]);
    let view = invoke(
        &main,
        "track_metadata_write",
        json!({ "path": &path, "changes": changes }),
    )
    .unwrap();
    assert_eq!(
        view["tandas"][0]["tracks"][0]["track"]["title"],
        "Gallo ciego"
    );
    // A custom tag to add: the file's own, or a new one.
    let singer = invoke(
        &main,
        "track_metadata_custom",
        json!({ "path": &path, "name": "singer" }),
    )
    .unwrap();
    assert_eq!(singer["values"], json!(["Alberto Morán"]));
    // A file neither the milonga nor the library has: refused.
    let stranger = app.track("tagged.flac");
    assert!(invoke(&main, "track_metadata", json!({ "path": &stranger })).is_err());
}

/// A WAV file at `path` of `seconds` of clicks at `bpm` (short bursts of
/// noise, mono, 16-bit, 44.1 kHz).
fn write_clicks(path: &Path, bpm: f32, seconds: f32) {
    const RATE: u32 = 44_100;
    let mut samples = vec![0i16; (seconds * RATE as f32) as usize];
    let every = 60.0 * RATE as f32 / bpm;
    let mut seed: u32 = 1;
    let mut beat = 0.0;
    while (beat * every) < samples.len() as f32 {
        let start = (beat * every) as usize;
        for (i, sample) in samples.iter_mut().skip(start).take(882).enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 16) as i16 as f32 / f32::from(i16::MAX);
            *sample = (noise * 20_000.0 * (1.0 - i as f32 / 882.0)) as i16;
        }
        beat += 1.0;
    }
    let data = (samples.len() * 2) as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    for field in [16u32, 1 | (1 << 16), RATE, RATE * 2, 2 | (16 << 16)] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn find_bpm_measures_library_tracks_in_the_background_and_writes_their_files() {
    let app = TestApp::start();
    let main = app.main();
    let path = app.dir.path().join("clicks.wav");
    write_clicks(&path, 120.0, 15.0);
    add_to_library(&main, &[&path]);
    let progress = events(&main, "find-bpm");
    invoke(&main, "library_find_bpm", json!({ "paths": [&path] })).unwrap();
    let over = loop {
        let told = next(&progress);
        if told["finished"] == true {
            break told;
        }
    };
    assert_eq!(
        over,
        json!({ "seq": 3, "total": 1, "done": 1, "written": 1, "failed": [], "finished": true, "cancelled": false })
    );
    let library = invoke(&main, "library_view", json!({})).unwrap();
    assert_eq!(library["tracks"][0]["bpm"], 120);
    // A page opened later asks how it went.
    let asked = invoke(&main, "library_find_bpm_progress", json!({})).unwrap();
    assert_eq!(asked, over);
}

#[test]
fn the_main_window_lists_the_installed_fonts_and_the_display_may_not() {
    let app = TestApp::start();
    let fonts = invoke(&app.main(), "system_fonts", json!({})).unwrap();
    // `null` where the system can't be asked (Linux without fontconfig).
    assert!(
        fonts.is_null() || (fonts["latin"].is_array() && fonts["other"].is_array()),
        "{fonts}"
    );
    assert!(invoke(&app.display(), "system_fonts", json!({})).is_err());
}

#[test]
fn a_tandas_own_look_is_previewed_with_what_the_display_would_show() {
    let app = TestApp::start();
    let main = app.main();
    drop_tracks(&main, &[&app.track("tagged.mp3")]);
    let at = json!({ "kind": "track", "tanda": 0, "index": 0 });
    let view = invoke(&main, "display_preview", json!({ "at": at })).unwrap();
    assert_eq!(view["kind"], "tanda");
    assert_eq!(view["current"], 0);
    assert_eq!(view["tracks"].as_array().map(Vec::len), Some(1));
    // Nothing plays for it, and the dancers' display may not ask.
    let playback = invoke(&main, "playback_view", json!({})).unwrap();
    assert_eq!(playback["state"], "stopped");
    assert!(invoke(&app.display(), "display_preview", json!({ "at": at })).is_err());
}

#[test]
fn a_track_dropped_into_the_milonga_joins_the_library_kept_for_the_next_start() {
    let app = TestApp::start();
    let main = app.main();
    let library = events(&main, "library");
    assert_eq!(
        invoke(&main, "library_view", json!({})).unwrap()["tracks"],
        json!([])
    );
    let track = app.track("tagged.flac");
    drop_tracks(&main, &[&track]);
    assert_eq!(next(&library), json!({ "added": 1, "background": false }));
    let view = invoke(&main, "library_view", json!({})).unwrap();
    assert_eq!(view["tracks"][0]["path"], json!(track));
    assert_eq!(view["tracks"][0]["missing"], false);

    // Written a moment later: now, for the test. The next start reads it.
    app.state().library().flush();
    let file = std::fs::read_to_string(app.dir.path().join("data/library.json")).unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["tracks"][0]["track"]["path"], json!(track));
}

#[test]
fn the_librarys_files_are_looked_at_again_in_the_background_cancelled_and_resumed() {
    let app = TestApp::start();
    let main = app.main();
    let track = app.track("tagged.mp3");
    add_to_library(&main, &[&track]);
    std::fs::remove_file(&track).unwrap();
    // A new tag mapping looks at every file again (as each start does).
    let checked = events(&main, "library-check");
    let changed = events(&main, "library");
    invoke(&main, "tag_mapping_set", json!({ "mapping": null })).unwrap();
    let over = loop {
        let told = next(&checked);
        if told["finished"] == true {
            break told;
        }
    };
    assert_eq!(
        (&over["done"], &over["cancelled"]),
        (&json!(1), &json!(false))
    );
    // Background work: a list in use may hold it back.
    assert_eq!(next(&changed)["background"], true);
    let library = invoke(&main, "library_view", json!({})).unwrap();
    assert_eq!(library["tracks"][0]["missing"], true);
    assert_eq!(
        invoke(&main, "library_check_progress", json!({})).unwrap(),
        over
    );
    // The rows in view, told; nothing left to resume.
    invoke(&main, "library_check_first", json!({ "paths": [&track] })).unwrap();
    invoke(&main, "library_check_resume", json!({})).unwrap();
    invoke(&main, "library_check_cancel", json!({})).unwrap();
}

#[test]
fn tracks_are_added_to_the_library_removed_from_it_and_with_the_milonga_put_back() {
    let app = TestApp::start();
    let main = app.main();
    let (one, two) = (app.track("tagged.flac"), app.track("tagged.mp3"));
    // In the background: the pages hear how it goes, and once it's over.
    let added = add_to_library(&main, &[&one, &two]);
    assert_eq!(
        (&added["added"], &added["already"], &added["skipped"]),
        (&json!(2), &json!(0), &json!(0))
    );
    assert_eq!(
        invoke(&main, "library_add_progress", json!({})).unwrap()["finished"],
        true
    );
    drop_tracks(&main, &[&one]);

    // One is in the milonga: Rust asks first, then takes it from both.
    let paths = json!([&one, &two]);
    let asked = invoke(
        &main,
        "library_remove",
        json!({ "paths": paths, "mode": "ask" }),
    );
    assert_eq!(asked.unwrap(), json!({ "kind": "ask", "inMilonga": 1 }));
    let removed = invoke(
        &main,
        "library_remove",
        json!({ "paths": paths, "mode": "all" }),
    );
    assert_eq!(
        removed.unwrap(),
        json!({ "kind": "done", "removed": 2, "fromMilonga": 1, "kept": 0 })
    );
    let library = invoke(&main, "library_view", json!({})).unwrap();
    assert_eq!(library["tracks"], json!([]));
    let milonga = invoke(&main, "milonga_view", json!({})).unwrap();
    assert_eq!(milonga["tandas"][0]["tracks"], json!([]));

    // The library's undo puts both back, and the milonga's row.
    invoke(&main, "library_focus", json!({ "focused": true, "seq": 1 })).unwrap();
    let undone = invoke(&main, "library_undo", json!({})).unwrap();
    assert_eq!(
        undone,
        json!({ "action": "Remove from Library", "kept": 0, "milongaChanged": true, "notesChanged": false })
    );
    let library = invoke(&main, "library_view", json!({})).unwrap();
    assert_eq!(library["tracks"].as_array().unwrap().len(), 2);
    let milonga = invoke(&main, "milonga_view", json!({})).unwrap();
    assert_eq!(
        milonga["tandas"][0]["tracks"][0]["track"]["path"],
        json!(one)
    );
}

#[test]
fn comments_and_ratings_are_kept_by_the_app_a_comment_undone_with_the_library() {
    let app = TestApp::start();
    let main = app.main();
    let path = "/Music/Pugliese/Recuerdo.flac";
    invoke(
        &main,
        "library_set_comment",
        json!({ "path": path, "comment": "Great intro" }),
    )
    .unwrap();
    invoke(
        &main,
        "library_set_rating",
        json!({ "path": path, "rating": 4 }),
    )
    .unwrap();
    let notes = invoke(&main, "library_notes", json!({})).unwrap();
    assert_eq!(
        notes,
        json!({ path: { "comment": "Great intro", "rating": 4 } })
    );

    invoke(&main, "library_focus", json!({ "focused": true, "seq": 1 })).unwrap();
    let undone = invoke(&main, "library_undo", json!({})).unwrap();
    assert_eq!(undone["action"], "Edit Comment");
    let notes = invoke(&main, "library_notes", json!({})).unwrap();
    assert_eq!(notes, json!({ path: { "rating": 4 } }));
    // Written a moment later: now, for the test.
    app.state().library().flush();
    assert!(app.dir.path().join("data/notes.json").exists());
}

#[test]
fn a_tanda_saved_to_the_library_goes_into_the_milonga_again_linked() {
    let app = TestApp::start();
    let main = app.main();
    let saved_events = events(&main, "saved-tandas");
    let track = app.track("tagged.flac");
    let view = drop_tracks(&main, &[&track]);
    let tanda = view["tandas"][0]["id"].clone();
    let saving = json!({
        "tanda": tanda, "name": "Pugliese 44", "orchestra": null, "genre": null, "replace": false,
        "asNew": false,
    });
    let done = invoke(&main, "tanda_to_library", saving).unwrap();
    assert_eq!(done["kind"], "done");
    let link = json!({ "name": "Pugliese 44", "changed": false });
    assert_eq!(done["view"]["tandas"][0]["libraryLink"], link);
    next(&saved_events);
    let listed = invoke(&main, "saved_tandas", json!({})).unwrap();
    assert_eq!(listed[0]["name"], "Pugliese 44");
    assert_eq!(listed[0]["tracks"].as_array().unwrap().len(), 1);
    // Its time from the library's tags.
    assert_eq!(listed[0]["time"]["unknown"], 0);
    assert!(listed[0]["time"]["ms"].as_u64().unwrap() > 0);

    // Dropped on the first tanda: a new tanda after it, linked too.
    let id = listed[0]["id"].clone();
    let target = json!({ "kind": "tanda", "index": 0 });
    let view = invoke(
        &main,
        "milonga_insert_saved",
        json!({ "id": id, "target": target }),
    )
    .unwrap();
    assert_eq!(view["tandas"][1]["name"], "Pugliese 44");
    assert_eq!(view["tandas"][1]["libraryLink"], link);

    // Removed from the library: neither is linked any more.
    invoke(&main, "saved_tanda_remove", json!({ "id": id })).unwrap();
    let view = invoke(&main, "milonga_view", json!({})).unwrap();
    let tandas = view["tandas"].as_array().unwrap();
    assert!(
        tandas
            .iter()
            .all(|t| t.get("libraryLink").is_none_or(Value::is_null))
    );
    assert_eq!(invoke(&main, "saved_tandas", json!({})).unwrap(), json!([]));
    // One not there any more: refused with a reason.
    let refused = invoke(
        &main,
        "milonga_insert_saved",
        json!({ "id": id, "target": target }),
    );
    assert!(
        refused
            .unwrap_err()
            .as_str()
            .unwrap()
            .contains("isn't in the library")
    );
}

#[test]
fn the_library_pops_out_into_its_own_window_and_drags_a_saved_tanda_back() {
    let app = TestApp::start();
    let main = app.main();
    let popped = events(&main, "library-window");
    invoke(&main, "library_window_open", json!({})).unwrap();
    assert_eq!(next(&popped), json!(true));
    assert_eq!(
        invoke(&main, "library_window_is_open", json!({})),
        Ok(json!(true))
    );
    let library = app.app.get_webview_window("library").unwrap();
    // Both windows hear of the library.
    let (here, there) = (events(&main, "library"), events(&library, "library"));
    let files = events(&library, "milonga-files");
    let track = app.track("tagged.flac");
    let view = drop_tracks(&main, &[&track]);
    assert_eq!(
        (next(&here), next(&there)),
        (
            json!({ "added": 1, "background": false }),
            json!({ "added": 1, "background": false })
        )
    );
    // And of the milonga's files, which it marks.
    assert_eq!(next(&files), json!([track]));
    assert_eq!(
        invoke(&library, "library_milonga_files", json!({})),
        Ok(json!([track]))
    );

    // "Show in Library" from the milonga: told to the library's own window
    // only (not the main window, nor any other); a file it hasn't, nowhere.
    let (revealed, leaked) = (
        events(&library, "library-reveal"),
        events(&main, "library-reveal"),
    );
    assert_eq!(
        invoke(&main, "library_has", json!({ "path": track })),
        Ok(json!(true))
    );
    assert_eq!(
        invoke(&main, "library_reveal", json!({ "path": track })),
        Ok(json!("inItsWindow"))
    );
    assert_eq!(next(&revealed), json!(track));
    assert_eq!(
        invoke(
            &main,
            "library_reveal",
            json!({ "path": "/nowhere/else.mp3" })
        ),
        Ok(json!("notInLibrary"))
    );
    assert!(leaked.try_recv().is_err());

    // The filter set in one window: the other hears it, and asks for it.
    let filtered = events(&library, "library-filter");
    let filter =
        json!({ "orchestra": ["Osvaldo Pugliese"], "singer": [], "genre": [], "years": "" });
    invoke(&main, "library_filter_set", json!({ "filter": filter })).unwrap();
    assert_eq!(next(&filtered), filter);
    assert_eq!(invoke(&library, "library_filter", json!({})), Ok(filter));

    // A tanda saved, then dragged from the library's window: its file,
    // dropped on the milonga, goes in as the saved tanda.
    let saving = json!({
        "tanda": view["tandas"][0]["id"], "name": "Pugliese 44",
        "orchestra": null, "genre": null, "replace": false, "asNew": false,
    });
    invoke(&main, "tanda_to_library", saving).unwrap();
    let id = invoke(&library, "saved_tandas", json!({})).unwrap()[0]["id"].clone();
    let file = invoke(&library, "saved_tanda_drag_file", json!({ "id": id })).unwrap();
    let dropped = invoke(
        &main,
        "milonga_drop",
        json!({ "paths": [file], "target": { "kind": "newTanda" } }),
    )
    .unwrap();
    assert_eq!(dropped["added"], 1);
    let tandas = dropped["view"]["tandas"].as_array().unwrap();
    assert_eq!(tandas.len(), 2);
    assert_eq!(tandas[1]["libraryLink"]["name"], "Pugliese 44");

    // Closed from its own "Back" button: allowed to it. (Tauri's test
    // runtime neither closes a window nor reports it destroyed, which is
    // how the main window hears of it.)
    invoke(&library, "library_window_close", json!({})).unwrap();
}

#[test]
fn a_library_track_is_sent_into_the_milonga_where_the_main_window_has_selected() {
    let app = TestApp::start();
    let main = app.main();
    let (first, second) = (app.track("tagged.mp3"), app.track("tagged.flac"));
    let view = drop_tracks(&main, &[&first]);
    invoke(&main, "library_window_open", json!({})).unwrap();
    let library = app.app.get_webview_window("library").unwrap();
    let changed = events(&main, "milonga-changed");

    // Nothing selected: the tandas to choose from, nothing changed.
    let asked = invoke(&library, "library_send", json!({ "paths": [&second] })).unwrap();
    assert_eq!(asked["kind"], "choose");
    assert_eq!(asked["tandas"][0]["label"], "Tanda 1");

    // The main window's track selected: right after it, the main window told.
    let track = &view["tandas"][0]["tracks"][0]["id"];
    invoke(&main, "milonga_select", json!({ "id": track, "seq": 1 })).unwrap();
    let sent = invoke(&library, "library_send", json!({ "paths": [&second] })).unwrap();
    assert_eq!(sent["kind"], "added");
    assert_eq!(sent["result"]["added"], 1);
    let tracks = &sent["result"]["view"]["tandas"][0]["tracks"];
    assert_eq!(tracks[1]["track"]["path"], json!(second));
    assert_eq!(next(&changed), Value::Null);

    // Chosen from the list: a new tanda.
    let chosen = invoke(
        &library,
        "library_send",
        json!({ "paths": [&first], "target": { "kind": "newTanda" } }),
    )
    .unwrap();
    assert_eq!(
        chosen["result"]["view"]["tandas"].as_array().unwrap().len(),
        2
    );
    // Only the main window tells Rust its selection.
    assert!(invoke(&library, "milonga_select", json!({ "id": null, "seq": 2 })).is_err());
}

#[test]
fn an_equalizer_is_set_from_its_window_heard_by_the_main_window_and_its_levels_kept() {
    let app = TestApp::start();
    let main = app.main();
    invoke(&main, "equalizer_window_open", json!({ "role": "preview" })).unwrap();
    let window = app.app.get_webview_window("equalizer-preview").unwrap();
    let heard = events(&main, "equalizer");
    let flat = [0.0; 10];
    let mut levels = json!({ "preamp": -4.0, "bands": flat });
    levels["bands"][0] = json!(20.0);
    let set = invoke(
        &window,
        "equalizer_set",
        json!({ "role": "preview", "eq": { "on": true, "levels": levels } }),
    )
    .unwrap();
    // Kept within range; the main window's EQ button hears of it.
    assert_eq!(set["levels"]["bands"][0], 15.0);
    assert_eq!(next(&heard), json!({ "role": "preview", "state": set }));
    assert_eq!(
        invoke(&window, "equalizer_view", json!({ "role": "preview" })),
        Ok(set)
    );
    // Its levels are kept for the next start (not that it's on).
    let file = std::fs::read_to_string(app.dir.path().join("config/settings.json")).unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["equalizers"]["preview"]["preamp"], -4.0);
    // The equalizer window may not save a milonga.
    assert!(invoke(&window, "milonga_save", json!({ "path": null })).is_err());
}

#[test]
fn the_previews_equalizer_is_used_on_main_but_for_whether_its_on() {
    let app = TestApp::start();
    let main = app.main();
    invoke(&main, "equalizer_window_open", json!({ "role": "preview" })).unwrap();
    let window = app.app.get_webview_window("equalizer-preview").unwrap();
    let flat = [0.0; 10];
    let levels = json!({ "preamp": -3.0, "bands": flat, "balance": -40.0, "mono": true });
    invoke(
        &window,
        "equalizer_set",
        json!({ "role": "preview", "eq": { "on": true, "levels": levels } }),
    )
    .unwrap();
    let heard = events(&main, "equalizer");
    let used = invoke(&window, "equalizer_use_on_main", json!({})).unwrap();
    // The main's stays off (it starts off), with the preview's settings.
    assert_eq!(used, json!({ "on": false, "levels": levels }));
    assert_eq!(next(&heard), json!({ "role": "main", "state": used }));
    let file = std::fs::read_to_string(app.dir.path().join("config/settings.json")).unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["equalizers"]["main"], levels);
}

#[test]
fn the_equalizer_presets_are_listed_from_their_folder_or_the_one_chosen() {
    let app = TestApp::start();
    let main = app.main();
    invoke(&main, "equalizer_window_open", json!({ "role": "main" })).unwrap();
    let window = app.app.get_webview_window("equalizer-main").unwrap();
    // The folder is made at the first look.
    assert_eq!(
        invoke(&window, "equalizer_presets", json!({})),
        Ok(json!([]))
    );
    let folder = app.dir.path().join("presets");
    std::fs::write(
        folder.join("Warm.sde"),
        "[Equalizer]\r\nBands=10\r\nLeftPreamp=-2\r\nRightreamp=-2\r\nLeft1=4\r\nRight1=4\r\n",
    )
    .unwrap();
    std::fs::write(folder.join("Broken.sde"), "nothing").unwrap();
    let presets = invoke(&window, "equalizer_presets", json!({})).unwrap();
    assert_eq!(presets.as_array().map(Vec::len), Some(1));
    assert_eq!(presets[0]["name"], "Warm");
    assert_eq!(presets[0]["levels"]["preamp"], -2.0);
    assert_eq!(presets[0]["levels"]["bands"][0], 4.0);

    // A folder chosen in Settings: listed from there instead.
    let chosen = app.dir.path().join("chosen");
    std::fs::create_dir(&chosen).unwrap();
    std::fs::copy(folder.join("Warm.sde"), chosen.join("Bright.sde")).unwrap();
    let mut preferences = invoke(&main, "preferences", json!({})).unwrap();
    preferences["presetFolder"] = json!(chosen);
    invoke(
        &main,
        "preferences_set",
        json!({ "preferences": preferences }),
    )
    .unwrap();
    let presets = invoke(&window, "equalizer_presets", json!({})).unwrap();
    assert_eq!(presets[0]["name"], "Bright");
}

#[test]
fn a_preference_is_saved_for_the_next_start() {
    let app = TestApp::start();
    let main = app.main();
    let mut preferences = invoke(&main, "preferences", json!({})).unwrap();
    preferences["defaultFadeMs"] = json!(4500);
    let saved = invoke(
        &main,
        "preferences_set",
        json!({ "preferences": preferences }),
    )
    .unwrap();
    assert_eq!(saved["defaultFadeMs"], 4500);
    let file = std::fs::read_to_string(app.dir.path().join("config/settings.json")).unwrap();
    let file: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["preferences"]["defaultFadeMs"], 4500);
}

#[test]
fn unsaved_changes_left_by_a_crash_are_offered_at_the_next_start() {
    let app = TestApp::start();
    let main = app.main();
    invoke(
        &main,
        "milonga_edit",
        json!({ "edit": { "kind": "setFadeMs", "ms": 6000 } }),
    )
    .unwrap();
    // The copy is written a moment after the change: now, for the test.
    app.state().recovery().flush();

    // The next start, after a crash: it finds the copy the first run left.
    // (A crash ends the process, which lets go of the recovery folder's
    // lock; here the first app lives on, so the copy goes to a new folder.)
    let next = tempfile::tempdir().unwrap();
    let recovery = next.path().join("data/recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    for entry in std::fs::read_dir(app.dir.path().join("data/recovery")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() != "lock" {
            std::fs::copy(entry.path(), recovery.join(entry.file_name())).unwrap();
        }
    }
    let again = TestApp::start_in(next);
    let main = again.main();
    let offer = invoke(&main, "recovery_offer", json!({})).unwrap();
    assert_eq!(offer["name"], "Untitled milonga");
    let restored = invoke(&main, "recovery_restore", json!({ "stop": false })).unwrap();
    assert_eq!(restored["kind"], "done");
    assert_eq!(restored["view"]["fadeMs"], 6000);
    assert_eq!(restored["view"]["dirty"], true);
    assert_eq!(
        invoke(&main, "recovery_offer", json!({})).unwrap(),
        Value::Null
    );
}

#[test]
fn the_display_window_may_not_save_a_milonga() {
    let app = TestApp::start();
    let display = app.display();
    let path = app.dir.path().join("Saturday.milonga");
    let refused = invoke(&display, "milonga_save", json!({ "path": path })).unwrap_err();
    // Refused for this window (not, say, for coming from elsewhere).
    let message = refused.to_string();
    assert!(
        message.contains("not allowed") && message.contains(r#"window \"display\""#),
        "{message}"
    );
    assert!(!path.exists());
    // What it may call works.
    assert!(invoke(&display, "display_view", json!({})).is_ok());
}

#[test]
fn a_tracks_waveform_is_measured_and_the_page_told() {
    let app = TestApp::start();
    let main = app.main();
    let ready = events(&main, "waveform");
    let track = app.track("tagged.flac");
    drop_tracks(&main, &[&track]);
    let path = track.to_string_lossy();
    // Measured ahead once dropped: ready, or told when it is.
    let mut found = invoke(&main, "waveform", json!({ "path": path })).unwrap();
    if found["kind"] == "pending" {
        let told = next(&ready);
        assert_eq!(told["path"], json!(path));
        found = told["lookup"].clone();
    }
    assert_eq!(found["kind"], "ready");
    assert_eq!(
        found["waveform"]["peaks"].as_array().map(Vec::len),
        Some(1000)
    );
    // Only the milonga's and the library's files.
    assert!(invoke(&main, "waveform", json!({ "path": "/etc/hosts" })).is_err());
}
