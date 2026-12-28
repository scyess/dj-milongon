import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import type { UsualWidth } from "../shared/columnWidths";
import { COLUMNS } from "../shared/trackColumns";

/** A regular expression's text matching `text` as it is. */
function literal(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Every width `css` gives each of `columns` in a rule of one of `tables`
 * ("`.library-tracks` `.col-x` { width: var(--w-x, 26%) }", or a plain
 * width; `table` for the rules both tables share): so a test keeps a
 * table's `ColumnSet.table` and its CSS alike, and sees a second rule (one
 * width each is expected). A rule for another table, or a `min-width`, is
 * left out.
 */
export function cssWidths(
  css: string,
  tables: string[],
  columns: readonly TrackColumn[],
): Partial<Record<TrackColumn, UsualWidth[]>> {
  const found: Partial<Record<TrackColumn, UsualWidth[]>> = {};
  const selector = `(?:${tables.map(literal).join("|")})`;
  for (const column of columns) {
    const name = literal(`.${COLUMNS[column].className}`);
    // At a rule's start: after the last rule, a comment, or a comma.
    const rules = new RegExp(`(?:^|[},/])\\s*${selector}\\s+${name}\\s*\\{([^}]*)\\}`, "g");
    const widths: UsualWidth[] = [];
    for (const [, body] of css.matchAll(rules)) {
      const width = /(?<![\w-])width:\s*(?:var\(--w-\w+,\s*)?([\d.]+)(px|%)/.exec(body);
      if (!width) continue;
      const [, amount, unit] = width;
      widths.push(unit === "%" ? (`${Number(amount)}%` as const) : Number(amount));
    }
    found[column] = widths;
  }
  return found;
}

/** `usual` as `cssWidths` should find it: one width each. */
export function eachOnce(
  usual: Partial<Record<TrackColumn, UsualWidth>>,
): Partial<Record<TrackColumn, UsualWidth[]>> {
  return Object.fromEntries(Object.entries(usual).map(([column, width]) => [column, [width]]));
}
