/** `items` with the item at `from` moved to `to` (the others shifting); itself if unchanged. */
export function moveItem<T>(items: readonly T[], from: number, to: number): readonly T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) {
    return items;
  }
  const next = [...items];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}
