import { useEffect, useState } from "react";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import { getDisplay, onDisplay } from "../ipc/display";
import { details, oneLine } from "./format";
import "./display.css";

/**
 * The display window, for the dancers: usually full screen on a second
 * monitor or a projector. It shows only what Rust sends it (see
 * `src-tauri/src/display.rs`): the playing tanda with the tandas around it,
 * or the cortina with the tanda that comes next.
 */
export function DisplayApp() {
  const [view, setView] = useState<DisplayView>({ kind: "idle" });

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // Listen first, so nothing sent while asking is lost; an event that
    // arrives before the answer is newer, so the answer is then ignored.
    let heard = false;
    onDisplay((next) => {
      heard = true;
      setView(next);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    getDisplay()
      .then((current) => {
        if (!heard && !cancelled) setView(current);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return <main className={`display display-${view.kind}`}>{content(view)}</main>;
}

function content(view: DisplayView) {
  switch (view.kind) {
    case "idle":
      return null;
    case "tanda":
      return (
        <>
          <Around label="Previous tanda" info={view.previous} />
          <section className="display-now" aria-label="Now playing">
            <Header info={view.info} />
            <ol className="display-tracks">
              {view.tracks.map((track, i) => (
                <li
                  key={i}
                  className={trackClass(i, view.current)}
                  aria-current={i === view.current || undefined}
                >
                  {track.title}
                  {track.orchestra && (
                    <span className="display-track-orchestra">{track.orchestra}</span>
                  )}
                </li>
              ))}
            </ol>
          </section>
          <Around label="Next tanda" info={view.next} />
        </>
      );
    case "cortina":
      return (
        <>
          <section className="display-now" aria-label="Cortina">
            <p className="display-label">Cortina</p>
            <h1 className="display-cortina-title">{view.title}</h1>
            {view.artist && <p className="display-singer">{view.artist}</p>}
          </section>
          {view.next && (
            <section className="display-coming" aria-label="Next tanda">
              <p className="display-label">Next tanda</p>
              <Header info={view.next} />
            </section>
          )}
        </>
      );
  }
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
function Around({ label, info }: { label: string; info: TandaInfo | null }) {
  const line = info ? oneLine(info) : "";
  if (!line) return <div className="display-around" />;
  return (
    <section className="display-around" aria-label={label}>
      <span className="display-label">{label}</span> {line}
    </section>
  );
}
