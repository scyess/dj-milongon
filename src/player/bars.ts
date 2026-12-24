import type { Waveform } from "../ipc/bindings/Waveform";

/** One bar of a drawn waveform: its loudest sample and its loudness, 0 to 1. */
export type Bar = { peak: number; level: number };

/**
 * A waveform as `count` bars across, each as loud as the loudest of its
 * columns, scaled so the track's loudest is full height (a quiet transfer
 * from a 78 shows its shape too).
 */
export function toBars(waveform: Waveform, count: number): Bar[] {
  const columns = waveform.peaks.length;
  if (count <= 0 || columns === 0) return [];
  const loudest = Math.max(1, ...waveform.peaks);
  const bars: Bar[] = [];
  for (let i = 0; i < count; i++) {
    const start = Math.floor((i * columns) / count);
    const end = Math.max(start + 1, Math.floor(((i + 1) * columns) / count));
    let peak = 0;
    let level = 0;
    for (let c = start; c < end && c < columns; c++) {
      peak = Math.max(peak, waveform.peaks[c]);
      level = Math.max(level, waveform.levels[c]);
    }
    bars.push({ peak: peak / loudest, level: level / loudest });
  }
  return bars;
}

/**
 * Where to draw `ms` across `width` pixels of a track `durationMs` long (0
 * to `width`); 0 if its length isn't known.
 */
export function xOf(ms: number, durationMs: number | null, width: number): number {
  if (!durationMs || durationMs <= 0) return 0;
  return Math.min(width, Math.max(0, (ms / durationMs) * width));
}
