import type { TandaOverrides } from "../ipc/bindings/TandaOverrides";
import type { TrackOverrides } from "../ipc/bindings/TrackOverrides";

/**
 * How the side panel turns what the DJ typed into an override.
 *
 * A field shows the value the DJ sees. Typing the file's (or derived) value
 * back means "no override"; anything else is an override. An empty field is
 * an override too: "show nothing here", even though the file has a value.
 */
export function textOverride(input: string, original: string | null): string | null {
  const typed = input.trim();
  return typed === (original ?? "").trim() ? null : typed;
}

/** Like {@link textOverride}, but a track always has a title: empty means "use the file's". */
export function titleOverride(input: string, original: string): string | null {
  const typed = input.trim();
  return typed === "" || typed === original.trim() ? null : typed;
}

/**
 * A year override: a year, `""` to hide the file's year (one known to be
 * wrong), or null for none. Returns "invalid" if it isn't a plausible year.
 */
export function yearOverride(
  input: string,
  original: number | null,
): number | "" | null | "invalid" {
  const typed = input.trim();
  if (typed === "") return original === null ? null : "";
  if (!/^\d{4}$/.test(typed)) return "invalid";
  const year = Number(typed);
  if (year < 1850 || year > 2100) return "invalid";
  return year === original ? null : year;
}

/** How many fields are overridden. */
export function countOverrides(overrides: TrackOverrides | TandaOverrides): number {
  return Object.values(overrides).filter((v) => v !== null && v !== undefined).length;
}

const TRACK_FIELDS: [keyof TrackOverrides, string][] = [
  ["title", "Title"],
  ["orchestra", "Orchestra"],
  ["singer", "Singer"],
  ["year", "Year"],
  ["genre", "Genre"],
];

/** The names of a track's overridden fields, in the side panel's order. */
export function overriddenFields(overrides: TrackOverrides): string[] {
  return TRACK_FIELDS.filter(
    ([key]) => overrides[key] !== null && overrides[key] !== undefined,
  ).map(([, label]) => label);
}
