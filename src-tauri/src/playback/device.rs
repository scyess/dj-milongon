//! The real audio devices, through cpal and rodio. The only code that
//! touches sound hardware; everything else uses [`OutputOpener`].

use std::num::NonZero;
use std::str::FromStr;
use std::sync::mpsc::{Sender, channel};

use rodio::DeviceSinkBuilder;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::{self, DeviceId};

use super::control::DeckLink;
use super::deck::{Deck, DeckEvent, Format, OutputId};
use super::outputs::{AudioDevice, Opened, Output, OutputError, OutputOpener};
use super::sharing::OpenedOn;

/// Most tango collections are CD rips at 44.1 kHz; playing them at that rate
/// avoids resampling (rodio's resampler is basic linear interpolation).
const PREFERRED_RATE: u32 = 44_100;

/// What a device's error was, for the problem log: its kind only (cpal's
/// own text may carry the system's message, or a device's name).
fn trouble(kind: cpal::ErrorKind) -> &'static str {
    use cpal::ErrorKind::*;
    match kind {
        DeviceBusy => "the device is busy",
        Xrun => "the audio was interrupted (the computer was too busy)",
        StreamInvalidated => "the device's stream stopped (its format or the default changed)",
        HostUnavailable => "the audio system is unavailable",
        PermissionDenied => "the system denied access to the device",
        ResourceExhausted => "the system ran out of audio resources",
        _ => "the device reported an error",
    }
}

/// The computer's output devices.
pub struct SystemDevices;

/// A device's id and name, as the page lists it.
fn described(device: &cpal::Device) -> Option<AudioDevice> {
    Some(AudioDevice {
        id: device.id().ok()?.to_string(),
        name: device.description().ok()?.name().to_owned(),
    })
}

impl OutputOpener for SystemDevices {
    fn devices(&self) -> Vec<AudioDevice> {
        let Ok(devices) = cpal::default_host().output_devices() else {
            return Vec::new();
        };
        devices.filter_map(|device| described(&device)).collect()
    }

    fn default_device(&self) -> Option<AudioDevice> {
        described(&cpal::default_host().default_output_device()?)
    }

    /// Opens a device (`None`, or one that's gone: the system default) and
    /// starts a deck on it.
    fn open(
        &self,
        device_id: Option<&str>,
        events: Sender<DeckEvent>,
        output: OutputId,
    ) -> Result<Opened, OutputError> {
        let host = cpal::default_host();
        let chosen = device_id
            .and_then(|id| DeviceId::from_str(id).ok())
            .and_then(|id| host.device_by_id(&id).map(|device| (device, id)));
        // Where it plays: the chosen device; else (none chosen, or not
        // connected) the system default, which on macOS it follows
        // (`DevicesChanged`); on Windows it stays where it opened; on Linux
        // (ALSA) its "default" is the sound server's, the same id whichever
        // it is. (A default whose id can't be read: taken as following it,
        // the nearest guess.)
        let (device, on) = match chosen {
            Some((device, id)) => (device, OpenedOn::Device(id.to_string())),
            None => {
                let device = host.default_output_device().ok_or(OutputError::NoDevice)?;
                let on = match device.id() {
                    Ok(id) if !cfg!(target_os = "macos") => OpenedOn::Device(id.to_string()),
                    _ => OpenedOn::FollowsDefault,
                };
                (device, on)
            }
        };

        let supports_preferred = device.supported_output_configs().is_ok_and(|mut configs| {
            configs.any(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&PREFERRED_RATE))
        });
        // The device's errors reach the controller like the deck's events:
        // rodio would only print them.
        let errors = events.clone();
        let mut builder = DeviceSinkBuilder::from_device(device)
            .map_err(|err| OutputError::Open(err.to_string()))?
            // Called on the audio system's thread, possibly its real-time
            // one: no allocation, no lock (`Sender::send` takes neither).
            .with_error_callback(move |err: cpal::Error| {
                let event = match err.kind() {
                    // Unplugged, or switched off: this stream is dead.
                    cpal::ErrorKind::DeviceNotAvailable => DeckEvent::DeviceLost { output },
                    // macOS: the system default moved (headphones plugged in
                    // or out), and the stream followed it: the page's pickers
                    // follow.
                    cpal::ErrorKind::DeviceChanged => DeckEvent::DevicesChanged,
                    // Windows: the default changed, and the music stays on
                    // the old device (see docs/PLAN.md): the pickers follow,
                    // and the problem log has it.
                    cpal::ErrorKind::StreamInvalidated => {
                        let _ = errors.send(DeckEvent::DevicesChanged);
                        DeckEvent::OutputTrouble(trouble(cpal::ErrorKind::StreamInvalidated))
                    }
                    kind => DeckEvent::OutputTrouble(trouble(kind)),
                };
                // Nobody listening: the app is closing.
                let _ = errors.send(event);
            });
        if supports_preferred && let Some(rate) = NonZero::new(PREFERRED_RATE) {
            builder = builder.with_sample_rate(rate);
        }
        let mut sink = builder
            .open_sink_or_fallback()
            .map_err(|err| OutputError::Open(err.to_string()))?;
        sink.log_on_drop(false);

        let format = Format {
            channels: sink.config().channel_count(),
            rate: sink.config().sample_rate(),
        };
        let (commands, deck_commands) = channel();
        sink.mixer().add(Deck::new(format, deck_commands, events));
        Ok(Opened {
            output: Output::new(sink),
            deck: DeckLink { commands, format },
            on,
        })
    }
}
