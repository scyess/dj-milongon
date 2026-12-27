//! The two outputs, main (speakers) and preview (headphones): which device
//! each uses, opening it when it's first needed, and switching devices.
//!
//! Devices are opened through [`OutputOpener`], so this is tested with a
//! fake; [`super::device::SystemDevices`] is the real one.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::control::{DeckLink, PlaybackError};
use super::deck::{DeckEvent, OutputId};
use super::player::{PlayState, Player};
use super::preview::Preview;
use super::sharing::{Devices, OpenedOn, Placed, Sharing};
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
    /// Counts up with each view: the page keeps the newest, whichever
    /// order Rust's answers and events arrive in.
    pub version: u32,
    pub devices: Vec<AudioDevice>,
    pub main: Option<String>,
    pub preview: Option<String>,
    /// The device each output plays on (or would, once open), by name:
    /// for "System default", the one it is for that output (on Windows, an
    /// open output stays where it opened when the default changes).
    pub main_on: Option<String>,
    pub preview_on: Option<String>,
    /// The system default's name now, if there is one ("System default
    /// (MacBook Pro Speakers)").
    pub default_name: Option<String>,
    /// The device both outputs play on (or would, once open), by name: the
    /// dancers would hear the previews.
    pub shared: Option<String>,
    /// The preview's choices (`None`: the system default) that would play
    /// on the main output's device: refused while the music plays.
    pub same_as_main: Vec<Option<String>>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OutputError {
    #[error("no audio output device was found")]
    NoDevice,
    #[error("the audio device can't be opened: {0}")]
    Open(String),
    #[error("the output device is disconnected: reconnect it, or choose another device")]
    Disconnected,
    #[error("the preview can't play on the main output's device while the music plays")]
    SameAsMain,
}

/// What an output's device reported, as `Outputs::on_event` reads it.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// Not about the device: the controller's own (position, started…).
    Nothing,
    /// Trouble to record in the problem log; playback carries on.
    Trouble {
        output: &'static str,
        reason: &'static str,
    },
    /// The open output's device is gone: the output is closed. Record it,
    /// pass the event to the controller (it pauses, and says so), and look
    /// for the device (opened as `opened`: `Outputs::still_lost`).
    Lost {
        output: &'static str,
        opened: OutputId,
    },
    /// About a device since replaced, or a loss already known: ignored, by
    /// the controller too (it would let go of its new deck).
    Stale,
}

/// How long to wait before looking again for a lost device, `lost_for`
/// after it went: every second for five minutes, every five seconds for
/// five more, then no more (`None`: ▶ still looks, and opens it if it's
/// back). The owner's schedule: a DJ plugging the cable back in sees the
/// app follow at once, and an output left unplugged costs nothing.
pub fn look_again_after(lost_for: Duration) -> Option<Duration> {
    const FIVE_MINUTES: u64 = 5 * 60;
    const TEN_MINUTES: u64 = 2 * FIVE_MINUTES;
    match lost_for.as_secs() {
        0..FIVE_MINUTES => Some(Duration::from_secs(1)),
        FIVE_MINUTES..TEN_MINUTES => Some(Duration::from_secs(5)),
        _ => None,
    }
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

    /// The system's default output device now, if there is one.
    fn default_device(&self) -> Option<AudioDevice>;

    /// Opens a device (`None`, or one that isn't connected: the system
    /// default) with a deck playing on it that reports to `events`; the
    /// device's own trouble too, numbered `output` (`DeckEvent::DeviceLost`).
    /// Says where it opened.
    fn open(
        &self,
        device: Option<&str>,
        events: Sender<DeckEvent>,
        output: OutputId,
    ) -> Result<Opened, OutputError>;
}

