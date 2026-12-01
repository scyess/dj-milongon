import type { DropResult } from "../ipc/bindings/DropResult";

/** 181000 → "3:01". */
export function formatDuration(ms: number | null): string {
  if (ms == null) return "";
  const totalSeconds = Math.round(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

/** A note for the DJ about a drop, or null if everything went in as expected. */
export function describeDrop(result: DropResult): string | null {
  if (result.added === 0) {
    return "No audio files found in what you dropped.";
  }
  const notes: string[] = [];
  if (result.unused > 0) {
    notes.push(
      `A cortina slot holds one file, so only the first of ${result.unused + 1} was used.`,
    );
  }
  if (result.skipped > 0) {
    const items =
      result.skipped === 1 ? "1 item that isn't" : `${result.skipped} items that aren't`;
    notes.push(`Skipped ${items} audio.`);
  }
  return notes.length > 0 ? notes.join(" ") : null;
}
