import type { MetadataTag } from "../ipc/bindings/MetadataTag";
import type { TagChange } from "../ipc/bindings/TagChange";

/** A tag's values as written: trimmed, blank ones left out (as Rust does). */
export function cleaned(values: readonly string[]): string[] {
  return values.map((value) => value.trim()).filter((value) => value !== "");
}

/**
 * What the DJ changed in the dialog: each tag whose values differ (`edited`,
 * by the tags' order), and how many values changed, for the question
 * ("Write 3 changes…"): one per value edited, added or removed.
 */
export function changesOf(
  tags: readonly MetadataTag[],
  edited: readonly (readonly string[])[],
): { changes: TagChange[]; count: number } {
  const changes: TagChange[] = [];
  let count = 0;
  tags.forEach((tag, i) => {
    // By line: lines are only added at the end, so each keeps its value's
    // place (one cleared is one change, not every value after it).
    const lines = edited[i] ?? [];
    let differ = 0;
    for (let at = 0; at < Math.max(tag.values.length, lines.length); at++) {
      if ((tag.values[at] ?? "").trim() !== (lines[at] ?? "").trim()) differ += 1;
    }
    if (differ > 0) {
      changes.push({ key: tag.key, values: cleaned(lines) });
      count += differ;
    }
  });
  return { changes, count };
}
