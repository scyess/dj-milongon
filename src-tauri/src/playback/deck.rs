//! The deck: the audio source that one output plays, forever.
//!
//! Each output (main, preview) has one deck, added once to the device's
//! mixer. rodio pulls samples from it on the audio thread; it plays the
//! current file, then the queued next one, with no gap unless asked for. It
//! inserts gap silence and runs the fade itself, so timing is exact to the
//! sample, whatever the UI or the controller thread are doing.
//!
//! The controller talks to it through channels, never shared memory: it sends
//! [`DeckCommand`]s and receives [`DeckEvent`]s. (Like two Java threads
//! exchanging messages through `BlockingQueue`s, without any locks.)

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rodio::source::UniformSourceIterator;
use rodio::{ChannelCount, Sample, SampleRate, Source};

use super::eq::{EqFilter, EqLevels};
use super::mix::ChannelMix;

/// Decoded audio, already converted to the deck's channel count and rate.
pub type Audio = Box<dyn Source + Send>;

/// Converts any source to the deck's format.
pub fn uniform(source: impl Source + Send + 'static, format: Format) -> Audio {
    Box::new(UniformSourceIterator::new(
        source,
        format.channels,
        format.rate,
    ))
}

/// The output's channel count and sample rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub channels: ChannelCount,
    pub rate: SampleRate,
}

impl Format {
    fn frames(self, duration: Duration) -> u64 {
        (duration.as_secs_f64() * f64::from(self.rate.get())).round() as u64
    }

    fn millis(self, frames: u64) -> u64 {
        frames * 1000 / u64::from(self.rate.get())
    }
}

/// Identifies one thing the controller asked the deck to play, so events can
/// be matched to it. (The same file can be played twice; tokens never repeat.)
pub type Token = u64;

pub enum DeckCommand {
    /// Plays `audio` now, dropping whatever was playing or queued.
    Play {
        token: Token,
        audio: Audio,
    },
    /// What to play when the current audio ends (`None` = stop there), and
    /// how much silence to put before it.
    Queue(Option<Queued>),
    Pause,
    Resume,
    /// Stops and drops everything.
    Stop,
    /// Moves within the current audio.
    Seek(Duration),
    /// Fades the current audio out over `over`, then plays `then_silence`,
    /// then starts the queued audio (without its own gap).
    Fade {
        over: Duration,
        then_silence: Duration,
    },
    /// Sets the output's volume, as a gain from 0 (silent) to 1 (as
    /// recorded). The deck glides to it over [`VOLUME_GLIDE`], so moving the
    /// volume slider never clicks.
    Volume(f32),
    /// Sets the equalizer's levels, as heard (flat when it's off). It
    /// glides to them, so a slider moved never clicks.
    Equalizer(EqLevels),
}

/// How often the deck says where it is while playing (the owner's call,
/// 2026-12-18: four, not ten; the page shows whole seconds). Commands are
/// checked more often, on their own count (`until_poll`).
pub const POSITIONS_A_SECOND: u64 = 4;

/// How often the deck says the sound is clipping, at most, while it goes
/// on (the page's light stays lit a moment after the last).
pub const CLIP_REPORTS_A_SECOND: u64 = 4;

/// How long the deck takes to move from one volume to another, at most.
pub const VOLUME_GLIDE: Duration = Duration::from_millis(30);

pub struct Queued {
    pub token: Token,
    pub audio: Audio,
    pub gap: Duration,
}

