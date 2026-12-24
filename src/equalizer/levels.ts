import type { EqLevels } from "../ipc/bindings/EqLevels";

/**
 * The equalizer's levels as the page shows them and reads them typed in.
 * Rust holds the rules (the range, a tenth of a dB) and keeps every level
 * within them; these only show them and catch what's typed.
 */

/** The furthest a level goes, up or down, in dB (as Rust's `LIMIT_DB`). */
export const LIMIT_DB = 15;

/** The bands, lowest first: their labels, and their names for a screen reader. */
export const BANDS = [
  { label: "32", name: "32 Hz" },
  { label: "64", name: "64 Hz" },
  { label: "125", name: "125 Hz" },
  { label: "250", name: "250 Hz" },
  { label: "500", name: "500 Hz" },
  { label: "1k", name: "1 kHz" },
  { label: "2k", name: "2 kHz" },
  { label: "4k", name: "4 kHz" },
  { label: "8k", name: "8 kHz" },
  { label: "16k", name: "16 kHz" },
] as const;

/** Every level at 0 dB: the sound as recorded. */
export const FLAT: EqLevels = { preamp: 0, bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };

/** A level as shown: "+3", "−2.5", "0" (a real minus sign, as typeset). */
export function showLevel(db: number): string {
  const rounded = Math.round(db * 10) / 10;
  if (rounded === 0) return "0";
  const digits = Math.abs(rounded).toFixed(1).replace(/\.0$/, "");
  return `${rounded > 0 ? "+" : "−"}${digits}`;
}

/**
 * A level typed in, to a tenth of a dB, or null if it isn't one in the
 * range: "3", "+3", "-2.5", "−2,5" (a comma or a typeset minus too), "3 dB".
 */
export function readLevel(text: string): number | null {
  const plain = text
    .trim()
    .replace(/\s*db$/i, "")
    .replace("−", "-")
    .replace(",", ".");
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(plain)) return null;
  const db = Number(plain);
  if (!Number.isFinite(db) || Math.abs(db) > LIMIT_DB) return null;
  return Math.round(db * 10) / 10 || 0;
}

/** `levels` with the pre-amp (index null) or a band set to `db`. */
export function withLevel(levels: EqLevels, band: number | null, db: number): EqLevels {
  if (band === null) return { ...levels, preamp: db };
  const bands = [...levels.bands] as EqLevels["bands"];
  bands[band] = db;
  return { ...levels, bands };
}
