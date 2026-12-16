//! The milongas opened most recently (the File menu's Open Recent), kept in
//! the app's settings: the rules, with no menus or files touched.

use std::path::Path;

/// How many the menu lists (the owner's number, 2026-12-16).
pub const RECENT_MAX: usize = 5;

/// `list` after `path` was opened (or saved to): first, once, the list kept
/// to [`RECENT_MAX`], newest first.
pub fn opened(list: &[String], path: &str) -> Vec<String> {
    std::iter::once(path.to_owned())
        .chain(list.iter().filter(|p| p.as_str() != path).cloned())
        .take(RECENT_MAX)
        .collect()
}

/// One of Open Recent's items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentEntry {
    /// The file's name without `.milonga`; with its folder if another listed
    /// file has the same name ("Saturday — 2026").
    pub label: String,
    /// Its place in the stored list (the menu item's id: a click finds its
    /// file there, whatever happened to the others since).
    pub place: usize,
}

/// Open Recent's items, newest first: the files still there (`exists`).
pub fn menu_entries(list: &[String], exists: impl Fn(&Path) -> bool) -> Vec<RecentEntry> {
    let there: Vec<(usize, &str)> = list
        .iter()
        .enumerate()
        .filter(|(_, path)| exists(Path::new(path)))
        .map(|(place, path)| (place, path.as_str()))
        .collect();
    let name = |path: &str| {
        Path::new(path)
            .file_stem()
            .map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned())
    };
    there
        .iter()
        .map(|&(place, path)| {
            let own = name(path);
            let shared = there.iter().filter(|(_, other)| name(other) == own).count() > 1;
            let folder = Path::new(path)
                .parent()
                .and_then(Path::file_name)
                .map(|f| f.to_string_lossy().into_owned());
            let label = match folder {
                Some(folder) if shared => format!("{own} — {folder}"),
                _ => own,
            };
            RecentEntry { label, place }
        })
        .collect()
}

/// The milonga a menu item's id names (`recent:<place>`), from the stored
/// list: no disk checked (a file gone since fails to open, and says so).
pub fn item_path<'a>(id: &str, prefix: &str, list: &'a [String]) -> Option<&'a str> {
    let place: usize = id.strip_prefix(prefix)?.parse().ok()?;
    list.get(place).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn the_newest_comes_first_once_and_five_at_most() {
        let list = paths(&["/m/a.milonga", "/m/b.milonga", "/m/c.milonga"]);
        assert_eq!(
            opened(&list, "/m/b.milonga"),
            paths(&["/m/b.milonga", "/m/a.milonga", "/m/c.milonga"])
        );
        let full = paths(&["/1", "/2", "/3", "/4", "/5"]);
        assert_eq!(opened(&full, "/6"), paths(&["/6", "/1", "/2", "/3", "/4"]));
        assert_eq!(opened(&[], "/x"), paths(&["/x"]));
    }

    #[test]
    fn the_menu_names_files_by_name_with_their_folder_when_two_shown_share_it() {
        let list = paths(&[
            "/m/2026/Saturday.milonga",
            "/m/Friday.milonga",
            "/m/old/Friday.milonga",
            "/m/2025/Saturday.milonga",
            "Bare.milonga",
        ]);
        // The other Friday is gone: this one needs no folder.
        let entries = menu_entries(&list, |p| !p.starts_with("/m/old"));
        let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Saturday — 2026", "Friday", "Saturday — 2025", "Bare"]
        );
        // Each by its place in the stored list.
        let places: Vec<usize> = entries.iter().map(|e| e.place).collect();
        assert_eq!(places, [0, 1, 3, 4]);
    }

    #[test]
    fn a_menu_item_names_its_file_by_its_place_in_the_stored_list() {
        let list = paths(&["/m/a.milonga", "/m/b.milonga"]);
        assert_eq!(
            item_path("recent:1", "recent:", &list),
            Some("/m/b.milonga")
        );
        assert_eq!(item_path("recent:5", "recent:", &list), None);
        assert_eq!(item_path("recent:x", "recent:", &list), None);
        assert_eq!(item_path("open", "recent:", &list), None);
    }
}
