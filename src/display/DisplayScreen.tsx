import type { CSSProperties } from "react";
import type { DisplayTrack } from "../ipc/bindings/DisplayTrack";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import { details, oneLine } from "./format";

/**
 * What the display shows for `view`: the playing tanda (its header and
 * tracks) or cortina, with the tandas before and after (the next one only
 * if the look in use says to: `showNext`). The display window's, and the
 * side panel's preview of it (in the same stylesheet, `screen.css`, scaled
 * to the preview's box).
 */
export function DisplayContent({ view, showNext }: { view: DisplayView; showNext: boolean }) {
  const next = showNext && view.kind !== "idle" ? view.next : null;
  switch (view.kind) {
    case "idle":
      return null;
    case "tanda":
      return (
        <>
          <Around label="Previous Tanda" info={view.previous} className="display-previous" />
          <section className="display-now" aria-label="Now playing">
            <Header info={view.info} />
            <Tracks tracks={view.tracks} current={view.current} />
          </section>
          <Around label="Next Tanda" info={next} className="display-next" />
        </>
      );
    case "cortina":
      return (
        <>
          <Around label="Previous Tanda" info={view.previous} className="display-previous" />
          <section className="display-now" aria-label="Cortina">
            <h1 className="display-cortina-heading">Cortina</h1>
            <p className="display-cortina-title">{view.title}</p>
            {view.artist && <p className="display-cortina-artist">{view.artist}</p>}
          </section>
          <Around label="Next Tanda" info={next} className="display-next" />
        </>
      );
  }
}

/** Up to this many tracks are listed one per line; more, in two columns. */
const ONE_COLUMN_MAX = 3;

/**
 * The tanda's tracks, numbered: up to three one per line, more in two
 * columns read top to bottom (1 and 2 on the left, 3 and 4 on the right;
 * the owner's, 2026-12-24), centered either way, their numbers in line.
 * The playing track's number becomes ▶, so its title stays in line with
 * the others.
 */
function Tracks({ tracks, current }: { tracks: DisplayTrack[]; current: number | null }) {
  if (tracks.length === 0) return null;
  const rows = tracks.length <= ONE_COLUMN_MAX ? tracks.length : Math.ceil(tracks.length / 2);
  return (
    <ol className="display-tracks" style={{ "--rows": rows } as CSSProperties}>
      {tracks.map((track, i) => (
        <li
          key={i}
          className={i === current ? "current" : undefined}
          aria-current={i === current || undefined}
        >
          <span className="display-track-number" aria-hidden="true">
            {i === current ? "▶" : `${i + 1}.`}
          </span>
          <span className="display-track-title">{track.title}</span>
          {track.orchestra && <span className="display-track-orchestra">{track.orchestra}</span>}
        </li>
      ))}
    </ol>
  );
}

/** A tanda's header, each field only if the tanda has it. */
function Header({ info }: { info: TandaInfo }) {
  const line = details(info);
  return (
    <header className="display-header">
      {info.orchestra && <h1 className="display-orchestra">{info.orchestra}</h1>}
      {info.singer && <p className="display-singer">{info.singer}</p>}
      {line && <p className="display-details">{line}</p>}
    </header>
  );
}

/** The previous or next tanda, on one line; nothing if there's none. */
function Around({
  label,
  info,
  className,
}: {
  label: string;
  info: TandaInfo | null;
  className: string;
}) {
  const line = info ? oneLine(info) : "";
  if (!line) return <div className={`display-around ${className}`} />;
  return (
    <section className={`display-around ${className}`} aria-label={label}>
      <span className="display-label">{label}</span>
      <span className="display-around-line">{line}</span>
    </section>
  );
}
