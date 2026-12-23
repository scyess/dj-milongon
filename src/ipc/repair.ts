import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/**
 * The folder dialog of "Try to find missing files", the milonga's and the
 * library's (each repair's command is with its own: `repairMilonga`,
 * `repairLibrary`).
 */

/** The folder "Try to find missing files" last searched, if it's still there. */
export function getRepairFolder(): Promise<string | null> {
  return invoke<string | null>("repair_folder");
}

/** Asks which folder to look for missing files in, starting in `start` (if any). */
export function pickRepairFolder(start: string | null): Promise<string | null> {
  return open({
    title: "Choose a place to look for missing files.",
    directory: true,
    multiple: false,
    defaultPath: start ?? undefined,
  });
}
