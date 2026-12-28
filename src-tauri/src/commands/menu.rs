//! The app's menus (macOS: the app menu, File and Edit; Windows and Linux: a
//! menu bar on the main window): File (New, Open, Open Recent, Save, Save
//! As, Import and Export Playlist), Edit (Undo, Redo), Settings… and About.

use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use std::sync::PoisonError;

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

/// File → Import Playlist… and Export Playlist… (milestone 12).
const IMPORT_MENU_ID: &str = "import";
const EXPORT_MENU_ID: &str = "export";

/// File → Open Recent → a milonga: `recent:` and its place in the list.
const RECENT_MENU_PREFIX: &str = "recent:";

/// File → Open Recent → Clear Menu.
const CLEAR_RECENT_MENU_ID: &str = "clear-recent";

/// Edit → Undo and Redo.
const UNDO_MENU_ID: &str = "undo";
const REDO_MENU_ID: &str = "redo";

/// The event asking the window with the keyboard to undo or redo
/// ([`EditMenu`]): in a text field being typed in, its typing; otherwise
/// the milonga's change, or the library's (in its own window, or its panel).
const EDIT_MENU_EVENT: &str = "edit-menu";

/// An Edit menu item, for the page to do.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EditMenu {
    Undo,
    Redo,
}

/// Edit → Undo and Redo as they are now: what they'd do (for their text:
/// "Undo Move Track"), and the items once built. Kept apart from the app's
/// locks, and never held while waiting on the main thread.
struct UndoRedo<R: Runtime> {
    actions: (Option<&'static str>, Option<&'static str>),
    items: Option<(MenuItem<R>, MenuItem<R>)>,
}

/// Managed only where the app has its menus (not in the tests).
struct UndoMenu<R: Runtime>(Mutex<UndoRedo<R>>);

impl<R: Runtime> UndoMenu<R> {
    /// Its state, even if a panic elsewhere poisoned the lock: plain data,
    /// never left half-changed.
    fn lock(&self) -> MutexGuard<'_, UndoRedo<R>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// "Undo Move Track", or just "Undo" (greyed) with nothing to undo; with
/// `&` before the letter Alt underlines (Windows, Linux).
fn undo_text(verb: &str, action: Option<&str>, mnemonic: bool) -> String {
    let verb = if mnemonic {
        format!("&{verb}")
    } else {
        verb.to_owned()
    };
    match action {
        Some(action) => format!("{verb} {action}"),
        None => verb,
    }
}

/// Shows what Undo and Redo would do now (after any change to the
/// milonga). Called with the session's lock held, so it doesn't wait.
pub fn show_undo_redo<R: Runtime>(
    app: &AppHandle<R>,
    actions: (Option<&'static str>, Option<&'static str>),
) {
    let Some(menu) = app.try_state::<UndoMenu<R>>() else {
        return;
    };
    menu.lock().actions = actions;
    update_undo_redo(app);
}

/// Sets Edit → Undo and Redo to what they'd do, on the main thread, later
/// (without waiting for it). What's current is read when it runs, so a menu
/// built meanwhile, or a later change, is never shown the older state.
fn update_undo_redo<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let set = move || {
        let Some(menu) = handle.try_state::<UndoMenu<R>>() else {
            return;
        };
        let (actions, items) = {
            let undo_redo = menu.lock();
            (undo_redo.actions, undo_redo.items.clone())
        };
        let Some((undo, redo)) = items else {
            return;
        };
        let mnemonic = !cfg!(target_os = "macos");
        let (to_undo, to_redo) = actions;
        let result = undo
            .set_text(undo_text("Undo", to_undo, mnemonic))
            .and_then(|()| undo.set_enabled(to_undo.is_some()))
            .and_then(|()| redo.set_text(undo_text("Redo", to_redo, mnemonic)))
            .and_then(|()| redo.set_enabled(to_redo.is_some()));
        if let Err(err) = result {
            handle
                .state::<AppState>()
                .problems()
                .record("updating the Edit menu", err);
        }
    };
    if let Err(err) = app.run_on_main_thread(set) {
        app.state::<AppState>()
            .problems()
            .record("updating the Edit menu", err);
    }
}

