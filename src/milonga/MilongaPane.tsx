import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { onFileDrop, type FileDropHandlers, type Point } from "../ipc/fileDrop";
import { DROP_TARGET_ATTRIBUTE, dropTargetAt, encodeTarget } from "./dropTarget";
import { modalOpen } from "../shared/modal";
import { describeTime } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { MilongaList } from "./MilongaList";
import { MilongaTitle } from "./MilongaTitle";
import { usePreferencesStore } from "../settings/preferencesStore";
import { ColumnPicker } from "../shared/ColumnPicker";
import { TANDA_COLUMNS } from "./tandaColumns";
import { ClearEmptyTandas } from "./ClearEmptyTandas";
import { FoldAllTandas } from "./FoldAllTandas";
import { HighlightIncomplete } from "./HighlightIncomplete";
import { RepairButton } from "./RepairButton";
import { SideDivider } from "./SideDivider";
import { SidePanel } from "./SidePanel";
import { FoldStrip } from "../shared/FoldStrip";
import { useFold } from "../shared/useFold";
import { sideColumns } from "./sideWidth";
import "./milonga.css";
import { useReveal } from "./useReveal";
import { toggleKey } from "../shared/platform";
import { isTextField } from "../shared/textField";
import { listening } from "../shared/listening";
import { inOwnKeys, overOwnDrop } from "../shared/ownArea";
import { onPageDrag } from "../shared/pageDrag";

const NEW_TANDA = encodeTarget({ kind: "newTanda" });

/**
 * The milonga: the whole main window. Tracks arrive by dragging files or
 * folders from Finder onto a tanda (adds to it), a cortina slot (fills it),
 * the gap above a tanda (starts a new tanda there), or the space below the
 * last tanda (starts a new tanda at the end). `belowDetails`
 * goes at the bottom of the side panel (App puts the Display section there).
 */
