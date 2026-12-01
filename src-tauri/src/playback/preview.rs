//! The preview output's controller: one file at a time on the headphones,
//! with pause, seek and stop. It never affects the main output.

use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

use super::deck::{DeckCommand, DeckEvent, Token};
use super::loader::Loader;
use super::player::{DeckLink, PlaybackError};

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
    loader: Box<dyn Loader>,
    deck: Option<DeckLink>,
    current: Option<(Token, PreviewView)>,
    next_token: Token,
}

impl Preview {
    pub fn new(loader: Box<dyn Loader>) -> Self {
        Self {
            loader,
            deck: None,
            current: None,
            next_token: 1,
        }
    }

    pub fn has_deck(&self) -> bool {
        self.deck.is_some()
    }

    /// Connects to a (new) deck, stopping any preview.
    pub fn attach(&mut self, deck: DeckLink) {
        self.stop();
        self.deck = Some(deck);
    }

    fn send(&self, command: DeckCommand) {
        if let Some(deck) = &self.deck {
            let _ = deck.commands.send(command);
        }
    }

    pub fn play(&mut self, path: &str) -> Result<(), PlaybackError> {
        let format = self.deck.as_ref().ok_or(PlaybackError::NoOutput)?.format;
        let loaded = self
            .loader
            .load(path, format)
            .map_err(|reason| PlaybackError::Load {
                name: std::path::Path::new(path)
                    .file_name()
                    .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned()),
                reason,
            })?;
        let token = self.next_token;
        self.next_token += 1;
        self.send(DeckCommand::Play {
            token,
            audio: loaded.audio,
        });
        self.current = Some((
            token,
            PreviewView {
                path: path.to_owned(),
                paused: false,
                position_ms: 0,
                duration_ms: loaded
                    .duration
                    .map(|d| u32::try_from(d.as_millis()).unwrap_or(u32::MAX)),
            },
        ));
        Ok(())
    }

    pub fn pause(&mut self) {
        if let Some((_, view)) = &mut self.current {
            view.paused = true;
            self.send(DeckCommand::Pause);
        }
    }

    pub fn resume(&mut self) {
        if let Some((_, view)) = &mut self.current {
            view.paused = false;
            self.send(DeckCommand::Resume);
        }
    }

    pub fn seek(&mut self, ms: u32) {
        if let Some((_, view)) = &mut self.current {
            let ms = view.duration_ms.map_or(ms, |d| ms.min(d));
            view.position_ms = ms;
            self.send(DeckCommand::Seek(Duration::from_millis(ms.into())));
        }
    }

    pub fn stop(&mut self) {
        if self.current.take().is_some() {
            self.send(DeckCommand::Stop);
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
    use std::num::NonZero;
    use std::sync::mpsc::{Receiver, channel};

    use rodio::buffer::SamplesBuffer;

    use super::*;
    use crate::playback::deck::Format;
    use crate::playback::loader::Loaded;

    const FORMAT: Format = Format {
        channels: NonZero::new(1).unwrap(),
        rate: NonZero::new(1000).unwrap(),
    };

    struct FakeLoader;

    impl Loader for FakeLoader {
        fn silence(&self, _: &str) -> Option<crate::playback::silence::Edges> {
            None
        }

        fn load(&self, path: &str, _: Format) -> Result<Loaded, String> {
            if path.contains("missing") {
                return Err("the file is missing".into());
            }
            Ok(Loaded {
                audio: Box::new(SamplesBuffer::new(
                    FORMAT.channels,
                    FORMAT.rate,
                    vec![0.5; 10],
                )),
                duration: Some(Duration::from_secs(60)),
            })
        }
    }

    fn preview() -> (Preview, Receiver<DeckCommand>) {
        let (commands, deck) = channel();
        let mut preview = Preview::new(Box::new(FakeLoader));
        preview.attach(DeckLink {
            commands,
            format: FORMAT,
        });
        (preview, deck)
    }

    fn kinds(deck: &Receiver<DeckCommand>) -> Vec<&'static str> {
        deck.try_iter()
            .map(|c| match c {
                DeckCommand::Play { .. } => "play",
                DeckCommand::Pause => "pause",
                DeckCommand::Resume => "resume",
                DeckCommand::Seek(_) => "seek",
                DeckCommand::Stop => "stop",
                DeckCommand::Queue(_) => "queue",
                DeckCommand::Fade { .. } => "fade",
            })
            .collect()
    }

    #[test]
    fn plays_pauses_seeks_and_stops() {
        let (mut preview, deck) = preview();
        preview.play("/Music/a.mp3").unwrap();
        preview.pause();
        preview.seek(90_000);
        let view = preview.view().unwrap();
        assert!(view.paused);
        assert_eq!(
            view.position_ms, 60_000,
            "seeking past the end stops at the end"
        );
        preview.resume();
        preview.stop();
        assert_eq!(preview.view(), None);
        assert_eq!(kinds(&deck), ["play", "pause", "seek", "resume", "stop"]);
    }

    #[test]
    fn ends_when_the_file_ends() {
        let (mut preview, _deck) = preview();
        preview.play("/Music/a.mp3").unwrap();
        assert!(preview.on_event(DeckEvent::Position { token: 1, ms: 400 }));
        assert_eq!(preview.view().unwrap().position_ms, 400);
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
    fn explains_a_file_that_cannot_be_played() {
        let (mut preview, _deck) = preview();
        let err = preview.play("/Music/missing.mp3").unwrap_err();
        assert_eq!(
            err.to_string(),
            "can't play “missing.mp3”: the file is missing"
        );
    }
}
