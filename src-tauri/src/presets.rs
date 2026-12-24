//! Equalizer presets (milestone 13): MediaMonkey's `.sde` files, kept in a
//! folder the app sets up (`Documents/DJ Milongón/Equalizer`) or one the DJ
//! chose in Settings ([`folder`]), listed by file name, saved through the
//! system's Save dialog. The only code that reads or writes them.
//!
//! A `.sde` file is an `.ini` file with one section, `[Equalizer]`:
//! `Bands=10`, `LeftPreamp`, `RightPreamp`, then `Left1`…`Left10` and
//! `Right1`…`Right10`, in dB from −20 to +20, its lines in any order
//! (MediaMonkey's wiki, "Equalizer Preset File Format"). MediaMonkey itself
//! writes the right pre-amp as `Rightreamp` (sic): both are read, and both
//! written, so its files and ours open in either app. Its left and right
//! are always the same (its dialog sets one value); if not, the average is
//! taken. A preset holds the pre-amp and the bands, not the balance or
//! mono (the format has neither): choosing one leaves those as they are.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::files;
use crate::playback::eq::{BAND_COUNT, EqLevels};

/// A preset file's extension.
pub const EXTENSION: &str = "sde";

/// The presets' usual folder, in the DJ's Documents folder.
pub const FOLDER: [&str; 2] = ["DJ Milongón", "Equalizer"];

/// Where the presets are: the folder the DJ chose, or else the usual one.
pub fn folder(chosen: Option<&str>, usual: &Path) -> PathBuf {
    chosen.map_or_else(|| usual.to_owned(), PathBuf::from)
}

/// The presets where they are ([`folder`]), as [`list`]: the usual folder
/// is made if it isn't there, a chosen one never (one that isn't there,
/// say on a drive unplugged, is an error).
pub fn list_from(
    chosen: Option<&str>,
    usual: &Path,
) -> std::io::Result<(Vec<Preset>, Vec<String>)> {
    if chosen.is_none() {
        std::fs::create_dir_all(usual)?;
    }
    list(&folder(chosen, usual))
}

/// A preset: its name (the file's, without `.sde`) and its levels (within
/// the equalizer's range; centered and not mono).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Preset {
    pub name: String,
    pub levels: EqLevels,
}

/// A preset just saved: its name, and the presets afterwards.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PresetSaved {
    pub name: String,
    pub presets: Vec<Preset>,
}

/// Why a file isn't a preset.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PresetError {
    #[error("it isn't an equalizer preset (no [Equalizer] section with levels)")]
    NotAPreset,
    #[error("it's an equalizer preset with {0} bands, not 10")]
    OtherBands(String),
}

/// A `.sde` file's levels, from its text.
pub fn read(text: &str) -> Result<EqLevels, PresetError> {
    // Each key's left and right values (the pre-amp is index 0).
    let mut left = [None; BAND_COUNT + 1];
    let mut right = [None; BAND_COUNT + 1];
    let mut in_section = false;
    let mut found = false;
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[equalizer]");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !in_section {
            continue;
        }
        // Another equalizer's: its Left1… are other frequencies.
        if key.trim().eq_ignore_ascii_case("bands") && value.trim().parse() != Ok(BAND_COUNT) {
            return Err(PresetError::OtherBands(value.trim().to_owned()));
        }
        let Some((side, index)) = slot(key.trim()) else {
            continue;
        };
        // A comma as the decimal point too (as some systems write it).
        let Ok(db) = value.trim().replace(',', ".").parse::<f32>() else {
            continue;
        };
        let sides = match side {
            Side::Left => &mut left,
            Side::Right => &mut right,
        };
        sides[index] = Some(db);
        found = true;
    }
    if !found {
        return Err(PresetError::NotAPreset);
    }
    let level = |i: usize| match (left[i], right[i]) {
        (Some(l), Some(r)) => (l + r) / 2.0,
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => 0.0,
    };
    Ok(EqLevels {
        preamp: level(0),
        bands: std::array::from_fn(|band| level(band + 1)),
        ..EqLevels::FLAT
    }
    .clamped())
}

enum Side {
    Left,
    Right,
}

/// Which value a key holds: its side, and 0 for the pre-amp or the band's
/// number (1 to 10). Not case-sensitive, as `.ini` keys aren't.
fn slot(key: &str) -> Option<(Side, usize)> {
    let key = key.to_ascii_lowercase();
    let (side, rest) = if let Some(rest) = key.strip_prefix("left") {
        (Side::Left, rest)
    } else {
        (Side::Right, key.strip_prefix("right")?)
    };
    // "Rightreamp": MediaMonkey's own spelling.
    if rest == "preamp" || rest == "reamp" {
        return Some((side, 0));
    }
    match rest.parse::<usize>() {
        Ok(band @ 1..=BAND_COUNT) => Some((side, band)),
        _ => None,
    }
}