/// An opened output: the device kept open, its deck, and where it plays.
pub struct Opened {
    pub output: Output,
    pub deck: DeckLink,
    pub on: OpenedOn,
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

/// An open output: its device, kept open, and where it plays.
struct Opening {
    _output: Output,
    on: OpenedOn,
}

/// One output: its chosen device, and the device while it's open.
struct Slot {
    device: Option<String>,
    open: Option<Opening>,
    events: Sender<DeckEvent>,
    /// The number of the latest opening (`DeckEvent::DeviceLost` names it).
    opened: OutputId,
    /// The chosen device disappeared while open (unplugged). Until it's
    /// back, or the DJ chooses another, the output doesn't open: not on the
    /// system default either, which the opener would otherwise use for a
    /// device that's gone (the music must never come out somewhere else).
    lost: bool,
}

impl Slot {
    fn new(events: Sender<DeckEvent>) -> Self {
        Self {
            device: None,
            open: None,
            events,
            opened: 0,
            lost: false,
        }
    }

    /// Whether the chosen device is connected (for the system default: any).
    fn present(&self, opener: &dyn OutputOpener) -> bool {
        let devices = opener.devices();
        match &self.device {
            Some(chosen) => devices.iter().any(|device| device.id == *chosen),
            None => !devices.is_empty(),
        }
    }

    /// Keeps an opened output open (replacing the old one closes its
    /// device), playing on `on`.
    fn keep(&mut self, output: Output, on: OpenedOn) {
        self.open = Some(Opening {
            _output: output,
            on,
        });
    }

    /// Where it is, as far as its device goes: open, where it opened; lost,
    /// waiting for its device; else its choice.
    fn placed(&self) -> Placed<'_> {
        match &self.open {
            Some(open) => Placed::Open(&open.on),
            None if self.lost => Placed::Lost(self.device.as_deref()),
            None => Placed::Closed(self.device.as_deref()),
        }
    }

    fn open(&mut self, opener: &dyn OutputOpener) -> Result<Opened, OutputError> {
        if self.lost && !self.present(opener) {
            return Err(OutputError::Disconnected);
        }
        let output = self.opened + 1;
        let opened = opener
            .open(self.device.as_deref(), self.events.clone(), output)
            .map_err(|err| match err {
                // Gone again meanwhile.
                OutputError::NoDevice if self.lost => OutputError::Disconnected,
                other => other,
            })?;
        self.opened = output;
        self.lost = false;
        Ok(opened)
    }

    /// Chooses a device: a new choice is no longer the lost one.
    fn choose(&mut self, device: Option<String>) {
        self.device = device;
        self.lost = false;
    }
}

pub struct Outputs {
    opener: Box<dyn OutputOpener>,
    main: Slot,
    preview: Slot,
    /// The last view's number (`AudioDevicesView::version`).
    views: AtomicU32,
}

impl Outputs {
    pub fn new(opener: Box<dyn OutputOpener>) -> (Self, DeckEvents) {
        let (main_events, main) = channel();
        let (preview_events, preview) = channel();
        let outputs = Self {
            opener,
            main: Slot::new(main_events),
            preview: Slot::new(preview_events),
            views: AtomicU32::new(0),
        };
        (outputs, DeckEvents { main, preview })
    }

    /// Sets the device choices remembered from last time. Used at startup,
    /// before anything is open.
    pub fn choose(&mut self, main: Option<String>, preview: Option<String>) {
        self.main.choose(main);
        self.preview.choose(preview);
    }

    pub fn view(&self) -> AudioDevicesView {
        let listed = self.opener.devices();
        let default = self.opener.default_device();
        let devices = Devices {
            listed: &listed,
            default: default.as_ref(),
        };
        let Sharing {
            main_on,
            preview_on,
            shared,
            same_as_main,
        } = devices.sharing(self.main.placed(), self.preview.placed());
        AudioDevicesView {
            version: self.views.fetch_add(1, Ordering::Relaxed) + 1,
            main: self.main.device.clone(),
            preview: self.preview.device.clone(),
            main_on,
            preview_on,
            default_name: default.map(|device| device.name),
            shared,
            same_as_main,
            devices: listed,
        }
    }

