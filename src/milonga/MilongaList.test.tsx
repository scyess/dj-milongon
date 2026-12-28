import { Profiler, type ComponentProps } from "react";
import type { DragEndEvent } from "@dnd-kit/core";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, makeTanda, makeTrackView, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { MilongaList } from "./MilongaList";
import { LIBRARY_DROP_ID } from "./dnd";
import { useTandaDropStore, whenTandaDropped } from "../shared/tandaDrop";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import { makePlayback, nowPlaying } from "../test/player";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";

/**
 * jsdom has no layout, so dnd-kit can't work out what's under a dragged
 * item. These tests let the real DndContext render, keep its handlers, and
 * call them as dnd-kit would: they check our wiring, not dnd-kit.
 */
const dnd = vi.hoisted(() => ({
  props: null as null | Record<string, ((event: unknown) => unknown) | undefined>,
  overlay: null as null | Record<string, unknown>,
}));
vi.mock("@dnd-kit/core", async (importOriginal) => {
  const real = await importOriginal<typeof import("@dnd-kit/core")>();
  return {
    ...real,
    DndContext: (props: ComponentProps<typeof real.DndContext>) => {
      dnd.props = props as unknown as typeof dnd.props;
      return <real.DndContext {...props} />;
    },
    DragOverlay: (props: ComponentProps<typeof real.DragOverlay>) => {
      dnd.overlay = props as Record<string, unknown>;
      return <real.DragOverlay {...props} />;
    },
  };
});

/** A drag event: what's dragged, and what it's over (if anything). */
const drag = (active: string, over: string | null = null) =>
  ({ active: { id: active }, over: over ? { id: over } : null }) as unknown as DragEndEvent;

/** A drag with layout: the dragged item's and the target's rectangles. */
const dragAt = (active: string, over: string, draggedTop: number, overTop: number) =>
  ({
    active: { id: active, rect: { current: { translated: { top: draggedTop, height: 20 } } } },
    over: { id: over, rect: { top: overTop, height: 20 } },
  }) as unknown as DragEndEvent;

async function fire(
  handler: "onDragStart" | "onDragOver" | "onDragMove" | "onDragEnd" | "onDragCancel",
  event?: DragEndEvent,
) {
  await act(async () => {
    await dnd.props![handler]!(event);
  });
}

// A drop into the library: its own test (MilongaMenus.test.tsx).
const library = vi.hoisted(() => ({ dropped: [] as string[] }));
vi.mock("./libraryDrop", () => ({
  dropIntoLibrary: async (tanda: { label: string }) => {
    library.dropped.push(tanda.label);
  },
}));

const view = makeView({
  tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Gallo ciego"])],
});
const titlesIn = (tanda: number) =>
  within(screen.getByRole("table", { name: `Tanda ${tanda} tracks` }))
    .queryAllByRole("row")
    .map((row) => row.textContent ?? "");

