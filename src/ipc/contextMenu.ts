import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";

/**
 * A right-click menu, the system's own (macOS's, Windows', GTK's), of
 * `items` (each a key and its text), in that order. `show` pops it up with
 * the items `on` says, doing `actions`' when one is chosen (those of the
 * last time it was shown: the track or tanda it was shown for), where the
 * pointer is or at `at` (in the window, for the keyboard's menu key).
 *
 * Each menu is made once per window for each set of items on (each made
 * would be kept by Rust until the window closes), and made again if making
 * it failed.
 */
export function systemMenu<K extends string>(items: readonly { key: K; text: string }[]) {
  let target: Record<K, () => void> | null = null;
  const menus = new Map<string, Promise<Menu>>();

  const made = (on: Record<K, boolean>): Promise<Menu> => {
    const key = items.map((item) => (on[item.key] ? 1 : 0)).join("");
    let menu = menus.get(key);
    if (!menu) {
      menu = Menu.new({
        items: items.map((item) => ({
          text: item.text,
          enabled: on[item.key],
          action: () => target?.[item.key](),
        })),
      }).catch((err: unknown) => {
        menus.delete(key);
        throw err;
      });
      menus.set(key, menu);
    }
    return menu;
  };

  return async function show(
    on: Record<K, boolean>,
    actions: Record<K, () => void>,
    at?: { x: number; y: number },
  ): Promise<void> {
    const menu = await made(on);
    target = actions;
    await menu.popup(at && new LogicalPosition(at.x, at.y));
  };
}

/** A library track's menu's items. */
export type TrackMenuItem = "metadata" | "copyPath" | "findBpm";

/**
 * A library track's right-click menu: "Track Metadata" (the track's), off
 * for a missing file (the owner's, 2026-12-26); "Copy File Path" (the
 * selected tracks', a missing one's too; milestone 21, the owner's,
 * 2026-12-28); "Find BpM" (the selected tracks').
 */
export const showTrackMenu = systemMenu<TrackMenuItem>([
  { key: "metadata", text: "Track Metadata" },
  { key: "copyPath", text: "Copy File Path" },
  { key: "findBpm", text: "Find BpM" },
]);

/** A milonga's tanda's menu's items. */
export type TandaMenuItem = "addNew" | "update";

/**
 * A milonga's tanda's right-click menu, from its header (milestone 18,
 * item 3; the owner's, 2026-12-28): "Add New to Library…" (the save
 * dialog: a new saved tanda, even for one already linked), off for an
 * empty tanda; "Update in Library" (its changes written over the saved
 * tanda it's linked to), off unless it's linked and changed.
 */
export const showTandaMenu = systemMenu<TandaMenuItem>([
  { key: "addNew", text: "Add New to Library…" },
  { key: "update", text: "Update in Library" },
]);

/**
 * A milonga's track's or cortina's right-click menu (milestone 18, item 4;
 * the owner's, 2026-12-27): "Show in Library", off for a file the library
 * hasn't.
 */
export const showMilongaTrackMenu = systemMenu<"show">([{ key: "show", text: "Show in Library" }]);
