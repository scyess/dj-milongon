//! Reading and writing `.milonga` files. This is the only module that touches
//! the file format.
//!
//! A milonga file is pretty-printed JSON:
//!
//! ```json
//! {
//!   "schemaVersion": 1,
//!   "tandas": [
//!     { "tracks": [{ "path": "/Music/Pugliese/Recuerdo.flac" }] },
//!     { "tracks": [...], "overrides": { "singer": "" } }
//!   ],
//!   "cortinas": [{ "path": "/Music/Cortinas/Fly me to the moon.mp3" }]
//! }
//! ```
//!
//! Changing the format means bumping [`SCHEMA_VERSION`] and keeping older
//! versions loadable (convert them in [`from_json`]).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::model::Milonga;

pub const SCHEMA_VERSION: u32 = 1;

/// The file extension, without the dot.
pub const EXTENSION: &str = "milonga";

#[derive(Debug, Error)]
pub enum FileError {
    #[error("could not read or write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("not a valid milonga file: {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "this milonga was saved by a newer version of DJ Milongón (file format {found}, \
         this version reads up to {SCHEMA_VERSION})"
    )]
    NewerSchema { found: u32 },
    #[error("the milonga file is damaged: {0}")]
    Invalid(String),
}

/// Just enough of the file to see which version it is.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    schema_version: u32,
}

/// The file's top level: the version, then the milonga's own fields.
/// `#[serde(flatten)]` puts the milonga's fields next to `schemaVersion`
/// instead of nesting them in an object.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileV1<M> {
    schema_version: u32,
    #[serde(flatten)]
    milonga: M,
}

/// Serializes a milonga to the file format, pretty-printed with a trailing newline.
pub fn to_json(milonga: &Milonga) -> Result<String, FileError> {
    let file = FileV1 {
        schema_version: SCHEMA_VERSION,
        milonga,
    };
    let mut json = serde_json::to_string_pretty(&file)?;
    json.push('\n');
    Ok(json)
}

/// Parses the file format, checking the version and the milonga's invariants.
pub fn from_json(json: &str) -> Result<Milonga, FileError> {
    let header: Header = serde_json::from_str(json)?;
    let milonga = match header.schema_version {
        1 => serde_json::from_str::<FileV1<Milonga>>(json)?.milonga,
        found if found > SCHEMA_VERSION => return Err(FileError::NewerSchema { found }),
        found => return Err(FileError::Invalid(format!("unknown file format {found}"))),
    };
    milonga.check().map_err(FileError::Invalid)?;
    Ok(milonga)
}

pub fn load(path: &Path) -> Result<Milonga, FileError> {
    let json = fs::read_to_string(path).map_err(|source| FileError::Io {
        path: path.to_owned(),
        source,
    })?;
    from_json(&json)
}

/// Saves the milonga to `path`, safely: the JSON goes to a temporary file next
/// to it, which then replaces the old file in one step (a rename). If the app
/// crashes or the disk fills up mid-save, the previous version stays intact.
pub fn save(path: &Path, milonga: &Milonga) -> Result<(), FileError> {
    let json = to_json(milonga)?;
    let temp = temp_path(path);
    let io_error = |source| FileError::Io {
        path: path.to_owned(),
        source,
    };

    let write = || -> io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(json.as_bytes())?;
        // Make sure the bytes are on disk before the rename makes them "the file".
        file.sync_all()?;
        fs::rename(&temp, path)
    };
    write().map_err(|err| {
        // Best effort: don't leave a stray temp file behind.
        let _ = fs::remove_file(&temp);
        io_error(err)
    })
}

/// `Saturday.milonga` → `.Saturday.milonga.tmp` in the same folder (a rename
/// is only atomic within one file system).
fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.tmp"))
}

