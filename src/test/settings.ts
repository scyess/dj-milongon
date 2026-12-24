import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";
import type { FoundTag } from "../ipc/bindings/FoundTag";
import type { Preferences } from "../ipc/bindings/Preferences";
import type { TagMapping } from "../ipc/bindings/TagMapping";

/** As Rust's `TagMapping::default()`. */
export const DEFAULT_TAG_MAPPING: TagMapping = {
  title: [{ kind: "title" }],
  orchestra: [{ kind: "artist" }, { kind: "albumArtist" }],
  singer: [
    { kind: "custom", name: "SINGER" },
    { kind: "custom", name: "VOCALIST" },
    { kind: "grouping" },
  ],
  album: [{ kind: "album" }],
  year: [{ kind: "date" }],
  genre: [{ kind: "genre" }],
};

/**
 * Answers the settings commands, starting from `preferences` (Rust's
 * defaults). `choose` stands in for the DJ in Rust's folder dialog: the
 * folder picked, or null for Cancel. Every file has the tags in `tags`.
 */
export function settingsHandlers(
  // Rust's defaults (as the page has them until Rust answers).
  preferences: Preferences = DEFAULT_PREFERENCES,
  choose: () => string | null = () => null,
  tags: FoundTag[] = [],
) {
  let current = preferences;
  let mapping = DEFAULT_TAG_MAPPING;
  return {
    tag_mapping: () => mapping,
    tag_mapping_set: (args: Record<string, unknown>) => {
      mapping = (args.mapping as TagMapping | null) ?? DEFAULT_TAG_MAPPING;
      return mapping;
    },
    track_tags: () => tags,
    problem_log: () => "/logs/dj-milongon/problems.log",
    preferences: () => current,
    cortina_folder: (args: Record<string, unknown>) => ({
      folder: args.folder ?? null,
      missing: false,
      error: null,
      tracks: [],
    }),
    cortina_folder_choose: () => {
      const folder = choose();
      if (folder) current = { ...current, cortinaFolder: folder };
      return current;
    },
    preset_folder_usual: () => "/Users/dj/Documents/DJ Milongón/Equalizer",
    preset_folder_choose: () => {
      const folder = choose();
      if (folder) current = { ...current, presetFolder: folder };
      return current;
    },
    preferences_set: (args: Record<string, unknown>) => {
      current = args.preferences as Preferences;
      return current;
    },
  };
}
