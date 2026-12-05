import type { TandaInfo } from "../ipc/bindings/TandaInfo";

/** The line under a tanda's orchestra and singer: its years, genre and style, those it has. */
export function details(info: TandaInfo): string {
  return [info.years, info.genre, info.style].filter(Boolean).join(" · ");
}

/** A whole tanda header on one line, for the previous and next tandas. */
export function oneLine(info: TandaInfo): string {
  return [info.orchestra, info.singer, details(info)].filter(Boolean).join(" · ");
}