    /// Whether the preview plays (or would) on the main output's device:
    /// the dancers would hear it.
    pub fn preview_shares_main(&self) -> bool {
        self.with_devices(|devices| {
            let preview_on = devices.playing_on(self.preview.placed());
            devices.joins_main(self.main.placed(), preview_on)
        })
    }

    /// Whether the preview on `choice` (`None`: the system default) would
    /// play on the main output's device.
    fn choice_joins_main(&self, choice: Option<&str>) -> bool {
        self.with_devices(|devices| {
            devices.joins_main(self.main.placed(), devices.opens_on(choice))
        })
    }

    /// Runs `f` with the devices the system lists now, and its default.
    fn with_devices<T>(&self, f: impl FnOnce(&Devices) -> T) -> T {
        let listed = self.opener.devices();
        let default = self.opener.default_device();
        f(&Devices {
            listed: &listed,
            default: default.as_ref(),
        })
    }

    /// Opens the main output on first use (or after its device was lost).
    pub fn ensure_main(&mut self, player: &mut Player) -> Result<(), OutputError> {
        if !player.has_deck() {
            let Opened { output, deck, on } = self.main.open(self.opener.as_ref())?;
            self.main.keep(output, on);
            player.attach(deck);
        }
        Ok(())
    }

    /// Opens the preview output on first use (or after its device was lost).
    pub fn ensure_preview(&mut self, preview: &mut Preview) -> Result<(), OutputError> {
        if !preview.has_deck() {
            let Opened { output, deck, on } = self.preview.open(self.opener.as_ref())?;
            self.preview.keep(output, on);
            preview.attach(deck);
        }
        Ok(())
    }

    fn slot(&self, role: OutputRole) -> &Slot {
        match role {
            OutputRole::Main => &self.main,
            OutputRole::Preview => &self.preview,
        }
    }

    fn slot_mut(&mut self, role: OutputRole) -> &mut Slot {
        match role {
            OutputRole::Main => &mut self.main,
            OutputRole::Preview => &mut self.preview,
        }
    }

    /// Reads what an output's device reported (`DeckEvent::DeviceLost`,
    /// `OutputTrouble`; anything else is the controller's). A lost device's
    /// output closes, once: a report from a device since replaced, or a
    /// second one, is `Stale`.
    pub fn on_event(&mut self, role: OutputRole, event: &DeckEvent) -> Heard {
        let output = match role {
            OutputRole::Main => "the main output",
            OutputRole::Preview => "the preview output",
        };
        match *event {
            DeckEvent::DeviceLost { output: opened } => {
                let slot = self.slot_mut(role);
                if opened != slot.opened || slot.lost || slot.open.is_none() {
                    return Heard::Stale;
                }
                slot.open = None;
                slot.lost = true;
                Heard::Lost { output, opened }
            }
            DeckEvent::OutputTrouble(reason) => Heard::Trouble { output, reason },
            _ => Heard::Nothing,
        }
    }

    /// Whether the output is still waiting for the device it lost when it
    /// was opened as `opened` (not reopened since, nor given another device).
    pub fn still_lost(&self, role: OutputRole, opened: OutputId) -> bool {
        let slot = self.slot(role);
        slot.lost && slot.opened == opened
    }

    /// Whether a lost output's device is connected again: then it can be
    /// reopened (`resume_main`, `resume_preview`).
    pub fn is_back(&self, role: OutputRole) -> bool {
        self.slot(role).present(self.opener.as_ref())
    }

    /// Before Resume: opens the main output again if its device was lost,
    /// with the paused item where it was. Nothing to do if it's open.
    pub fn resume_main(
        &mut self,
        milonga: &Milonga,
        player: &mut Player,
    ) -> Result<(), DeviceError> {
        if !player.has_deck() {
            let Opened { output, deck, on } = self.main.open(self.opener.as_ref())?;
            player.switch_deck(milonga, deck)?;
            self.main.keep(output, on);
        }
        Ok(())
    }

