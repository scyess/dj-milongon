import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { NowPlaying } from "../ipc/bindings/NowPlaying";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import { fileName } from "../shared/path";

/** What the player bar says about a playing (or next) item. */
export type Described = {
  title: string;
  /** The orchestra, or null. */
  detail: string | null;
  /** Where it is, e.g. "Tanda 2, track 3", or with the tanda's name. */
  place: string;
};

/** Names an item as the milonga shows it (with the DJ's overrides). */
export function describeItem(view: MilongaView | null, item: NowPlaying): Described {
  const { at } = item;
  const name = fileName(item.path);
  if (at?.kind === "track") {
    const track = view?.tandas[at.tanda]?.tracks[at.index]?.track;
    return {
      title: track?.title ?? name,
      detail: track?.orchestra ?? null,
      place: `${view?.tandas[at.tanda]?.label ?? `Tanda ${at.tanda + 1}`}, track ${at.index + 1}`,
    };
  }
  if (at?.kind === "cortina") {
    const track = view?.cortinas[at.slot]?.track;
    return {
      title: track?.title ?? name,
      detail: track?.orchestra ?? null,
      place: `Cortina ${at.slot + 1}`,
    };
  }
  return { title: name, detail: null, place: "No longer in the milonga" };
}

/**
 * The item at `at` in the milonga, as the player bar names a playing one
 * (not playing: at its start), or null if there's none (an empty slot).
 */
export function itemAt(view: MilongaView | null, at: PlayPos): NowPlaying | null {
  const track =
    at.kind === "track"
      ? view?.tandas[at.tanda]?.tracks[at.index]?.track
      : view?.cortinas[at.slot]?.track;
  if (!track) return null;
  return {
    at,
    cortina: at.kind === "cortina",
    path: track.path,
    positionMs: 0,
    durationMs: track.durationMs,
  };
}

export function samePos(a: PlayPos | null | undefined, b: PlayPos): boolean {
  if (!a || a.kind !== b.kind) return false;
  if (a.kind === "cortina" && b.kind === "cortina") return a.slot === b.slot;
  if (a.kind === "track" && b.kind === "track") return a.tanda === b.tanda && a.index === b.index;
  return false;
}

/** The title the milonga shows for a file (for the preview strip), or its file name. */
export function titleForPath(view: MilongaView | null, path: string): string {
  const all = [...(view?.tandas.flatMap((t) => t.tracks) ?? []), ...(view?.cortinas ?? [])];
  const found = all.find((item) => item?.track.path === path);
  return found?.track.title ?? fileName(path);
}
