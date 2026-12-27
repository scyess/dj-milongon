//! The Mac's Open panel choosing folders and audio files together, for the
//! library's "Add Music" (the owner's, 2026-12-26): Tauri's dialog chooses
//! one or the other, and Windows' can't do both (there, the page offers
//! "Add Folder" and "Add Tracks" instead). The only code that opens it; out
//! of the coverage minimum, like `monitor_names.rs` (a dialog the DJ
//! answers, which tests can't).

use tauri::{Runtime, WebviewWindow};

/// Asks, in a sheet on `window` (the one whose "Add Music" was clicked),
/// for folders and audio files to add to the library (several at once);
/// `None` if cancelled. `Err` (why) if the panel couldn't be shown, or on a
/// system without it. Waits as long as the DJ takes: hold no lock.
pub fn choose<R: Runtime>(window: &WebviewWindow<R>) -> Result<Option<Vec<String>>, String> {
    platform::choose(window)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::mpsc::{Sender, channel};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, Message};
    use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel, NSWindow};
    use objc2_foundation::{NSArray, NSString};
    use objc2_uniform_type_identifiers::{UTType, UTTypeFolder};
    use tauri::{Runtime, WebviewWindow};

    use crate::tracks::scan::AUDIO_EXTENSIONS;

    /// The paths chosen (`None`: cancelled), or why the panel didn't show.
    type Answer = Result<Option<Vec<String>>, String>;

    pub fn choose<R: Runtime>(window: &WebviewWindow<R>) -> Answer {
        // AppKit's panels open on the main thread only.
        let (send, receive) = channel();
        let asking = window.clone();
        window
            .run_on_main_thread(move || {
                if let Err(why) = open_sheet(&asking, send.clone()) {
                    let _ = send.send(Err(why));
                }
            })
            .map_err(|err| format!("the main thread couldn't be asked: {err}"))?;
        // The sheet's handler answers once the DJ closes it (or, should the
        // panel go without answering, its sender goes with it).
        receive
            .recv()
            .map_err(|_| "the Open panel didn't answer".to_owned())?
    }

    /// Shows the panel as a sheet on `window`, which returns at once: the
    /// app's event loop goes on meanwhile, so the display and the player
    /// bar keep following the music (a modal panel, `runModal`, would hold
    /// back every message to the pages until it closed). `send` gets the
    /// answer.
    fn open_sheet<R: Runtime>(
        window: &WebviewWindow<R>,
        send: Sender<Answer>,
    ) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        let pointer = window
            .ns_window()
            .map_err(|err| format!("its window isn't there ({err})"))?;
        // SAFETY: Tauri gives the window's own NSWindow, alive while the
        // window is; we're on the main thread, where it may be used, and
        // keep it retained while we do.
        let ns_window: Retained<NSWindow> =
            unsafe { Retained::retain(pointer.cast()) }.ok_or("its window isn't there")?;

        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(true);
        panel.setMessage(Some(&NSString::from_str(
            "Choose folders or files to add to the library.",
        )));
        panel.setPrompt(Some(&NSString::from_str("Add")));
        // Only folders and the audio files the app reads can be chosen (by
        // extension, so one the system doesn't know as audio, .ogg say,
        // still can be). The folders must be among the types too: with a
        // list of types, the panel lets nothing else be chosen, folders
        // included (only opened), whatever `canChooseDirectories` says.
        // SAFETY: a constant of the framework's, set before any code runs.
        let folder = unsafe { UTTypeFolder }.retain();
        let types: Vec<Retained<UTType>> = AUDIO_EXTENSIONS
            .iter()
            .filter_map(|ext| UTType::typeWithFilenameExtension(&NSString::from_str(ext)))
            .chain(std::iter::once(folder))
            .collect();
        panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));

        let answered = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let chosen = (response == NSModalResponseOK).then(|| {
                answered
                    .URLs()
                    .iter()
                    .filter_map(|url| url.path())
                    .map(|path| path.to_string())
                    .collect()
            });
            let _ = send.send(Ok(chosen));
        });
        panel.beginSheetModalForWindow_completionHandler(&ns_window, &handler);
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use tauri::{Runtime, WebviewWindow};

    pub fn choose<R: Runtime>(_window: &WebviewWindow<R>) -> Result<Option<Vec<String>>, String> {
        Err("the Mac's Open panel isn't on this system".to_owned())
    }
}