export function MilongaPane({
  belowDetails,
  byTitle,
}: {
  belowDetails?: ReactNode;
  /** After the milonga's name (App puts the display's 🖥️ there). */
  byTitle?: ReactNode;
}) {
  useReveal();
  const view = useMilongaStore((s) => s.view);
  const busy = useMilongaStore((s) => s.busy);
  const notice = useMilongaStore((s) => s.notice);
  const error = useMilongaStore((s) => s.error);
  const { load, drop, select, removeSelected, selectAll } = useMilongaStore.getState();
  /** Files are being dragged over the window. */
  const [dragging, setDragging] = useState(false);
  const body = useRef<HTMLDivElement>(null);
  const sidePanelId = useId();
  const savedWidth = usePreferencesStore((s) => s.preferences.sidePanelWidth);
  /** The side panel's width while its border is dragged. */
  const [draggedWidth, setDraggedWidth] = useState<number | null>(null);
  const sideWidth = draggedWidth ?? savedWidth;
  const sideCollapsed = usePreferencesStore((s) => s.preferences.sidePanelCollapsed);
  const { toggle: sideToggle, fold: foldSide } = useFold(
    sideCollapsed,
    (sidePanelCollapsed) => void usePreferencesStore.getState().change({ sidePanelCollapsed }),
  );
  /** The encoded drop target under the cursor while dragging, or null. */
  const [hover, setHover] = useState<string | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  // Delete/Backspace removes the selection; Escape deselects; ⌘A (Ctrl+A on
  // Windows) selects every row. Ignored while typing in a field, where those
  // keys edit text, and while a modal (Settings) is open: it isn't about the
  // selection.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      // Not behind the Settings window, nor in the library (its own keys).
      if (modalOpen() || inOwnKeys(target)) return;
      // ⌘A: in a text field, its text; anywhere else (a checkbox, a
      // slider), every row.
      if (event.key.toLowerCase() === "a" && toggleKey(event) && !event.shiftKey) {
        if (isTextField(target)) return;
        event.preventDefault();
        selectAll();
        return;
      }
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        void removeSelected();
      } else if (event.key === "Escape") {
        select(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [removeSelected, select, selectAll]);

  useEffect(() => {
    const encoded = (point: Point) => {
      const target = dropTargetAt(point);
      return target ? encodeTarget(target) : null;
    };
    const stopDragging = () => {
      setDragging(false);
      setHover(null);
    };
    const handlers: FileDropHandlers = {
      // Over the library (which takes drops itself): not the milonga's.
      onOver: (point) => {
        const ours = !overOwnDrop(point);
        setDragging(ours);
        setHover(ours ? encoded(point) : null);
      },
      onLeave: stopDragging,
      onDrop: (paths, point) => {
        stopDragging();
        if (!overOwnDrop(point)) void drop(paths, dropTargetAt(point));
      },
    };
    // Files from Finder, and tracks dragged from the library: the same. A
    // saved tanda from the library: a new tanda where it's let go.
    const stopFinder = listening(onFileDrop(handlers));
    const stopPage = onPageDrag({
      ...handlers,
      onDrop: (dragged, point) => {
        if (dragged.kind === "files") return handlers.onDrop(dragged.paths, point);
        stopDragging();
        if (overOwnDrop(point)) return;
        void useMilongaStore.getState().insertSavedTanda(dragged.id, dropTargetAt(point));
      },
    });
    return () => {
      stopFinder();
      stopPage();
    };
  }, [drop]);

  const tandas = view?.tandas ?? [];
  const trackCount = tandas.reduce((sum, t) => sum + t.tracks.length, 0);
  const counts = `${tandas.length} ${tandas.length === 1 ? "tanda" : "tandas"}, ${trackCount} ${trackCount === 1 ? "track" : "tracks"}`;
  // Cortinas count only when they fade by themselves: otherwise their
  // length depends on when the DJ fades them (Rust says which).
  const time = view && trackCount > 0 ? describeTime(view.time) : null;
  const which = view?.timeCountsCortinas ? "(with auto cortina fades)" : "(without cortinas)";
  const statusText = time
    ? `${counts}, ${time.text}${time.note ? "+" : ""} ${which}${time.note ? `. ${time.note}` : ""}`
    : counts;
  const summary = time ? (
    <>
      {counts}, {time.text}
      {time.note && "+"} {which}
      {time.note && <span className="visually-hidden"> ({time.note})</span>}
    </>
  ) : (
    counts
  );

  return (
    <section className={`pane milonga-pane${dragging ? " dragging" : ""}`} aria-label="Milonga">
      <div
        className="milonga-toolbar"
        style={{ gridTemplateColumns: sideColumns(sideWidth, sideCollapsed) }}
      >
        <div className="milonga-toolbar-main">
          <MilongaTitle view={view} />
          {byTitle}
          <div className="milonga-toolbar-end">
            <RepairButton />
            <ClearEmptyTandas />
            <FoldAllTandas />
            <HighlightIncomplete />
            <ColumnPicker
              set={TANDA_COLUMNS}
              label="Tanda columns"
              title="Which columns the tandas show, in every milonga (drag a header to move its column, its right edge to resize it)"
            />
          </div>
        </div>
        <span
          className="milonga-status"
          role="status"
          aria-label="Milonga status"
          // In full: it's cut short when the side panel is narrow.
          title={busy ? undefined : statusText}
        >
          {busy ? "Working…" : summary}
        </span>
      </div>
      {notice && (
        // At the right of the list's column, by the buttons that give most
        // notices ("Find missing tracks", "Clear empty tandas").
        <div
          className="milonga-notice-row"
          style={{ gridTemplateColumns: sideColumns(sideWidth, sideCollapsed) }}
        >
          <p className="milonga-notice">{notice}</p>
        </div>
      )}
      {error && (
        <p className="milonga-error" role="alert">
          {error}
        </p>
      )}

      <div
        className="milonga-body"
        ref={body}
        style={{ gridTemplateColumns: sideColumns(sideWidth, sideCollapsed) }}
      >
        {view && tandas.length > 0 ? (
          <MilongaList view={view} hover={hover} />
        ) : (
          <p
            className={`drop-hint${hover === NEW_TANDA ? " drop-hover" : ""}`}
            {...{ [DROP_TARGET_ATTRIBUTE]: NEW_TANDA }}
          >
            Drag tracks or folders from Finder here to start a tanda.
          </p>
        )}
        {sideCollapsed ? (
          <>
            {/* The border's place, empty: the strip in the panel's. */}
            <span aria-hidden="true" />
            <FoldStrip
              id={sidePanelId}
              name="Details"
              icon="📋"
              onOpen={() => foldSide(false)}
              button={sideToggle}
            />
          </>
        ) : (
          <>
            <SideDivider
              body={body}
              width={sideWidth}
              onDrag={setDraggedWidth}
              controls={sidePanelId}
            />
            <SidePanel id={sidePanelId} onFold={foldSide} foldButton={sideToggle}>
              {belowDetails}
            </SidePanel>
          </>
        )}
      </div>
    </section>
  );
}
