//! The app's menus (macOS: the app menu and File; Windows and Linux: a menu
//! bar on the main window): File (New, Open, Open Recent, Save, Save As),
//! Settings… and About.

use tauri::menu::{IsMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};

use super::*;
use crate::settings::recent::{RecentEntry, item_path, menu_entries};

const SETTINGS_MENU_ID: &str = "settings";

const ABOUT_MENU_ID: &str = "about";

/// Quit (macOS, ⌘Q) or Exit (Windows): both close the main window.
const QUIT_MENU_ID: &str = "quit";

/// File → New Milonga, Open Milonga…, Save Milonga, Save Milonga As….
const NEW_MENU_ID: &str = "new";
const OPEN_MENU_ID: &str = "open";
const SAVE_MENU_ID: &str = "save";
const SAVE_AS_MENU_ID: &str = "save-as";

/// File → Open Recent → a milonga: `recent:` and its place in the list.
const RECENT_MENU_PREFIX: &str = "recent:";

/// File → Open Recent → Clear Menu.
const CLEAR_RECENT_MENU_ID: &str = "clear-recent";

/// The event asking the main window to do what a File menu item says
/// ([`FileMenu`]). The page does it as its own shortcuts do: asking first,
/// for New and Open, about unsaved changes or the music playing.
const FILE_MENU_EVENT: &str = "file-menu";

/// A File menu item, for the page to do.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FileMenu {
    New,
    /// Open Recent's milonga (`path`), or Open Milonga… (none: ask for one).
    Open {
        #[ts(optional = nullable)]
        path: Option<String>,
    },
    Save,
    SaveAs,
}

/// The app's menus. Each item brings the main window forward and asks it to
/// act (About shows the license in full, which the system's About box can't).
///
/// - macOS: the default menus, with Settings… after About, as macOS apps do
///   (⌘, also works from the display window), and File: New Milonga (⌘N),
///   Open Milonga… (⌘O), Open Recent, Save Milonga (⌘S), Save Milonga As…
///   (⇧⌘S), Close Window (the page's own shortcuts take the keys first,
///   doing the same; the menu shows them). Its items name the app explicitly: the defaults
///   take the running program's name, which is "dj-milongon" in `tauri dev`
///   (the installed app's is "DJ Milongón"). Quit (⌘Q) is the app's own
///   item, not the system's: the system's ends the app without asking about
///   unsaved changes.
/// - Windows (and Linux): a menu bar on the main window only (an app-wide
///   one would put it on the dancers' display window too): File (New, Open,
///   Open Recent, Save, Save As, Settings…, Exit) and Help (About DJ
///   Milongón). Ctrl+N/O/S and Ctrl+Shift+S are the page's own shortcuts
///   (the menu shows none).
pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    attach_menu(app)?;
    app.on_menu_event(|app, event| {
        let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
            return;
        };
        let forward = || {
            let _ = main.set_focus();
        };
        let id = event.id().as_ref();
        match id {
            SETTINGS_MENU_ID => {
                forward();
                let _ = app.emit_to(MAIN_WINDOW, OPEN_SETTINGS_EVENT, ());
            }
            ABOUT_MENU_ID => {
                forward();
                let _ = app.emit_to(MAIN_WINDOW, OPEN_ABOUT_EVENT, ());
            }
            NEW_MENU_ID | OPEN_MENU_ID | SAVE_MENU_ID | SAVE_AS_MENU_ID => {
                let action = match id {
                    NEW_MENU_ID => FileMenu::New,
                    OPEN_MENU_ID => FileMenu::Open { path: None },
                    SAVE_MENU_ID => FileMenu::Save,
                    _ => FileMenu::SaveAs,
                };
                forward();
                let _ = app.emit_to(MAIN_WINDOW, FILE_MENU_EVENT, action);
            }
            CLEAR_RECENT_MENU_ID => {
                let state = app.state::<AppState>();
                match state.settings() {
                    Ok(mut settings) => {
                        state.remember(&mut settings, "clearing the recent milongas", |s| {
                            s.recent_milongas.clear()
                        })
                    }
                    Err(err) => state.problems().record("clearing the recent milongas", err),
                }
                refresh_menu(app);
            }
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
            _ => {
                // Its file from the stored list (by place: the list changes
                // only with the menu), no disk checked here on the main
                // thread.
                let path = recent_list(app)
                    .and_then(|list| item_path(id, RECENT_MENU_PREFIX, &list).map(str::to_owned));
                if let Some(path) = path {
                    forward();
                    let path = Some(path);
                    let _ = app.emit_to(MAIN_WINDOW, FILE_MENU_EVENT, FileMenu::Open { path });
                }
            }
        }
    });
    Ok(())
}

/// The stored list of recent milongas (None, recorded, if the settings
/// can't be read).
fn recent_list<R: Runtime>(app: &AppHandle<R>) -> Option<Vec<String>> {
    let state = app.state::<AppState>();
    match state.settings() {
        Ok(settings) => Some(settings.get().recent_milongas.clone()),
        Err(err) => {
            state.problems().record("reading the recent milongas", err);
            None
        }
    }
}

