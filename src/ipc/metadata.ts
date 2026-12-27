import { invoke } from "@tauri-apps/api/core";
import type { MetadataTag } from "./bindings/MetadataTag";
import type { MilongaView } from "./bindings/MilongaView";
import type { TagChange } from "./bindings/TagChange";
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
 * "Add Custom Tag": the custom tag named `name` for the file at `path`
 * (its own, values and all, or a new one, blank); refused, saying why, for
 * a name the file can't have.
 */
export function getCustomTag(path: string, name: string): Promise<MetadataTag> {
  return invoke<MetadataTag>("track_metadata_custom", { path, name });
}
