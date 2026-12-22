/** `items` with the item at `from` moved to `to` (the others shifting); itself if unchanged. */
export function moveItem<T>(items: readonly T[], from: number, to: number): readonly T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) {
    return items;
  }
  const next = [...items];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/**
 * `items` with `item` moved to where `onto` is (a column's header dropped
 * on another, a tag on another); null if either isn't there or nothing
 * moves.
 */
export function moveOnto<T>(items: readonly T[], item: T, onto: T | null): readonly T[] | null {
  const [from, to] = [items.indexOf(item), onto === null ? -1 : items.indexOf(onto)];
  if (from < 0 || to < 0 || from === to) return null;
  return moveItem(items, from, to);
}
