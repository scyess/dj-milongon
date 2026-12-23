import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Note } from "./bindings/Note";

/**
 * Typed wrappers for the DJ's comments and ratings on tracks
 * (`src-tauri/src/commands/library.rs`): the app's, by file path.
 */

export function getNotes(): Promise<Record<string, Note>> {
  return invoke<Record<string, Note>>("library_notes");
}

/** A track's comment (blank or null: none): a step of the library's undo. */
export function setComment(path: string, comment: string | null): Promise<void> {
  return invoke<void>("library_set_comment", { path, comment });
}

/** A track's rating, 1 to 5 (null: none). */
export function setRating(path: string, rating: number | null): Promise<void> {
  return invoke<void>("library_set_rating", { path, rating });
}

/** The comments or ratings changed in the other window showing the library: ask for them again. */
export function onNotesChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("notes", () => handler());
}
