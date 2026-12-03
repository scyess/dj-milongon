/**
 * Wraps a "send these overrides" function so it only sends when the
 * overrides actually changed (ignoring empty fields).
 */
export function useOverrideEditor<T extends object>(current: T, send: (next: T) => void) {
  return (next: T) => {
    const normalize = (o: T) =>
      JSON.stringify(Object.entries(o).filter(([, v]) => v !== null && v !== undefined));
    if (normalize(next) !== normalize(current)) send(next);
  };
}
