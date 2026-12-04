import { Fragment, useMemo, useState } from "react";
import {
  DndContext,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  useDroppable,
  useSensor,
  useSensors,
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
import type { Edit } from "../ipc/bindings/Edit";
import {
  collision,
  layoutOf,
  moveAcross,
  NEW_TANDA_ID,
  parseId,
  tandaId,
  tandaMoveEdit,
  trackDrop,
  trackId,
  type Layout,
} from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { useMilongaStore } from "./milongaStore";
import { TandaBlock } from "./TandaBlock";

const NEW_TANDA = encodeTarget({ kind: "newTanda" });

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
  /** The last drop changed something: no drop animation (it would fly back to where the item was). */
  const [moved, setMoved] = useState(false);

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
    setMoved(false);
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
    let change: Edit | null;
    if (parseId(id)?.kind === "track") {
      const drop = trackDrop(layout ?? layoutOf(view), id, overId);
      change = drop.edit;
      // Show the track where it landed until Rust's new view arrives.
      if (change) setLayout(drop.layout);
    } else {
      change = tandaMoveEdit(id, overId);
    }
    if (!change) return reset();
    setMoved(true);
    setActiveId(null);
    try {
      await edit(change);
    } finally {
      reset();
    }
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
        <NewTandaZone hovered={hover === NEW_TANDA} armed={active?.kind === "track"} />
      </div>
      <DragOverlay dropAnimation={moved ? null : undefined}>
        {active?.kind === "track" && activeId && (
          <div className="drag-preview">{lookup(activeId)?.track.title}</div>
        )}
        {active?.kind === "tanda" && <div className="drag-preview">Tanda {active.index + 1}</div>}
      </DragOverlay>
    </DndContext>
  );
}

/**
 * "Drop here to start a new tanda": a target for files from Finder and for
 * tracks dragged within the milonga. It fills the space below the last tanda,
 * and shows its outline (`armed`) while a track is being dragged.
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
