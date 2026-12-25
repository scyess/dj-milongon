//! Commands for the display window: opening it on a monitor, full screen,
//! what it shows and how it looks.

use super::*;

/// Moves the display along with playback (what changes: `DisplayFeed::follow`),
/// and sends the display window what's new.
pub(super) fn follow_display<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    session: &Session,
    playback: &PlaybackView,
    milonga_changed: bool,
) -> Result<(), CommandError> {
    if milonga_changed {
        // Every look the milonga has: the main window's previews show them.
        for look in session.milonga().looks() {
            allow_image(app, look);
        }
    }
    let (view, look) = state.display()?.follow(
        || session.view(),
        |at| look_at(session.milonga(), at).clone(),
        playback,
        milonga_changed,
    );
    if let Some(view) = view {
        let _ = app.emit_to(DISPLAY_WINDOW, DISPLAY_EVENT, view);
    }
    if let Some(look) = look {
        allow_image(app, &look);
        let _ = app.emit_to(DISPLAY_WINDOW, DISPLAY_LOOK_EVENT, look);
    }
    Ok(())
}

/// Closes the display window if it's open. Best effort: the milonga has
/// already changed, so a failure here mustn't fail the command.
pub(super) fn close_display<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(DISPLAY_WINDOW)
        && let Err(err) = window.destroy()
    {
        app.state::<AppState>()
            .problems()
            .record("closing the display", err);
    }
}

/// What the display would show while the open milonga's item at `at`
/// plays (a tanda's track, or a cortina slot): the preview of a tanda's or
/// slot's own look, in its tab's Display section. Nothing it plays changes.
#[tauri::command]
pub async fn display_preview<R: Runtime>(
    app: AppHandle<R>,
    at: PlayPos,
) -> Result<DisplayView, CommandError> {
    blocking(app, move |state| {
        // The session's lock only while its view is made.
        let view = state.session()?.view();
        Ok(crate::display::display_view(&view, Some(at)))
    })
    .await
}

/// What the display window shows now (it asks once when it opens, then
/// follows the `display` event).
#[tauri::command]
pub async fn display_view<R: Runtime>(app: AppHandle<R>) -> Result<DisplayView, CommandError> {
    blocking(app, |state| Ok(state.display()?.shown())).await
}

/// The connected monitors, which one to offer, and whether the display is open.
#[tauri::command]
pub async fn display_setup<R: Runtime>(app: AppHandle<R>) -> Result<DisplaySetup, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| display_setup_of(&handle, state)).await
}

fn display_setup_of<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
) -> Result<DisplaySetup, CommandError> {
    let screens = screens(app)?;
    let remembered = state.settings()?.get().display_screen.clone();
    Ok(DisplaySetup {
        choice: screen_choice(&screens, remembered.as_deref()),
        screens,
        open: app.get_webview_window(DISPLAY_WINDOW).is_some(),
    })
}

/// The connected monitors, each with a name that picks it out alone: as the
/// system shows it where it can say (`monitor_names`), else Tauri's.
fn named_monitors<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Vec<(String, tauri::Monitor)>, CommandError> {
    let monitors = app.available_monitors().map_err(window_error)?;
    let friendly = crate::monitor_names::friendly(app, &monitors).unwrap_or_else(|reason| {
        app.state::<AppState>()
            .problems()
            .record("naming the monitors", reason);
        vec![None; monitors.len()]
    });
    let names: Vec<Option<String>> = monitors
        .iter()
        .zip(friendly)
        .map(|(monitor, friendly)| friendly.or_else(|| monitor.name().cloned()))
        .collect();
    Ok(screen_names(&names).into_iter().zip(monitors).collect())
}

fn screens<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<Screen>, CommandError> {
    // Monitors are told apart by position: names can be shared or missing.
    let main = app
        .get_webview_window(MAIN_WINDOW)
        .and_then(|window| window.current_monitor().ok().flatten())
        .map(|monitor| *monitor.position());
    Ok(named_monitors(app)?
        .into_iter()
        .map(|(name, monitor)| {
            let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
            Screen {
                main: main == Some(*monitor.position()),
                name,
                width: size.width.round() as u32,
                height: size.height.round() as u32,
            }
        })
        .collect())
}

/// Opens the display window: full screen on the monitor named `screen`, or
/// in an ordinary window if `None`. It doesn't take the keyboard focus, so
/// the DJ's shortcuts keep working. If it's already open, nothing changes.
#[tauri::command]
pub async fn display_open<R: Runtime>(
    app: AppHandle<R>,
    screen: Option<String>,
) -> Result<DisplaySetup, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if handle.get_webview_window(DISPLAY_WINDOW).is_none() {
            open_display_window(&handle, screen.as_deref())?;
            state.remember(&mut *state.settings()?, "saving the display monitor", |s| {
                s.display_screen = screen
            });
            let _ = handle.emit_to(MAIN_WINDOW, DISPLAY_OPEN_EVENT, true);
        }
        display_setup_of(&handle, state)
    })
    .await
}

