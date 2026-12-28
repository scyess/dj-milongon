import { usePreferencesStore } from "../settings/preferencesStore";
import { useLibraryStore } from "./libraryStore";
import { isOwnWindow } from "./ownWindow";
import { useSavedTandasStore } from "./savedTandasStore";

/**
 * "Show in Library" (milestone 18, item 4), in this window's library: it
 * opens if folded (the owner's, 2026-12-28), on its Tracks tab, and shows
 * the track at `path` selected, alone, the keyboard in its list
 * (`useLibraryStore`'s `reveal`).
 */
export function revealTrack(path: string) {
  const { preferences, change } = usePreferencesStore.getState();
  if (preferences.libraryCollapsed && !isOwnWindow()) void change({ libraryCollapsed: false });
  useSavedTandasStore.getState().showTab("tracks");
  useLibraryStore.getState().reveal(path);
}

/**
 * A tanda dropped into the library from the milonga: it opens if folded,
 * on its Tandas tab, where the tanda goes once saved.
 */
export function showSavedTandas() {
  const { preferences, change } = usePreferencesStore.getState();
  if (preferences.libraryCollapsed && !isOwnWindow()) void change({ libraryCollapsed: false });
  useSavedTandasStore.getState().showTab("tandas");
}
