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
