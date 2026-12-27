import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";

/** What "Track Metadata" does now: the track it was shown for. */
let target: (() => void) | null = null;

/**
 * The menu, made once per window (each made would be kept by Rust until
 * closed): one with "Track Metadata" on, one with it off (a missing file).
 * Made again if making it failed.
 */
let menus: Promise<{ on: Menu; off: Menu }> | null = null;

function made() {
  menus ??= Promise.all([build(true), build(false)])
    .then(([on, off]) => ({ on, off }))
    .catch((err: unknown) => {
      menus = null;
      throw err;
    });
  return menus;
}

function build(enabled: boolean): Promise<Menu> {
  return Menu.new({
    items: [{ text: "Track Metadata", enabled, action: () => target?.() }],
  });
}

/**
 * A library track's right-click menu, the system's own: "Track Metadata"
 * (its only item for now: the owner's, 2026-12-26), off for a missing file.
 * `onMetadata` opens the dialog. Where the pointer is, or `at` (in the
 * window, for the keyboard's menu key: at the row).
 */
export async function showTrackMenu(
  missing: boolean,
  onMetadata: () => void,
  at?: { x: number; y: number },
): Promise<void> {
  const { on, off } = await made();
  target = onMetadata;
  await (missing ? off : on).popup(at && new LogicalPosition(at.x, at.y));
}
