import { Fragment, memo, useMemo, useRef, useState } from "react";
import {
  DndContext,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  useDroppable,
  useSensor,
  useSensors,
  type DragEndEvent,
  type DragMoveEvent,
  type DragOverEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import { SortableContext, verticalListSortingStrategy } from "@dnd-kit/sortable";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TrackView } from "../ipc/bindings/TrackView";
import { CortinaSlot } from "./CortinaSlot";
import type { Edit } from "../ipc/bindings/Edit";
import {
  collisionFor,
  columnsSideways,
  cortinaDrop,
  draggedRow,
  gapId,
  insertionAt,
  columnDrop,
  isBelow,
  keyboardCoordinates,
  layoutOf,
  moveAcross,
  NEW_TANDA_ID,
  onLibrary,
  parseId,
  rowsDrop,
  tandaId,
  tandaMoveEdit,
  trackDrop,
  trackId,
  type Insertion,
  type Layout,
} from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { useMilongaStore } from "./milongaStore";
import { isFoldedTanda, tandaReceiving, useFoldStore } from "./foldStore";
import { isRowSelected, selectedIds } from "./rows";
import { describeRows, type Row } from "./selection";
import { usePreferencesStore } from "../settings/preferencesStore";
import { SIDEWAYS_SCROLL } from "../shared/columnDrag";
import { useWidthVariables } from "../shared/columnSet";
import { COLUMNS } from "../shared/trackColumns";
import { TANDA_COLUMNS } from "./tandaColumns";
import { TandaBlock } from "./TandaBlock";
import type { ItemId } from "../ipc/bindings/ItemId";
import { tandaDropped, useTandaDropStore } from "../shared/tandaDrop";
import { clickMode } from "../shared/clickMode";
import { dropIntoLibrary } from "./libraryDrop";
import { SaveToLibraryDialog } from "./SaveToLibrary";

/**
 * dnd-kit's pointer sensor, but never for a Ctrl-click on a Mac: a
 * right-click there (a menu opens), which WebKit sends as the main
 * button's press. Left waiting, a drag would start once the menu had
 * taken the release and the mouse moved, no button held. (The library's
 * rows leave it alone too: `useRowDrag`.) As in Java, a subclass hides
 * the static it redefines.
 */
class MilongaPointerSensor extends PointerSensor {
  static activators: typeof PointerSensor.activators = [
    {
      eventName: "onPointerDown",
      handler: (event, options) =>
        clickMode(event.nativeEvent) !== null &&
        PointerSensor.activators[0].handler(event, options),
    },
  ];
}

const NEW_TANDA = encodeTarget({ kind: "newTanda" });

type Props = {
  view: MilongaView;
  /** The Finder drop target under the cursor, encoded, or null. */
  hover: string | null;
};

/**
 * The tandas and cortina slots, with drag and drop: tracks within and between
 * tandas and into cortina slots, cortinas into tandas, several selected rows
 * together, tandas by their headers (or into the library beside it). Rust
 * applies each move; while dragging, a local `layout` previews where one
 * track will land, and a line where a cortina or several rows will.
 */
