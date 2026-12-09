//! The preview output's controller: one file at a time on the headphones,
//! with pause, seek and stop. It never affects the main output.

use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

use super::control::{DeckDriver, DeckLink, PlaybackError, millis};
use super::deck::{DeckCommand, DeckEvent, Token};
use super::loader::Loader;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewView {
    pub path: String,
    pub paused: bool,
    pub position_ms: u32,
    pub duration_ms: Option<u32>,
}

pub struct Preview {
    driver: DeckDriver,
    current: Option<(Token, PreviewView)>,
}

impl Preview {
    pub fn new(loader: Box<dyn Loader>) -> Self {
        Self {
            driver: DeckDriver::new(loader),
            current: None,
        }
    }

    pub fn has_deck(&self) -> bool {
        self.driver.has_deck()
    }

    /// The preview output's volume (0 to 100).
    pub fn volume(&self) -> u8 {
        self.driver.volume()
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.driver.set_volume(volume);
    }

    /// Connects to a (new) deck, stopping any preview.
    pub fn attach(&mut self, deck: DeckLink) {
        self.stop();
        self.driver.connect(deck);
    }

    pub fn play(&mut self, path: &str) -> Result<(), PlaybackError> {
        let loaded = self.driver.load(path)?;
        let token = self.driver.token();
        self.driver.send(DeckCommand::Play {
            token,
            audio: loaded.audio,
        });
        self.current = Some((
            token,
            PreviewView {
                path: path.to_owned(),
                paused: false,
                position_ms: 0,
                duration_ms: loaded.duration.map(millis),
            },
        ));
        Ok(())
    }

    pub fn pause(&mut self) {
        if let Some((_, view)) = &mut self.current {
            view.paused = true;
            self.driver.send(DeckCommand::Pause);
        }
    }

    pub fn resume(&mut self) {
        if let Some((_, view)) = &mut self.current {
            view.paused = false;
            self.driver.send(DeckCommand::Resume);
        }
    }

    pub fn seek(&mut self, ms: u32) {
        if let Some((_, view)) = &mut self.current {
            let ms = view.duration_ms.map_or(ms, |d| ms.min(d));
            view.position_ms = ms;
            self.driver
                .send(DeckCommand::Seek(Duration::from_millis(ms.into())));
        }
    }

    pub fn stop(&mut self) {
        if self.current.take().is_some() {
            self.driver.send(DeckCommand::Stop);
        }
    }

    /// Returns whether the view changed.
    pub fn on_event(&mut self, event: DeckEvent) -> bool {
        let Some((token, view)) = &mut self.current else {
            return false;
        };
        match event {
            DeckEvent::Position { token: t, ms } if t == *token => {
                view.position_ms = u32::try_from(ms).unwrap_or(u32::MAX);
                true
            }
            DeckEvent::Finished { token: t } if t == *token => {
                self.current = None;
                true
            }
            _ => false,
        }
    }

    pub fn view(&self) -> Option<PreviewView> {
        self.current.as_ref().map(|(_, view)| view.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::playback::testing::{FakeLoader, fake_deck, sent};

    fn preview() -> (Preview, Receiver<DeckCommand>) {
        let (link, deck) = fake_deck();
        let mut preview = Preview::new(Box::new(FakeLoader));
        preview.attach(link);
        (preview, deck)
    }

    #[test]
    fn plays_pauses_seeks_and_stops() {
        let (mut preview, deck) = preview();
        preview.play("/Music/a.mp3").unwrap();
        preview.pause();
        preview.seek(999_000);
        let view = preview.view().unwrap();
        assert!(view.paused);
        assert_eq!(
            view.position_ms, 180_000,
            "seeking past the end stops at the end"
        );
        preview.resume();
        assert!(!preview.view().unwrap().paused);
        preview.stop();
        assert_eq!(preview.view(), None);
        assert_eq!(
            sent(&deck),
            ["play 1", "pause", "seek 180000", "resume", "stop"]
        );
    }

    #[test]
    fn controls_do_nothing_when_nothing_is_previewing() {
        let (mut preview, deck) = preview();
        preview.pause();
        preview.resume();
        preview.seek(1000);
        preview.stop();
        assert!(sent(&deck).is_empty());
        assert!(!preview.on_event(DeckEvent::Finished { token: 1 }));
    }

    #[test]
    fn ends_when_the_file_ends() {
        let (mut preview, _deck) = preview();
        preview.play("/Music/a.mp3").unwrap();
        assert!(preview.on_event(DeckEvent::Position { token: 1, ms: 400 }));
        assert_eq!(preview.view().unwrap().position_ms, 400);
        assert!(!preview.on_event(DeckEvent::Started { token: 1 }));
        assert!(preview.on_event(DeckEvent::Finished { token: 1 }));
        assert_eq!(preview.view(), None);
    }

    #[test]
    fn ignores_events_from_an_earlier_preview() {
        let (mut preview, _deck) = preview();
        preview.play("/Music/a.mp3").unwrap();
        preview.play("/Music/b.mp3").unwrap();
        assert!(!preview.on_event(DeckEvent::Finished { token: 1 }));
        assert_eq!(preview.view().unwrap().path, "/Music/b.mp3");
    }

    #[test]
    fn a_new_output_stops_the_preview() {
        let (mut preview, old) = preview();
        preview.play("/Music/a.mp3").unwrap();
        let (link, new) = fake_deck();
        preview.attach(link);
        assert_eq!(preview.view(), None);
        assert_eq!(sent(&old), ["play 1", "stop"]);
        assert!(sent(&new).is_empty());
    }

    #[test]
    fn explains_a_file_that_cannot_be_played() {
        let (mut preview, _deck) = preview();
        let err = preview.play("/Music/missing.mp3").unwrap_err();
        assert_eq!(
            err.to_string(),
            "can't play “missing.mp3”: the file is missing"
        );
        let mut unattached = Preview::new(Box::new(FakeLoader));
        assert!(!unattached.has_deck());
        assert_eq!(
            unattached.play("/Music/a.mp3"),
            Err(PlaybackError::NoOutput)
        );
    }
}
