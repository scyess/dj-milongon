//! The fonts installed on this computer, for the display's Font list: the
//! only code that asks the system for them (CoreText on macOS, DirectWrite
//! on Windows, fontconfig's `fc-list` on Linux). Only their family names: the
//! display's page draws a font by its name, as the system knows it, so no
//! font file is ever read, and the system's list includes fonts outside the
//! usual folders (a font manager's, downloaded ones).

use serde::Serialize;
use ts_rs::TS;

/// The installed font families, each list sorted by name: first those that
/// can write a tanda's titles (they have every letter of `LATIN_LETTERS`; on
/// Linux, those fontconfig says cover Spanish), then the others (other
/// alphabets, symbols), which the Font list shows last (the owner's,
/// 2026-12-25).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SystemFonts {
    pub latin: Vec<String>,
    pub other: Vec<String>,
}

/// The letters a font needs to be listed with the Latin ones: English's and
/// Spanish's (the titles: "Corazón", "Niño bien", "¿Dónde estás?").
pub const LATIN_LETTERS: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyzÁÉÍÓÚÜÑáéíóúüñ¿¡";

/// The installed families, sorted and split. `Err` (why) if the system
/// couldn't be asked: for the problem log (the bundled fonts still work).
pub fn installed() -> Result<SystemFonts, String> {
    platform::families().map(sorted)
}

/// Each family once (the first time it's named), sorted by name ignoring
/// case, split by whether it's Latin. Hidden families are left out: macOS's
/// own (".SF NS", named with a dot), and Windows' vertical ones ("@MS
/// Gothic"), which aren't for horizontal text.
fn sorted(families: Vec<(String, bool)>) -> SystemFonts {
    let mut seen = std::collections::HashSet::new();
    let mut fonts = SystemFonts::default();
    for (name, latin) in families {
        let name = name.trim().to_owned();
        if name.is_empty() || name.starts_with(['.', '@']) || !seen.insert(name.clone()) {
            continue;
        }
        if latin {
            fonts.latin.push(name);
        } else {
            fonts.other.push(name);
        }
    }
    for list in [&mut fonts.latin, &mut fonts.other] {
        list.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    }
    fonts
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString};
    use objc2_core_text::{
        CTFont, CTFontDescriptor, CTFontManagerCopyAvailableFontFamilyNames,
        kCTFontFamilyNameAttribute,
    };

    use super::LATIN_LETTERS;

    /// Every family CoreText knows, each with whether its regular face has
    /// every Latin letter.
    pub fn families() -> Result<Vec<(String, bool)>, String> {
        // SAFETY: no arguments; CoreText may be asked from any thread.
        let names = unsafe { CTFontManagerCopyAvailableFontFamilyNames() };
        // SAFETY: the function returns an array of CFStrings.
        let names = unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(names) };
        Ok(names
            .iter()
            .map(|name| (name.to_string(), latin(&name)))
            .collect())
    }

    /// Whether the family's regular face has every Latin letter. Found by
    /// its family name (a font's own name may differ): CoreText gives some
    /// other font for one it can't find, so a face of another family counts
    /// as not Latin (listed last, rather than wrongly first).
    fn latin(family: &CFString) -> bool {
        // SAFETY: CoreText's own constant, set before any code runs.
        let key = unsafe { kCTFontFamilyNameAttribute };
        let attributes = CFDictionary::<CFString, CFString>::from_slices(&[key], &[family]);
        // SAFETY: the dictionary maps a CoreText attribute to a value of its
        // type (the family name attribute takes a CFString).
        let descriptor = unsafe { CTFontDescriptor::with_attributes(attributes.as_ref()) };
        // SAFETY: a null matrix is allowed (the identity).
        let font = unsafe { CTFont::with_font_descriptor(&descriptor, 12.0, std::ptr::null()) };
        // SAFETY: CTFontCopyFamilyName and CTFontCopyCharacterSet ask only for
        // a valid CTFont, which `CFRetained` guarantees.
        if unsafe { font.family_name() }.to_string() != family.to_string() {
            return false;
        }
        // SAFETY: as above.
        let letters = unsafe { font.character_set() };
        LATIN_LETTERS
            .chars()
            .all(|letter| letters.is_long_character_member(u32::from(letter)))
    }
}

