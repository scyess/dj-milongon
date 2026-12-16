//! The app's menus (macOS: the app menu; Windows: a menu bar on the main
//! window), with Settings… and About.

use super::*;

const SETTINGS_MENU_ID: &str = "settings";

const ABOUT_MENU_ID: &str = "about";

/// Quit (macOS, ⌘Q) or Exit (Windows): both close the main window.
const QUIT_MENU_ID: &str = "quit";

/// The app's menus, with "About DJ Milongón" and "Settings…" (Ctrl+, or
/// ⌘,). Each brings the main window forward and asks it to show that window
/// (About shows the license in full, which the system's About box can't).
///
/// - macOS: the default menus, with Settings… after About, as macOS apps do
///   (⌘, also works from the display window). Its items name the app
///   explicitly: the defaults take the running program's name, which is
///   "dj-milongon" in `tauri dev` (the installed app's is "DJ Milongón").
///   Quit (⌘Q) is the app's own item, not the system's: the system's ends
///   the app without asking about unsaved changes.
/// - Windows: a menu bar on the main window only (an app-wide one would put
///   it on the dancers' display window too): File (Settings…, Exit) and
///   Help (About DJ Milongón).
pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    attach_menu(app)?;
    app.on_menu_event(|app, event| {
        let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
            return;
        };
        let ask = |request: &str| {
            let _ = main.set_focus();
            let _ = app.emit_to(MAIN_WINDOW, request, ());
        };
        match event.id().as_ref() {
            SETTINGS_MENU_ID => ask(OPEN_SETTINGS_EVENT),
            ABOUT_MENU_ID => ask(OPEN_ABOUT_EVENT),
            // Quit and Exit close the main window as its × does: the page
            // first asks about unsaved changes (Close Milonga), and the
            // display window goes with it, so the app ends.
            // Brought forward first: the question is a sheet on the main
            // window, which may be minimized, or behind the full-screen
            // display.
            QUIT_MENU_ID => {
                let state = app.state::<AppState>();
                let problems = state.problems();
                if let Err(err) = main
                    .unminimize()
                    .and_then(|()| main.show())
                    .and_then(|()| main.set_focus())
                {
                    problems.record("bringing the window forward to quit", err);
                }
                if let Err(err) = main.close() {
                    problems.record("quitting", err);
                }
            }
            _ => {}
        }
    });
    Ok(())
}

/// The product's name, "DJ Milongón": Tauri takes it from `productName` in
/// tauri.conf.json.
fn product_name(app: &AppHandle) -> &str {
    &app.package_info().name
}

#[cfg(target_os = "macos")]
fn attach_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let name = product_name(app);
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("About {name}"),
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(
        app,
        SETTINGS_MENU_ID,
        "Settings…",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let app_menu = Submenu::with_items(
        app,
        name,
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some(&format!("Hide {name}")))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                QUIT_MENU_ID,
                format!("Quit {name}"),
                true,
                Some("CmdOrCtrl+Q"),
            )?,
        ],
    )?;
    // The default menus (File, Edit, View, Window, Help), with this one first
    // in place of the default's. In this order: removing the default's also
    // removes the system's Services menu, which this one's registers again
    // when it's added.
    let menu = Menu::default(app)?;
    menu.remove_at(0)?;
    menu.prepend(&app_menu)?;
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn attach_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
        return Ok(());
    };
    // "&": the letter Alt underlines (Alt+F opens File).
    let settings = MenuItem::with_id(
        app,
        SETTINGS_MENU_ID,
        "&Settings…",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let exit = MenuItem::with_id(app, QUIT_MENU_ID, "E&xit", true, None::<&str>)?;
    let file = Submenu::with_items(
        app,
        "&File",
        true,
        &[&settings, &PredefinedMenuItem::separator(app)?, &exit],
    )?;
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("&About {}", product_name(app)),
        true,
        None::<&str>,
    )?;
    let help = Submenu::with_items(app, "&Help", true, &[&about])?;
    main.set_menu(Menu::with_items(app, &[&file, &help])?)?;
    Ok(())
}
