import { usePlayerStore } from "./playerStore";
import "./previewButton.css";

type Props = {
  path: string;
  /** What's previewed, for the button's name, e.g. "La yumba" or "cortina 1". */
  name: string;
  disabled?: boolean;
  /** Shown next to the icon (the side panel's button has text; rows don't). */
  text?: string;
  className?: string;
  /** -1 in a list that's one Tab stop (the library's), which previews by a key of its own. */
  tabIndex?: number;
};

/**
 * 🎧 previews a file on the headphones; while that file is previewing, it
 * turns into 🟥, which stops the preview.
 */
export function PreviewButton({ path, name, disabled, text, className, tabIndex }: Props) {
  const previewing = usePlayerStore((s) => s.preview?.path === path);
  const { previewTrack, previewStop } = usePlayerStore.getState();
  return (
    <button
      type="button"
      className={className}
      aria-label={previewing ? `Stop preview of ${name}` : `Preview ${name}`}
      title={previewing ? "Stop the preview" : "Preview on the headphones"}
      disabled={disabled}
      tabIndex={tabIndex}
      // Inside a draggable, selectable row: keep this button's presses to
      // itself (the keys that press it, Space and Enter, would pick its row
      // up); the list's other keys (arrows, Delete) still reach the list.
      onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (e.key === " " || e.key === "Enter") e.stopPropagation();
      }}
      onClick={(e) => {
        e.stopPropagation();
        void (previewing ? previewStop() : previewTrack(path));
      }}
    >
      {previewing ? "🟥" : "🎧"}
      {text && ` ${previewing ? "Stop preview" : text}`}
    </button>
  );
}
