import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { LibraryFilter } from "../ipc/bindings/LibraryFilter";

/**
 * The Tracks tab's filter (the owner's rules, 2026-12-21): orchestras,
 * singers and genres picked from lists of the library's own values, and a
 * year or a range of years. Within one list, any value picked matches (Di
 * Sarli OR D'Arienzo); the lists together must all match (orchestra AND
 * singer). Pure functions, for a list of up to 20,000 tracks.
 */

/** The fields picked from lists. */
export type FilterField = "orchestra" | "singer" | "genre";

export const FILTER_FIELDS: readonly FilterField[] = ["orchestra", "singer", "genre"];

// What's picked in each list, and the years typed: Rust's type, which
// keeps it for the run, the same in the main window and the library's own.
export type { LibraryFilter };

export const NO_FILTER: LibraryFilter = { orchestra: [], singer: [], genre: [], years: "" };

/** The value standing for a track with none (an instrumental's singer, say). */
export const NONE = "";

/** Values a list shows at once: more are found by typing. */
export const MAX_LISTED = 300;

/** How a value shows in its list ("(no singer)" for none). */
export function shownValue(field: FilterField, value: string): string {
  return value === NONE ? `(no ${field})` : value;
}

/** A track's value for `field` (`NONE` if it hasn't one). */
export function valueOf(track: LibraryTrack, field: FilterField): string {
  // Composed one way, as a tagger may not (an "á" one character or two).
  return track[field]?.normalize("NFC").trim() || NONE;
}

/**
 * What a value is compared by: a genre's capitalization doesn't count
 * ("Vals", "vals" and "VALS" are one genre: the owner's rule, 2026-12-22);
 * an orchestra's and a singer's spelling is taken as it is.
 */
export function keyOf(field: FilterField, value: string): string {
  // Not the system's language's rules (Turkish lowers "I" to "ı").
  return field === "genre" ? value.toLowerCase() : value;
}

/** The keys of the values picked in `field`'s list. */
export function pickedKeys(filter: LibraryFilter, field: FilterField): Set<string> {
  return new Set(filter[field].map((value) => keyOf(field, value)));
}

/** Text to compare as the DJ reads it: case and accents ignored ("Morán" = "moran"). */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** The years asked for: from and to, each inclusive, null for no limit. */
export type YearRange = { from: number | null; to: number | null };

/**
 * The years typed: `null` for blank (any year), "invalid" for text that
 * isn't a year or a range. A range given backwards is turned around.
 */
export function parseYears(text: string): YearRange | null | "invalid" {
  const typed = text.trim();
  if (typed === "") return null;
  const year = /^\d{4}$/;
  if (year.test(typed)) return { from: Number(typed), to: Number(typed) };
  // Any dash: hyphens, en and em dashes, a minus sign.
  const range = /^(\d{4})?\s*[-‐‑‒–—−]\s*(\d{4})?$/.exec(typed);
  if (!range || (range[1] === undefined && range[2] === undefined)) return "invalid";
  const [from, to] = [range[1], range[2]].map((y) => (y === undefined ? null : Number(y)));
  return from !== null && to !== null && from > to ? { from: to, to: from } : { from, to };
}

/** Whether the filter asks for anything. */
export function filtering(filter: LibraryFilter): boolean {
  return FILTER_FIELDS.some((field) => filter[field].length > 0) || filter.years.trim() !== "";
}

/** Whether it filters the tracks: years that can't be read don't. */
function narrowing(filter: LibraryFilter): boolean {
  const years = parseYears(filter.years);
  return (
    FILTER_FIELDS.some((field) => filter[field].length > 0) ||
    (years !== null && years !== "invalid")
  );
}

/**
 * A test for tracks matching `filter`, leaving out `except`'s list (for
 * that list's own counts). Years that can't be read (yet: "194" on the way
 * to "1944") don't filter: the field shows they can't be read.
 */
