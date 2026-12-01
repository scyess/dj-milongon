//! Audio output devices: listing them, and opening one with a deck on it.

use std::num::NonZero;
use std::str::FromStr;
use std::sync::mpsc::{Sender, channel};

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::{self, DeviceId};
use rodio::{DeviceSinkBuilder, MixerDeviceSink};
use serde::Serialize;
use thiserror::Error;
use ts_rs::TS;

use super::deck::{Deck, DeckEvent, Format};
use super::player::DeckLink;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioDevice {
    /// Stable across launches; what the settings store.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("no audio output device was found")]
    NoDevice,
    #[error("the audio device can't be opened: {0}")]
    Open(String),
}

/// The output devices currently available.
pub fn output_devices() -> Vec<AudioDevice> {
    let Ok(devices) = cpal::default_host().output_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|device| {
            Some(AudioDevice {
                id: device.id().ok()?.to_string(),
                name: device.description().ok()?.name().to_owned(),
            })
        })
        .collect()
}

/// Most tango collections are CD rips at 44.1 kHz; playing them at that rate
/// avoids resampling (rodio's resampler is basic linear interpolation).
const PREFERRED_RATE: u32 = 44_100;

/// An open device, playing a deck. Dropping it closes the device.
pub struct Output {
    _sink: MixerDeviceSink,
}

/// Opens a device (`None`, or one that's gone: the system default) and
/// starts a deck on it, which reports to `events`.
pub fn open(
    device_id: Option<&str>,
    events: Sender<DeckEvent>,
) -> Result<(Output, DeckLink), OutputError> {
    let host = cpal::default_host();
    let chosen = device_id
        .and_then(|id| DeviceId::from_str(id).ok())
        .and_then(|id| host.device_by_id(&id));
    let device = chosen
        .or_else(|| host.default_output_device())
        .ok_or(OutputError::NoDevice)?;

    let supports_preferred = device.supported_output_configs().is_ok_and(|mut configs| {
        configs.any(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&PREFERRED_RATE))
    });
    let mut builder =
        DeviceSinkBuilder::from_device(device).map_err(|err| OutputError::Open(err.to_string()))?;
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
    Ok((Output { _sink: sink }, DeckLink { commands, format }))
}
