import { useEffect, useState, type CSSProperties } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplayTrack } from "../ipc/bindings/DisplayTrack";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import {
  getDisplay,
  getDisplayLook,
  imageUrl,
  isDisplayFullscreen,
  leaveDisplayFullscreen,
  makeDisplayFullscreen,
  onDisplay,
  onDisplayLook,
} from "../ipc/display";
import { details, oneLine } from "./format";
import { lookStyle } from "./look";
import "./display.css";

/**
 * Follows what Rust sends on `subscribe`, after asking once with `ask`.
 * Listens first, so nothing sent while asking is lost; an event that
 * arrives before the answer is newer, so the answer is then ignored.
 */
function useFromRust<T>(
  initial: T,
  ask: () => Promise<T>,
  subscribe: (handler: (value: T) => void) => Promise<() => void>,
): T {
  const [value, setValue] = useState(initial);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    let heard = false;
    subscribe((next) => {
      heard = true;
      setValue(next);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    ask()
      .then((current) => {
        if (!heard && !cancelled) setValue(current);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // `ask` and `subscribe` are module functions: they never change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return value;
}

/** How long after the last resize to check again (macOS animates full screen). */
export const SETTLE_MS = 1000;

/**
 * Whether the window is full screen; re-checked whenever it resizes, and
 * again once resizing has settled. (Leaving full screen resizes the window
 * during macOS's animation, before the window says it isn't full screen.)
 */
function useFullscreen(): boolean | null {
  const [fullscreen, setFullscreen] = useState<boolean | null>(null);
  useEffect(() => {
    let cancelled = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const check = () => {
      isDisplayFullscreen()
        .then((now) => {
          if (!cancelled) setFullscreen(now);
        })
        .catch(() => {});
    };
    const onResize = () => {
      check();
      clearTimeout(settle);
      settle = setTimeout(check, SETTLE_MS);
    };
    check();
    window.addEventListener("resize", onResize);
    return () => {
      cancelled = true;
      clearTimeout(settle);
      window.removeEventListener("resize", onResize);
    };
  }, []);
  return fullscreen;
}

/**
 * How long after going full screen a double-click is ignored: one on the
 * Full screen button would otherwise take it straight back out.
 */
export const DOUBLE_CLICK_GRACE_MS = 600;

/**
 * Esc, or a double-click anywhere, takes the window out of full screen. Esc
 * as on macOS, where the page handles it too (so the system doesn't act on
 * it as well); Windows has no key of its own for it.
 */
function useLeaveFullscreenOnEscOrDoubleClick(fullscreen: boolean) {
  useEffect(() => {
    if (!fullscreen) return;
    const since = Date.now();
    const leave = () => void leaveDisplayFullscreen().catch(() => {});
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.repeat) return;
      event.preventDefault();
      leave();
    };
    const onDoubleClick = () => {
      if (Date.now() - since >= DOUBLE_CLICK_GRACE_MS) leave();
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("dblclick", onDoubleClick);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("dblclick", onDoubleClick);
    };
  }, [fullscreen]);
}

/**
 * The display window, for the dancers: usually full screen on a second
 * monitor or a projector. It shows only what Rust sends it (see
 * `src-tauri/src/display.rs`): the playing tanda or cortina, with the
 * tandas around it, in the milonga's look.
 */
export function DisplayApp() {
  const view = useFromRust<DisplayView>({ kind: "idle" }, getDisplay, onDisplay);
  const look = useFromRust<DisplayLook | null>(null, getDisplayLook, onDisplayLook);
  const fullscreen = useFullscreen();
  useLeaveFullscreenOnEscOrDoubleClick(fullscreen === true);

  const style = look ? lookStyle(look, look.image ? imageUrl(look.image) : null) : undefined;
  const windowed = fullscreen === false;
  return (
    <main className={`display display-${view.kind}${windowed ? " windowed" : ""}`} style={style}>
      {content(view)}
      {windowed && (
        <button
          type="button"
          className="display-fullscreen"
          onClick={() => void makeDisplayFullscreen().catch(() => {})}
        >
          Full screen
        </button>
      )}
    </main>
  );
}

function content(view: DisplayView) {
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
          <Around label="Next Tanda" info={view.next} className="display-next" />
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
          <Around label="Next Tanda" info={view.next} className="display-next" />
        </>
      );
  }
}

/**
 * The tanda's tracks, numbered, in two columns read top to bottom (1 and 2
 * on the left, 3 and 4 on the right). The playing track's number becomes ▶,
 * so its title stays in line with the others.
 */
function Tracks({ tracks, current }: { tracks: DisplayTrack[]; current: number | null }) {
  const rows = Math.ceil(tracks.length / 2);
  return (
    <ol className="display-tracks" style={{ "--rows": rows } as CSSProperties}>
      {tracks.map((track, i) => (
        <li key={i} className={trackClass(i, current)} aria-current={i === current || undefined}>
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

/** Played tracks are dimmed; the playing one stands out. */
function trackClass(index: number, current: number | null): string | undefined {
  if (current === null) return undefined;
  if (index === current) return "current";
  return index < current ? "played" : undefined;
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
