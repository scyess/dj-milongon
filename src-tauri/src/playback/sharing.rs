//! Whether Main and Preview play on one device (milestone 16): the dancers
//! would hear the previews. Pure: given the devices the system lists, its
//! default, and where each output is (open: where it opened; closed: its
//! choice; lost: waiting for its device), it says which device each plays
//! on, and whether they share.
//!
//! "System default" is the device the default is: an output opened on it
//! follows it where the system does (macOS), else stays where it opened
//! (Windows). A chosen device that isn't connected opens on the default
//! (as the opener falls back), so it counts as the default too; but one
//! disconnected while open waits for it, playing nowhere.

use super::outputs::AudioDevice;

/// Whether two devices, by id, are the same: the same id, or on Linux
/// (ALSA) two of the sound server's names for its own default output, which
/// all go to the same place.
pub fn same_device(a: &str, b: &str) -> bool {
    const SOUND_SERVER: [&str; 3] = ["alsa:default", "alsa:pulse", "alsa:pipewire"];
    a == b || (SOUND_SERVER.contains(&a) && SOUND_SERVER.contains(&b))
}

/// Where an opened output plays, as its opener says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenedOn {
    /// This device (chosen; or, on a system whose outputs don't follow the
    /// default, the default it opened on).
    Device(String),
    /// The system default, whichever it is now: it follows it (macOS).
    FollowsDefault,
}

