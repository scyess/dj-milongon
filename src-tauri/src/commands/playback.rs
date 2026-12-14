//! Commands for the main output and the preview, the audio devices, and
//! the deck-event loops that follow them.

use super::display::follow_display;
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
                let session = state.session()?;
                let mut player = state.player()?;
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
                let mut preview = state.preview()?;
                if preview.on_event(event) {
                    emit(&preview_app, PREVIEW_EVENT, &preview.view());
                }
                Ok::<_, CommandError>(())
            },
            || {},
        );
    });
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
            Transport::Resume => player.resume(),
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

/// Previews a file on the preview output.
#[tauri::command]
pub async fn preview_play<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, move |state| {
        let mut preview = state.preview()?;
        state.outputs()?.ensure_preview(&mut preview)?;
        preview.play(&path)?;
        Ok(preview.view())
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
    action: PreviewAction,
) -> Result<Option<PreviewView>, CommandError> {
    blocking(app, move |state| {
        let mut preview = state.preview()?;
        match action {
            PreviewAction::Pause => preview.pause(),
            PreviewAction::Resume => preview.resume(),
            PreviewAction::Stop => preview.stop(),
            PreviewAction::Seek { ms } => preview.seek(ms),
        }
        Ok(preview.view())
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
            OutputRole::Preview => outputs.set_preview(device.clone(), &mut preview)?,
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
        emit(&handle, PREVIEW_EVENT, &preview.view());
        Ok(outputs.view())
    })
    .await
}
