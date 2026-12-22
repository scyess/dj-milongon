import type { Repaired } from "../ipc/bindings/Repaired";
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

/** Some file names, the first few, then how many more. */
function someNames(names: string[], shown = 3): string {
  const listed = names
    .slice(0, shown)
    .map((name) => `“${name}”`)
    .join(", ");
  const more = names.length - shown;
  return more > 0 ? `${listed} and ${more} more` : listed;
}

/** What "Try to find missing files" did, for the notice. */
export function describeRepair(result: Repaired): string {
  const { missing, found, notFound, unclear } = result;
  if (missing === 0) return "No files are missing.";
  const files = missing === 1 ? "1 missing file" : `${missing} missing files`;
  const notes = [`Repaired ${found} of ${files}.`];
  if (notFound.length > 0) {
    notes.push(notFound.length === 1 ? "1 wasn't found." : `${notFound.length} weren't found.`);
  }
  if (unclear.length > 0) {
    const were = unclear.length === 1 ? "was" : "were";
    notes.push(
      `${someNames(unclear)} ${were} found in several places, none a better match, so left as ${unclear.length === 1 ? "it was" : "they were"}.`,
    );
  }
  return notes.join(" ");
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
