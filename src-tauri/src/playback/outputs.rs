//! The two outputs, main (speakers) and preview (headphones): which device
//! each uses, opening it when it's first needed, and switching devices.
//!
//! Devices are opened through [`OutputOpener`], so this is tested with a
//! fake; [`super::device::SystemDevices`] is the real one.

use std::sync::mpsc::{Receiver, Sender, channel};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::control::{DeckLink, PlaybackError};
use super::deck::DeckEvent;
use super::player::{PlayState, Player};
use super::preview::Preview;
use crate::milonga::model::Milonga;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioDevice {
    /// Stable across launches; what the settings store.
    pub id: String,
    pub name: String,
}

/// Which output a device choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OutputRole {
    Main,
    Preview,
}

/// The output devices, and which one each output uses (`None` = the system default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioDevicesView {
    pub devices: Vec<AudioDevice>,
    pub main: Option<String>,
    pub preview: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OutputError {
    #[error("no audio output device was found")]
    NoDevice,
    #[error("the audio device can't be opened: {0}")]
    Open(String),
}

/// Why a device couldn't be switched.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeviceError {
    #[error(transparent)]
    Output(#[from] OutputError),
    #[error(transparent)]
    Playback(#[from] PlaybackError),
}

/// Lists and opens output devices (an interface, so tests can fake it).
pub trait OutputOpener: Send {
    fn devices(&self) -> Vec<AudioDevice>;

    /// Opens a device (`None` = the system default) with a deck playing on
    /// it that reports to `events`.
    fn open(
        &self,
        device: Option<&str>,
        events: Sender<DeckEvent>,
    ) -> Result<(Output, DeckLink), OutputError>;
}

/// An open device. Dropping it closes the device.
pub struct Output {
    _device: Box<dyn Send>,
}

impl Output {
    /// Wraps whatever keeps the device open.
    pub fn new(device: impl Send + 'static) -> Self {
        Self {
            _device: Box::new(device),
        }
    }
}

/// The receiving ends of the decks' events: whoever reads them keeps the
/// controllers up to date.
pub struct DeckEvents {
    pub main: Receiver<DeckEvent>,
    pub preview: Receiver<DeckEvent>,
}

/// One output: its chosen device, and the device while it's open.
struct Slot {
    device: Option<String>,
    open: Option<Output>,
    events: Sender<DeckEvent>,
}

impl Slot {
    fn new(events: Sender<DeckEvent>) -> Self {
        Self {
            device: None,
            open: None,
            events,
        }
    }

    fn open(&self, opener: &dyn OutputOpener) -> Result<(Output, DeckLink), OutputError> {
        opener.open(self.device.as_deref(), self.events.clone())
    }
}

pub struct Outputs {
    opener: Box<dyn OutputOpener>,
    main: Slot,
    preview: Slot,
}

impl Outputs {
    pub fn new(opener: Box<dyn OutputOpener>) -> (Self, DeckEvents) {
        let (main_events, main) = channel();
        let (preview_events, preview) = channel();
        let outputs = Self {
            opener,
            main: Slot::new(main_events),
            preview: Slot::new(preview_events),
        };
        (outputs, DeckEvents { main, preview })
    }

    /// Sets the device choices remembered from last time. Used at startup,
    /// before anything is open.
    pub fn choose(&mut self, main: Option<String>, preview: Option<String>) {
        self.main.device = main;
        self.preview.device = preview;
    }

    pub fn view(&self) -> AudioDevicesView {
        AudioDevicesView {
            devices: self.opener.devices(),
            main: self.main.device.clone(),
            preview: self.preview.device.clone(),
        }
    }

    /// Opens the main output on first use.
    pub fn ensure_main(&mut self, player: &mut Player) -> Result<(), OutputError> {
        if !player.has_deck() {
            let (output, deck) = self.main.open(self.opener.as_ref())?;
            self.main.open = Some(output);
            player.attach(deck);
        }
        Ok(())
    }

    /// Opens the preview output on first use.
    pub fn ensure_preview(&mut self, preview: &mut Preview) -> Result<(), OutputError> {
        if !preview.has_deck() {
            let (output, deck) = self.preview.open(self.opener.as_ref())?;
            self.preview.open = Some(output);
            preview.attach(deck);
        }
        Ok(())
    }

    /// Chooses the main output's device. If the output is open, it switches
    /// right away, but not while music plays: switching would cut it
    /// (paused is fine). A device that can't be opened changes nothing.
    pub fn set_main(
        &mut self,
        device: Option<String>,
        milonga: &Milonga,
        player: &mut Player,
    ) -> Result<(), DeviceError> {
        if player.state() == PlayState::Playing {
            return Err(PlaybackError::Playing.into());
        }
        if self.main.open.is_some() {
            let (output, deck) = self
                .opener
                .open(device.as_deref(), self.main.events.clone())?;
            player.switch_deck(milonga, deck)?;
            // Replacing the old output closes its device.
            self.main.open = Some(output);
        }
        self.main.device = device;
        Ok(())
    }

    /// Chooses the preview output's device. If it's open, it switches right
    /// away, stopping the preview.
    pub fn set_preview(
        &mut self,
        device: Option<String>,
        preview: &mut Preview,
    ) -> Result<(), OutputError> {
        if self.preview.open.is_some() {
            let (output, deck) = self
                .opener
                .open(device.as_deref(), self.preview.events.clone())?;
            preview.attach(deck);
            self.preview.open = Some(output);
        }
        self.preview.device = device;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};
    use crate::playback::order::PlayPos;
    use crate::playback::testing::{FakeLoader, FakeSilence, fake_deck};

    /// Records what was opened and closed. A device named "broken" can't be opened.
    #[derive(Clone, Default)]
    struct FakeDevices {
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
        fn log(&self) -> Vec<String> {
            std::mem::take(&mut *self.log.lock().unwrap())
        }
    }

    fn setup() -> (Outputs, FakeDevices, Player, Preview) {
        let devices = FakeDevices::default();
        let (outputs, _events) = Outputs::new(Box::new(devices.clone()));
        let player = Player::new(Box::new(FakeLoader), Box::new(FakeSilence));
        let preview = Preview::new(Box::new(FakeLoader));
        (outputs, devices, player, preview)
    }

    fn milonga() -> Milonga {
        let mut milonga = Milonga::default();
        milonga.push_tanda(Tanda::new(vec![TrackRef::new("/Music/a.flac")]));
        milonga
    }

    #[test]
    fn opens_each_output_once_on_the_chosen_device() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        outputs.choose(Some("speakers".into()), None);
        assert!(devices.log().is_empty(), "nothing opens until it's needed");

        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_preview(&mut preview).unwrap();
        assert!(player.has_deck() && preview.has_deck());
        assert_eq!(devices.log(), ["opened speakers", "opened default"]);
    }

    #[test]
    fn lists_devices_with_the_choices() {
        let (mut outputs, _, _, _) = setup();
        outputs.choose(None, Some("phones".into()));
        let view = outputs.view();
        assert_eq!(view.devices[0].name, "Headphones");
        assert_eq!((view.main, view.preview), (None, Some("phones".into())));
    }

    #[test]
    fn a_choice_made_before_opening_is_used_when_it_opens() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        let m = milonga();
        outputs
            .set_main(Some("speakers".into()), &m, &mut player)
            .unwrap();
        outputs
            .set_preview(Some("phones".into()), &mut preview)
            .unwrap();
        assert!(devices.log().is_empty());

        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_preview(&mut preview).unwrap();
        assert_eq!(devices.log(), ["opened speakers", "opened phones"]);
    }

    #[test]
    fn the_main_output_switches_while_paused_but_not_while_playing() {
        let (mut outputs, devices, mut player, _) = setup();
        let m = milonga();
        outputs.ensure_main(&mut player).unwrap();
        player
            .play_from(&m, PlayPos::Track { tanda: 0, index: 0 })
            .unwrap();
        devices.log();

        assert_eq!(
            outputs.set_main(Some("speakers".into()), &m, &mut player),
            Err(DeviceError::Playback(PlaybackError::Playing))
        );
        assert!(devices.log().is_empty(), "nothing was opened");
        assert_eq!(outputs.view().main, None, "the choice is unchanged");

        player.pause();
        outputs
            .set_main(Some("speakers".into()), &m, &mut player)
            .unwrap();
        assert_eq!(devices.log(), ["opened speakers", "closed default"]);
        assert_eq!(
            player.state(),
            PlayState::Paused,
            "still paused, on the new device"
        );
        assert_eq!(outputs.view().main.as_deref(), Some("speakers"));
    }

    #[test]
    fn switching_the_preview_stops_it() {
        let (mut outputs, devices, _, mut preview) = setup();
        outputs.ensure_preview(&mut preview).unwrap();
        preview.play("/Music/a.flac").unwrap();
        outputs
            .set_preview(Some("phones".into()), &mut preview)
            .unwrap();
        assert_eq!(preview.view(), None);
        assert_eq!(
            devices.log(),
            ["opened default", "opened phones", "closed default"]
        );
    }

    #[test]
    fn a_device_that_cannot_open_changes_nothing() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        let m = milonga();
        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_preview(&mut preview).unwrap();
        devices.log();

        let err = outputs.set_main(Some("broken".into()), &m, &mut player);
        assert_eq!(
            err.unwrap_err().to_string(),
            "the audio device can't be opened: it's broken"
        );
        assert!(
            outputs
                .set_preview(Some("broken".into()), &mut preview)
                .is_err()
        );
        assert!(devices.log().is_empty(), "the open devices stay open");
        let view = outputs.view();
        assert_eq!((view.main, view.preview), (None, None));

        let (mut outputs, _, mut player, _) = setup();
        outputs.choose(Some("broken".into()), None);
        assert_eq!(
            outputs.ensure_main(&mut player),
            Err(OutputError::Open("it's broken".into()))
        );
        assert!(!player.has_deck());
    }
}