/// The milongas Open Recent lists now (files still there), newest first.
fn recent_entries<R: Runtime>(app: &AppHandle<R>) -> Vec<RecentEntry> {
    recent_list(app).map_or_else(Vec::new, |list| menu_entries(&list, Path::exists))
}

/// Builds the menus again with the recent milongas as they are now (after
/// opening or saving one, or Clear Menu). Only where the app has its menus:
/// not in the tests, which run without them.
pub fn refresh_menu<R: Runtime>(app: &AppHandle<R>) {
    let installed = if cfg!(target_os = "macos") {
        app.menu().is_some()
    } else {
        app.get_webview_window(MAIN_WINDOW)
            .is_some_and(|main| main.menu().is_some())
    };
    if installed && let Err(err) = attach_menu(app) {
        app.state::<AppState>()
            .problems()
            .record("updating the Open Recent menu", err);
    }
}

/// File → Open Recent: the recent milongas (or a note that there are none),
/// then Clear Menu.
fn recent_menu<R: Runtime>(app: &AppHandle<R>, title: &str) -> tauri::Result<Submenu<R>> {
    let entries = recent_entries(app);
    let submenu = Submenu::new(app, title, true)?;
    if entries.is_empty() {
        submenu.append(&MenuItem::new(
            app,
            "No recent milongas",
            false,
            None::<&str>,
        )?)?;
    }
    for entry in &entries {
        let id = format!("{RECENT_MENU_PREFIX}{}", entry.place);
        submenu.append(&MenuItem::with_id(
            app,
            id,
            &entry.label,
            true,
            None::<&str>,
        )?)?;
    }
    submenu.append(&PredefinedMenuItem::separator(app)?)?;
    submenu.append(&MenuItem::with_id(
        app,
        CLEAR_RECENT_MENU_ID,
        "Clear Menu",
        !entries.is_empty(),
        None::<&str>,
    )?)?;
    Ok(submenu)
}

/// The product's name, "DJ Milongón": Tauri takes it from `productName` in
/// tauri.conf.json.
fn product_name<R: Runtime>(app: &AppHandle<R>) -> &str {
    &app.package_info().name
}

#[cfg(target_os = "macos")]
fn attach_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let name = product_name(app).to_owned();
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
        &name,
        true,
        &[
            &about as &dyn IsMenuItem<R>,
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
    let item = |id: &str, text: &str, shortcut: &str| {
        MenuItem::with_id(app, id, text, true, Some(shortcut))
    };
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item(NEW_MENU_ID, "New Milonga", "CmdOrCtrl+N")? as &dyn IsMenuItem<R>,
            &item(OPEN_MENU_ID, "Open Milonga…", "CmdOrCtrl+O")?,
            &recent_menu(app, "Open Recent")?,
            &PredefinedMenuItem::separator(app)?,
            &item(SAVE_MENU_ID, "Save Milonga", "CmdOrCtrl+S")?,
            &item(SAVE_AS_MENU_ID, "Save Milonga As…", "CmdOrCtrl+Shift+S")?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    // The default menus (File, Edit, View, Window, Help), with these two
    // first in place of the default's app menu and File. In this order:
    // removing the default's app menu also removes the system's Services
    // menu, which this one's registers again when it's added. (Tauri 2.13's
    // default order: app, File, Edit, View, Window, Help. The File removed
    // only if it's there, should a later Tauri change it.)
    let menu = Menu::default(app)?;
    menu.remove_at(0)?;
    let default_file = match menu.items()?.first() {
        Some(MenuItemKind::Submenu(first)) => first.text()? == "File",
        _ => false,
    };
    if default_file {
        menu.remove_at(0)?;
    }
    menu.prepend(&file)?;
    menu.prepend(&app_menu)?;
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn attach_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let Some(main) = app.get_webview_window(MAIN_WINDOW) else {
        return Ok(());
    };
    // "&": the letter Alt underlines (Alt+F opens File).
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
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
        &[
            &item(NEW_MENU_ID, "&New Milonga")? as &dyn IsMenuItem<R>,
            &item(OPEN_MENU_ID, "&Open Milonga…")?,
            &recent_menu(app, "Open &Recent")?,
            &PredefinedMenuItem::separator(app)?,
            &item(SAVE_MENU_ID, "&Save Milonga")?,
            &item(SAVE_AS_MENU_ID, "Save Milonga &As…")?,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &exit,
        ],
    )?;
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("&About {}", product_name(app)),
        true,
        None::<&str>,
    )?;
    let help = Submenu::with_items(app, "&Help", true, &[&about as &dyn IsMenuItem<R>])?;
    main.set_menu(Menu::with_items(app, &[&file, &help])?)?;
    Ok(())
}