function matcher(filter: LibraryFilter, except?: FilterField): (track: LibraryTrack) => boolean {
  const lists = FILTER_FIELDS.filter((field) => field !== except && filter[field].length > 0).map(
    (field) => [field, pickedKeys(filter, field)] as const,
  );
  const years = parseYears(filter.years);
  return (track) => {
    for (const [field, picked] of lists) {
      if (!picked.has(keyOf(field, valueOf(track, field)))) return false;
    }
    if (years === null || years === "invalid") return true;
    if (track.year === null) return false;
    return (
      (years.from === null || track.year >= years.from) &&
      (years.to === null || track.year <= years.to)
    );
  };
}

/** The tracks matching `filter`, in their order. */
export function applyFilter(tracks: LibraryTrack[], filter: LibraryFilter): LibraryTrack[] {
  return narrowing(filter) ? tracks.filter(matcher(filter)) : tracks;
}

/** A value to pick, and how many tracks would show with it. */
export type Choice = { value: string; count: number };

/**
 * The values of `field` among the tracks the rest of the filter shows,
 * each with how many have it (what picking it would add), in alphabetical
 * order (accents and case ignored), "none" last. A value already picked is
 * always listed, even with none.
 */
export function choices(
  tracks: LibraryTrack[],
  filter: LibraryFilter,
  field: FilterField,
): Choice[] {
  const others = matcher(filter, field);
  // By key: how many tracks, and how many of each spelling.
  const found = new Map<string, { count: number; spellings: Map<string, number> }>();
  const entry = (key: string) => {
    let seen = found.get(key);
    if (!seen) found.set(key, (seen = { count: 0, spellings: new Map() }));
    return seen;
  };
  for (const value of filter[field]) {
    const seen = entry(keyOf(field, value));
    seen.spellings.set(value, seen.spellings.get(value) ?? 0);
  }
  for (const track of tracks) {
    if (!others(track)) continue;
    const value = valueOf(track, field);
    const seen = entry(keyOf(field, value));
    seen.count += 1;
    seen.spellings.set(value, (seen.spellings.get(value) ?? 0) + 1);
  }
  const collator = new Intl.Collator(undefined, { sensitivity: "base" });
  return [...found.values()]
    .map(({ count, spellings }) => ({ value: spelling(spellings, collator), count }))
    .sort((a, b) =>
      a.value === NONE ? 1 : b.value === NONE ? -1 : collator.compare(a.value, b.value),
    );
}

/**
 * The spelling a value is listed by, of those its tracks have: one with a
 * capital then lower case ("Vals" over "vals" and "VALS"), then the most
 * used.
 */
function spelling(spellings: Map<string, number>, collator: Intl.Collator): string {
  // "Vals", not "VALS": a capital, then not all capitals.
  const capital = (text: string) => /^\p{Lu}/u.test(text) && text !== text.toUpperCase();
  return [...spellings].sort(
    ([a, aCount], [b, bCount]) =>
      Number(capital(b)) - Number(capital(a)) || bCount - aCount || collator.compare(a, b),
  )[0][0];
}

/** The choices whose value has `typed` in it, anywhere (case and accents ignored). */
export function narrow(list: Choice[], typed: string): Choice[] {
  const wanted = fold(typed.trim());
  if (wanted === "") return list;
  return list.filter((choice) => choice.value !== NONE && fold(choice.value).includes(wanted));
}

/**
 * How `value` of `field` is spelled in the list now: its tracks' spelling
 * (a genre's capitals, as `choices` picks it), or `value` itself if no
 * track has it.
 */
export function spellingOf(tracks: LibraryTrack[], field: FilterField, value: string): string {
  const key = keyOf(field, value);
  const spellings = new Map<string, number>();
  for (const track of tracks) {
    const own = valueOf(track, field);
    if (keyOf(field, own) === key) spellings.set(own, (spellings.get(own) ?? 0) + 1);
  }
  return spellings.size === 0
    ? value
    : spelling(spellings, new Intl.Collator(undefined, { sensitivity: "base" }));
}

/** Whether two filters ask for the same. */
export function sameFilter(a: LibraryFilter, b: LibraryFilter): boolean {
  return (
    a.years === b.years &&
    FILTER_FIELDS.every(
      (field) =>
        a[field].length === b[field].length && a[field].every((value, i) => value === b[field][i]),
    )
  );
}
