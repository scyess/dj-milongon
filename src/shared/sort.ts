import type { Sort } from "../ipc/bindings/Sort";

/**
 * Sorting a list by one of its columns (the cortina list, the library):
 * a header clicked sorts by it ascending, then descending, then back to
 * the list's own order. Text compares as a person reads it (case and
 * accents aside, numbers as numbers), numbers as numbers; an item without
 * a value goes last either way; ties keep the list's own order.
 */
export type { Sort };

/** A header for `column` clicked, from `sort`. */
export function nextSort<C>(sort: Sort<C> | null, column: C): Sort<C> | null {
  if (sort?.by !== column) return { by: column, descending: false };
  return sort.descending ? null : { by: column, descending: true };
}

/** Text compared as a person reads it: case and accents aside, "Track 9" before "Track 10". */
export const textOrder = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

/**
 * `items` sorted by `valueOf` (null: no value, last either way), ties in
 * their own order. Each value found once, not at every comparison.
 */
export function sortedBy<T>(
  items: readonly T[],
  valueOf: (item: T) => string | number | null,
  descending: boolean,
): T[] {
  const way = descending ? -1 : 1;
  const keyed = items.map((item, place) => ({ item, place, value: valueOf(item) }));
  keyed.sort((a, b) => {
    if (a.value === null || b.value === null) {
      return a.value === b.value ? a.place - b.place : a.value === null ? 1 : -1;
    }
    const order =
      typeof a.value === "number" && typeof b.value === "number"
        ? a.value - b.value
        : textOrder.compare(String(a.value), String(b.value));
    return order * way || a.place - b.place;
  });
  return keyed.map(({ item }) => item);
}

/** How `column` is sorted now, in words ("ascending"), for `aria-sort` and names. */
export function sortWord<C>(sort: Sort<C> | null, column: C): "ascending" | "descending" | null {
  if (sort?.by !== column) return null;
  return sort.descending ? "descending" : "ascending";
}

/** Whether two sorts are the same (each answer from Rust is a new object). */
export function sameSort<C>(a: Sort<C> | null, b: Sort<C> | null): boolean {
  return a?.by === b?.by && a?.descending === b?.descending;
}