    /// Before resuming the preview: as `resume_main`.
    pub fn resume_preview(&mut self, preview: &mut Preview) -> Result<(), DeviceError> {
        if !preview.has_deck() {
            let Opened { output, deck, on } = self.preview.open(self.opener.as_ref())?;
            self.preview.keep(output, on);
            preview.reconnect(deck)?;
        }
        Ok(())
    }

    /// Opens another device for an output, numbered as its next opening;
    /// `switched` records it once the output has switched to it.
    fn open_other(&self, role: OutputRole, device: Option<&str>) -> Result<Opened, OutputError> {
        let slot = self.slot(role);
        self.opener
            .open(device, slot.events.clone(), slot.opened + 1)
    }

    /// The output now plays on `on`, opened as its next opening.
    fn switched(&mut self, role: OutputRole, output: Output, on: OpenedOn) {
        let slot = self.slot_mut(role);
        slot.opened += 1;
        slot.keep(output, on);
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
            let Opened { output, deck, on } =
                self.open_other(OutputRole::Main, device.as_deref())?;
            player.switch_deck(milonga, deck)?;
            self.switched(OutputRole::Main, output, on);
        }
        self.main.choose(device);
        Ok(())
    }

    /// Chooses the preview output's device. If it's open, it switches right
    /// away, stopping the preview. Not the main output's device while the
    /// music plays (`main_playing`): the dancers would hear the previews
    /// (the owner's rule, 2026-12-27).
    pub fn set_preview(
        &mut self,
        device: Option<String>,
        preview: &mut Preview,
        main_playing: bool,
    ) -> Result<(), OutputError> {
        if main_playing && self.choice_joins_main(device.as_deref()) {
            return Err(OutputError::SameAsMain);
        }
        if self.preview.open.is_some() {
            let Opened { output, deck, on } =
                self.open_other(OutputRole::Preview, device.as_deref())?;
            preview.attach(deck);
            self.switched(OutputRole::Preview, output, on);
        }
        self.preview.choose(device);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::{Tanda, TrackRef};
    use crate::playback::order::PlayPos;
    use crate::playback::testing::{FakeDevices, FakeLoader, FakeSilence};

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
        let names: Vec<_> = view
            .devices
            .iter()
            .map(|device| device.name.as_str())
            .collect();
        assert_eq!(names, ["Speakers", "Headphones"]);
        assert_eq!((view.main, view.preview), (None, Some("phones".into())));
        assert_eq!(
            (view.main_on.as_deref(), view.preview_on.as_deref()),
            (Some("Speakers"), Some("Headphones"))
        );
        // Each view is newer than the last.
        assert!(outputs.view().version > view.version);
    }

    #[test]
    fn names_the_default_and_the_device_both_outputs_share() {
        let (mut outputs, devices, _, _) = setup();
        // Both on the system default (every first run): the same speakers.
        let view = outputs.view();
        assert_eq!(view.default_name.as_deref(), Some("Speakers"));
        assert_eq!(view.shared.as_deref(), Some("Speakers"));
        // The preview's choices that would join the main's device: the
        // default, and the speakers it is (the headphones are elsewhere).
        assert_eq!(view.same_as_main, [None, Some("speakers".into())]);
        assert_eq!(view.main_on.as_deref(), Some("Speakers"));
        assert!(outputs.preview_shares_main());

        outputs.choose(None, Some("phones".into()));
        let view = outputs.view();
        assert_eq!(view.shared, None);
        assert!(!outputs.preview_shares_main());

        // The headphones become the default: the main's system default is
        // now the headphones too, chosen or not.
        devices.set_default(Some("phones"));
        let view = outputs.view();
        assert_eq!(view.shared.as_deref(), Some("Headphones"));
        assert_eq!(view.same_as_main, [None, Some("phones".into())]);

        // No device at all: nothing shared.
        devices.set_default(None);
        outputs.choose(None, None);
        assert_eq!(outputs.view().shared, None);
    }

    #[test]
    fn an_open_output_on_the_default_follows_it_only_where_the_system_does() {
        // Windows: the main output stays on the speakers it opened on.
        let (mut outputs, devices, mut player, _) = setup();
        outputs.choose(None, Some("phones".into()));
        outputs.ensure_main(&mut player).unwrap();
        devices.set_default(Some("phones"));
        assert_eq!(outputs.view().shared, None);

        // macOS: it follows the default to the headphones.
        let (mut outputs, devices, mut player, _) = setup();
        devices.set_follows(true);
        outputs.choose(None, Some("phones".into()));
        outputs.ensure_main(&mut player).unwrap();
        devices.set_default(Some("phones"));
        assert_eq!(outputs.view().shared.as_deref(), Some("Headphones"));
    }

    #[test]
    fn a_lost_output_shares_no_device_while_it_waits_for_its_own() {
        // The preview's headphones pulled out while open: it waits for them,
        // playing nowhere (not on the main's speakers).
        let (mut outputs, devices, _, mut preview) = setup();
        outputs.choose(None, Some("phones".into()));
        outputs.ensure_preview(&mut preview).unwrap();
        devices.unplug(true);
        pull_out(&mut outputs, OutputRole::Preview, 1);
        assert!(!outputs.preview_shares_main());
        let view = outputs.view();
        assert_eq!((view.shared, view.preview_on), (None, None));
    }

    #[test]
    fn a_remembered_device_not_connected_counts_as_the_default_it_opens_on() {
        // The preview's headphones left at home: it would play on the
        // speakers, where the main plays.
        let (mut outputs, devices, _, mut preview) = setup();
        outputs.choose(None, Some("phones".into()));
        devices.unplug(true);
        assert_eq!(outputs.view().shared.as_deref(), Some("Speakers"));
        assert!(outputs.preview_shares_main());
        // Opened there, it plays there.
        outputs.ensure_preview(&mut preview).unwrap();
        assert!(outputs.preview_shares_main());
        // Plugged back in: the open preview is still on the speakers.
        devices.unplug(false);
        assert!(outputs.preview_shares_main());
    }

    #[test]
    fn the_preview_cant_take_the_mains_device_while_the_music_plays() {
        let (mut outputs, _, _, mut preview) = setup();
        outputs.choose(Some("phones".into()), None);
        assert_eq!(
            outputs.set_preview(Some("phones".into()), &mut preview, true),
            Err(OutputError::SameAsMain)
        );
        assert_eq!(outputs.view().preview, None, "unchanged");
        // Another device is fine; the main's too while it doesn't play.
        outputs.set_preview(None, &mut preview, true).unwrap();
        outputs
            .set_preview(Some("phones".into()), &mut preview, false)
            .unwrap();
        assert_eq!(outputs.view().shared.as_deref(), Some("Headphones"));
    }

    #[test]
    fn a_choice_made_before_opening_is_used_when_it_opens() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        let m = milonga();
        outputs
            .set_main(Some("speakers".into()), &m, &mut player)
            .unwrap();
        outputs
            .set_preview(Some("phones".into()), &mut preview, false)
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
            .set_preview(Some("phones".into()), &mut preview, false)
            .unwrap();
        assert_eq!(preview.view(), None);
        assert_eq!(
            devices.log(),
            ["opened default", "opened phones", "closed default"]
        );
    }

    /// The device opened as `output` for `role` is pulled out: the outputs
    /// and the controller hear of it, as in the app's event loops.
    fn pull_out(outputs: &mut Outputs, role: OutputRole, output: OutputId) -> Heard {
        outputs.on_event(role, &DeckEvent::DeviceLost { output })
    }

    #[test]
    fn after_its_device_is_lost_the_main_output_reopens_only_that_device() {
        let (mut outputs, devices, mut player, _) = setup();
        let m = milonga();
        outputs.choose(Some("phones".into()), None);
        outputs.ensure_main(&mut player).unwrap();
        player
            .play_from(&m, PlayPos::Track { tanda: 0, index: 0 })
            .unwrap();
        devices.unplug(true);
        assert_eq!(
            pull_out(&mut outputs, OutputRole::Main, 1),
            Heard::Lost {
                output: "the main output",
                opened: 1
            }
        );
        player.on_event(&m, DeckEvent::DeviceLost { output: 1 });
        assert_eq!(devices.log(), ["opened phones", "closed phones"]);
        assert!(outputs.still_lost(OutputRole::Main, 1));
        assert!(!outputs.is_back(OutputRole::Main));

        // Still unplugged: nothing opens, not even the system default.
        assert_eq!(
            outputs.resume_main(&m, &mut player),
            Err(DeviceError::Output(OutputError::Disconnected))
        );
        assert_eq!(
            outputs.ensure_main(&mut player),
            Err(OutputError::Disconnected),
            "nor to play from elsewhere"
        );
        assert!(devices.log().is_empty());
        assert_eq!(player.state(), PlayState::Paused);

        // Plugged back in: the same place, paused, ready to resume.
        devices.unplug(false);
        assert!(outputs.is_back(OutputRole::Main));
        outputs.resume_main(&m, &mut player).unwrap();
        assert_eq!(devices.log(), ["opened phones"]);
        assert_eq!(player.state(), PlayState::Paused);
        assert!(player.has_deck());
        assert!(!outputs.still_lost(OutputRole::Main, 1), "back");
        outputs.resume_main(&m, &mut player).unwrap();
        assert!(devices.log().is_empty(), "open once");
    }

    #[test]
    fn device_trouble_is_recorded_and_a_lost_device_closes_its_output_once() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_preview(&mut preview).unwrap();
        devices.log();
        assert_eq!(
            outputs.on_event(OutputRole::Main, &DeckEvent::OutputTrouble("busy")),
            Heard::Trouble {
                output: "the main output",
                reason: "busy"
            }
        );
        assert!(devices.log().is_empty(), "trouble alone closes nothing");
        assert_eq!(
            pull_out(&mut outputs, OutputRole::Preview, 1),
            Heard::Lost {
                output: "the preview output",
                opened: 1
            }
        );
        assert_eq!(devices.log(), ["closed default"]);
        assert_eq!(
            pull_out(&mut outputs, OutputRole::Preview, 1),
            Heard::Stale,
            "already known: recorded, and looked for, once"
        );
        assert_eq!(
            outputs.on_event(OutputRole::Main, &DeckEvent::Finished { token: 1 }),
            Heard::Nothing
        );
    }

    #[test]
    fn a_late_report_from_a_device_since_replaced_changes_nothing() {
        let (mut outputs, devices, mut player, _) = setup();
        let m = milonga();
        outputs.choose(Some("phones".into()), None);
        outputs.ensure_main(&mut player).unwrap();
        // The DJ moves to the speakers (opened as 2); then the old device's
        // report arrives.
        outputs
            .set_main(Some("speakers".into()), &m, &mut player)
            .unwrap();
        devices.log();
        assert_eq!(pull_out(&mut outputs, OutputRole::Main, 1), Heard::Stale);
        assert!(devices.log().is_empty(), "the speakers stay open");
        assert_eq!(
            pull_out(&mut outputs, OutputRole::Main, 2),
            Heard::Lost {
                output: "the main output",
                opened: 2
            }
        );
    }

    #[test]
    fn a_watcher_stops_once_its_device_is_reopened_even_if_lost_again() {
        let (mut outputs, devices, mut player, _) = setup();
        let m = milonga();
        outputs.choose(Some("phones".into()), None);
        outputs.ensure_main(&mut player).unwrap();
        pull_out(&mut outputs, OutputRole::Main, 1);
        player.on_event(&m, DeckEvent::DeviceLost { output: 1 });
        // ▶ reopens it (as 2), then it's lost again.
        outputs.resume_main(&m, &mut player).unwrap();
        pull_out(&mut outputs, OutputRole::Main, 2);
        assert!(
            !outputs.still_lost(OutputRole::Main, 1),
            "the first watcher stops"
        );
        assert!(outputs.still_lost(OutputRole::Main, 2), "the second looks");
        devices.log();
    }

    #[test]
    fn the_system_default_with_no_device_left_waits_for_one() {
        let (mut outputs, devices, mut player, _) = setup();
        let m = milonga();
        outputs.ensure_main(&mut player).unwrap();
        devices.unplug_all(true); // The fake lists no device at all now.
        pull_out(&mut outputs, OutputRole::Main, 1);
        player.on_event(&m, DeckEvent::DeviceLost { output: 1 });
        assert!(!outputs.is_back(OutputRole::Main));
        assert_eq!(
            outputs.resume_main(&m, &mut player),
            Err(DeviceError::Output(OutputError::Disconnected)),
            "\"disconnected\", not \"no device\": the watcher looks again"
        );
        devices.unplug_all(false);
        assert!(outputs.is_back(OutputRole::Main));
    }

    #[test]
    fn a_lost_device_is_looked_for_every_second_then_every_five_then_not() {
        let after = |seconds| look_again_after(Duration::from_secs(seconds));
        assert_eq!(after(0), Some(Duration::from_secs(1)));
        assert_eq!(after(299), Some(Duration::from_secs(1)));
        assert_eq!(after(300), Some(Duration::from_secs(5)));
        assert_eq!(after(599), Some(Duration::from_secs(5)));
        assert_eq!(after(600), None, "after ten minutes, ▶ looks");
    }

    #[test]
    fn after_its_device_is_lost_another_choice_opens() {
        let (mut outputs, devices, mut player, mut preview) = setup();
        let m = milonga();
        outputs.choose(Some("phones".into()), Some("phones".into()));
        outputs.ensure_main(&mut player).unwrap();
        outputs.ensure_preview(&mut preview).unwrap();
        devices.unplug(true);
        player.on_event(&m, DeckEvent::DeviceLost { output: 1 });
        preview.on_event(DeckEvent::DeviceLost { output: 1 });
        pull_out(&mut outputs, OutputRole::Main, 1);
        pull_out(&mut outputs, OutputRole::Preview, 1);
        devices.log();

        // The DJ chooses another device (here the system default).
        outputs.set_main(None, &m, &mut player).unwrap();
        outputs.set_preview(None, &mut preview, false).unwrap();
        assert!(
            !outputs.still_lost(OutputRole::Main, 1),
            "no longer waited for"
        );
        assert!(!outputs.still_lost(OutputRole::Preview, 1));
        devices.unplug(false);
        outputs.resume_main(&m, &mut player).unwrap();
        outputs.resume_preview(&mut preview).unwrap();
        assert_eq!(devices.log(), ["opened default", "opened default"]);
    }

    #[test]
    fn after_its_device_is_lost_the_preview_reopens_only_that_device() {
        let (mut outputs, devices, _, mut preview) = setup();
        outputs.choose(None, Some("phones".into()));
        outputs.ensure_preview(&mut preview).unwrap();
        preview.play("/Music/a.flac").unwrap();
        devices.unplug(true);
        preview.on_event(DeckEvent::DeviceLost { output: 1 });
        pull_out(&mut outputs, OutputRole::Preview, 1);
        devices.log();

        assert_eq!(
            outputs.resume_preview(&mut preview),
            Err(DeviceError::Output(OutputError::Disconnected))
        );
        devices.unplug(false);
        outputs.resume_preview(&mut preview).unwrap();
        assert_eq!(devices.log(), ["opened phones"]);
        assert!(preview.view().unwrap().paused, "where it was, paused");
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
                .set_preview(Some("broken".into()), &mut preview, false)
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