/// Edit → Undo and Redo, as they are now (kept to change them later).
fn undo_redo_items<R: Runtime>(
    app: &AppHandle<R>,
    shortcuts: bool,
) -> tauri::Result<(MenuItem<R>, MenuItem<R>)> {
    let mnemonic = !cfg!(target_os = "macos");
    let menu = app.try_state::<UndoMenu<R>>();
    let (to_undo, to_redo) = menu
        .as_ref()
        .map(|menu| menu.lock().actions)
        .unwrap_or_default();
    let item = |id: &str, verb: &str, action: Option<&str>, shortcut: &str| {
        MenuItem::with_id(
            app,
            id,
            undo_text(verb, action, mnemonic),
            action.is_some(),
            shortcuts.then_some(shortcut),
        )
    };
    let undo = item(UNDO_MENU_ID, "Undo", to_undo, "CmdOrCtrl+Z")?;
    let redo = item(REDO_MENU_ID, "Redo", to_redo, "CmdOrCtrl+Shift+Z")?;
    if let Some(menu) = menu {
        menu.lock().items = Some((undo.clone(), redo.clone()));
        // A change while these were built shows too.
        update_undo_redo(app);
    }
    Ok((undo, redo))
}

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
    /// Import Playlist…: as Open, a playlist read as a new milonga.
    Import,
    /// Export Playlist…: the page asks how (M3U or M3U8, full or relative
    /// paths), then where.
    Export,
}

