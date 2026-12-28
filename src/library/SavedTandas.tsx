import type { PointerEvent } from "react";
import type { SavedTandaView } from "../ipc/bindings/SavedTandaView";
import { PreviewButton } from "../player/PreviewButton";
import { classNames } from "../shared/classNames";
import "../shared/trackCells.css";
import { describeTime } from "../shared/duration";
import { isOwnWindow, prepareTandaDrag } from "./ownWindow";
import { RowDragLabel } from "./RowDragLabel";
import { useSavedTandasStore } from "./savedTandasStore";
import { useRowDrag, type DragStart } from "./useRowDrag";

/** What a drag from a saved tanda's row takes: the saved tanda, put in as a new tanda. */
function savedTandaDrag(tanda: SavedTandaView): DragStart {
  return () => ({ dragged: { kind: "savedTanda", id: tanda.id }, label: tanda.name });
}

/**
 * "Osvaldo Pugliese · Tango · 11:42": what's known of it, its time last
 * ("+" when some tracks' length isn't known, as a milonga's tanda shows it).
 */
function details(tanda: SavedTandaView): string {
  const time = describeTime(tanda.time);
  const length = tanda.tracks.length > 0 ? `${time.text}${time.note ? "+" : ""}` : null;
  return [tanda.orchestra, tanda.genre, length].filter(Boolean).join(" · ");
}

/**
 * The library's Tandas tab: the tandas the DJ saved from a milonga (a
 * tanda's right-click menu, or one dragged into the library), by name, orchestra and genre. Each opens to show its tracks
 * (each with 🎧, to preview it on the headphones), goes with × (asking
 * first), and is dragged into the milonga, where it's
 * always a new tanda. They aren't renamed or changed here: that's done in
 * a milonga, and saved again.
 */
export function SavedTandas() {
  const tandas = useSavedTandasStore((s) => s.tandas);
  const opened = useSavedTandasStore((s) => s.opened);
  const { press, endsDrag } = useRowDrag();

  if (tandas === null) return null;
  if (tandas.length === 0) {
    return (
      <p className="library-empty">
        No saved tandas yet. To save one, right-click a tanda&apos;s header in the milonga and
        choose “Add New to Library…”{isOwnWindow() ? "" : ", or drag the tanda onto the library"}.
      </p>
    );
  }

  return (
    <div className="library-scroll">
      <ul className="saved-tandas" aria-label="Saved tandas">
        {tandas.map((tanda) => {
          const open = opened.has(tanda.id);
          const tracksId = `saved-tanda-tracks-${tanda.id}`;
          return (
            <li key={tanda.id} className="saved-tanda">
              <div
                className="saved-tanda-row"
                title="Drag into the milonga to add it as a new tanda"
                // × is pressed, not dragged (the rest opens it on a click,
                // and drags it on a move).
                onPointerDown={(event: PointerEvent<HTMLElement>) => {
                  const on = event.target instanceof Element ? event.target : null;
                  if (!on?.closest(".saved-tanda-remove")) {
                    prepareTandaDrag(tanda.id);
                    press(savedTandaDrag(tanda))(event);
                  }
                }}
              >
                <button
                  type="button"
                  className="saved-tanda-open"
                  aria-expanded={open}
                  aria-controls={open ? tracksId : undefined}
                  onClick={() => {
                    if (!endsDrag()) useSavedTandasStore.getState().toggleOpened(tanda.id);
                  }}
                >
                  <span aria-hidden="true">{open ? "▾" : "▸"}</span>
                  <span className="saved-tanda-name">{tanda.name}</span>
                  <span
                    className="saved-tanda-details"
                    title={describeTime(tanda.time).note ?? undefined}
                  >
                    {details(tanda)}
                  </span>
                </button>
                <button
                  type="button"
                  className="saved-tanda-remove"
                  aria-label={`Remove ${tanda.name} from the library`}
                  title="Remove from the library"
                  onClick={() => void useSavedTandasStore.getState().remove(tanda)}
                >
                  ×
                </button>
              </div>
              {open && (
                <ol id={tracksId} className="saved-tanda-tracks">
                  {tanda.tracks.map((track, index) => (
                    <li
                      key={index}
                      className={classNames("saved-tanda-track", track.missing && "track-missing")}
                    >
                      {/* The title gives way (…) to the MISSING tag after it. */}
                      <span className="title-cell">
                        <PreviewButton
                          className="preview-button"
                          path={track.path}
                          name={track.title}
                          disabled={track.missing}
                        />
                        <span className="title-text">{track.title}</span>
                        {track.missing && <span className="badge-missing">missing</span>}
                      </span>
                    </li>
                  ))}
                </ol>
              )}
            </li>
          );
        })}
      </ul>
      <RowDragLabel />
    </div>
  );
}
