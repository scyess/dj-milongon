import type { ComponentProps } from "react";
import type { DragEndEvent } from "@dnd-kit/core";
import { act, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { makeTanda, makeView } from "../test/milonga";
import { MilongaList } from "./MilongaList";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

/**
 * jsdom has no layout, so dnd-kit can't work out what's under a dragged
 * item. These tests let the real DndContext render, keep its handlers, and
 * call them as dnd-kit would: they check our wiring, not dnd-kit.
 */
const dnd = vi.hoisted(() => ({
  props: null as null | Record<string, ((event: unknown) => unknown) | undefined>,
}));
vi.mock("@dnd-kit/core", async (importOriginal) => {
  const real = await importOriginal<typeof import("@dnd-kit/core")>();
  return {
    ...real,
    DndContext: (props: ComponentProps<typeof real.DndContext>) => {
      dnd.props = props as unknown as typeof dnd.props;
      return <real.DndContext {...props} />;
    },
  };
});

/** A drag event: what's dragged, and what it's over (if anything). */
const drag = (active: string, over: string | null = null) =>
  ({ active: { id: active }, over: over ? { id: over } : null }) as unknown as DragEndEvent;

async function fire(
  handler: "onDragStart" | "onDragOver" | "onDragEnd" | "onDragCancel",
  event?: DragEndEvent,
) {
  await act(async () => {
    await dnd.props![handler]!(event);
  });
}

const view = makeView({
  tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Gallo ciego"])],
});
const titlesIn = (tanda: number) =>
  within(screen.getByRole("table", { name: `Tanda ${tanda} tracks` }))
    .queryAllByRole("row")
    .map((row) => row.textContent ?? "");

describe("MilongaList drag and drop", () => {
  const edit = vi.fn(async () => {});

  beforeEach(() => {
    edit.mockClear();
    useMilongaStore.setState({ ...initialMilongaState, view, edit });
    render(<MilongaList view={view} hover={null} />);
  });

  it("previews a track crossing into another tanda, then sends the move", async () => {
    await fire("onDragStart", drag("track:0:0"));
    await fire("onDragOver", drag("track:0:0", "track:1:0"));
    expect(titlesIn(2).some((row) => row.includes("Recuerdo"))).toBe(true);

    // Once it has crossed, the dragged track sits where it's hovering, so
    // dnd-kit reports it as over itself on release.
    await fire("onDragEnd", drag("track:0:0", "track:0:0"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrack",
      from: { tanda: 0, index: 0 },
      to: { tanda: 1, index: 0 },
    });
  });

  it("moves a tanda by its handle", async () => {
    await fire("onDragStart", drag("tanda:0"));
    await fire("onDragOver", drag("tanda:0", "tanda:1"));
    await fire("onDragEnd", drag("tanda:0", "tanda:1"));
    expect(edit).toHaveBeenCalledWith({ kind: "moveTanda", from: 0, to: 1 });
  });

  it("does nothing when a track is dropped where it started or nowhere", async () => {
    await fire("onDragStart", drag("track:0:0"));
    await fire("onDragEnd", drag("track:0:0", "track:0:0"));
    await fire("onDragStart", drag("track:0:1"));
    await fire("onDragEnd", drag("track:0:1"));
    await fire("onDragStart", drag("tanda:1"));
    await fire("onDragEnd", drag("tanda:1"));
    expect(edit).not.toHaveBeenCalled();
    const first = titlesIn(1).join(" | ");
    expect(first).toContain("Recuerdo");
    expect(first).toContain("La yumba");
  });

  it("puts the preview back when the drag is cancelled", async () => {
    await fire("onDragStart", drag("track:0:0"));
    await fire("onDragOver", drag("track:0:0", "track:1:0"));
    await fire("onDragCancel");
    expect(titlesIn(1).some((row) => row.includes("Recuerdo"))).toBe(true);
    expect(edit).not.toHaveBeenCalled();
  });
});