/// The app's menus. Each item brings the main window forward and asks it to
/// act (About shows the license in full, which the system's About box can't).
///
/// - macOS: the default menus, with Settings… after About, as macOS apps do
///   (⌘, also works from the display window), and File: New Milonga (⌘N),
///   Open Milonga… (⌘O), Open Recent, Save Milonga (⌘S), Save Milonga As…
///   (⇧⌘S), Import Playlist…, Export Playlist…, Close Window (the page's own shortcuts take the keys first,
///   doing the same; the menu shows them); and Edit: Undo (⌘Z) and Redo
///   (⇧⌘Z), naming the change ("Undo Move Track"), then the system's Cut,
///   Copy, Paste and Select All, for text fields. Its items name the app explicitly: the defaults
///   take the running program's name, which is "dj-milongon" in `tauri dev`
///   (the installed app's is "DJ Milongón"). Quit (⌘Q) is the app's own
///   item, not the system's: the system's ends the app without asking about
///   unsaved changes.
/// - Windows (and Linux): a menu bar on the main window only (an app-wide
///   one would put it on the dancers' display window too): File (New, Open,
///   Open Recent, Save, Save As, Import Playlist, Export Playlist, Settings…, Exit), Edit (Undo, Redo) and
///   Help (About DJ Milongón). Ctrl+N/O/S, Ctrl+Shift+S, Ctrl+Z, Ctrl+Y and
///   Ctrl+Shift+Z are the page's own shortcuts (the menu shows none).
pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    app.manage(UndoMenu(Mutex::new(UndoRedo::<tauri::Wry> {
        actions: (None, None),
        items: None,
    })));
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
            NEW_MENU_ID | OPEN_MENU_ID | SAVE_MENU_ID | SAVE_AS_MENU_ID | IMPORT_MENU_ID
            | EXPORT_MENU_ID => {
                let action = match id {
                    NEW_MENU_ID => FileMenu::New,
                    OPEN_MENU_ID => FileMenu::Open { path: None },
                    SAVE_MENU_ID => FileMenu::Save,
                    SAVE_AS_MENU_ID => FileMenu::SaveAs,
                    IMPORT_MENU_ID => FileMenu::Import,
                    _ => FileMenu::Export,
                };
                forward();
                let _ = app.emit_to(MAIN_WINDOW, FILE_MENU_EVENT, action);
            }
            UNDO_MENU_ID | REDO_MENU_ID => {
                // For the window with the keyboard: the main window, or the
                // library's own (its undo). With a Save or Open panel up (a
                // sheet on the main window, macOS), ⌘Z is the panel's
                // typing, whose Undo this menu took the system's place of:
                // never the milonga's change behind it.
                let library = app.get_webview_window(LIBRARY_WINDOW);
                let to = if library.is_some_and(|w| w.is_focused().unwrap_or(false)) {
                    LIBRARY_WINDOW
                } else if main.is_focused().unwrap_or(false) {
                    MAIN_WINDOW
                } else {
                    return;
                };
                let action = if id == UNDO_MENU_ID {
                    EditMenu::Undo
                } else {
                    EditMenu::Redo
                };
                let _ = app.emit_to(to, EDIT_MENU_EVENT, action);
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

/// The product's name, as people see it: `productName` in tauri.conf.json
/// (a test keeps them alike). Not Tauri's own, which on Linux is "DJ
/// Milongon" (tauri.linux.conf.json: a package's name must be plain ASCII).
pub const PRODUCT_NAME: &str = "DJ Milongón";

#[cfg(target_os = "macos")]
fn attach_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    // Here only: Windows and Linux build their menus whole (an import
    // unused there fails their Clippy check).
    use tauri::menu::MenuItemKind;

    let name = PRODUCT_NAME.to_owned();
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
            &MenuItem::with_id(app, IMPORT_MENU_ID, "Import Playlist…", true, None::<&str>)?,
            &MenuItem::with_id(app, EXPORT_MENU_ID, "Export Playlist…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let (undo, redo) = undo_redo_items(app, true)?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &undo as &dyn IsMenuItem<R>,
            &redo,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    // The default menus (File, Edit, View, Window, Help), with these three
    // first in place of the default's app menu, File and Edit. In this
    // order: removing the default's app menu also removes the system's
    // Services menu, which this one's registers again when it's added.
    // (Tauri 2.13's default order: app, File, Edit, View, Window, Help. File
    // and Edit removed only if they're there, should a later Tauri change
    // it.)
    let menu = Menu::default(app)?;
    menu.remove_at(0)?;
    for name in ["File", "Edit"] {
        let found = match menu.items()?.first() {
            Some(MenuItemKind::Submenu(first)) => first.text()? == name,
            _ => false,
        };
        if found {
            menu.remove_at(0)?;
        }
    }
    menu.prepend(&edit)?;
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
            &item(IMPORT_MENU_ID, "&Import Playlist…")?,
            &item(EXPORT_MENU_ID, "&Export Playlist…")?,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &exit,
        ],
    )?;
    let about = MenuItem::with_id(
        app,
        ABOUT_MENU_ID,
        format!("&About {PRODUCT_NAME}"),
        true,
        None::<&str>,
    )?;
    let (undo, redo) = undo_redo_items(app, false)?;
    let edit = Submenu::with_items(app, "&Edit", true, &[&undo as &dyn IsMenuItem<R>, &redo])?;
    let help = Submenu::with_items(app, "&Help", true, &[&about as &dyn IsMenuItem<R>])?;
    main.set_menu(Menu::with_items(app, &[&file, &edit, &help])?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_see_the_name_with_its_accent_and_linux_packages_get_it_plain() {
        let config = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        let app = config(include_str!("../../tauri.conf.json"));
        assert_eq!(app["productName"], PRODUCT_NAME);
        // A Linux package's name is its product name, kebab-cased: plain
        // ASCII only ("dj-milongón" wouldn't install).
        let linux = config(include_str!("../../tauri.linux.conf.json"));
        assert_eq!(linux["productName"], "DJ Milongon");
        // The applications menu shows it with its accent.
        let desktop = include_str!("../../linux/dj-milongon.desktop");
        assert!(desktop.contains(&format!("\nName={PRODUCT_NAME}\n")));
    }

    #[test]
    fn undo_and_redo_name_the_change() {
        assert_eq!(
            undo_text("Undo", Some("Move Track"), false),
            "Undo Move Track"
        );
        assert_eq!(undo_text("Redo", None, false), "Redo");
        assert_eq!(
            undo_text("Undo", Some("Move Track"), true),
            "&Undo Move Track"
        );
        assert_eq!(undo_text("Redo", None, true), "&Redo");
    }
}