/// Numbers each opening of an output's device, so a report from a device
/// since replaced is told apart (`DeckEvent::DeviceLost`).
pub type OutputId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckEvent {
    /// The audio for `token` started (after any gap or silence before it).
    Started { token: Token },
    /// Played up to `ms` (sent [`POSITIONS_A_SECOND`] times a second while playing).
    Position { token: Token, ms: u64 },
    /// The audio for `token` ended, or was faded out.
    Finished { token: Token },
    /// The device opened as `output` is gone (unplugged): its deck no
    /// longer plays, nor takes commands. Sent by the device, not the deck.
    DeviceLost { output: OutputId },
    /// The device reported other trouble, of this kind; playback may carry
    /// on. For the problem log. (A fixed text: it's made on the audio
    /// thread, which mustn't allocate, and names no device.)
    OutputTrouble(&'static str),
    /// The sound sent to the device went past full scale (after the
    /// equalizer and the volume): it's distorted. Sent at most
    /// [`CLIP_REPORTS_A_SECOND`] times a second while it goes on.
    Clipping,
    /// The devices may have changed: the output followed the system
    /// default to another device (macOS), or the default changed while it
    /// stays where it was (Windows). The page's pickers follow. Sent by the
    /// device, not the deck.
    DevicesChanged,
}

struct Current {
    token: Token,
    audio: Audio,
    /// Frames played so far: the position.
    frames: u64,
}

/// A fade in progress: the gain drops from 1 to 0 over `total` frames.
struct Fade {
    done: u64,
    total: u64,
    then_silence: u64,
}

impl Fade {
    /// A squared curve: it sounds more even than a straight line, which seems
    /// to hold and then drop suddenly at the end.
    fn gain(&self) -> f32 {
        let left = 1.0 - (self.done as f32 / self.total.max(1) as f32);
        left * left
    }
}

pub struct Deck {
    format: Format,
    commands: Receiver<DeckCommand>,
    events: Sender<DeckEvent>,
    current: Option<Current>,
    queued: Option<Queued>,
    /// Frames of silence still to play before the queued audio starts.
    silence: u64,
    paused: bool,
    fade: Option<Fade>,
    /// The next sample's channel: state only changes between frames.
    channel: u16,
    /// Frames until the next command check and position report.
    until_poll: u64,
    until_report: u64,
    /// The volume now (a gain), gliding toward `volume_target`.
    volume: f32,
    volume_target: f32,
    /// How far the volume may move in one frame.
    volume_step: f32,
    /// The equalizer, after the fade, then its balance and mono, then the
    /// volume.
    eq: EqFilter,
    mix: ChannelMix,
    /// The frame being played: made whole at its first sample (mono needs
    /// both sides at once), handed out a sample at a time.
    frame: Vec<Sample>,
    /// Frames until clipping may be reported again.
    until_clip_report: u64,
}

/// Commands are checked every this many frames (about 10 ms at 48 kHz).
/// Tests check every frame, so they can say exactly when a command applies.
#[cfg(not(test))]
const POLL_FRAMES: u64 = 512;
#[cfg(test)]
const POLL_FRAMES: u64 = 1;

impl Deck {
    pub fn new(format: Format, commands: Receiver<DeckCommand>, events: Sender<DeckEvent>) -> Self {
        Self {
            format,
            commands,
            events,
            current: None,
            queued: None,
            silence: 0,
            paused: false,
            fade: None,
            channel: 0,
            until_poll: 0,
            until_report: 0,
            volume: 1.0,
            volume_target: 1.0,
            volume_step: 1.0 / (format.frames(VOLUME_GLIDE).max(1) as f32),
            eq: EqFilter::new(usize::from(format.channels.get()), format.rate.get()),
            mix: ChannelMix::new(usize::from(format.channels.get()), format.rate.get()),
            frame: vec![0.0; usize::from(format.channels.get())],
            until_clip_report: 0,
        }
    }

    fn send(&self, event: DeckEvent) {
        // The controller is gone only while the app shuts down.
        let _ = self.events.send(event);
    }

    fn poll(&mut self) {
        // Until the queue is empty (or the controller is gone, at shutdown).
        while let Ok(command) = self.commands.try_recv() {
            self.handle(command);
        }
    }

    fn handle(&mut self, command: DeckCommand) {
        match command {
            DeckCommand::Play { token, audio } => {
                self.queued = None;
                self.fade = None;
                self.silence = 0;
                self.paused = false;
                self.start(token, audio);
            }
            DeckCommand::Queue(queued) => {
                // Arriving while idle (the current audio already ended): its
                // gap still applies, counted from now.
                if self.current.is_none()
                    && self.silence == 0
                    && let Some(q) = &queued
                {
                    self.silence = self.format.frames(q.gap);
                }
                self.queued = queued;
            }
            DeckCommand::Pause => self.paused = true,
            DeckCommand::Resume => self.paused = false,
            DeckCommand::Stop => {
                self.current = None;
                self.queued = None;
                self.fade = None;
                self.silence = 0;
                self.paused = false;
            }
            DeckCommand::Seek(to) => {
                if let Some(current) = &mut self.current {
                    // A failed seek leaves the audio where it was.
                    if current.audio.try_seek(to).is_ok() {
                        current.frames = self.format.frames(to);
                        self.until_report = 0;
                    }
                }
            }
            DeckCommand::Volume(gain) => {
                // Not a number: ignored (it would silence everything after).
                if !gain.is_finite() {
                    return;
                }
                self.volume_target = gain.clamp(0.0, 1.0);
                // Nothing to hear: no need to glide.
                if self.current.is_none() || self.paused {
                    self.volume = self.volume_target;
                }
            }
            DeckCommand::Equalizer(levels) => {
                self.eq.set(levels);
                self.mix.set(levels.balance, levels.mono);
            }
            DeckCommand::Fade { over, then_silence } => {
                if self.current.is_some() {
                    self.fade = Some(Fade {
                        done: 0,
                        total: self.format.frames(over),
                        then_silence: self.format.frames(then_silence),
                    });
                }
            }
        }
    }

    fn start(&mut self, token: Token, audio: Audio) {
        self.current = Some(Current {
            token,
            audio,
            frames: 0,
        });
        self.until_report = 0;
        self.send(DeckEvent::Started { token });
    }

    /// The current audio ended (or was faded out): queue up what's next.
    fn finish(&mut self, silence: Option<u64>) {
        if let Some(done) = self.current.take() {
            self.send(DeckEvent::Finished { token: done.token });
        }
        self.fade = None;
        self.silence = match silence {
            Some(frames) => frames,
            None => self
                .queued
                .as_ref()
                .map_or(0, |q| self.format.frames(q.gap)),
        };
    }

    /// Called at the start of every frame: the only place state changes.
    fn begin_frame(&mut self) {
        if self.until_poll == 0 {
            self.poll();
            self.until_poll = POLL_FRAMES;
        }
        self.until_poll -= 1;
        let glide = self.volume_target - self.volume;
        if glide.abs() <= self.volume_step {
            self.volume = self.volume_target; // exactly there
        } else {
            self.volume += glide.signum() * self.volume_step;
        }
        self.eq.begin_frame();
        self.mix.begin_frame();
        self.until_clip_report = self.until_clip_report.saturating_sub(1);
        if self.paused {
            return;
        }

        if self.current.is_none() {
            if self.silence > 0 {
                self.silence -= 1;
            } else if let Some(next) = self.queued.take() {
                self.start(next.token, next.audio);
            }
        }

        if let Some(fade) = &mut self.fade {
            fade.done += 1;
            // The last frame of the fade has no volume left: it's silent.
            if fade.done >= fade.total {
                let then_silence = fade.then_silence;
                self.finish(Some(then_silence));
            }
        }

        if let Some(current) = &mut self.current {
            if self.until_report == 0 {
                let event = DeckEvent::Position {
                    token: current.token,
                    ms: self.format.millis(current.frames),
                };
                self.until_report = u64::from(self.format.rate.get()) / POSITIONS_A_SECOND;
                // `self.send()` would borrow all of `self`, but `current`
                // still borrows `self.current`; using the field directly
                // borrows only `self.events`, which doesn't overlap.
                let _ = self.events.send(event);
            }
            self.until_report -= 1;
            current.frames += 1;
        }
    }
}

impl Deck {
    /// The next frame, whole: each channel's sample from the audio, through
    /// the equalizer, its balance and mono, and the volume.
    fn make_frame(&mut self) {
        for channel in 0..self.frame.len() {
            let sample = self.read(channel == 0);
            // Silence too: a filter's ring dies away rather than stopping dead.
            self.frame[channel] = self.eq.process(channel, sample);
        }
        self.mix.process(&mut self.frame);
        let mut clipped = false;
        for sample in &mut self.frame {
            *sample *= self.volume;
            clipped |= sample.abs() > 1.0;
        }
        // Past full scale, the device cuts it off: distorted.
        if clipped && self.until_clip_report == 0 {
            self.send(DeckEvent::Clipping);
            self.until_clip_report = u64::from(self.format.rate.get()) / CLIP_REPORTS_A_SECOND;
        }
    }

    /// The current audio's next sample (faded, if fading), or silence.
    fn read(&mut self, first_of_frame: bool) -> Sample {
        if self.paused {
            return 0.0;
        }
        let Some(current) = &mut self.current else {
            return 0.0;
        };
        match current.audio.next() {
            Some(s) => s * self.fade.as_ref().map_or(1.0, Fade::gain),
            // Audio ends between frames; if it ended mid-frame, the rest of
            // the frame is silent.
            None if first_of_frame => {
                self.finish(None);
                // Start the next audio within this same frame, if there's
                // no gap: back to back, sample-accurate.
                if self.silence == 0 {
                    if let Some(next) = self.queued.take() {
                        self.start(next.token, next.audio);
                        if let Some(current) = &mut self.current {
                            current.frames = 1;
                            return current.audio.next().unwrap_or(0.0);
                        }
                    }
                } else {
                    // This frame is the first of the gap.
                    self.silence -= 1;
                }
                0.0
            }
            None => 0.0,
        }
    }
}

impl Iterator for Deck {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if self.channel == 0 {
            self.begin_frame();
            self.make_frame();
        }
        let sample = self.frame.get(usize::from(self.channel)).copied();
        self.channel = (self.channel + 1) % self.format.channels;
        // A deck never ends: it outputs silence when there's nothing to play.
        Some(sample.unwrap_or(0.0))
    }
}

