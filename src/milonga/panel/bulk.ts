import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TrackChange } from "../../ipc/bindings/TrackChange";
import type { TrackField } from "../../ipc/bindings/TrackField";
import type { TrackOverrides } from "../../ipc/bindings/TrackOverrides";
import type { TrackPos } from "../../ipc/bindings/TrackPos";
import type { TrackView } from "../../ipc/bindings/TrackView";
import { fileName } from "../../shared/path";
import { countOverrides, textOverride, titleOverride, yearOverride } from "../overrides";
import type { Row } from "../selection";

/**
 * Editing several tracks' details at once (milestone 10, item 2): a field
 * shows a value only if every track has the same one; what's typed goes to
 * all of them, each against its own file's value (typing a track's file
 * value back is no edit for that one). Rust gets the tracks by id and sets
 * only that field (`Edit::SetTracksField`), so a change queued meanwhile
 * can't send it to another track, or undo another field.
 */

/** The selected tracks among `rows`, as they are in `view`, with their positions. */
export function selectedTracks(
  view: MilongaView,
  rows: Row[],
): { at: TrackPos; track: TrackView }[] {
  return rows.flatMap((row) => {
    const track = row.kind === "track" ? view.tandas[row.at.tanda]?.tracks[row.at.index] : null;
    return row.kind === "track" && track ? [{ at: row.at, track }] : [];
  });
}

/** What a field shows for a track (as the side panel's field does). */
function shownOf(track: TrackView["track"], field: TrackField): string {
  const value = track[field];
  return value === null || value === undefined ? "" : String(value);
}

/** The value every track shares in `field` (what they show, or the files'), or null if they differ. */
export function shared(
  tracks: TrackView[],
  field: TrackField,
  of: "track" | "tags" = "track",
): string | null {
  const values = new Set(tracks.map((track) => shownOf(track[of], field)));
  return values.size === 1 ? [...values][0] : null;
}

/**
 * Whether `field` gets "Clear for all" (✕): when it shows "Mixed" (it can't
 * be emptied by typing then), except Title (a track always has one: an
 * empty title is the file's). The owner's choice, 2026-12-17.
 */
export function canClearAll(tracks: TrackView[], field: TrackField): boolean {
  return field !== "title" && shared(tracks, field) === null;
}

/** Whether any of them has an edit in `field`. */
export function anyEdited(tracks: TrackView[], field: TrackField): boolean {
  return tracks.some(
    ({ overrides }) => overrides[field] !== null && overrides[field] !== undefined,
  );
}

/** `typed` as `field`'s edit for a track whose file has `tags` (only that field set); "invalid" for a year that isn't one. */
function overrideFor(
  field: TrackField,
  typed: string,
  tags: TrackView["tags"],
): TrackOverrides | "invalid" {
  switch (field) {
    case "title":
      return { title: titleOverride(typed, tags.title) };
    case "orchestra":
      return { orchestra: textOverride(typed, tags.orchestra) };
    case "singer":
      return { singer: textOverride(typed, tags.singer) };
    case "genre":
      return { genre: textOverride(typed, tags.genre) };
    case "year": {
      const year = yearOverride(typed, tags.year);
      return year === "invalid" ? "invalid" : { year };
    }
  }
}

/**
 * The edits that set `field` to `typed` on every track, each against its own
 * file's value; "invalid" for a year that isn't one.
 */
export function bulkChanges(
  tracks: TrackView[],
  field: TrackField,
  typed: string,
): TrackChange[] | "invalid" {
  const changes: TrackChange[] = [];
  for (const { id, tags } of tracks) {
    const overrides = overrideFor(field, typed, tags);
    if (overrides === "invalid") return "invalid";
    changes.push({ id, overrides });
  }
  return changes;
}

/** The edits that take `field` back to every track's file value (↺): the field left unset. */
export function bulkReset(tracks: TrackView[]): TrackChange[] {
  return tracks.map(({ id }) => ({ id, overrides: {} }));
}

/**
 * What "Write changes back" would write for the selected `rows`: their
 * tracks with edits, one per file. The same file selected twice with the
 * same edits is written once; with different edits, nothing is (the last
 * written would win, silently): `conflict` names it. Missing files are
 * skipped, and counted.
 */
export function writePlan(
  view: MilongaView,
  rows: Row[],
): { writes: { at: TrackPos; track: TrackView }[]; conflict: string | null; missing: number } {
  const edited = selectedTracks(view, rows).filter(
    ({ track }) => countOverrides(track.overrides) > 0,
  );
  const byFile = new Map<string, { at: TrackPos; track: TrackView }>();
  let conflict: string | null = null;
  for (const write of edited.filter(({ track }) => !track.missing)) {
    const path = write.track.track.path;
    const earlier = byFile.get(path);
    if (!earlier) byFile.set(path, write);
    else if (!sameEdits(earlier.track.overrides, write.track.overrides)) {
      conflict ??= fileName(path);
    }
  }
  return {
    writes: [...byFile.values()],
    conflict,
    missing: edited.filter(({ track }) => track.missing).length,
  };
}

function sameEdits(a: TrackOverrides, b: TrackOverrides): boolean {
  const fields: TrackField[] = ["title", "orchestra", "singer", "year", "genre"];
  return fields.every((field) => (a[field] ?? null) === (b[field] ?? null));
}
