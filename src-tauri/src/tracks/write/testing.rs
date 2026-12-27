//! Helpers the write module's tests share.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::fields::{Field, FieldWrite};

pub const FORMATS: [&str; 5] = [
    "tagged.mp3",
    "tagged.flac",
    "tagged.m4a",
    "tagged.ogg",
    "tagged.aac",
];
/// A temp copy of a fixture: writing to the real fixtures would break other tests.
pub fn copy_of(name: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
        &path,
    )
    .unwrap();
    (dir, path)
}
pub fn set(field: Field, value: &str) -> FieldWrite {
    FieldWrite {
        field,
        value: Some(value.to_owned()),
    }
}
pub fn remove(field: Field) -> FieldWrite {
    FieldWrite { field, value: None }
}
/// The file names in `path`'s folder, sorted.
pub fn folder_of(path: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}