fn open_display_window<R: Runtime>(
    app: &AppHandle<R>,
    screen: Option<&str>,
) -> Result<(), CommandError> {
    let monitor = screen
        .map(|name| {
            named_monitors(app)?
                .into_iter()
                .find(|(other, _)| other == name)
                .map(|(_, monitor)| monitor)
                .ok_or_else(|| CommandError::Window(format!("{name} is not connected")))
        })
        .transpose()?;
    let mut builder =
        WebviewWindowBuilder::new(app, DISPLAY_WINDOW, WebviewUrl::App("display.html".into()))
            .title("DJ Milongón display")
            .focused(false);
    builder = match &monitor {
        Some(monitor) => {
            let scale = monitor.scale_factor();
            let position = monitor.position().to_logical::<f64>(scale);
            let size = monitor.size().to_logical::<f64>(scale);
            builder
                .position(position.x, position.y)
                .inner_size(size.width, size.height)
        }
        None => builder.inner_size(960.0, 540.0),
    };
    let window = builder.build().map_err(window_error)?;
    if monitor.is_some()
        && let Err(err) = window.set_fullscreen(true)
    {
        // The window is open all the same: the DJ can still make it full screen.
        app.state::<AppState>()
            .problems()
            .record("making the display full screen", err);
    }
    Ok(())
}

/// Makes the display window full screen on the monitor it's on now (the DJ
/// may have left full screen and moved it), and remembers that monitor.
#[tauri::command]
pub async fn display_fullscreen<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let Some(window) = handle.get_webview_window(DISPLAY_WINDOW) else {
            return Ok(());
        };
        let on = window.current_monitor().map_err(window_error)?;
        window.set_fullscreen(true).map_err(window_error)?;
        let name = on.and_then(|on| {
            named_monitors(&handle)
                .ok()?
                .into_iter()
                .find(|(_, monitor)| monitor.position() == on.position())
                .map(|(name, _)| name)
        });
        if let Some(name) = name {
            state.remember(&mut *state.settings()?, "saving the display monitor", |s| {
                s.display_screen = Some(name)
            });
        }
        Ok(())
    })
    .await
}

/// Takes the display window out of full screen: Esc or a double-click on the
/// display page.
/// (Windows has no key for it; the page handles Esc on macOS too, so both
/// behave alike.)
#[tauri::command]
pub async fn display_leave_fullscreen<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |_| {
        if let Some(window) = handle.get_webview_window(DISPLAY_WINDOW)
            && window.is_fullscreen().map_err(window_error)?
        {
            window.set_fullscreen(false).map_err(window_error)?;
        }
        Ok(())
    })
    .await
}

/// Whether the display window is full screen (it shows a Full screen button
/// when it isn't).
#[tauri::command]
pub async fn display_is_fullscreen<R: Runtime>(app: AppHandle<R>) -> Result<bool, CommandError> {
    let handle = app.clone();
    // The window answers on the main thread: wait for it off the async runtime.
    blocking(app, move |_| {
        match handle.get_webview_window(DISPLAY_WINDOW) {
            Some(window) => window.is_fullscreen().map_err(window_error),
            None => Ok(false),
        }
    })
    .await
}

/// How the display looks: the look of what it shows (the playing tanda's or
/// cortina's own, or the milonga's). Asking for it also lets the display
/// window read the image, through the asset protocol.
#[tauri::command]
pub async fn display_look<R: Runtime>(app: AppHandle<R>) -> Result<DisplayLook, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let session = state.session()?;
        let mut feed = state.display()?;
        // The feed keeps its look up to date (`follow_display`, after every
        // change), holding it between items (see `DisplayFeed::follow`); it
        // has none only before the first.
        if !feed.has_look() {
            let at = feed.at();
            feed.update_look(look_at(session.milonga(), at));
        }
        let look = feed.look();
        allow_image(&handle, &look);
        Ok(look)
    })
    .await
}

/// Lets the display window (and the main window's preview) load the look's
/// image through the asset protocol: that one file, not its folder.
fn allow_image<R: Runtime>(app: &AppHandle<R>, look: &DisplayLook) {
    if let Some(path) = &look.image
        && let Err(err) = app.asset_protocol_scope().allow_file(path)
    {
        // Not its path: the log never names the DJ's files.
        let reason = err.to_string().replace(path.as_str(), "(the image)");
        app.state::<AppState>()
            .problems()
            .record("letting the display read its background image", reason);
    }
}

/// Closes the display window, if it's open.
#[tauri::command]
pub async fn display_close<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    if let Some(window) = app.get_webview_window(DISPLAY_WINDOW) {
        window.destroy().map_err(window_error)?;
    }
    Ok(())
}

/// The fonts installed on this computer, for the look's Font list (the main
/// window's). `None` if the system couldn't be asked (recorded): the bundled
/// fonts still work, and the page can't tell which fonts are here. Asked
/// again each time, so a font installed meanwhile shows next time the page
/// asks.
#[tauri::command]
pub async fn system_fonts<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<crate::system_fonts::SystemFonts>, CommandError> {
    blocking(app, |state| {
        Ok(crate::system_fonts::installed()
            .map_err(|reason| {
                state
                    .problems()
                    .record("listing the installed fonts", reason);
            })
            .ok())
    })
    .await
}