/// Adds the `.milonga` extension if the DJ typed a name without it.
pub fn with_extension(path: &Path) -> PathBuf {
    let has_extension = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION));
    if has_extension {
        path.to_owned()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(EXTENSION);
        PathBuf::from(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{CortinaRef, Tanda, TandaOverrides, TrackOverrides, TrackRef};

    fn sample() -> Milonga {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![
            TrackRef::new("/Music/Pugliese/Recuerdo.flac"),
            TrackRef {
                path: "/Music/Pugliese/La yumba.flac".into(),
                overrides: TrackOverrides {
                    year: Some(1946),
                    ..TrackOverrides::default()
                },
            },
        ]));
        milonga.push_tanda(Tanda {
            tracks: vec![TrackRef::new("/Music/Di Sarli/Bahía Blanca.mp3")],
            overrides: TandaOverrides {
                singer: Some(String::new()),
                ..TandaOverrides::default()
            },
        });
        milonga.set_cortina(
            0,
            Some(CortinaRef {
                path: "/Music/Cortinas/One.mp3".into(),
            }),
        );
        milonga
    }

    #[test]
    fn round_trips_through_json() {
        let milonga = sample();
        let json = to_json(&milonga).unwrap();
        assert_eq!(from_json(&json).unwrap(), milonga);
    }

    #[test]
    fn writes_readable_json_with_the_schema_version_first() {
        let json = to_json(&sample()).unwrap();
        assert!(json.starts_with("{\n  \"schemaVersion\": 1,\n"), "{json}");
        assert!(json.ends_with("}\n"));
        // Empty overrides are left out to keep the file readable.
        assert!(!json.contains("\"overrides\": {}"), "{json}");
        assert!(
            json.contains("\"singer\": \"\""),
            "an explicit blank is kept"
        );
    }

    #[test]
    fn an_empty_milonga_round_trips() {
        let json = to_json(&Milonga::default()).unwrap();
        assert_eq!(from_json(&json).unwrap(), Milonga::default());
    }

    #[test]
    fn files_from_a_newer_version_are_refused() {
        let err = from_json(r#"{ "schemaVersion": 2, "tandas": [], "cortinas": [] }"#).unwrap_err();
        assert!(matches!(err, FileError::NewerSchema { found: 2 }), "{err}");
    }

    #[test]
    fn a_wrong_number_of_cortina_slots_is_refused() {
        let json = r#"{ "schemaVersion": 1, "tandas": [{ "tracks": [] }], "cortinas": [null] }"#;
        assert!(matches!(from_json(json), Err(FileError::Invalid(_))));
    }

    #[test]
    fn non_milonga_json_is_refused() {
        assert!(matches!(from_json("{}"), Err(FileError::Json(_))));
        assert!(matches!(from_json("not json"), Err(FileError::Json(_))));
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");

        save(&path, &sample()).unwrap();
        save(&path, &sample()).unwrap(); // overwriting works too

        assert_eq!(load(&path).unwrap(), sample());
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Saturday.milonga"]);
    }

    #[test]
    fn a_failed_save_keeps_the_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Saturday.milonga");
        save(&path, &Milonga::default()).unwrap();

        // A folder where the temp file would go makes the write fail.
        fs::create_dir(dir.path().join(".Saturday.milonga.tmp")).unwrap();
        assert!(save(&path, &sample()).is_err());

        assert_eq!(load(&path).unwrap(), Milonga::default());
    }

    #[test]
    fn loading_a_missing_file_names_it() {
        let err = load(Path::new("/nowhere/Saturday.milonga")).unwrap_err();
        assert!(
            err.to_string().contains("/nowhere/Saturday.milonga"),
            "{err}"
        );
    }

    #[test]
    fn with_extension_adds_it_only_when_missing() {
        assert_eq!(
            with_extension(Path::new("/m/Saturday")),
            Path::new("/m/Saturday.milonga")
        );
        assert_eq!(
            with_extension(Path::new("/m/Saturday.milonga")),
            Path::new("/m/Saturday.milonga")
        );
        assert_eq!(
            with_extension(Path::new("/m/Saturday.MILONGA")),
            Path::new("/m/Saturday.MILONGA")
        );
        assert_eq!(
            with_extension(Path::new("/m/Sat. 12.3")),
            Path::new("/m/Sat. 12.3.milonga")
        );
    }
}