/// A `.sde` file's text for `levels` (the pre-amp and bands), as
/// MediaMonkey writes one (Windows line ends), and `RightPreamp` as its
/// wiki spells it.
pub fn write(levels: &EqLevels) -> String {
    let levels = levels.clamped();
    let mut text = String::from("[Equalizer]\r\nBands=10\r\n");
    let preamp = number(levels.preamp);
    for key in ["LeftPreamp", "RightPreamp", "Rightreamp"] {
        text += &format!("{key}={preamp}\r\n");
    }
    for (i, db) in levels.bands.iter().enumerate() {
        let db = number(*db);
        text += &format!("Left{0}={db}\r\nRight{0}={db}\r\n", i + 1);
    }
    text
}

/// A level as MediaMonkey writes it: "0", "4", "-1.5".
fn number(db: f32) -> String {
    let tenths = (db * 10.0).round();
    if tenths == 0.0 {
        "0".into()
    } else if tenths % 10.0 == 0.0 {
        format!("{:.0}", tenths / 10.0)
    } else {
        format!("{:.1}", tenths / 10.0)
    }
}

/// Every preset in `folder`, by name (not minding case; of two named alike
/// but for the extension's case, the first). A file that can't be read or
/// isn't a preset is left out, and why returned (without its name: for the
/// problem log).
pub fn list(folder: &Path) -> std::io::Result<(Vec<Preset>, Vec<String>)> {
    let mut presets = Vec::new();
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(err) => {
                problems.push(err.to_string());
                continue;
            }
        };
        let is_preset = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_preset || !path.is_file() || name.starts_with('.') {
            continue;
        }
        // Only the keys and numbers matter (plain ASCII): any other bytes
        // can be anything.
        let text = match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(err) => {
                problems.push(err.to_string());
                continue;
            }
        };
        match read(&text) {
            Ok(levels) => presets.push(Preset {
                name: name.to_owned(),
                levels,
            }),
            Err(err) => problems.push(err.to_string()),
        }
    }
    presets.sort_by_cached_key(|p| (p.name.to_lowercase(), p.name.clone()));
    // A case-sensitive disk can hold `Rock.sde` and `Rock.SDE`.
    presets.dedup_by(|a, b| a.name == b.name);
    Ok((presets, problems))
}

/// `path` as a preset's file: with `.sde` if it has another extension or
/// none (the Save dialog may leave it off).
fn with_extension(path: &Path) -> PathBuf {
    let has = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    if has {
        path.to_path_buf()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(EXTENSION);
        PathBuf::from(name)
    }
}

