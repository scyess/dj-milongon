//! Test doubles shared by the playback modules' tests (like a `testFixtures`
//! source set in Gradle).

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::buffer::SamplesBuffer;

use super::control::DeckLink;
use super::deck::{DeckCommand, Format};
use super::deck::{DeckEvent, OutputId};
use super::loader::{Loaded, Loader};
use super::outputs::{AudioDevice, Opened, Output, OutputError, OutputOpener};
use super::sharing::OpenedOn;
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
            DeckCommand::Equalizer(levels) => {
                let mut said = format!("equalizer {} {:?}", levels.preamp, levels.bands);
                // Only when set: most tests have neither.
                if levels.balance != 0.0 {
                    said += &format!(" balance {}", levels.balance);
                }
                if levels.mono {
                    said += " mono";
                }
                said
            }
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

/// Audio devices that open instantly, each with a fake deck: "Speakers" and
/// "Headphones" are listed (the headphones unless unplugged); "broken" fails
/// to open; the system default is "speakers" until `set_default`. Logs what's
/// opened and closed.
#[derive(Clone)]
pub struct FakeDevices {
    log: Arc<Mutex<Vec<String>>>,
    /// The system default's id ("speakers" until changed; `None`: none).
    default: Arc<Mutex<Option<String>>>,
    /// Whether an output on the system default follows it (macOS).
    follows: Arc<AtomicBool>,
    unplugged: Arc<AtomicBool>,
    /// No device at all, the speakers gone too.
    none: Arc<AtomicBool>,
    /// Where each opened device reports its trouble.
    reports: Arc<Mutex<Vec<Report>>>,
}

/// An opened device: its name, where it reports its trouble, and the
/// number it was opened as.
type Report = (String, Sender<DeckEvent>, OutputId);

impl Default for FakeDevices {
    fn default() -> Self {
        Self {
            log: Arc::default(),
            default: Arc::new(Mutex::new(Some("speakers".into()))),
            follows: Arc::default(),
            unplugged: Arc::default(),
            none: Arc::default(),
            reports: Arc::default(),
        }
    }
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
    /// The speakers (the default, at first), and the headphones while
    /// plugged in.
    fn devices(&self) -> Vec<AudioDevice> {
        if self.none.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let speakers = AudioDevice {
            id: "speakers".into(),
            name: "Speakers".into(),
        };
        if self.unplugged.load(Ordering::Relaxed) {
            return vec![speakers];
        }
        vec![
            speakers,
            AudioDevice {
                id: "phones".into(),
                name: "Headphones".into(),
            },
        ]
    }

    fn default_device(&self) -> Option<AudioDevice> {
        let id = self.default.lock().unwrap().clone()?;
        let name = if id == "phones" {
            "Headphones"
        } else {
            "Speakers"
        };
        Some(AudioDevice {
            id,
            name: name.into(),
        })
    }

    /// Opens "phones" (while plugged in), or else (none chosen, or a device
    /// that isn't connected) the system default, as a real device falls
    /// back; "broken" fails. Logs the name asked for.
    fn open(
        &self,
        device: Option<&str>,
        events: Sender<DeckEvent>,
        output: OutputId,
    ) -> Result<Opened, OutputError> {
        let name = device.unwrap_or("default").to_owned();
        if name == "broken" {
            return Err(OutputError::Open("it's broken".into()));
        }
        let listed = self
            .devices()
            .iter()
            .any(|listed| Some(listed.id.as_str()) == device);
        let on = if listed {
            OpenedOn::Device(name.clone())
        } else if self.follows.load(Ordering::Relaxed) {
            OpenedOn::FollowsDefault
        } else {
            let default = self.default_device().ok_or(OutputError::NoDevice)?;
            OpenedOn::Device(default.id)
        };
        self.log.lock().unwrap().push(format!("opened {name}"));
        self.reports
            .lock()
            .unwrap()
            .push((name.clone(), events, output));
        let handle = FakeHandle {
            name,
            log: self.log.clone(),
        };
        Ok(Opened {
            output: Output::new(handle),
            deck: fake_deck().0,
            on,
        })
    }
}

impl FakeDevices {
    /// Makes `id` the system default ("speakers", "phones"; `None`: none).
    pub fn set_default(&self, id: Option<&str>) {
        *self.default.lock().unwrap() = id.map(str::to_owned);
    }

    /// Whether an output on the system default follows it, as on macOS
    /// (`true`), or stays where it opened, as on Windows (`false`, at first).
    pub fn set_follows(&self, follows: bool) {
        self.follows.store(follows, Ordering::Relaxed);
    }

    pub fn log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    /// Unplugs the headphones (`false` plugs them back in): they're no
    /// longer listed.
    pub fn unplug(&self, unplugged: bool) {
        self.unplugged.store(unplugged, Ordering::Relaxed);
    }

    /// Takes every device away, the speakers too (`false` brings them back).
    pub fn unplug_all(&self, gone: bool) {
        self.none.store(gone, Ordering::Relaxed);
    }

    /// Tells every opened output the devices changed, as a real device
    /// does when the system default moves (`DeckEvent::DevicesChanged`).
    pub fn change_devices(&self) {
        for (_, events, _) in self.reports.lock().unwrap().iter() {
            let _ = events.send(DeckEvent::DevicesChanged);
        }
    }

    /// Pulls the headphones out, as a real device does: unlisted, and every
    /// opening of them reports it's lost them (those since replaced too, as
    /// a late report would).
    pub fn pull_out(&self) {
        self.unplug(true);
        for (name, events, output) in self.reports.lock().unwrap().iter() {
            if name == "phones" {
                let _ = events.send(DeckEvent::DeviceLost { output: *output });
            }
        }
    }
}
