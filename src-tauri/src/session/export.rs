//! The open milonga as a playlist (milestone 12): its tracks and cortinas
//! in play order, as the milonga shows them (their edits applied), for
//! `playlist::write`. An empty cortina slot has nothing to play, so it's
//! left out.

use super::Session;
use crate::playlist::Entry;
use crate::tracks::Track;

/// A track as a playlist names it (taken, not copied): the orchestra is its artist.
fn entry(track: Track) -> Entry {
    Entry {
        seconds: track.duration_ms.map(|ms| ms.div_ceil(1000)),
        path: track.path,
        artist: track.orchestra,
        title: track.title,
    }
}

impl Session {
    /// Its name, and its files in play order: each tanda's tracks, then
    /// the cortina after it (as the player plays them: a test checks).
    pub fn playlist(&self) -> (String, Vec<Entry>) {
        let view = self.view();
        let mut cortinas = view.cortinas.into_iter();
        let mut entries = Vec::new();
        for tanda in view.tandas {
            entries.extend(tanda.tracks.into_iter().map(|row| entry(row.track)));
            if let Some(Some(cortina)) = cortinas.next() {
                entries.push(entry(cortina.track));
            }
        }
        (view.name, entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Milonga, Tanda, TrackOverrides, TrackRef};
    use crate::tracks::tags::TagMapping;

    #[test]
    fn its_tracks_and_cortinas_are_listed_in_play_order_edits_applied() {
        let mut milonga = Milonga::default();
        let mut edited = TrackRef::new("/gone/Recuerdo.mp3");
        edited.overrides = TrackOverrides {
            title: Some("Recuerdo (1944)".into()),
            orchestra: Some("Osvaldo Pugliese".into()),
            ..TrackOverrides::default()
        };
        milonga.push_tanda(Tanda::new(vec![edited, TrackRef::new("/gone/Yumba.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/gone/Mandria.mp3")]));
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/gone/Pasional.mp3")]));
        // A cortina after the first tanda; the second slot empty.
        milonga.set_cortina(0, Some("/gone/Fanfare.mp3".into()));
        let session = Session::recovered(milonga.clone(), None, &TagMapping::default());

        let (name, entries) = session.playlist();
        assert_eq!(name, "Untitled milonga");
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "/gone/Recuerdo.mp3",
                "/gone/Yumba.mp3",
                "/gone/Fanfare.mp3",
                "/gone/Mandria.mp3",
                "/gone/Pasional.mp3"
            ]
        );
        // The order the player plays them in.
        let played: Vec<String> = (crate::playback::order::play_order(&milonga).into_iter())
            .map(|e| e.path)
            .collect();
        assert_eq!(paths, played);
        assert_eq!(entries[0].title, "Recuerdo (1944)");
        assert_eq!(entries[0].artist.as_deref(), Some("Osvaldo Pugliese"));
        // Missing files: only their names known.
        assert_eq!(
            (entries[1].title.as_str(), entries[1].seconds),
            ("Yumba", None)
        );
    }

    #[test]
    fn a_length_is_rounded_up_to_whole_seconds() {
        let mut track = Track::placeholder(std::path::Path::new("/m/a.mp3"));
        track.duration_ms = Some(180_001);
        assert_eq!(entry(track.clone()).seconds, Some(181));
        track.duration_ms = Some(180_000);
        assert_eq!(entry(track).seconds, Some(180));
    }
}
