import { Fragment, useEffect, useState } from "react";
import { onFileDrop } from "../ipc/fileDrop";
import { CortinaSlot } from "./CortinaSlot";
import { DROP_TARGET_ATTRIBUTE, dropTargetAt, encodeTarget } from "./dropTarget";
import { useMilongaStore } from "./milongaStore";
import { TandaBlock } from "./TandaBlock";
import "./milonga.css";

const NEW_TANDA = encodeTarget({ kind: "newTanda" });

/**
 * The milonga: the whole main window. Tracks arrive by dragging files or
 * folders from Finder onto a tanda (adds to it), a cortina slot (fills it),
 * or anywhere else (starts a new tanda).
 */
export function MilongaPane() {
  const view = useMilongaStore((s) => s.view);
  const busy = useMilongaStore((s) => s.busy);
  const notice = useMilongaStore((s) => s.notice);
  const error = useMilongaStore((s) => s.error);
  const { load, drop, newMilonga, open, save, saveAs } = useMilongaStore.getState();
  /** The encoded drop target under the cursor while dragging, or null. */
  const [hover, setHover] = useState<string | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    // Subscribing is async, so the component may unmount before it finishes;
    // `cancelled` makes sure we still unsubscribe in that case.
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onFileDrop({
      onOver: (point) => setHover(encodeTarget(dropTargetAt(point))),
      onLeave: () => setHover(null),
      onDrop: (paths, point) => {
        setHover(null);
        void drop(paths, dropTargetAt(point));
      },
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [drop]);

  const tandas = view?.tandas ?? [];
  const trackCount = tandas.reduce((sum, t) => sum + t.tracks.length, 0);
  const summary = `${tandas.length} ${tandas.length === 1 ? "tanda" : "tandas"}, ${trackCount} ${trackCount === 1 ? "track" : "tracks"}`;

  return (
    <section className={`pane milonga-pane${hover ? " dragging" : ""}`} aria-label="Milonga">
      <div className="milonga-toolbar">
        <h2>
          {view?.name ?? "Milonga"}
          {view?.dirty && (
            <>
              <span className="dirty-marker" title="Unsaved changes" aria-hidden="true">
                •
              </span>
              <span className="visually-hidden">, unsaved changes</span>
            </>
          )}
        </h2>
        <button type="button" onClick={newMilonga} disabled={busy}>
          New
        </button>
        <button type="button" onClick={() => open()} disabled={busy}>
          Open…
        </button>
        <button type="button" onClick={save} disabled={busy || !view}>
          Save
        </button>
        <button type="button" onClick={saveAs} disabled={busy || !view}>
          Save As…
        </button>
        <span className="milonga-status" role="status">
          {busy ? "Working…" : summary}
        </span>
      </div>
      {notice && <p className="milonga-notice">{notice}</p>}
      {error && (
        <p className="milonga-error" role="alert">
          {error}
        </p>
      )}

      {tandas.length === 0 ? (
        <p
          className={`drop-hint${hover === NEW_TANDA ? " drop-hover" : ""}`}
          {...{ [DROP_TARGET_ATTRIBUTE]: NEW_TANDA }}
        >
          Drag tracks or folders from Finder here to start a tanda.
        </p>
      ) : (
        <div className="milonga-scroll">
          {tandas.map((tanda, i) => (
            <Fragment key={i}>
              {i > 0 && (
                <CortinaSlot
                  cortina={view?.cortinas[i - 1] ?? null}
                  slot={i - 1}
                  hovered={hover === encodeTarget({ kind: "cortina", slot: i - 1 })}
                />
              )}
              <TandaBlock
                tanda={tanda}
                index={i}
                hovered={hover === encodeTarget({ kind: "tanda", index: i })}
              />
            </Fragment>
          ))}
          <div
            className={`new-tanda-zone${hover === NEW_TANDA ? " drop-hover" : ""}`}
            {...{ [DROP_TARGET_ATTRIBUTE]: NEW_TANDA }}
          >
            Drop here to start a new tanda
          </div>
        </div>
      )}
    </section>
  );
}