// Memoized: dragging the side panel's border re-renders the pane on every
// pointer move, and the list doesn't change with it.
export const MilongaList = memo(function MilongaList({ view, hover }: Props) {
  const edit = useMilongaStore((s) => s.edit);
  const insertTandaAbove = useMilongaStore((s) => s.insertTandaAbove);
  const moveTrackToCortina = useMilongaStore((s) => s.moveTrackToCortina);
  /** Where the cortina, or the rows, being dragged would land; null otherwise. */
  const [insertion, setInsertion] = useState<Insertion | null>(null);
  /**
   * The selected rows, while one of them is dragged: all of them move
   * (milestone 10, item 2); null otherwise.
   */
  const [several, setSeveral] = useState<{ rows: Row[]; ids: ItemId[] } | null>(null);
  const collision = useMemo(() => collisionFor(several !== null), [several]);
  /** Track ids per tanda while a track is being dragged; null otherwise. */
  const [layout, setLayout] = useState<Layout | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);
  /** The last drop changed something: no drop animation (it would fly back to where the item was). */
  const [moved, setMoved] = useState(false);

  // The columns' widths, for every tanda (milonga.css reads them).
  const scroll = useRef<HTMLDivElement>(null);
  useWidthVariables(scroll, TANDA_COLUMNS);

  const sensors = useSensors(
    // A small distance before dragging starts, so a click still selects.
    useSensor(MilongaPointerSensor, { activationConstraint: { distance: 5 } }),
    useSensor(KeyboardSensor, { coordinateGetter: keyboardCoordinates }),
  );

  const lookup = useMemo(() => {
    const byId = new Map<string, TrackView>();
    view.tandas.forEach((tanda, t) =>
      tanda.tracks.forEach((track, i) => byId.set(trackId(t, i), track)),
    );
    return (id: string) => byId.get(id);
  }, [view]);

  const viewLayout = useMemo(() => layoutOf(view), [view]);
  const shown = layout ?? viewLayout;
  const tandaIds = view.tandas.map((_, i) => tandaId(i));

  const setDragging = useMilongaStore((s) => s.setDragging);

  const reset = () => {
    setLayout(null);
    setActiveId(null);
    setInsertion(null);
    setDragging(false);
    setSeveral(null);
    useTandaDropStore.setState({ over: false });
  };

  /** Where a cortina or rows dragged now would land (the pointer's half of the track it's over). */
  const landing = ({ active, over }: Pick<DragEndEvent, "active" | "over">) =>
    insertionAt(
      viewLayout,
      over ? String(over.id) : null,
      isBelow(active.rect.current.translated, over?.rect),
    );

  const onDragMove = (event: DragMoveEvent) => {
    const dragged = parseId(event.active.id);
    if (dragged?.kind === "tanda") {
      // Over the library (beside the milonga): it shows it. An empty tanda
      // can't be saved.
      const over =
        onLibrary(event.collisions) && (view.tandas[dragged.index]?.tracks.length ?? 0) > 0;
      if (useTandaDropStore.getState().over !== over) useTandaDropStore.setState({ over });
      return;
    }
    if (dragged?.kind !== "cortina" && !several) return;
    const next = landing(event);
    setInsertion((current) =>
      current?.tanda === next?.tanda && current?.index === next?.index ? current : next,
    );
  };

  const onDragStart = ({ active }: DragStartEvent) => {
    setDragging(true);
    setMoved(false);
    setActiveId(String(active.id));
    // One of several selected rows: they all move, shown by a line where
    // they'd land (the rows stay put meanwhile: owner's choice).
    // Their ids taken now, as everything else follows items by id.
    const { selection } = useMilongaStore.getState();
    const row = draggedRow(active.id);
    if (row && selection?.kind === "rows" && isRowSelected(selection, row)) {
      setSeveral({ rows: selection.rows, ids: selectedIds(view, selection) });
      return;
    }
    if (parseId(active.id)?.kind === "track") setLayout(layoutOf(view));
  };

  const onDragOver = ({ active, over }: DragOverEvent) => {
    if (over && parseId(active.id)?.kind === "track" && !several) {
      // Not into a folded tanda while dragging: it draws no rows, so its
      // source tanda would shrink and move what's under the pointer (a
      // cortina slot). The move is made at the drop.
      if (isFoldedTanda(view, String(over.id))) return;
      setLayout((current) => current && moveAcross(current, String(active.id), String(over.id)));
    }
  };

  const onDragEnd = async ({ active, over, collisions }: DragEndEvent) => {
    const id = String(active.id);
    const overId = over ? String(over.id) : null;
    const dragged = parseId(id);
    const kind = dragged?.kind;
    if (dragged?.kind === "column") {
      // A column moved among one tanda's headers: in every tanda, for the
      // app (a preference, not an edit of the milonga).
      reset();
      const preferences = usePreferencesStore.getState();
      const next = columnDrop(preferences.preferences.trackColumns, id, overId);
      if (next) await preferences.change({ trackColumns: [...next] });
      return;
    }
    // A tanda let go over the library: into it, the milonga left as it is;
    // the library shows its saved tandas. (An empty one goes back.)
    if (dragged?.kind === "tanda" && onLibrary(collisions)) {
      const tanda = view.tandas[dragged.index];
      reset();
      if (!tanda || tanda.tracks.length === 0) return;
      // Taken where it was let go: no flying back.
      setMoved(true);
      tandaDropped();
      void dropIntoLibrary(tanda).catch((err: unknown) =>
        console.error("The tanda couldn't go into the library:", err),
      );
      return;
    }
    let change: Edit | null;
    if (several) {
      change = rowsDrop(several.ids, overId, landing({ active, over }));
    } else if (kind === "track") {
      const current = layout ?? layoutOf(view);
      // Onto a folded tanda: moved there only now (see onDragOver).
      const shown =
        overId && isFoldedTanda(view, overId) ? moveAcross(current, id, overId) : current;
      const drop = trackDrop(shown, id, overId);
      change = drop.edit;
      // Show the track where it landed until Rust's new view arrives.
      if (change) setLayout(drop.layout);
    } else if (kind === "cortina") {
      change = cortinaDrop(id, landing({ active, over }));
    } else {
      change = tandaMoveEdit(id, overId);
    }
    if (!change) return reset();
    // Into a folded tanda: it opens, to show where the track went.
    const receiving = tandaReceiving(view, change);
    if (receiving !== null) useFoldStore.getState().open(receiving);
    setMoved(true);
    setActiveId(null);
    setInsertion(null);
    try {
      // Into a cortina slot: the store says which of its edits stay behind.
      if (change.kind === "moveTrackToCortina") await moveTrackToCortina(change.from, change.slot);
      else await edit(change);
    } finally {
      reset();
    }
  };

  const active = activeId ? parseId(activeId) : null;

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={collision}
      modifiers={[columnsSideways]}
      // A column header being dragged: the list scrolls sideways only.
      autoScroll={active?.kind === "column" ? SIDEWAYS_SCROLL : true}
      onDragStart={onDragStart}
      onDragOver={onDragOver}
      onDragMove={onDragMove}
      onDragEnd={onDragEnd}
      onDragCancel={reset}
    >
      <div className="milonga-scroll" ref={scroll}>
        <SortableContext items={tandaIds} strategy={verticalListSortingStrategy}>
          {view.tandas.map((tanda, i) => (
            <Fragment key={tandaIds[i]}>
              {i > 0 && (
                <CortinaSlot
                  cortina={view.cortinas[i - 1] ?? null}
                  slot={i - 1}
                  id={view.cortinaIds[i - 1]}
                  hovered={hover === encodeTarget({ kind: "cortina", slot: i - 1 })}
                />
              )}
              {/* After the cortina slot above: a new tanda starts just above this one. */}
              <TandaGap
                index={i}
                label={tanda.label}
                hovered={hover === encodeTarget({ kind: "newTandaAt", index: i })}
                armed={active?.kind === "track" || several !== null}
                onInsert={() => void insertTandaAbove(tanda.id)}
              />
              <TandaBlock
                tanda={tanda}
                index={i}
                trackIds={shown[i] ?? []}
                lookup={lookup}
                hovered={hover === encodeTarget({ kind: "tanda", index: i })}
                insertAt={insertion?.tanda === i ? insertion.index : null}
                still={several !== null}
              />
            </Fragment>
          ))}
        </SortableContext>
        <NewTandaZone
          hovered={hover === NEW_TANDA}
          armed={active?.kind === "track" || several !== null}
        />
      </div>
      <DragOverlay dropAnimation={moved ? null : undefined}>
        {several && <div className="drag-preview">{describeRows(several.rows)}</div>}
        {!several && active?.kind === "track" && activeId && (
          <div className="drag-preview">{lookup(activeId)?.track.title}</div>
        )}
        {active?.kind === "tanda" && (
          <div className="drag-preview">{view.tandas[active.index]?.label}</div>
        )}
        {active?.kind === "column" && (
          <div className="drag-preview">{COLUMNS[active.column].label}</div>
        )}
        {!several && active?.kind === "cortina" && (
          <div className="drag-preview">{view.cortinas[active.slot]?.track.title}</div>
        )}
      </DragOverlay>
      {/* A tanda's "Add New to Library" (its menu, or dropped into the library). */}
      <SaveToLibraryDialog view={view} />
    </DndContext>
  );
});

