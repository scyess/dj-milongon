import { invoke } from "@tauri-apps/api/core";
import type { MetadataTag } from "./bindings/MetadataTag";
import type { MilongaView } from "./bindings/MilongaView";
import type { TagChange } from "./bindings/TagChange";
import type { TrackColumn } from "./bindings/TrackColumn";
import type { TrackMetadata } from "./bindings/TrackMetadata";

/**
 * Typed wrappers for the metadata dialog's commands in
 * `src-tauri/src/commands/metadata.rs`.
 */

/** Every tag of the file at `path` (the open milonga's or the library's). */
export function getTrackMetadata(path: string): Promise<TrackMetadata> {
  return invoke<TrackMetadata>("track_metadata", { path });
}

/**
 * Writes `changes` into the file at `path` (the DJ's explicit action, after
 * the question): the milonga as it is then, its rows showing what the file
 * says now.
 */
export function writeTrackMetadata(path: string, changes: TagChange[]): Promise<MilongaView> {
  return invoke<MilongaView>("track_metadata_write", { path, changes });
}

/**
 * A library cell edited (its double-click; the DJ's explicit action, after
 * the question): `value` (blank: removed) written as the tag behind
 * `column` in the file at `path`. The milonga and the library then show
 * what it says (Rust tells them).
 */
export function writeTrackCell(path: string, column: TrackColumn, value: string): Promise<void> {
  return invoke<void>("track_write_cell", { path, column, value });
}

/**
 * "Add Custom Tag": the custom tag named `name` for the file at `path`
 * (its own, values and all, or a new one, blank); refused, saying why, for
 * a name the file can't have.
 */
export function getCustomTag(path: string, name: string): Promise<MetadataTag> {
  return invoke<MetadataTag>("track_metadata_custom", { path, name });
}
