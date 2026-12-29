//! How commands fail (`CommandError`), and what the page is told.

use super::*;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Playback(#[from] PlaybackError),
    #[error(transparent)]
    Output(#[from] OutputError),
    #[error(transparent)]
    Device(#[from] DeviceError),
    #[error(transparent)]
    Tags(#[from] TagError),
    #[error("that file isn't in the open milonga or the library")]
    UnknownFile,
    #[error("that column isn't one of the file's tags")]
    NotATag,
    #[error("the library is adding music: wait for it to finish, or cancel it")]
    Importing,
    #[error(transparent)]
    CustomTag(#[from] crate::tracks::metadata::CustomTagError),
    #[error("that file isn't in the open milonga")]
    NotInMilonga,
    #[error("Find BpM is at work already: wait for it, or cancel it")]
    FindingBpm,
    #[error("that saved tanda isn't in the library any more")]
    NoSavedTanda,
    #[error("the library's saved tandas can't be saved now (the library says why)")]
    TandasNotSaved,
    #[error("the tanda couldn't be made ready to drag: {0}")]
    DragFile(std::io::Error),
    #[error("internal error: no folder for dragged tandas")]
    NoDragFolder,
    #[error("the playlist couldn't be written: {0}")]
    Export(std::io::Error),
    #[error("the playlist couldn't be read: {0}")]
    Import(std::io::Error),
    #[error("the equalizer presets' folder couldn't be read: {0}")]
    Presets(std::io::Error),
    #[error("the preset couldn't be saved: {0}")]
    PresetSave(std::io::Error),
    #[error("that playlist lists no files")]
    EmptyPlaylist,
    #[error("that folder isn't there any more")]
    NoFolder,
    #[error("there are no unsaved changes to restore")]
    NoRecovery,
    #[error("display window: {0}")]
    Window(String),
    #[error("the Open panel couldn't be shown: {0}")]
    Picker(String),
    #[error("internal error: a lock was poisoned by an earlier crash")]
    Poisoned,
    #[error("internal error: background task failed: {0}")]
    Task(String),
}

impl CommandError {
    /// A failure of the app itself, not of what the DJ asked for: it's
    /// recorded in the problem log, and the DJ is told where that is.
    pub(super) fn is_internal(&self) -> bool {
        matches!(self, Self::Poisoned | Self::Task(_))
    }
}

/// Tauri sends command errors to the UI as JSON. We send the message string,
/// which the UI shows as-is; `invoke()` rejects its promise with it. An
/// internal error also says where its details are.
impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_internal() {
            serializer.serialize_str(&format!(
                "{self}. Restarting the app should help; Settings → Problem log says where the details are."
            ))
        } else {
            serializer.serialize_str(&self.to_string())
        }
    }
}

/// The command a `blocking` closure belongs to, from its type's name:
/// "dj_milongon::commands::milonga::milonga_open<tauri_runtime_wry::Wry<…>>
/// ::{{closure}}::{{closure}}" → "milonga_open" (type parameters left out).
pub(super) fn command_name<F>() -> String {
    let mut plain = String::new();
    let mut depth = 0;
    for c in std::any::type_name::<F>().chars() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split("::")
        .take_while(|part| !part.starts_with('{'))
        .last()
        .unwrap_or("a command")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::EditError;

    #[test]
    fn errors_serialize_as_their_message() {
        let err = CommandError::Session(SessionError::Edit(EditError::NoSuchTanda(2)));
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#""there is no tanda 3""#
        );
    }

    #[test]
    fn an_internal_error_says_where_its_details_are() {
        let message = serde_json::to_string(&CommandError::Poisoned).unwrap();
        assert!(message.starts_with(r#""internal error: a lock was poisoned"#));
        assert!(message.ends_with(r#"Settings → Problem log says where the details are.""#));
        let task = serde_json::to_string(&CommandError::Task("cancelled".into())).unwrap();
        assert!(task.contains("cancelled. Restarting the app"));
        // What the DJ asked for that couldn't be done isn't the app's own failure.
        assert!(!CommandError::NotInMilonga.is_internal());
    }

    #[test]
    fn a_blocking_closure_is_named_after_its_command() {
        fn name_of<F>(_: F) -> String {
            command_name::<F>()
        }
        assert_eq!(
            name_of(|| ()),
            "a_blocking_closure_is_named_after_its_command"
        );
        assert_eq!(command_name::<u8>(), "u8");
    }

    #[test]
    fn a_generic_command_is_named_without_its_type_parameters() {
        // Commands are generic over Tauri's runtime: their closures' type
        // names carry it, `milonga_open<tauri_runtime_wry::Wry<…>>::{{closure}}`.
        #[allow(clippy::extra_unused_type_parameters, reason = "only its name matters")]
        fn generic_command<T>() -> String {
            fn name_of<F>(_: F) -> String {
                command_name::<F>()
            }
            name_of(|| ())
        }
        assert_eq!(
            generic_command::<Vec<std::collections::HashMap<u8, u8>>>(),
            "generic_command"
        );
    }
}