impl Source for Deck {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.format.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.format.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use rodio::buffer::SamplesBuffer;

    use super::*;

    /// Mono at 1 kHz: one frame per millisecond, so frames are easy to count.
    const FORMAT: Format = Format {
        channels: NonZero::new(1).unwrap(),
        rate: NonZero::new(1000).unwrap(),
    };

    struct Rig {
        deck: Deck,
        commands: Sender<DeckCommand>,
        events: Receiver<DeckEvent>,
    }

    fn rig() -> Rig {
        let (commands, command_rx) = channel();
        let (event_tx, events) = channel();
        Rig {
            deck: Deck::new(FORMAT, command_rx, event_tx),
            commands,
            events,
        }
    }

    /// `frames` samples, all `value`.
    fn tone(value: f32, frames: usize) -> Audio {
        Box::new(SamplesBuffer::new(
            FORMAT.channels,
            FORMAT.rate,
            vec![value; frames],
        ))
    }

    impl Rig {
        fn send(&self, command: DeckCommand) {
            self.commands.send(command).unwrap();
        }

        fn take(&mut self, n: usize) -> Vec<f32> {
            (&mut self.deck).take(n).collect()
        }

        /// Events other than position reports.
        fn changes(&self) -> Vec<DeckEvent> {
            self.events
                .try_iter()
                .filter(|e| !matches!(e, DeckEvent::Position { .. }))
                .collect()
        }
    }

