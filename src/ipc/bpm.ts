import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import type { BpmProgress } from "./bindings/BpmProgress";

/**
 * Typed wrappers for "Find BpM"'s commands and event (milestone 21,
 * `src-tauri/src/commands/bpm.rs`): Rust measures the tracks in the
 * background, writing each one's BPM into its file, and says how it goes.
 */

/** Starts measuring the library's tracks at `paths` (asked already); refused while a run goes on. */
export function findBpm(paths: string[]): Promise<void> {
  return invoke("library_find_bpm", { paths });
}

/** Cancel: the run stops within a moment. */
export function cancelFindBpm(): Promise<void> {
  return invoke("library_find_bpm_cancel");
}

/** How the run goes, or how the last one went (none since the app started). */
export function getFindBpmProgress(): Promise<BpmProgress | null> {
  return invoke<BpmProgress | null>("library_find_bpm_progress");
}

/** How the run goes: after each track, and once it's over. */
export function onFindBpm(handler: (progress: BpmProgress) => void): Promise<UnlistenFn> {
  return listen<BpmProgress>("find-bpm", (event) => handler(event.payload));
}

/** Asks before Find BpM changes audio files (`question`: `findBpmQuestion`'s). */
export function confirmFindBpm(question: { title: string; text: string }): Promise<boolean> {
  return ask(question.text, {
    title: question.title,
    kind: "warning",
    okLabel: "Find BpM",
    cancelLabel: "Cancel",
  });
}
