import type { RunningTime } from "../ipc/bindings/RunningTime";

const twoDigits = (n: number) => n.toString().padStart(2, "0");

/** 181000 → "3:01"; from an hour on, 4993000 → "1:23:13". */
export function formatDuration(ms: number | null): string {
  if (ms == null) return "";
  const totalSeconds = Math.round(ms / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const seconds = totalSeconds % 60;
  return hours > 0
    ? `${hours}:${twoDigits(minutes)}:${twoDigits(seconds)}`
    : `${minutes}:${twoDigits(seconds)}`;
}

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