#[cfg(windows)]
mod platform {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteFontFamily,
    };
    use windows::core::w;

    use super::LATIN_LETTERS;

    /// Every family in the system's font collection (what WebView2 draws
    /// with: per-user fonts too), each by its English name (else its first)
    /// with whether its regular face has every Latin letter. A family that
    /// can't be read is left out.
    pub fn families() -> Result<Vec<(String, bool)>, String> {
        let reason = |err: windows::core::Error| format!("DirectWrite: {}", err.message());
        // SAFETY: COM calls on live interfaces (the `windows` crate's types
        // hold them); `&mut collection` is a valid out-pointer for the call.
        unsafe {
            let factory: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(reason)?;
            let mut collection = None;
            // Checking for fonts installed since the system's list was made,
            // so one installed meanwhile is listed (the DJ asked, by opening
            // a look editor: it's worth the moment).
            factory
                .GetSystemFontCollection(&mut collection, true)
                .map_err(reason)?;
            let collection = collection.ok_or("DirectWrite gave no font collection")?;
            Ok((0..collection.GetFontFamilyCount())
                .filter_map(|index| collection.GetFontFamily(index).ok())
                .filter_map(|family| family_of(&family))
                .collect())
        }
    }

    /// The family's English name (else its first) and whether its regular
    /// face has every Latin letter; `None` if it can't be read.
    fn family_of(family: &IDWriteFontFamily) -> Option<(String, bool)> {
        // SAFETY: COM calls on live interfaces (the `windows` crate's types
        // hold them); `&mut index`, `&mut english` and `&mut text` are valid
        // for the calls, `text` as long as the length DirectWrite gave, plus
        // its terminating zero.
        unsafe {
            let names = family.GetFamilyNames().ok()?;
            let mut index = 0;
            let mut english = Default::default();
            names
                .FindLocaleName(w!("en-us"), &mut index, &mut english)
                .ok()?;
            if !english.as_bool() {
                index = 0;
            }
            let length = names.GetStringLength(index).ok()? as usize;
            let mut text = vec![0u16; length + 1];
            names.GetString(index, &mut text).ok()?;
            let name = String::from_utf16_lossy(&text[..length]);
            let font = family
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .ok()?;
            let latin = LATIN_LETTERS.chars().all(|letter| {
                font.HasCharacter(u32::from(letter))
                    .is_ok_and(|has| has.as_bool())
            });
            Some((name, latin))
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use std::process::Command;

    /// Every family fontconfig knows (what WebKitGTK draws with), each with
    /// whether it covers Spanish (fontconfig's own language coverage).
    pub fn families() -> Result<Vec<(String, bool)>, String> {
        let all = list(&[])?;
        let latin: std::collections::HashSet<String> = list(&[":lang=es"])?.into_iter().collect();
        Ok(all
            .into_iter()
            .map(|name| {
                let is_latin = latin.contains(&name);
                (name, is_latin)
            })
            .collect())
    }

    /// The first family name of each font `fc-list` lists for `pattern`.
    fn list(pattern: &[&str]) -> Result<Vec<String>, String> {
        let output = Command::new("fc-list")
            .args(pattern)
            .args(["--format", "%{family[0]}\\n"])
            .output()
            .map_err(|err| format!("fc-list couldn't be run ({err})"))?;
        if !output.status.success() {
            return Err(format!("fc-list failed ({})", output.status));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(names: &[(&str, bool)]) -> Vec<(String, bool)> {
        names
            .iter()
            .map(|(name, latin)| ((*name).to_owned(), *latin))
            .collect()
    }

    #[test]
    fn families_are_sorted_ignoring_case_latin_first_each_once() {
        let fonts = sorted(named(&[
            ("Zapfino", true),
            ("arial", true),
            ("Al Bayan", false),
            ("Baskerville", true),
            ("Webdings", false),
            ("Arial Black", true),
            ("Baskerville", true),
            (" Didot ", true),
        ]));
        assert_eq!(
            fonts.latin,
            ["arial", "Arial Black", "Baskerville", "Didot", "Zapfino"]
        );
        assert_eq!(fonts.other, ["Al Bayan", "Webdings"]);
    }

    #[test]
    fn hidden_families_are_left_out() {
        let fonts = sorted(named(&[
            (".SF NS", true),
            ("@MS Gothic", false),
            ("", true),
            ("MS Gothic", false),
        ]));
        assert_eq!(fonts.latin, Vec::<String>::new());
        assert_eq!(fonts.other, ["MS Gothic"]);
    }

    #[test]
    fn the_system_lists_its_fonts() {
        // Every Mac and Windows PC has Latin fonts; a Linux machine without
        // fontconfig (a bare CI runner) may list none, or not answer.
        let listed = installed();
        if cfg!(any(target_os = "macos", windows)) {
            let fonts = listed.unwrap_or_else(|reason| panic!("{reason}"));
            assert!(!fonts.latin.is_empty(), "{fonts:?}");
            if cfg!(target_os = "macos") {
                // Fonts every Mac has, on either side.
                assert!(
                    fonts.latin.iter().any(|name| name == "Helvetica"),
                    "{fonts:?}"
                );
                assert!(
                    fonts.other.iter().any(|name| name == "Webdings"),
                    "{fonts:?}"
                );
            }
        }
    }
}