/**
 * The gap just above a tanda, where a new one can start (owner's choice,
 * 2026-12-16): its "+" (shown on hover) inserts an empty tanda there, and
 * files from Finder or a track dragged within the milonga dropped on it
 * start one with them. Either way a new empty cortina slot comes after it.
 */
function TandaGap({
  index,
  label,
  hovered,
  armed,
  onInsert,
}: {
  index: number;
  /** The tanda below it, for screen readers. */
  label: string;
  /** Files from Finder are over it. */
  hovered: boolean;
  /** A track, or several rows, are being dragged. */
  armed: boolean;
  onInsert: () => void;
}) {
  const { setNodeRef, isOver } = useDroppable({ id: gapId(index) });
  const over = hovered || isOver;
  const classes = ["tanda-gap", armed && "armed", over && "drop-hover"];
  return (
    <div
      ref={setNodeRef}
      className={classes.filter(Boolean).join(" ")}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "newTandaAt", index }) }}
    >
      <button
        type="button"
        className="tanda-gap-button"
        // No tooltip: the pill shows on hover, and a screen reader would
        // read the same words twice.
        aria-label={`New tanda above ${label}`}
        onClick={onInsert}
      >
        <span className="tanda-gap-pill" aria-hidden="true">
          {over ? "New tanda here" : "+ New tanda"}
        </span>
      </button>
    </div>
  );
}

/**
 * "Drop here to start a new tanda": a target for files from Finder and for
 * tracks dragged within the milonga. It fills the space below the last tanda,
 * and shows its outline (`armed`) while a track, or several rows, are being
 * dragged.
 */
function NewTandaZone({ hovered, armed }: { hovered: boolean; armed: boolean }) {
  const { setNodeRef, isOver } = useDroppable({ id: NEW_TANDA_ID });
  const classes = ["new-tanda-zone", armed && "armed", (hovered || isOver) && "drop-hover"];
  return (
    <div
      ref={setNodeRef}
      className={classes.filter(Boolean).join(" ")}
      {...{ [DROP_TARGET_ATTRIBUTE]: NEW_TANDA }}
    >
      Drop here to start a new tanda
    </div>
  );
}
