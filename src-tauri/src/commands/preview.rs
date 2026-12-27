//! Commands for the preview (the headphones): playing a file, resuming,
//! pausing, stopping, seeking. While the music plays on the device the
//! preview would play on, 🎧 and the preview bar's ▶ ask first.

use super::*;

/// The preview output's state.
#[tauri::command]
pub async fn preview_view<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, |state| Ok(state.preview()?.view())).await
}

/// What `preview_play` or `preview_resume` did.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewStart {
    /// The preview plays (or, a file that won't play, doesn't: `None`).
    Started { view: Option<PreviewView> },
    /// Not started: the music plays, and the preview would play on the
    /// main output's device; the page asks the DJ first.
    SameAsMain,
}

/// Previews a file on the preview output. While the music plays on the
/// device the preview would play on, only once the DJ said so
/// (`allow_same_as_main`, after the page's question).
#[tauri::command]
pub async fn preview_play<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    path: String,
    allow_same_as_main: bool,
) -> Result<PreviewStart, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if !allow_same_as_main && asks_first(&handle, state)? {
            return Ok(PreviewStart::SameAsMain);
        }
        let mut preview = state.preview()?;
        state.outputs()?.ensure_preview(&mut preview)?;
        preview.play(&path)?;
        let view = preview.view();
        // The other window showing a 🎧 (the library's own) follows.
        emit_others(&handle, Some(window.label()), PREVIEW_EVENT, &view);
        Ok(PreviewStart::Started { view })
    })
    .await
}

/// Whether the preview would play on the main output's device while the
/// music plays: the dancers would hear it, so the page asks first, and the
/// main window shows its warning again (`PREVIEW_ASKED_EVENT`, with the
/// devices as they are, whichever window asked).
///
/// It looks as 🎧 or ▶ is pressed, before the preview's lock is taken (the
/// lock order: player, preview, outputs), and lets each lock go at once:
/// holding the player's while a device opens (a Bluetooth headset can take
/// a second) would hold up the main deck's events. Music started a moment
/// later isn't asked about, as the main's ▶ never asks.
fn asks_first<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> Result<bool, CommandError> {
    let main_playing = state.player()?.state() == PlayState::Playing;
    if !main_playing {
        return Ok(false);
    }
    let outputs = state.outputs()?;
    let asks = outputs.preview_shares_main();
    if asks {
        let view = outputs.view();
        drop(outputs);
        emit(app, PREVIEW_ASKED_EVENT, &view);
    }
    Ok(asks)
}

/// Resumes the paused preview (the preview bar's ▶): asking first, as
/// `preview_play` does, while the music plays on the device the preview
/// plays on (`allow_same_as_main`, after the page's question). Reopens its
/// output first if its device was lost.
#[tauri::command]
pub async fn preview_resume<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    allow_same_as_main: bool,
) -> Result<PreviewStart, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if !allow_same_as_main && asks_first(&handle, state)? {
            return Ok(PreviewStart::SameAsMain);
        }
        let mut preview = state.preview()?;
        if let Err(err) = state.outputs()?.resume_preview(&mut preview) {
            // The preview may have changed (a file that won't load again is
            // dropped): the page shows it as it is.
            emit_pages(&handle, PREVIEW_EVENT, &preview.view());
            return Err(err.into());
        }
        preview.resume();
        // No deck event says so: the other window follows.
        let view = preview.view();
        emit_others(&handle, Some(window.label()), PREVIEW_EVENT, &view);
        Ok(PreviewStart::Started { view })
    })
    .await
}

/// The preview's other controls (resuming is `preview_resume`, which may
/// ask first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewAction {
    Pause,
    Stop,
    Seek { ms: u32 },
}

#[tauri::command]
pub async fn preview_control<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    action: PreviewAction,
) -> Result<Option<PreviewView>, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut preview = state.preview()?;
        match action {
            PreviewAction::Pause => preview.pause(),
            PreviewAction::Stop => preview.stop(),
            PreviewAction::Seek { ms } => preview.seek(ms),
        }
        // Paused or stopped, no deck event says so: the other window follows.
        let view = preview.view();
        emit_others(&handle, Some(window.label()), PREVIEW_EVENT, &view);
        Ok(view)
    })
    .await
}
