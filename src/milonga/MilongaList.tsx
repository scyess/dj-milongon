import { Fragment, useMemo, useState } from "react";
import {
  closestCenter,
  closestCorners,
  DndContext,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  type CollisionDetection,
  type DragEndEvent,
  type DragOverEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import {
  SortableContext,
  sortableKeyboardCoordinates,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TrackView } from "../ipc/bindings/TrackView";
import { CortinaSlot } from "./CortinaSlot";
import {
  finishMove,
  layoutOf,
  moveAcross,
  parseId,
  tandaId,
  tandaMoveEdit,
  trackId,
  trackMoveEdit,
  type Layout,
} from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { useMilongaStore } from "./milongaStore";
import { TandaBlock } from "./TandaBlock";

const NEW_TANDA = encodeTarget({ kind: "newTanda" });

/**
 * Only consider drop zones of the kind being dragged: tandas land among
 * tandas, tracks among tracks and track areas.
 */
const collision: CollisionDetection = (args) => {
  const dragging = parseId(args.active.id)?.kind;
  const droppableContainers = args.droppableContainers.filter((container) => {
    const kind = parseId(container.id)?.kind;
    return dragging === "tanda" ? kind === "tanda" : kind === "track" || kind === "tracks";
  });
  const detect = dragging === "tanda" ? closestCenter : closestCorners;
  return detect({ ...args, droppableContainers });
};

type Props = {
  view: MilongaView;
  /** The Finder drop target under the cursor, encoded, or null. */
  hover: string | null;
};

/**
 * The tandas and cortina slots, with drag and drop: tracks within and between
 * tandas, tandas by their handle. Rust applies each move; while dragging,
 * a local `layout` previews where tracks will land.
 */
export function MilongaList({ view, hover }: Props) {
  const edit = useMilongaStore((s) => s.edit);
  /** Track ids per tanda while a track is being dragged; null otherwise. */
  const [layout, setLayout] = useState<Layout | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);

  const sensors = useSensors(
    // A small distance before dragging starts, so a click still selects.
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const lookup = useMemo(() => {
    const byId = new Map<string, TrackView>();
    view.tandas.forEach((tanda, t) =>
      tanda.tracks.forEach((track, i) => byId.set(trackId(t, i), track)),
    );
    return (id: string) => byId.get(id);
  }, [view]);

  const shown = layout ?? layoutOf(view);
  const tandaIds = view.tandas.map((_, i) => tandaId(i));

  const reset = () => {
    setLayout(null);
    setActiveId(null);
  };

  const onDragStart = ({ active }: DragStartEvent) => {
    setActiveId(String(active.id));
    if (parseId(active.id)?.kind === "track") setLayout(layoutOf(view));
  };

  const onDragOver = ({ active, over }: DragOverEvent) => {
    if (over && parseId(active.id)?.kind === "track") {
      setLayout((current) => current && moveAcross(current, String(active.id), String(over.id)));
    }
  };

  const onDragEnd = async ({ active, over }: DragEndEvent) => {
    const id = String(active.id);
    const overId = over ? String(over.id) : null;
    const change =
      parseId(id)?.kind === "track"
        ? trackMoveEdit(finishMove(layout ?? layoutOf(view), id, overId), id)
        : tandaMoveEdit(id, overId);
    if (change) {
      // Keep the preview until Rust's new view arrives, so nothing jumps back.
      setActiveId(null);
      await edit(change);
    }
    reset();
  };

  const active = activeId ? parseId(activeId) : null;

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={collision}
      onDragStart={onDragStart}
      onDragOver={onDragOver}
      onDragEnd={onDragEnd}
      onDragCancel={reset}
    >
      <div className="milonga-scroll">
        <SortableContext items={tandaIds} strategy={verticalListSortingStrategy}>
          {view.tandas.map((tanda, i) => (
            <Fragment key={tandaIds[i]}>
              {i > 0 && (
                <CortinaSlot
                  cortina={view.cortinas[i - 1] ?? null}
                  slot={i - 1}
                  hovered={hover === encodeTarget({ kind: "cortina", slot: i - 1 })}
                />
              )}
              <TandaBlock
                tanda={tanda}
                index={i}
                trackIds={shown[i] ?? []}
                lookup={lookup}
                hovered={hover === encodeTarget({ kind: "tanda", index: i })}
              />
            </Fragment>
          ))}
        </SortableContext>
        <div
          className={`new-tanda-zone${hover === NEW_TANDA ? " drop-hover" : ""}`}
          {...{ [DROP_TARGET_ATTRIBUTE]: NEW_TANDA }}
        >
          Drop here to start a new tanda
        </div>
      </div>
      <DragOverlay>
        {active?.kind === "track" && activeId && (
          <div className="drag-preview">{lookup(activeId)?.track.title}</div>
        )}
        {active?.kind === "tanda" && <div className="drag-preview">Tanda {active.index + 1}</div>}
      </DragOverlay>
    </DndContext>
  );
}