    #[test]
    fn plays_at_the_volume_set_gliding_to_a_new_one() {
        let mut rig = rig();
        // Set before anything plays: it applies at once.
        rig.send(DeckCommand::Volume(0.5));
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.8, 100),
        });
        assert_eq!(rig.take(2), [0.4, 0.4]);

        // While playing, it glides: silent to full takes 30 frames (30 ms
        // at 1 kHz), so from 0.5 to 0 takes 15.
        rig.send(DeckCommand::Volume(0.0));
        let gliding = rig.take(20);
        assert!(
            (gliding[0] - 0.8 * (0.5 - 1.0 / 30.0)).abs() < 1e-6,
            "{gliding:?}"
        );
        assert!(
            gliding.windows(2).all(|w| w[1] <= w[0]),
            "only down: {gliding:?}"
        );
        assert!(gliding[13] > 0.0, "not silent yet: {gliding:?}");
        assert!(gliding[15..].iter().all(|&s| s == 0.0), "{gliding:?}");

        // Out of range is held to silent..as recorded.
        rig.send(DeckCommand::Pause);
        rig.send(DeckCommand::Volume(3.0));
        rig.send(DeckCommand::Resume);
        assert_eq!(rig.take(1), [0.8]);
    }

    #[test]
    fn plays_through_the_equalizer_gliding_to_its_levels_and_back() {
        let mut rig = rig();
        rig.send(DeckCommand::Equalizer(EqLevels {
            preamp: -6.0,
            ..EqLevels::FLAT
        }));
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.8, 300),
        });
        let turned_down = rig.take(100);
        assert!(
            turned_down.windows(2).all(|w| w[1] <= w[0]),
            "a glide down: {turned_down:?}"
        );
        assert!((turned_down[99] - 0.8 * 10f32.powf(-6.0 / 20.0)).abs() < 1e-4);
        // Off (flat): back as recorded, exactly.
        rig.send(DeckCommand::Equalizer(EqLevels::FLAT));
        assert_eq!(rig.take(100)[99], 0.8);
    }

    #[test]
    fn says_when_the_sound_clips_four_times_a_second_at_most() {
        let mut rig = rig();
        let clips = |rig: &Rig| {
            rig.changes()
                .into_iter()
                .filter(|e| *e == DeckEvent::Clipping)
                .count()
        };
        // Full scale isn't clipping.
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(1.0, 100),
        });
        rig.take(100);
        assert_eq!(clips(&rig), 0);
        // A recording past it (a decoded loud master), with no equalizer: too.
        rig.send(DeckCommand::Play {
            token: 3,
            audio: tone(1.05, 10),
        });
        rig.take(10);
        assert_eq!(clips(&rig), 1);
        rig.take(300);

        // Boosted past it: said at once, then every quarter of a second.
        rig.send(DeckCommand::Equalizer(EqLevels {
            preamp: 6.0,
            ..EqLevels::FLAT
        }));
        rig.send(DeckCommand::Play {
            token: 2,
            audio: tone(0.9, 2000),
        });
        rig.take(600);
        assert_eq!(clips(&rig), 3, "about 0, 250 and 500 ms in");

        // Turned down by the volume: no longer.
        rig.send(DeckCommand::Volume(0.5));
        rig.take(400);
        rig.changes();
        rig.take(1000);
        assert_eq!(clips(&rig), 0);
    }

    #[test]
    fn the_volume_holds_across_items_and_pauses() {
        let mut rig = rig();
        rig.send(DeckCommand::Volume(0.5));
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.8, 2),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.4, 2),
            gap: Duration::ZERO,
        })));
        // The next item, started back to back mid-frame, is turned down too.
        assert_eq!(rig.take(4), [0.4, 0.4, 0.2, 0.2]);

        // A glide under way when Pause comes ends while paused: Resume plays
        // at the new volume. A volume that isn't a number is ignored.
        rig.send(DeckCommand::Play {
            token: 3,
            audio: tone(0.8, 100),
        });
        rig.take(1);
        rig.send(DeckCommand::Volume(1.0));
        rig.send(DeckCommand::Pause);
        rig.take(30);
        rig.send(DeckCommand::Volume(f32::NAN));
        rig.send(DeckCommand::Resume);
        assert_eq!(rig.take(1), [0.8]);
    }

    #[test]
    fn plays_silence_when_idle() {
        let mut rig = rig();
        assert_eq!(rig.take(3), [0.0; 3]);
    }

    #[test]
    fn plays_the_queued_audio_right_after_the_current_one() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 3),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.25, 2),
            gap: Duration::ZERO,
        })));
        assert_eq!(rig.take(6), [0.5, 0.5, 0.5, 0.25, 0.25, 0.0]);
        assert_eq!(
            rig.changes(),
            [
                DeckEvent::Started { token: 1 },
                DeckEvent::Finished { token: 1 },
                DeckEvent::Started { token: 2 },
                DeckEvent::Finished { token: 2 },
            ]
        );
    }

    #[test]
    fn puts_the_gap_between_the_current_and_the_queued_audio() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 2),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.25, 1),
            gap: Duration::from_millis(3),
        })));
        assert_eq!(rig.take(7), [0.5, 0.5, 0.0, 0.0, 0.0, 0.25, 0.0]);
    }

    #[test]
    fn a_new_queue_replaces_the_old_one() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 1),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.25, 1),
            gap: Duration::ZERO,
        })));
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 3,
            audio: tone(0.75, 1),
            gap: Duration::ZERO,
        })));
        assert_eq!(rig.take(3), [0.5, 0.75, 0.0]);
    }

    #[test]
    fn stops_at_the_end_when_nothing_is_queued() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 2),
        });
        assert_eq!(rig.take(4), [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(
            rig.changes(),
            [
                DeckEvent::Started { token: 1 },
                DeckEvent::Finished { token: 1 },
            ]
        );
    }

    #[test]
    fn pausing_holds_the_position_and_outputs_silence() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 3),
        });
        assert_eq!(rig.take(1), [0.5]);
        rig.send(DeckCommand::Pause);
        assert_eq!(rig.take(3), [0.0; 3]);
        rig.send(DeckCommand::Resume);
        assert_eq!(
            rig.take(3),
            [0.5, 0.5, 0.0],
            "the two frames that were left"
        );
    }

    #[test]
    fn a_fade_lowers_the_volume_to_nothing_then_plays_silence_then_the_next() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(1.0, 100),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.5, 1),
            // A fade replaces the queued audio's gap with its own silence.
            gap: Duration::from_millis(50),
        })));
        rig.send(DeckCommand::Fade {
            over: Duration::from_millis(4),
            then_silence: Duration::from_millis(2),
        });
        let out = rig.take(8);
        assert_eq!(out[..3], [0.5625, 0.25, 0.0625], "(3/4)², (2/4)², (1/4)²");
        assert_eq!(out[3], 0.0, "the end of the fade");
        assert_eq!(out[4..6], [0.0, 0.0], "then 2 ms of silence");
        assert_eq!(
            out[6..8],
            [0.5, 0.0],
            "then the next audio, without its gap"
        );
        assert_eq!(
            rig.changes(),
            [
                DeckEvent::Started { token: 1 },
                DeckEvent::Finished { token: 1 },
                DeckEvent::Started { token: 2 },
                DeckEvent::Finished { token: 2 },
            ]
        );
    }

    #[test]
    fn stop_drops_everything() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(0.5, 10),
        });
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.25, 10),
            gap: Duration::ZERO,
        })));
        rig.send(DeckCommand::Stop);
        assert_eq!(rig.take(20), [0.0; 20]);
    }

    #[test]
    fn reports_the_position_four_times_a_second() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 7,
            audio: tone(0.5, 600),
        });
        rig.take(600);
        let positions: Vec<u64> = rig
            .events
            .try_iter()
            .filter_map(|e| match e {
                DeckEvent::Position { token: 7, ms } => Some(ms),
                _ => None,
            })
            .collect();
        assert_eq!(positions, [0, 250, 500]);
    }

    #[test]
    fn plays_through_the_balance_and_mono_after_the_equalizer() {
        let stereo = Format {
            channels: NonZero::new(2).unwrap(),
            rate: NonZero::new(1000).unwrap(),
        };
        let (commands, command_rx) = channel();
        let (event_tx, _events) = channel();
        let mut deck = Deck::new(stereo, command_rx, event_tx);
        let frames = [0.8, 0.0].repeat(200);
        commands
            .send(DeckCommand::Play {
                token: 1,
                audio: Box::new(SamplesBuffer::new(stereo.channels, stereo.rate, frames)),
            })
            .unwrap();
        commands
            .send(DeckCommand::Equalizer(EqLevels {
                balance: 50.0,
                mono: true,
                ..EqLevels::FLAT
            }))
            .unwrap();
        commands.send(DeckCommand::Volume(0.5)).unwrap();
        let heard: Vec<f32> = (&mut deck).take(200).collect();
        // After the glide: the middle (0.4) on both, the left at half, and
        // the volume (half).
        assert_eq!(heard[198..], [0.1, 0.2]);
    }

    #[test]
    fn stereo_audio_switches_only_between_frames() {
        let stereo = Format {
            channels: NonZero::new(2).unwrap(),
            rate: NonZero::new(1000).unwrap(),
        };
        let (commands, command_rx) = channel();
        let (event_tx, _events) = channel();
        let mut deck = Deck::new(stereo, command_rx, event_tx);
        let left_right = |l: f32, r: f32| -> Audio {
            Box::new(SamplesBuffer::new(stereo.channels, stereo.rate, vec![l, r]))
        };
        commands
            .send(DeckCommand::Play {
                token: 1,
                audio: left_right(0.1, 0.2),
            })
            .unwrap();
        commands
            .send(DeckCommand::Queue(Some(Queued {
                token: 2,
                audio: left_right(0.3, 0.4),
                gap: Duration::ZERO,
            })))
            .unwrap();
        let out: Vec<f32> = (&mut deck).take(6).collect();
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4, 0.0, 0.0]);
    }

    /// `frames` samples counting up by 0.001: the value says where it is.
    fn ramp(frames: usize) -> Audio {
        Box::new(SamplesBuffer::new(
            FORMAT.channels,
            FORMAT.rate,
            (0..frames).map(|i| i as f32 / 1000.0).collect::<Vec<_>>(),
        ))
    }

    #[test]
    fn seeks_within_the_current_audio_and_reports_the_new_position() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: ramp(1000),
        });
        rig.take(10);
        rig.events.try_iter().for_each(drop);

        rig.send(DeckCommand::Seek(Duration::from_millis(500)));
        let after = rig.take(2);
        assert!((after[0] - 0.5).abs() < 0.002, "{after:?}");
        let reported: Vec<u64> = rig
            .events
            .try_iter()
            .filter_map(|e| match e {
                DeckEvent::Position { token: 1, ms } => Some(ms),
                _ => None,
            })
            .collect();
        assert!(
            reported.first().is_some_and(|ms| (500..=502).contains(ms)),
            "reported right away: {reported:?}"
        );
    }

    #[test]
    fn seeking_with_nothing_playing_does_nothing() {
        let mut rig = rig();
        rig.send(DeckCommand::Seek(Duration::from_millis(500)));
        assert_eq!(rig.take(3), [0.0; 3]);
        assert!(rig.changes().is_empty());
    }

    #[test]
    fn a_queued_item_arriving_after_the_end_still_gets_its_gap() {
        let mut rig = rig();
        rig.send(DeckCommand::Play {
            token: 1,
            audio: tone(1.0, 2),
        });
        assert_eq!(rig.take(4), [1.0, 1.0, 0.0, 0.0], "ended, now idle");
        rig.send(DeckCommand::Queue(Some(Queued {
            token: 2,
            audio: tone(0.5, 2),
            gap: Duration::from_millis(3),
        })));
        assert_eq!(rig.take(6), [0.0, 0.0, 0.0, 0.5, 0.5, 0.0]);
    }
}
