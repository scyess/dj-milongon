import type { DropResult } from "../ipc/bindings/DropResult";
import type { RunningTime } from "../ipc/bindings/RunningTime";
import { formatDuration } from "../shared/duration";

/**
 * A running time to show: "12:03". When some tracks' length isn't known
 * (missing or unreadable files), `note` says so, and the time is shown
 * with a "+" after it: it's at least that long.
 */
export function describeTime(time: RunningTime): { text: string; note: string | null } {
  const text = formatDuration(time.ms);
  if (time.unknown === 0) return { text, note: null };
  const tracks = time.unknown === 1 ? "1 track" : `${time.unknown} tracks`;
  return { text, note: `Not counting ${tracks} of unknown length` };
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