/// Saves `levels` as a preset at `path`, with `.sde` added if it lacks it
/// (safely: a crash leaves any file there as it was); its name.
pub fn save(path: &Path, levels: &EqLevels) -> std::io::Result<String> {
    let path = with_extension(path);
    files::replace_file(&path, write(levels).as_bytes())?;
    Ok(path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MediaMonkey's "Rock", as it saved it: `Bands` in the middle,
    /// `Rightreamp`, Windows line ends.
    const ROCK: &str = "[Equalizer]\r\nLeftPreamp=0\r\nRightreamp=0\r\nLeft1=5.9\r\nRight1=5.9\r\nLeft2=4.8\r\nRight2=4.8\r\nLeft3=1.5\r\nRight3=1.5\r\nLeft4=-1.8\r\nRight4=-1.8\r\nLeft5=-4.6\r\nRight5=-4.6\r\nLeft6=-1.1\r\nRight6=-1.1\r\nLeft7=2.6\r\nRight7=2.6\r\nLeft8=5.5\r\nRight8=5.5\r\nLeft9=6.6\r\nRight9=6.6\r\nBands=10\r\nLeft10=7\r\nRight10=7\r\n";

    #[test]
    fn reads_mediamonkeys_own_files() {
        let rock = read(ROCK).unwrap();
        assert_eq!(rock.preamp, 0.0);
        assert_eq!(
            rock.bands,
            [5.9, 4.8, 1.5, -1.8, -4.6, -1.1, 2.6, 5.5, 6.6, 7.0]
        );
        assert_eq!((rock.balance, rock.mono), (0.0, false));
    }

    #[test]
    fn reads_the_wikis_spelling_any_order_and_case_and_holds_levels_to_the_range() {
        let text = "; a comment\n[equalizer]\nright3 = 2,5\nRightPreamp=-18\nLEFTPREAMP=-18\nLeft3=2.5\nLeft1=20\nLeft11=9\nBands=10\nnonsense\n";
        let read = read(text).unwrap();
        assert_eq!(read.preamp, -15.0);
        assert_eq!(&read.bands[..3], [15.0, 0.0, 2.5]);
        assert_eq!(read.bands[9], 0.0);
    }

    #[test]
    fn a_left_and_right_that_differ_are_averaged() {
        let read = read("[Equalizer]\nLeft2=4\nRight2=2\nRightPreamp=-3\n").unwrap();
        assert_eq!(read.bands[1], 3.0);
        assert_eq!(read.preamp, -3.0);
    }

    #[test]
    fn a_file_without_levels_in_an_equalizer_section_isnt_a_preset() {
        assert_eq!(read(""), Err(PresetError::NotAPreset));
        assert_eq!(read("[Other]\nLeft1=3\n"), Err(PresetError::NotAPreset));
        assert_eq!(
            read("[Equalizer]\nBands=10\n"),
            Err(PresetError::NotAPreset)
        );
    }

    #[test]
    fn writes_as_mediamonkey_does_and_reads_back_the_same() {
        let mut levels = EqLevels {
            preamp: -2.5,
            balance: 30.0,
            mono: true,
            ..EqLevels::FLAT
        };
        levels.bands[0] = 4.0;
        levels.bands[9] = -0.04;
        let text = write(&levels);
        assert!(text.starts_with("[Equalizer]\r\nBands=10\r\nLeftPreamp=-2.5\r\nRightPreamp=-2.5\r\nRightreamp=-2.5\r\nLeft1=4\r\nRight1=4\r\n"), "{text}");
        assert!(text.ends_with("Left10=0\r\nRight10=0\r\n"), "{text}");
        // The balance and mono aren't a preset's.
        assert_eq!(
            read(&text).unwrap(),
            EqLevels {
                balance: 0.0,
                mono: false,
                bands: [4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                ..levels
            }
        );
    }

    #[test]
    fn a_chosen_folder_is_used_as_it_is_never_made() {
        let dir = tempfile::tempdir().unwrap();
        let usual = dir.path().join("usual");
        let chosen = dir.path().join("gone");
        assert_eq!(folder(chosen.to_str(), &usual), chosen);
        assert_eq!(folder(None, &usual), usual);
        assert!(list_from(chosen.to_str(), &usual).is_err());
        assert!(!chosen.exists() && !usual.exists());
        // The usual folder is made at the first look: empty.
        assert_eq!(list_from(None, &usual).unwrap(), (vec![], vec![]));
        assert!(usual.is_dir());
    }

    #[test]
    fn another_equalizers_bands_arent_ours() {
        let fifteen = ROCK.replace("Bands=10", "Bands=15");
        assert_eq!(read(&fifteen), Err(PresetError::OtherBands("15".into())));
        // Without `Bands`: ours.
        assert!(read(&ROCK.replace("Bands=10\r\n", "")).is_ok());
    }

    #[test]
    fn a_saved_presets_name_ends_in_its_extension_once() {
        let named = |name: &str| with_extension(Path::new(name));
        assert_eq!(named("/p/Rock"), Path::new("/p/Rock.sde"));
        assert_eq!(named("/p/Rock.SDE"), Path::new("/p/Rock.SDE"));
        assert_eq!(named("/p/Rock.txt"), Path::new("/p/Rock.txt.sde"));
    }

    #[test]
    fn lists_the_folders_presets_by_name_leaving_out_what_isnt_one() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("DJ Milongón").join("Equalizer");
        // Not there: no presets, the reason.
        assert!(list(&folder).is_err());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("rock.sde"), ROCK).unwrap();
        std::fs::write(folder.join("Warm hall.SDE"), write(&EqLevels::FLAT)).unwrap();
        std::fs::write(folder.join("Broken.sde"), "not a preset").unwrap();
        std::fs::write(folder.join("notes.txt"), ROCK).unwrap();
        std::fs::write(folder.join(".hidden.sde"), ROCK).unwrap();
        std::fs::create_dir(folder.join("Folder.sde")).unwrap();
        // Not UTF-8 (Latin-1), as an old file may be.
        let mut latin = b"[Equalizer]\nLeft1=3\n; caf\xe9\n".to_vec();
        latin.extend_from_slice(b"Right1=3\n");
        std::fs::write(folder.join("Café.sde"), latin).unwrap();

        let (presets, problems) = list(&folder).unwrap();
        let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Café", "rock", "Warm hall"]);
        assert_eq!(presets[0].levels.bands[0], 3.0);
        assert_eq!(presets[1].levels.bands[9], 7.0);
        assert_eq!(problems, [PresetError::NotAPreset.to_string()]);
    }

    #[test]
    fn a_preset_is_saved_with_its_extension_and_listed() {
        let dir = tempfile::tempdir().unwrap();
        let mut levels = EqLevels::FLAT;
        levels.bands[4] = -6.0;
        let path = with_extension(&dir.path().join("Small room"));
        assert_eq!(path, dir.path().join("Small room.sde"));
        assert_eq!(with_extension(&path), path);
        assert_eq!(
            with_extension(&dir.path().join("a.Sde")),
            dir.path().join("a.Sde")
        );
        assert_eq!(save(&path, &levels).unwrap(), "Small room");
        assert_eq!(save(&dir.path().join("Hall"), &levels).unwrap(), "Hall");
        std::fs::remove_file(dir.path().join("Hall.sde")).unwrap();
        let (presets, _) = list(dir.path()).unwrap();
        assert_eq!(
            presets,
            [Preset {
                name: "Small room".into(),
                levels
            }]
        );
    }
}
