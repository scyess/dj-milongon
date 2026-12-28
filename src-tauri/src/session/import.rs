//! A playlist imported as a new milonga (milestone 12): its files grouped
//! into tandas and cortinas (`playlist::group`) by their orchestras, as
//! their tags say (or, for a missing file, what the playlist said of it).
//! Unsaved, named after the playlist.

use super::{ReadFiles, Session};
use crate::milonga::model::{Milonga, Tanda, TrackRef};
use crate::milonga::sizes::MilongaDefaults;
use crate::playlist::group::group;
use crate::playlist::read::Playlist;

/// What an imported milonga holds, for the page's notice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportCounts {
    /// The playlist's files, all in it (a file listed twice counted
    /// twice, as for `missing`).
    pub tracks: u32,
    pub tandas: u32,
    pub cortinas: u32,
    /// Of its files, those missing (for Repair).
    pub missing: u32,
    /// Entries that weren't files (a web address), left out.
    pub skipped: u32,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Session {
    /// The milonga `playlist` makes, named `name`, with the app's
    /// `defaults`: its files' tags `read` beforehand (without a lock).
    /// Unsaved, and not saved anywhere yet.
    pub fn imported(
        playlist: &Playlist,
        name: &str,
        defaults: &MilongaDefaults,
        read: ReadFiles,
    ) -> (Self, ImportCounts) {
        let entries = &playlist.entries;
        let ReadFiles(files) = &read;
        // The file's orchestra, as its tags say; a missing one's as the
        // playlist said.
        let orchestras: Vec<Option<&str>> = (entries.iter())
            .map(|entry| match files.get(&entry.path) {
                Some(info) if !info.missing => info.track.orchestra.as_deref(),
                _ => entry.artist.as_deref(),
            })
            .collect();
        let groups = group(&orchestras);

        let mut milonga = Milonga::default();
        milonga.fill_defaults(defaults);
        milonga.set_title(Some(name));
        let path = |index: usize| entries[index].path.clone();
        for each in &groups {
            milonga.push_tanda(Tanda::new(
                each.tanda.iter().map(|&i| TrackRef::new(path(i))).collect(),
            ));
        }
        // Each cortina in the slot after its tanda (there's always a tanda after it).
        let mut cortinas = 0;
        for (slot, each) in groups.iter().enumerate() {
            if let Some(cortina) = each.cortina
                && milonga.set_cortina(slot, Some(path(cortina)))
            {
                cortinas += 1;
            }
        }
        let missing = (entries.iter())
            .filter(|entry| files.get(&entry.path).is_none_or(|info| info.missing))
            .count();
        let counts = ImportCounts {
            tracks: count(entries.len()),
            tandas: count(groups.len()),
            cortinas,
            missing: count(missing),
            skipped: count(playlist.skipped),
        };
        (Self::unsaved_with(milonga, None, read), counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::read::Listed;
    use crate::session::read_files;
    use crate::tracks::tags::TagMapping;

    fn listed(path: &str, artist: Option<&str>) -> Listed {
        Listed {
            path: path.into(),
            artist: artist.map(Into::into),
            title: None,
        }
    }

    #[test]
    fn a_playlist_becomes_an_unsaved_milonga_of_tandas_and_cortinas() {
        // Missing files: their orchestras are what the playlist said.
        let playlist = Playlist {
            name: Some("Saturday".into()),
            entries: vec![
                listed("/gone/p1.mp3", Some("Osvaldo Pugliese")),
                listed("/gone/p2.mp3", Some("Pugliese, Osvaldo")),
                listed("/gone/cortina.mp3", Some("Scissor Sisters")),
                listed("/gone/d1.mp3", Some("Carlos Di Sarli")),
                listed("/gone/d2.mp3", Some("Di Sarli")),
                listed("/gone/p1.mp3", Some("Osvaldo Pugliese")),
            ],
            skipped: 1,
        };
        let paths: Vec<&str> = playlist.entries.iter().map(|e| e.path.as_str()).collect();
        let read = read_files(paths, &TagMapping::default());
        let (session, counts) = Session::imported(
            &playlist,
            "Saturday",
            &MilongaDefaults::with_fade_ms(4000),
            read,
        );

        assert_eq!(
            counts,
            ImportCounts {
                tracks: 6,
                tandas: 3,
                cortinas: 1,
                missing: 6,
                skipped: 1
            }
        );
        let view = session.view();
        assert_eq!(view.name, "Saturday");
        assert_eq!(view.path, None);
        assert!(view.dirty, "unsaved");
        assert_eq!(view.fade_ms, 4000);
        let tandas: Vec<Vec<&str>> = (view.tandas.iter())
            .map(|t| t.tracks.iter().map(|r| r.track.path.as_str()).collect())
            .collect();
        assert_eq!(
            tandas,
            [
                vec!["/gone/p1.mp3", "/gone/p2.mp3"],
                vec!["/gone/d1.mp3", "/gone/d2.mp3"],
                vec!["/gone/p1.mp3"],
            ]
        );
        assert_eq!(
            view.cortinas[0].as_ref().unwrap().track.path,
            "/gone/cortina.mp3"
        );
        assert!(view.cortinas[1].is_none());
    }

    #[test]
    fn a_files_tags_say_its_orchestra() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = |name: &str| {
            let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join("tagged.mp3");
            let to = dir.path().join(name);
            std::fs::copy(from, &to).unwrap();
            to.to_string_lossy().into_owned()
        };
        let (a, b) = (fixture("a.mp3"), fixture("b.mp3"));
        // The playlist says otherwise: the tags (Osvaldo Pugliese) win.
        let playlist = Playlist {
            name: None,
            entries: vec![listed(&a, Some("Someone")), listed(&b, Some("Else"))],
            skipped: 0,
        };
        let read = read_files([a.as_str(), b.as_str()], &TagMapping::default());
        let (session, counts) = Session::imported(
            &playlist,
            "Imported",
            &MilongaDefaults::with_fade_ms(3000),
            read,
        );
        assert_eq!((counts.tandas, counts.missing), (1, 0));
        assert_eq!(session.view().tandas[0].tracks.len(), 2);
    }
}
