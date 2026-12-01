import type { DroppedTracks } from "../ipc/bindings/DroppedTracks";

/** 181000 → "3:01". */
export function formatDuration(ms: number | null): string {
  if (ms == null) return "";
  const totalSeconds = Math.round(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

/** A note for the DJ about a drop, or null if everything went in normally. */
export function describeDrop(dropped: DroppedTracks): string | null {
  if (dropped.tracks.length === 0) {
    return "No audio files found in what you dropped.";
  }
  if (dropped.skipped > 0) {
    const items =
      dropped.skipped === 1 ? "1 item that isn't" : `${dropped.skipped} items that aren't`;
    return `Skipped ${items} audio.`;
  }
  return null;
}
