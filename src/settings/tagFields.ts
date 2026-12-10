import type { TagField } from "../ipc/bindings/TagField";
import type { TagMapping } from "../ipc/bindings/TagMapping";

/** The track fields a mapping reads, in the order the Settings window shows them. */
export const TRACK_FIELDS: { key: keyof TagMapping; label: string }[] = [
  { key: "title", label: "Title" },
  { key: "orchestra", label: "Orchestra" },
  { key: "singer", label: "Singer" },
  { key: "album", label: "Album" },
  { key: "year", label: "Year" },
  { key: "genre", label: "Genre" },
];

type StandardTag = Exclude<TagField, { kind: "custom" }>;

/** The tags every format has, as Rust's `TagField::STANDARD` lists them. */
export const STANDARD_TAGS: StandardTag[] = [
  { kind: "title" },
  { kind: "artist" },
  { kind: "albumArtist" },
  { kind: "album" },
  { kind: "genre" },
  { kind: "grouping" },
  { kind: "date" },
  { kind: "composer" },
  { kind: "comment" },
];

const STANDARD_NAMES: Record<StandardTag["kind"], string> = {
  title: "Title",
  artist: "Artist",
  albumArtist: "Album Artist",
  album: "Album",
  genre: "Genre",
  grouping: "Grouping",
  date: "Date",
  composer: "Composer",
  comment: "Comment",
};

/** How the DJ sees a tag: "Album Artist", or a custom tag's own name. */
export function tagName(tag: TagField): string {
  return tag.kind === "custom" ? tag.name : STANDARD_NAMES[tag.kind];
}

/** A–Z in lower case, the rest as is: Rust's `eq_ignore_ascii_case`. */
function asciiLower(text: string): string {
  return text.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
}

/** The same tag? Custom names match ignoring (ASCII) case, as Rust reads them. */
export function sameTag(a: TagField, b: TagField): boolean {
  if (a.kind === "custom" && b.kind === "custom") return asciiLower(a.name) === asciiLower(b.name);
  return a.kind === b.kind;
}

/** A stable key for a tag in a list (Rust never keeps the same tag twice in one). */
export function tagKey(tag: TagField): string {
  return tag.kind === "custom" ? `custom:${asciiLower(tag.name)}` : tag.kind;
}
