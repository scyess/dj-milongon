import type { MouseEvent } from "react";
import { showMilongaTrackMenu } from "../ipc/contextMenu";
import { libraryHas } from "../ipc/library";
import { menuPlace } from "../shared/menuPlace";
import { showInLibrary } from "../shared/showInLibrary";

/** What in a row is its own: a right-click there keeps its own menu (📄's comments). */
const OWN_MENU = "input, textarea, .comment-area";

/**
 * A tanda's track's, or a cortina's, right-click menu (milestone 18, item
 * 4; the owner's, 2026-12-27): "Show in Library", off for a file the
 * library hasn't (a missing one it never had). `select` makes the row
 * selected (as a library track right-clicked is). Not in a field: its own
 * menu stays.
 */
export function openTrackMenu(event: MouseEvent<Element>, path: string, select: () => void) {
  if (event.target instanceof Element && event.target.closest(OWN_MENU)) return;
  event.preventDefault();
  select();
  const at = menuPlace(event);
  void (async () => {
    const has = await libraryHas(path).catch(() => false);
    await showMilongaTrackMenu(
      { show: has },
      {
        show: () =>
          void showInLibrary(path).catch((err: unknown) =>
            console.error("The track couldn't be shown in the library:", err),
          ),
      },
      at,
    );
  })().catch((err: unknown) => console.error("The track's menu couldn't open:", err));
}
