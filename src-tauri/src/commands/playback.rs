//! Commands for the main output and the preview, the audio devices, and
//! the deck-event loops that follow them.

use std::time::Instant;

use super::display::follow_display;
use super::equalizer::tell_clipping;
use super::*;

/// Receives the decks' events (position, started, finished) and keeps the
/// controllers and the UI up to date. Runs for the life of the app, on two
/// plain threads that sleep until an event arrives. An event that can't be
/// handled is recorded in the problem log; for the main deck, the DJ is
/// also told playback may no longer be followed (`PlaybackView::behind`).
pub fn run_event_loops<R: Runtime>(app: &AppHandle<R>, events: DeckEvents) {
    let main_app = app.clone();
    std::thread::spawn(move || {
        let state = main_app.state::<AppState>();
        problems::follow(
            events.main,
            "playback events",
            state.problems(),
            |event| {
                if matches!(event, DeckEvent::Clipping) {
                    tell_clipping(&main_app, OutputRole::Main);
                    return Ok(());
                }
                if matches!(event, DeckEvent::Rerouted) {
                    return tell_devices(&main_app, state.inner());
                }
                let session = state.session()?;
                let mut player = state.player()?;
                if !output_trouble(&main_app, state.inner(), OutputRole::Main, &event)? {
                    return Ok(());
                }
                if player.on_event(session.milonga(), event) {
                    let view = state.playback_view(&player, session.milonga());
                    emit(&main_app, PLAYBACK_EVENT, &view);
                    follow_display(&main_app, state.inner(), &session, &view, false)?;
                }
                #[cfg(debug_assertions)]
                if state.test_problem {
                    return Err(CommandError::Task(
                        "DJ_MILONGON_TEST_PROBLEM: this event failed on purpose".into(),
                    ));
                }
                Ok::<_, CommandError>(())
            },
            || fell_behind(&main_app, state.inner()),
        );
    });

    let preview_app = app.clone();
    std::thread::spawn(move || {
        let state = preview_app.state::<AppState>();
        problems::follow(
            events.preview,
            "preview events",
            state.problems(),
            |event| {
                if matches!(event, DeckEvent::Clipping) {
                    tell_clipping(&preview_app, OutputRole::Preview);
                    return Ok(());
                }
                if matches!(event, DeckEvent::Rerouted) {
                    return tell_devices(&preview_app, state.inner());
                }
                let mut preview = state.preview()?;
                if !output_trouble(&preview_app, state.inner(), OutputRole::Preview, &event)? {
                    return Ok(());
                }
                if preview.on_event(event) {
                    emit_pages(&preview_app, PREVIEW_EVENT, &preview.view());
                }
                Ok::<_, CommandError>(())
            },
            || {},
        );
    });
}

/// An output followed the system default to another device (macOS): the
/// main window's pickers and its warning about a shared device follow.
fn tell_devices<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> Result<(), CommandError> {
    let view = state.outputs()?.view();
    emit(app, AUDIO_DEVICES_EVENT, &view);
    Ok(())
}

/// Looks for an output's lost device, opened as `opened`, on the owner's
/// schedule (`look_again_after`: every second, then every five, then no
/// more), on a thread of its own: until it's back (then reopens the output,
/// paused where it was, and tells the page), or ▶ reopened it, or the DJ
/// chose another device. Checks with the outputs' lock alone, taking the
/// controller's only to reopen.
fn look_for_lost_device<R: Runtime>(app: AppHandle<R>, role: OutputRole, opened: OutputId) {
    std::thread::spawn(move || {
        let lost_at = Instant::now();
        while let Some(wait) = look_again_after(lost_at.elapsed()) {
            std::thread::sleep(wait);
            let state = app.state::<AppState>();
            let back = match state.outputs() {
                Ok(outputs) if outputs.still_lost(role, opened) => outputs.is_back(role),
                _ => return,
            };
            if !back {
                continue;
            }
            let reopened = match role {
                OutputRole::Main => reopen_main(&app, &state),
                OutputRole::Preview => reopen_preview(&app, &state),
            };
            match reopened {
                Ok(()) => {
                    emit(&app, OUTPUT_BACK_EVENT, &role);
                    return;
                }
                // Gone again meanwhile: look again later.
                Err(CommandError::Device(DeviceError::Output(OutputError::Disconnected))) => {}
                Err(err) => state
                    .problems()
                    .record("reopening an output whose device is back", reason(&err)),
            }
        }
    });
}

