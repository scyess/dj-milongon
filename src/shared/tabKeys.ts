/**
 * Where a tab list's keys take its choice, from tab `at` of `count`: the
 * arrow keys (wrapping), Home and End; null for any other key, or one
 * with ⌘, Ctrl or Alt. The caller opens that tab and focuses it (the
 * keyboard's pattern for tabs: one Tab stop, the arrows within).
 */
export function tabKeyTarget(
  event: { key: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean },
  at: number,
  count: number,
): number | null {
  if (event.metaKey || event.ctrlKey || event.altKey || count === 0) return null;
  const to = {
    ArrowLeft: (at + count - 1) % count,
    ArrowRight: (at + 1) % count,
    Home: 0,
    End: count - 1,
  }[event.key];
  return to ?? null;
}