/// An output, as far as its device goes.
#[derive(Debug, Clone, Copy)]
pub enum Placed<'a> {
    /// Open, where it opened.
    Open(&'a OpenedOn),
    /// Closed: it would open on its choice (`None`: the system default).
    Closed(Option<&'a str>),
    /// Its device was disconnected while open: it opens again only on that
    /// device, never on the default (`None`: the system default, any).
    Lost(Option<&'a str>),
}

/// The devices the system lists, and its default now.
pub struct Devices<'a> {
    pub listed: &'a [AudioDevice],
    pub default: Option<&'a AudioDevice>,
}

impl<'a> Devices<'a> {
    fn default_id(&self) -> Option<&'a str> {
        self.default.map(|device| device.id.as_str())
    }

    fn is_listed(&self, id: &str) -> bool {
        self.listed.iter().any(|device| device.id == id)
    }

    /// The device a choice opens on: the chosen one if it's connected, else
    /// the system default (as the opener falls back).
    pub fn opens_on(&self, choice: Option<&'a str>) -> Option<&'a str> {
        choice
            .filter(|chosen| self.is_listed(chosen))
            .or_else(|| self.default_id())
    }

    /// The device an output plays on (open), or would open on (closed, or
    /// lost and its device back).
    pub fn playing_on(&self, placed: Placed<'a>) -> Option<&'a str> {
        match placed {
            Placed::Open(OpenedOn::Device(id)) => Some(id),
            Placed::Open(OpenedOn::FollowsDefault) => self.default_id(),
            Placed::Closed(choice) | Placed::Lost(choice @ None) => self.opens_on(choice),
            // Nowhere until it's back.
            Placed::Lost(Some(chosen)) => self.is_listed(chosen).then_some(chosen),
        }
    }

    /// Whether a preview playing on `preview_on` would play on the main
    /// output's device.
    pub fn joins_main(&self, main: Placed<'a>, preview_on: Option<&str>) -> bool {
        self.playing_on(main)
            .zip(preview_on)
            .is_some_and(|(main, preview)| same_device(main, preview))
    }

    /// A device's name, by id (the default's too).
    fn name_of(&self, id: &str) -> Option<String> {
        self.listed
            .iter()
            .chain(self.default)
            .find(|device| device.id == id)
            .map(|device| device.name.clone())
    }

    /// What the page shows of it: where each output plays, by name; the
    /// device both play on, if they share one; and the preview's choices
    /// (`None`: the system default) that would play on the main's device.
    pub fn sharing(&self, main: Placed<'a>, preview: Placed<'a>) -> Sharing {
        let main_on = self.playing_on(main);
        let preview_on = self.playing_on(preview);
        let shared = self.joins_main(main, preview_on).then(|| {
            main_on
                .and_then(|id| self.name_of(id))
                .unwrap_or_else(|| "the same device".to_owned())
        });
        let same_as_main = std::iter::once(None)
            .chain(self.listed.iter().map(|device| Some(device.id.as_str())))
            .filter(|choice| self.joins_main(main, self.opens_on(*choice)))
            .map(|choice| choice.map(str::to_owned))
            .collect();
        Sharing {
            main_on: main_on.and_then(|id| self.name_of(id)),
            preview_on: preview_on.and_then(|id| self.name_of(id)),
            shared,
            same_as_main,
        }
    }
}

/// See [`Devices::sharing`].
#[derive(Debug, PartialEq, Eq)]
pub struct Sharing {
    pub main_on: Option<String>,
    pub preview_on: Option<String>,
    pub shared: Option<String>,
    pub same_as_main: Vec<Option<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> AudioDevice {
        AudioDevice {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_sound_servers_names_for_its_default_are_one_device() {
        assert!(same_device("coreaudio:abc", "coreaudio:abc"));
        assert!(!same_device("coreaudio:abc", "coreaudio:xyz"));
        assert!(same_device("alsa:default", "alsa:pipewire"));
        assert!(same_device("alsa:pulse", "alsa:default"));
        assert!(!same_device("alsa:default", "alsa:hw:CARD=PCH,DEV=0"));
    }

    #[test]
    fn a_closed_output_opens_on_its_choice_if_connected_else_the_default() {
        let listed = [
            device("speakers", "Speakers"),
            device("phones", "Headphones"),
        ];
        let devices = Devices {
            listed: &listed,
            default: Some(&listed[0]),
        };
        assert_eq!(devices.opens_on(Some("phones")), Some("phones"));
        assert_eq!(devices.opens_on(None), Some("speakers"));
        // Left at home: the opener falls back to the default.
        assert_eq!(devices.opens_on(Some("usb")), Some("speakers"));
        let none = Devices {
            listed: &[],
            default: None,
        };
        assert_eq!(none.opens_on(None), None);
    }

    #[test]
    fn an_open_output_plays_where_it_opened_or_on_the_default_it_follows() {
        let listed = [
            device("speakers", "Speakers"),
            device("phones", "Headphones"),
        ];
        let devices = Devices {
            listed: &listed,
            default: Some(&listed[1]),
        };
        let stayed = OpenedOn::Device("speakers".into());
        assert_eq!(devices.playing_on(Placed::Open(&stayed)), Some("speakers"));
        let follows = OpenedOn::FollowsDefault;
        assert_eq!(devices.playing_on(Placed::Open(&follows)), Some("phones"));
    }

    #[test]
    fn a_lost_output_plays_nowhere_until_its_device_is_back() {
        let listed = [device("speakers", "Speakers")];
        let devices = Devices {
            listed: &listed,
            default: Some(&listed[0]),
        };
        // Its headphones pulled out: not on the speakers (it waits for them).
        let lost = Placed::Lost(Some("phones"));
        assert_eq!(devices.playing_on(lost), None);
        assert_eq!(devices.sharing(Placed::Closed(None), lost).shared, None);
        // Back: there again. On the system default: whichever it is now.
        let back = [
            device("speakers", "Speakers"),
            device("phones", "Headphones"),
        ];
        let devices = Devices {
            listed: &back,
            default: Some(&back[0]),
        };
        assert_eq!(devices.playing_on(lost), Some("phones"));
        assert_eq!(devices.playing_on(Placed::Lost(None)), Some("speakers"));
    }

    #[test]
    fn says_where_each_plays_which_device_they_share_and_which_choices_join_the_main() {
        let listed = [
            device("speakers", "Speakers"),
            device("phones", "Headphones"),
        ];
        let devices = Devices {
            listed: &listed,
            default: Some(&listed[0]),
        };
        let main = Placed::Closed(None);
        // The preview's headphones left at home: on the speakers too.
        assert_eq!(
            devices.sharing(main, Placed::Closed(Some("usb"))),
            Sharing {
                main_on: Some("Speakers".into()),
                preview_on: Some("Speakers".into()),
                shared: Some("Speakers".into()),
                same_as_main: vec![None, Some("speakers".into())],
            }
        );
        let apart = devices.sharing(main, Placed::Closed(Some("phones")));
        assert_eq!(apart.shared, None);
        assert_eq!(apart.preview_on.as_deref(), Some("Headphones"));
    }
}
