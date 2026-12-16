// The app's command names, for `build.rs` and `tests/permissions.rs`.

/// Every command registered in `lib.rs` (`generate_handler!`). Tauri makes
/// an `allow-<command>` permission for each (underscores become dashes),
/// which the capabilities grant. A command missing here can't be allowed,
/// so every call to it is refused; `tests/permissions.rs` checks the lists
/// agree.
///
/// In a file of its own so `build.rs` and the test both load this very list
/// (`include!` pastes a file's code in, like a shared constants class).
pub const COMMANDS: &[&str] = &[
    "app_version",
    "problem_log",
    "milonga_view",
    "milonga_new",
    "milonga_open",
    "milonga_save",
    "recovery_offer",
    "recovery_restore",
    "recovery_discard",
    "recovery_clear",
    "milonga_drop",
    "milonga_edit",
    "milonga_undo",
    "milonga_redo",
    "milonga_write_tags",
    "preferences",
    "preferences_set",
    "audio_volumes",
    "audio_set_volume",
    "cortina_folder",
    "cortina_folder_choose",
    "tag_mapping",
    "tag_mapping_set",
    "track_tags",
    "playback_view",
    "playback_play_from",
    "playback_transport",
    "playback_seek",
    "preview_view",
    "preview_play",
    "preview_control",
    "audio_devices",
    "audio_set_device",
    "display_view",
    "display_setup",
    "display_open",
    "display_close",
    "display_fullscreen",
    "display_is_fullscreen",
    "display_leave_fullscreen",
    "display_look",
];