/// Why something failed, for the problem log: without a file's name.
fn reason(err: &CommandError) -> String {
    match err {
        CommandError::Playback(err) | CommandError::Device(DeviceError::Playback(err)) => {
            err.reason()
        }
        other => other.to_string(),
    }
}

/// Reopens the main output if its device is back, and shows the player bar.
fn reopen_main<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> Result<(), CommandError> {
    let session = state.session()?;
    let mut player = state.player()?;
    state
        .outputs()?
        .resume_main(session.milonga(), &mut player)?;
    emit(
        app,
        PLAYBACK_EVENT,
        &state.playback_view(&player, session.milonga()),
    );
    Ok(())
}

/// Reopens the preview output if its device is back, and shows the preview.
fn reopen_preview<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> Result<(), CommandError> {
    let mut preview = state.preview()?;
    let reopened = state.outputs()?.resume_preview(&mut preview);
    // Failed or not, the preview may have changed (a file that won't load
    // again is dropped).
    emit_pages(app, PREVIEW_EVENT, &preview.view());
    Ok(reopened?)
}

/// Passes what an output's device reported to `Outputs::on_event`, records
/// it, and looks for a lost device. Returns whether the controller gets the
/// event (not a stale report: it would let go of its new deck). Its own
/// events (position, started…) don't take the outputs' lock, which comes
/// after the controller's, in the lock order.
fn output_trouble<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    role: OutputRole,
    event: &DeckEvent,
) -> Result<bool, CommandError> {
    if !matches!(
        event,
        DeckEvent::DeviceLost { .. } | DeckEvent::OutputTrouble(_)
    ) {
        return Ok(true);
    }
    let heard = state.outputs()?.on_event(role, event);
    Ok(match heard {
        Heard::Nothing => true,
        Heard::Trouble { output, reason } => {
            state.problems().record(output, reason);
            false
        }
        Heard::Lost { output, opened } => {
            // Not the device's name: the log never names one.
            state
                .problems()
                .record(output, "its device was disconnected");
            look_for_lost_device(app.clone(), role, opened);
            true
        }
        Heard::Stale => false,
    })
}

/// The app couldn't handle an event from the main deck: from now on its
/// playback views say so, starting with one sent now (if the locks allow).
fn fell_behind<R: Runtime>(app: &AppHandle<R>, state: &AppState) {
    state.behind.store(true, Ordering::Relaxed);
    if let Ok(session) = state.session()
        && let Ok(player) = state.player()
    {
        emit(
            app,
            PLAYBACK_EVENT,
            &state.playback_view(&player, session.milonga()),
        );
    }
}

/// The main output's state.
#[tauri::command]
pub async fn playback_view<R: Runtime>(app: AppHandle<R>) -> Result<PlaybackView, CommandError> {
    blocking(app, |state| {
        let session = state.session()?;
        Ok(state.playback_view(&*state.player()?, session.milonga()))
    })
    .await
}

/// Plays the milonga from a track or cortina, replacing whatever is playing.
#[tauri::command]
pub async fn playback_play_from<R: Runtime>(
    app: AppHandle<R>,
    at: PlayPos,
) -> Result<PlaybackView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        state.outputs()?.ensure_main(&mut player)?;
        player.play_from(session.milonga(), at)?;
        let view = state.playback_view(&player, session.milonga());
        follow_display(&handle, state, &session, &view, false)?;
        Ok(view)
    })
    .await
}

/// Each output's volume (0 to 100).
#[tauri::command]
pub async fn audio_volumes<R: Runtime>(app: AppHandle<R>) -> Result<Volumes, CommandError> {
    blocking(app, |state| {
        let player = state.player()?;
        let preview = state.preview()?;
        Ok(Volumes {
            main: player.volume(),
            preview: preview.volume(),
        })
    })
    .await
}

