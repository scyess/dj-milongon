import type { DropResult } from "../ipc/bindings/DropResult";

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
