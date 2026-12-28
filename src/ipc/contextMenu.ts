import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";

/** Which of the menu's items are on. */
export type TrackMenuChoices = {
  /** "Track Metadata": the track right-clicked isn't missing. */
  metadata: boolean;
  /** "Find BpM": a selected track isn't missing, and no run goes on. */
  findBpm: boolean;
};

/** What the menu's items do now: for the track (and selection) it was shown for. */
export type TrackMenuActions = {
  onMetadata: () => void;
  onCopyPath: () => void;
  onFindBpm: () => void;
};

let target: TrackMenuActions | null = null;

/**
 * The menus, each made once per window (each made would be kept by Rust
 * until closed), by which items are on (at most four). Made again if
 * making one failed.
 */
const menus = new Map<string, Promise<Menu>>();

function made({ metadata, findBpm }: TrackMenuChoices): Promise<Menu> {
  const key = `${metadata}/${findBpm}`;
  let menu = menus.get(key);
  if (!menu) {
    menu = Menu.new({
      items: [
        { text: "Track Metadata", enabled: metadata, action: () => target?.onMetadata() },
        { text: "Copy File Path", action: () => target?.onCopyPath() },
        { text: "Find BpM", enabled: findBpm, action: () => target?.onFindBpm() },
      ],
    }).catch((err: unknown) => {
      menus.delete(key);
      throw err;
    });
    menus.set(key, menu);
  }
  return menu;
}

/**
 * A library track's right-click menu, the system's own: "Track Metadata"
 * (the track's), off for a missing file (the owner's, 2026-12-26); "Copy
 * File Path" (the selected tracks', a missing one's too; milestone 21, the
 * owner's, 2026-12-28); "Find BpM" (the selected tracks'). Where
 * the pointer is, or `at` (in the window, for the keyboard's menu key: at
 * the row).
 */
export async function showTrackMenu(
  choices: TrackMenuChoices,
  actions: TrackMenuActions,
  at?: { x: number; y: number },
): Promise<void> {
  const menu = await made(choices);
  target = actions;
  await menu.popup(at && new LogicalPosition(at.x, at.y));
}