/// Sets an output's volume (0 to 100; more counts as 100), at once, and
/// remembers it for the next launch.
#[tauri::command]
pub async fn audio_set_volume<R: Runtime>(
    app: AppHandle<R>,
    role: OutputRole,
    volume: u8,
) -> Result<Volumes, CommandError> {
    blocking(app, move |state| {
        let volumes = {
            let mut player = state.player()?;
            let mut preview = state.preview()?;
            match role {
                OutputRole::Main => player.set_volume(volume),
                OutputRole::Preview => preview.set_volume(volume),
            }
            Volumes {
                main: player.volume(),
                preview: preview.volume(),
            }
        }; // The player and preview are free again before the disk is touched.
        state.remember(&mut *state.settings()?, "saving the settings", |s| {
            s.volumes = volumes
        });
        Ok(volumes)
    })
    .await
}

/// Moves within the playing track or cortina.
#[tauri::command]
pub async fn playback_seek<R: Runtime>(
    app: AppHandle<R>,
    ms: u32,
) -> Result<PlaybackView, CommandError> {
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        player.seek(ms);
        Ok(state.playback_view(&player, session.milonga()))
    })
    .await
}

/// What the transport buttons do. There is no Stop (the owner's call): Pause
/// keeps the place, so a mis-click never loses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Transport {
    Pause,
    Resume,
    FadeCortina,
}

#[tauri::command]
pub async fn playback_transport<R: Runtime>(
    app: AppHandle<R>,
    action: Transport,
) -> Result<PlaybackView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        match action {
            Transport::Pause => player.pause(),
            Transport::Resume => {
                // After its device was lost: on that device, where it was.
                state
                    .outputs()?
                    .resume_main(session.milonga(), &mut player)?;
                player.resume();
            }
            Transport::FadeCortina => player.fade(session.milonga())?,
        }
        let view = state.playback_view(&player, session.milonga());
        follow_display(&handle, state, &session, &view, false)?;
        Ok(view)
    })
    .await
}

/// The preview output's state.
#[tauri::command]
pub async fn preview_view<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, |state| Ok(state.preview()?.view())).await
}

/// What `preview_play` did.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewStart {
    /// The preview started (or, a file that won't play, didn't: `None`).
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
        if !allow_same_as_main
            && state.player()?.state() == PlayState::Playing
            && state.outputs()?.preview_shares_main()
        {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PreviewAction {
    Pause,
    Resume,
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
            PreviewAction::Resume => {
                if let Err(err) = state.outputs()?.resume_preview(&mut preview) {
                    // The preview may have changed (a file that won't load
                    // again is dropped): the page shows it as it is.
                    emit_pages(&handle, PREVIEW_EVENT, &preview.view());
                    return Err(err.into());
                }
                preview.resume();
            }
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

/// The output devices and the current choices.
#[tauri::command]
pub async fn audio_devices<R: Runtime>(
    app: AppHandle<R>,
) -> Result<AudioDevicesView, CommandError> {
    blocking(app, |state| Ok(state.outputs()?.view())).await
}

/// Chooses an output's device (`None` = the system default) and remembers
/// it. An output that's already open switches right away; the main output
/// not while music plays, since switching would cut it (paused is fine).
#[tauri::command]
pub async fn audio_set_device<R: Runtime>(
    app: AppHandle<R>,
    role: OutputRole,
    device: Option<String>,
) -> Result<AudioDevicesView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut player = state.player()?;
        let mut preview = state.preview()?;
        let mut outputs = state.outputs()?;
        match role {
            OutputRole::Main => outputs.set_main(device.clone(), session.milonga(), &mut player)?,
            OutputRole::Preview => {
                let main_playing = player.state() == PlayState::Playing;
                outputs.set_preview(device.clone(), &mut preview, main_playing)?
            }
        }
        state.remember(
            &mut *state.settings()?,
            "saving the settings",
            |s| match role {
                OutputRole::Main => s.main_device = device,
                OutputRole::Preview => s.preview_device = device,
            },
        );
        emit(
            &handle,
            PLAYBACK_EVENT,
            &state.playback_view(&player, session.milonga()),
        );
        emit_pages(&handle, PREVIEW_EVENT, &preview.view());
        Ok(outputs.view())
    })
    .await
}
