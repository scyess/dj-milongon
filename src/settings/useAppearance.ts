import { useEffect } from "react";
import { usePreferencesStore } from "./preferencesStore";

/**
 * Applies the DJ's appearance (Settings) to the page: `data-theme` on
 * <html> picks the colors (App.css); with none, they follow the system's
 * setting. Rust gives the window's title bar the same.
 */
export function useAppearance() {
  const appearance = usePreferencesStore((s) => s.preferences.appearance);
  useEffect(() => {
    const root = document.documentElement;
    if (appearance === "system") delete root.dataset.theme;
    else root.dataset.theme = appearance;
  }, [appearance]);
}
