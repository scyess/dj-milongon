import { useRef, useState, type SyntheticEvent } from "react";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { confirmWriteTags } from "../ipc/milonga";
import { fileName } from "../shared/path";
import { COLUMNS } from "../shared/trackColumns";
import { useLibraryStore } from "./libraryStore";

/**
 * Which of the library's columns a double-click edits (milestone 21, item
 * 5): those that are the file's tags. Not the time or bit rate (the
 * audio's), 🎧, the file's path, nor the app's own comments and ratings.
 * Every column named, so a new one must be decided on here, as in Rust's
 * `CellTag::of` (a test keeps them alike).
 */
export const EDITABLE: Record<TrackColumn, boolean> = {
  title: true,
  orchestra: true,
  singer: true,
  album: true,
  year: true,
  genre: true,
  bpm: true,
  time: false,
  preview: false,
  bitRate: false,
  rating: false,
  comments: false,
  path: false,
};

/** Whether a double-click on `track`'s `column` edits it (not a missing file's). */
export function editable(track: LibraryTrack, column: TrackColumn): boolean {
  return EDITABLE[column] && !track.missing;
}

/** What `track`'s `column` says, as text to edit. */
function cellText(track: LibraryTrack, column: TrackColumn): string {
  switch (column) {
    case "title":
      return track.title;
    case "year":
    case "bpm":
      return track[column]?.toString() ?? "";
    case "orchestra":
    case "singer":
    case "album":
    case "genre":
      return track[column] ?? "";
    case "time":
    case "preview":
    case "bitRate":
    case "rating":
    case "comments":
    case "path":
      return "";
  }
}

/** Its events are its own: not the row's (a click selecting, a press dragging) nor the list's keys. */
const own = (event: SyntheticEvent) => event.stopPropagation();

/**
 * A library cell being edited (its double-click): its tag's value, written
 * into the file on Enter, after the usual question ("Write 1 change into
 * the tags of…"), as the metadata dialog writes; blank removes the tag.
 * Escape, or leaving it, keeps the file as it is. Answered Cancel, or
 * refused (the library says why), it stays, with what was typed.
 */
export function CellEditor({
  track,
  column,
  onDone,
}: {
  track: LibraryTrack;
  column: TrackColumn;
  /**
   * Edited, or not: the list goes back to its rows, and the keyboard to the
   * list (`refocus`: Enter or Escape; not when it went elsewhere, a click).
   */
  onDone: (refocus: boolean) => void;
}) {
  const initial = cellText(track, column);
  const [draft, setDraft] = useState(initial);
  const input = useRef<HTMLInputElement>(null);
  /** Asking, or writing: leaving it (the question's window takes the keyboard) isn't Escape. */
  const busy = useRef(false);

  const commit = async () => {
    if (busy.current) return;
    if (draft.trim() === initial.trim()) return onDone(true);
    busy.current = true;
    const written = await (async () => {
      try {
        const write = await confirmWriteTags(fileName(track.path), 1);
        return write && (await useLibraryStore.getState().writeCell(track.path, column, draft));
      } finally {
        busy.current = false;
      }
    })();
    if (written) onDone(true);
    else input.current?.focus();
  };

  return (
    <input
      ref={input}
      className="cell-editor"
      aria-label={`${COLUMNS[column].label} of “${track.title}”`}
      value={draft}
      autoFocus
      onFocus={(e) => e.target.select()}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => {
        if (!busy.current) onDone(false);
      }}
      onKeyDown={(e) => {
        own(e);
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Enter") {
          e.preventDefault();
          commit().catch((err: unknown) => console.error("The tag couldn't be written:", err));
        } else if (e.key === "Escape") {
          e.preventDefault();
          onDone(true);
        }
      }}
      onPointerDown={own}
      onClick={own}
      onDoubleClick={own}
      onContextMenu={own}
    />
  );
}