describe("MilongaList drag and drop", () => {
  const edit = vi.fn(async () => {});
  const moveTrackToCortina = vi.fn(async () => {});
  const insertTandaAbove = vi.fn(async () => {});

  beforeEach(() => {
    usePlayerStore.setState(initialPlayerState);
    edit.mockClear();
    moveTrackToCortina.mockClear();
    insertTandaAbove.mockClear();
    usePreferencesStore.setState(initialPreferencesState);
    useMilongaStore.setState({
      ...initialMilongaState,
      view,
      edit,
      moveTrackToCortina,
      insertTandaAbove,
    });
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

  it("says while something is dragged, so undo waits", async () => {
    await fire("onDragStart", drag("tanda:0"));
    expect(useMilongaStore.getState().dragging).toBe(true);
    await fire("onDragCancel");
    expect(useMilongaStore.getState().dragging).toBe(false);
  });

  it("moves several selected rows together to the line, the rows staying put meanwhile", async () => {
    const rows = [
      { kind: "track", at: { tanda: 0, index: 0 } },
      { kind: "track", at: { tanda: 1, index: 0 } },
    ] as const;
    act(() => useMilongaStore.setState({ selection: { kind: "rows", rows: [...rows] } }));
    await fire("onDragStart", drag("track:1:0"));
    // The overlay (shown by dnd-kit during a real drag) says how many.
    const shown = [dnd.overlay?.children].flat() as { props?: { children?: unknown } }[];
    expect(shown.some((child) => child?.props?.children === "2 tracks")).toBe(true);
    // Over the lower half of La yumba: after it.
    await fire("onDragMove", dragAt("track:1:0", "track:0:1", 105, 100));
    await fire("onDragOver", drag("track:1:0", "track:0:1"));
    expect(
      titlesIn(2).some((row) => row.includes("Gallo ciego")),
      "not moved meanwhile",
    ).toBe(true);
    await fire("onDragEnd", dragAt("track:1:0", "track:0:1", 105, 100));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveItems",
      ids: [view.tandas[0].tracks[0].id, view.tandas[1].tracks[0].id],
      to: { kind: "tanda", tanda: 0, index: 2 },
    });
  });

  it("moves several rows dragged by a selected cortina, and nothing when let go elsewhere", async () => {
    const cortinaView = makeView({
      tandas: view.tandas,
      cortinas: [makeTrackView({ title: "Fly me to the moon" })],
    });
    act(() => {
      useMilongaStore.setState({
        view: cortinaView,
        selection: {
          kind: "rows",
          rows: [
            { kind: "track", at: { tanda: 0, index: 0 } },
            { kind: "cortina", slot: 0 },
          ],
        },
      });
    });
    render(<MilongaList view={cortinaView} hover={null} />);
    await fire("onDragStart", drag("cortina:0"));
    await fire("onDragEnd", dragAt("cortina:0", "slot:0", 0, 0));
    expect(edit, "a slot: nowhere for several").not.toHaveBeenCalled();
    await fire("onDragStart", drag("cortina:0"));
    await fire("onDragEnd", dragAt("cortina:0", "newTanda", 0, 0));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveItems",
      ids: [view.tandas[0].tracks[0].id, cortinaView.cortinaIds[0]],
      to: { kind: "newTanda" },
    });
  });

  it("moves several selected rows into a new tanda in a gap", async () => {
    const rows = [
      { kind: "track", at: { tanda: 0, index: 1 } },
      { kind: "track", at: { tanda: 1, index: 0 } },
    ] as const;
    act(() => useMilongaStore.setState({ selection: { kind: "rows", rows: [...rows] } }));
    await fire("onDragStart", drag("track:0:1"));
    expect(document.querySelector(".tanda-gap")?.className).toContain("armed");
    await fire("onDragEnd", dragAt("track:0:1", "gap:0", 0, 0));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveItems",
      ids: [view.tandas[0].tracks[1].id, view.tandas[1].tracks[0].id],
      to: { kind: "newTanda", at: 0 },
    });
  });

  it("marks the playing row, and redraws no row when only the position moves", () => {
    const at = { kind: "track", tanda: 0, index: 1 } as const;
    act(() =>
      usePlayerStore.setState({
        playback: makePlayback({ state: "playing", current: nowPlaying(at, 1000) }),
      }),
    );
    const playing = screen.getByRole("img", { name: "Playing" }).closest("tr");
    expect(playing).toHaveAttribute("aria-current", "true");
    expect(playing).toHaveTextContent("La yumba");

    // The same place, a new position (a new object, as each update brings).
    const renders = vi.fn();
    render(
      <Profiler id="list" onRender={renders}>
        <MilongaList view={view} hover={null} />
      </Profiler>,
    );
    renders.mockClear();
    act(() =>
      usePlayerStore.setState({
        playback: makePlayback({ state: "playing", current: nowPlaying({ ...at }, 2000) }),
      }),
    );
    expect(renders).not.toHaveBeenCalled();
  });

  it("marks a playing cortina", () => {
    const cortinaView = makeView({
      tandas: view.tandas,
      cortinas: [makeTrackView({ title: "Fly me to the moon" })],
    });
    act(() =>
      usePlayerStore.setState({
        playback: makePlayback({
          state: "playing",
          current: nowPlaying({ kind: "cortina", slot: 0 }),
        }),
      }),
    );
    const { container } = render(<MilongaList view={cortinaView} hover={null} />);
    const slot = within(container).getByRole("group", { name: "Cortina 1" });
    expect(slot).toHaveAttribute("aria-current", "true");
    expect(within(slot).getByRole("img", { name: "Playing" })).toBeInTheDocument();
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

  it("shows a moved track in its new place while Rust applies the move, with no fly-back", async () => {
    let finish = () => {};
    edit.mockImplementationOnce(() => new Promise<void>((resolve) => (finish = resolve)));
    await fire("onDragStart", drag("track:0:1"));
    expect(dnd.overlay?.dropAnimation).toBeUndefined();
    // Rust hasn't answered yet: fire the drop without waiting for it.
    let dropped: unknown;
    await act(async () => {
      dropped = dnd.props!.onDragEnd!(drag("track:0:1", "track:0:0"));
    });
    expect(titlesIn(1).join(" | ")).toMatch(/La yumba.*Recuerdo/);
    expect(dnd.overlay?.dropAnimation, "no drop animation back to the old place").toBeNull();
    await act(async () => {
      finish();
      await dropped;
    });

    // A drop that changes nothing animates back, and says so.
    await fire("onDragStart", drag("track:0:1"));
    await fire("onDragEnd", drag("track:0:1", "track:0:1"));
    expect(dnd.overlay?.dropAnimation).toBeUndefined();
  });

  it("starts a new tanda when a track is dropped below the last tanda", async () => {
    await fire("onDragStart", drag("track:0:0"));
    const zone = screen.getByText("Drop here to start a new tanda");
    expect(zone.className).toContain("armed");
    await fire("onDragOver", drag("track:0:0", "newTanda"));
    await fire("onDragEnd", drag("track:0:0", "newTanda"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrackToNewTanda",
      from: { tanda: 0, index: 0 },
    });
    expect(zone.className).not.toContain("armed");
  });

  it("starts a new tanda above another when a track is dropped in the gap above it", async () => {
    await fire("onDragStart", drag("track:1:0"));
    expect(document.querySelector(".tanda-gap")?.className).toContain("armed");
    await fire("onDragOver", drag("track:1:0", "gap:0"));
    await fire("onDragEnd", drag("track:1:0", "gap:0"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrackToNewTanda",
      from: { tanda: 1, index: 0 },
      at: 0,
    });
  });

  it("keeps a dragged track in the tandas while it passes a gap or a slot", async () => {
    // Crossing from Tanda 1 into Tanda 2 passes the slot and the gap between
    // them: the track must still land where it's let go.
    await fire("onDragStart", drag("track:0:0"));
    await fire("onDragOver", drag("track:0:0", "slot:0"));
    await fire("onDragOver", drag("track:0:0", "gap:1"));
    expect(titlesIn(1).some((row) => row.includes("Recuerdo"))).toBe(true);
    await fire("onDragOver", drag("track:0:0", "track:1:0"));
    expect(titlesIn(2).some((row) => row.includes("Recuerdo"))).toBe(true);
    await fire("onDragEnd", drag("track:0:0", "track:0:0"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrack",
      from: { tanda: 0, index: 0 },
      to: { tanda: 1, index: 0 },
    });
  });

  it("moves a track within the first tanda, past the gap above it", async () => {
    await fire("onDragStart", drag("track:0:1"));
    await fire("onDragOver", drag("track:0:1", "gap:0"));
    await fire("onDragOver", drag("track:0:1", "track:0:0"));
    await fire("onDragEnd", drag("track:0:1", "track:0:0"));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveTrack",
      from: { tanda: 0, index: 1 },
      to: { tanda: 0, index: 0 },
    });
  });

  it("shows where files from Finder would start a new tanda", () => {
    const { container } = render(<MilongaList view={view} hover="newTandaAt:1" />);
    const gaps = container.querySelectorAll(".tanda-gap");
    expect(gaps[0]).not.toHaveClass("drop-hover");
    expect(gaps[1]).toHaveClass("drop-hover");
    expect(gaps[1].textContent).toBe("New tanda here");
  });

  it("inserts an empty tanda with the + above a tanda", async () => {
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "New tanda above Tanda 2" }));
    expect(insertTandaAbove).toHaveBeenCalledWith(view.tandas[1].id);
    // One above each tanda.
    expect(screen.getAllByRole("button", { name: /^New tanda above/ })).toHaveLength(2);
    // Each just above its tanda: after the cortina slot above it, the
    // first at the top of the list.
    const gaps = [...document.querySelectorAll(".tanda-gap")];
    expect(gaps[0].previousElementSibling).toBeNull();
    expect(gaps[0].nextElementSibling).toHaveClass("tanda");
    expect(gaps[1].previousElementSibling).toHaveClass("cortina-slot");
    expect(gaps[1].nextElementSibling).toHaveClass("tanda");
  });

  it("moves a track into a cortina slot, gone from its tanda meanwhile", async () => {
    await fire("onDragStart", drag("track:0:1"));
    await fire("onDragEnd", drag("track:0:1", "slot:0"));
    expect(moveTrackToCortina).toHaveBeenCalledWith({ tanda: 0, index: 1 }, 0);
    expect(edit).not.toHaveBeenCalled();
  });

  it("shows where a cortina would land in a tanda, and moves it there", async () => {
    await fire("onDragStart", drag("cortina:0"));
    // Over the upper half of tanda 1's second track: before it.
    await fire("onDragMove", dragAt("cortina:0", "track:0:1", 95, 100));
    const rows = () =>
      within(screen.getByRole("table", { name: "Tanda 1 tracks" })).getAllByRole("row");
    expect(rows()[2]).toHaveClass("insert-before");
    // Over the lower half of tanda 2's only track: after it, at the end.
    await fire("onDragMove", dragAt("cortina:0", "track:1:0", 115, 100));
    expect(rows()[2]).not.toHaveClass("insert-before");
    const tanda2 = screen.getByRole("table", { name: "Tanda 2 tracks" });
    expect(tanda2.querySelector("tbody")).toHaveClass("insert-end");

    await fire("onDragEnd", dragAt("cortina:0", "track:1:0", 115, 100));
    expect(edit).toHaveBeenCalledWith({
      kind: "moveCortinaToTrack",
      slot: 0,
      to: { tanda: 1, index: 1 },
    });
    expect(tanda2.querySelector("tbody")).not.toHaveClass("insert-end");
  });

  it("keeps the slot a plain group whose buttons answer the keyboard", async () => {
    const withCortina = makeView({
      tandas: [makeTanda(["Recuerdo"]), makeTanda(["Gallo ciego"])],
      cortinas: [makeTrackView({ title: "Fly me to the moon" })],
    });
    useMilongaStore.setState({ view: withCortina });
    const { unmount } = render(<MilongaList view={withCortina} hover={null} />);
    const slots = screen.getAllByRole("group", { name: "Cortina 1" });
    const slot = slots[slots.length - 1];
    expect(slot).not.toHaveAttribute("tabindex");
    expect(slot).not.toHaveAttribute("aria-roledescription");
    within(slot).getByRole("button", { name: "Remove cortina 1" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(edit).toHaveBeenCalledWith({ kind: "clearCortina", slot: 0 });
    unmount();
  });

  it("moves a column in every tanda when its header is dropped on another", async () => {
    const calls = fakeBackend(settingsHandlers());
    await fire("onDragStart", drag("column:1:time"));
    await fire("onDragEnd", drag("column:1:time", "column:1:title"));
    const saved = calls
      .filter((c) => c.cmd === "preferences_set")
      .map((c) => (c.args.preferences as { trackColumns: string[] }).trackColumns);
    expect(saved).toEqual([["time", "title", "orchestra", "singer", "year", "genre", "preview"]]);
    // Both tandas show it.
    for (const name of ["Tanda 1 tracks", "Tanda 2 tracks"]) {
      const headers = within(screen.getByRole("table", { name }))
        .getAllByRole("columnheader")
        .map((th) => th.textContent);
      expect(headers.slice(0, 3)).toEqual(["#", "Time", "Title"]);
    }
    expect(edit).not.toHaveBeenCalled();
  });

  it("drags a tanda from anywhere on its header but its name and buttons", async () => {
    const header = screen.getByRole("region", { name: "Tanda 1" }).querySelector("header")!;
    const press = (on: Element) => {
      fireEvent.pointerDown(on, { button: 0, isPrimary: true, clientX: 10, clientY: 10 });
      // Past the few pixels a click may slip.
      fireEvent.pointerMove(on, { isPrimary: true, clientX: 10, clientY: 40 });
    };
    press(header.querySelector(".tanda-info")!);
    expect(useMilongaStore.getState().dragging).toBe(true);
    await act(async () => fireEvent.pointerUp(header, { isPrimary: true }));
    expect(useMilongaStore.getState().dragging).toBe(false);

    press(within(header).getByRole("button", { name: "Tanda 1" }));
    press(within(header).getByRole("button", { name: "Remove Tanda 1" }));
    expect(useMilongaStore.getState().dragging).toBe(false);
  });

  it("starts no drag from the press of a click that's a right-click (Ctrl on a Mac)", () => {
    // The tests aren't on a Mac: there, the other key is the Windows key.
    const info = screen.getByRole("region", { name: "Tanda 1" }).querySelector(".tanda-info")!;
    fireEvent.pointerDown(info, { button: 0, isPrimary: true, metaKey: true, clientX: 10 });
    fireEvent.pointerMove(info, { isPrimary: true, clientX: 10, clientY: 40 });
    expect(useMilongaStore.getState().dragging).toBe(false);
    const row = screen.getByText("Recuerdo").closest("tr")!;
    fireEvent.pointerDown(row, { button: 0, isPrimary: true, metaKey: true, clientX: 10 });
    fireEvent.pointerMove(row, { isPrimary: true, clientX: 10, clientY: 40 });
    expect(useMilongaStore.getState().dragging).toBe(false);
  });

  it("drops a tanda into the library when let go over it, the milonga left alone", async () => {
    library.dropped = [];
    const shown = vi.fn();
    whenTandaDropped(shown);
    const overLibrary = (active: string) =>
      ({ ...drag(active), collisions: [{ id: LIBRARY_DROP_ID }] }) as unknown as DragEndEvent;
    await fire("onDragStart", drag("tanda:1"));
    await fire("onDragMove", overLibrary("tanda:1"));
    expect(useTandaDropStore.getState().over).toBe(true);
    await fire("onDragEnd", overLibrary("tanda:1"));
    expect(useTandaDropStore.getState().over).toBe(false);
    expect(library.dropped).toEqual(["Tanda 2"]);
    expect(shown).toHaveBeenCalledTimes(1);
    expect(edit).not.toHaveBeenCalled();
    // Taken where it was let go: no flying back.
    expect(dnd.overlay?.dropAnimation).toBeNull();
  });

  it("puts the preview back when the drag is cancelled", async () => {
    await fire("onDragStart", drag("track:0:0"));
    await fire("onDragOver", drag("track:0:0", "track:1:0"));
    await fire("onDragCancel");
    expect(titlesIn(1).some((row) => row.includes("Recuerdo"))).toBe(true);
    expect(edit).not.toHaveBeenCalled();
  });
});
