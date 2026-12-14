//! The app's menus (macOS: the app menu; Windows: a menu bar on the main
//! window), with Settings… and About.

use super::*;

const SETTINGS_MENU_ID: &str = "settings";

const ABOUT_MENU_ID: &str = "about";

#[cfg(not(target_os = "macos"))]
const EXIT_MENU_ID: &str = "exit";

/// The app's menus, with "About DJ Milongón" and "Settings…" (Ctrl+, or
/// ⌘,). Each brings the main window forward and asks it to show that window
/// (About shows the license in full, which the system's About box can't).
///
/// - macOS: the default menus, with Settings… after About, as macOS apps do
///   (⌘, also works from the display window). Its items name the app
///   explicitly: the defaults take the running program's name, which is
///   "dj-milongon" in `tauri dev` (the installed app's is "DJ Milongón").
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
            // Exit closes the main window as its × does: the page first asks
            // about unsaved changes, and the display window goes with it.
            #[cfg(not(target_os = "macos"))]
            EXIT_MENU_ID => {
                let _ = main.close();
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
            &PredefinedMenuItem::quit(app, Some(&format!("Quit {name}")))?,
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
    let exit = MenuItem::with_id(app, EXIT_MENU_ID, "E&xit", true, None::<&str>)?;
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
