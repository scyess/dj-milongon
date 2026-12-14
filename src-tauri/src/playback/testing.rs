//! Test doubles shared by the playback modules' tests (like a `testFixtures`
//! source set in Gradle).

use std::num::NonZero;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::buffer::SamplesBuffer;

use super::control::DeckLink;
use super::deck::DeckEvent;
use super::deck::{DeckCommand, Format};
use super::loader::{Loaded, Loader};
use super::outputs::{AudioDevice, Output, OutputError, OutputOpener};
use super::silence::{Edges, SilenceMeter};

/// A small format, so fake audio is a few samples long.
pub const FORMAT: Format = Format {
    channels: NonZero::new(1).unwrap(),
    rate: NonZero::new(1000).unwrap(),
};

/// How long every fake file is.
pub const FAKE_DURATION: Duration = Duration::from_secs(180);

/// "Opens" any path, except those containing "missing".
pub struct FakeLoader;

impl Loader for FakeLoader {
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
            duration: Some(FAKE_DURATION),
        })
    }
}

/// Every file has 0.3 s of silence at the start and 0.5 s at the end.
pub struct FakeSilence;

impl SilenceMeter for FakeSilence {
    fn measure(&self, _: &str) -> Option<Edges> {
        Some(Edges {
            leading: Duration::from_millis(300),
            trailing: Duration::from_millis(500),
        })
    }
}

/// A deck that only records commands: the link, and its receiving end.
pub fn fake_deck() -> (DeckLink, Receiver<DeckCommand>) {
    let (commands, deck) = channel();
    (
        DeckLink {
            commands,
            format: FORMAT,
        },
        deck,
    )
}

/// The commands sent to a deck so far, in short form.
pub fn sent(deck: &Receiver<DeckCommand>) -> Vec<String> {
    deck.try_iter()
        .map(|command| match command {
            DeckCommand::Play { token, .. } => format!("play {token}"),
            DeckCommand::Queue(Some(q)) => {
                format!("queue {} gap {}", q.token, q.gap.as_millis())
            }
            DeckCommand::Queue(None) => "queue none".into(),
            DeckCommand::Pause => "pause".into(),
            DeckCommand::Resume => "resume".into(),
            DeckCommand::Stop => "stop".into(),
            DeckCommand::Seek(to) => format!("seek {}", to.as_millis()),
            DeckCommand::Volume(gain) => format!("volume {gain}"),
            DeckCommand::Fade { over, then_silence } => {
                format!(
                    "fade {} then {}",
                    over.as_millis(),
                    then_silence.as_millis()
                )
            }
        })
        .collect()
}

/// Audio devices that open instantly, each with a fake deck: "Headphones"
/// is listed; "broken" fails to open. Logs what's opened and closed.
#[derive(Clone, Default)]
pub struct FakeDevices {
    log: Arc<Mutex<Vec<String>>>,
}

/// Logs "closed <device>" when dropped, like a real device closing.
struct FakeHandle {
    name: String,
    log: Arc<Mutex<Vec<String>>>,
}

impl Drop for FakeHandle {
    fn drop(&mut self) {
        self.log
            .lock()
            .unwrap()
            .push(format!("closed {}", self.name));
    }
}

impl OutputOpener for FakeDevices {
    fn devices(&self) -> Vec<AudioDevice> {
        vec![AudioDevice {
            id: "phones".into(),
            name: "Headphones".into(),
        }]
    }

    fn open(
        &self,
        device: Option<&str>,
        _: Sender<DeckEvent>,
    ) -> Result<(Output, DeckLink), OutputError> {
        let name = device.unwrap_or("default").to_owned();
        if name == "broken" {
            return Err(OutputError::Open("it's broken".into()));
        }
        self.log.lock().unwrap().push(format!("opened {name}"));
        let handle = FakeHandle {
            name,
            log: self.log.clone(),
        };
        Ok((Output::new(handle), fake_deck().0))
    }
}

impl FakeDevices {
    pub fn log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }
}
