import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { fakeBackend, makeTanda, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { TANDA_COLUMNS } from "./tandaColumns";
import { MilongaList } from "./MilongaList";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

const view = makeView({ tandas: [makeTanda(["Recuerdo"]), makeTanda(["Uno"])] });

function setup() {
  const calls = fakeBackend(settingsHandlers());
  useMilongaStore.setState({ ...initialMilongaState, view });
  render(<MilongaList view={view} hover={null} />);
  // jsdom has no layout: every header is 100 px wide.
  for (const th of screen.getAllByRole("columnheader")) {
    th.getBoundingClientRect = () => ({ width: 100 }) as DOMRect;
  }
  const saved = () =>
    calls
      .filter((c) => c.cmd === "preferences_set")
      .map((c) => (c.args.preferences as { trackColumnWidths: object }).trackColumnWidths);
  return { calls, saved };
}

/** The strip on a column's header in a tanda. */
const strip = (column: string, tanda = 1) =>
  within(screen.getByRole("table", { name: `Tanda ${tanda} tracks` })).getByRole("separator", {
    name: `${column} column width`,
  });
/** A column's width as every tanda shows it ("": its usual width). */
const width = (column: string) =>
  document.querySelector<HTMLElement>(".milonga-scroll")!.style.getPropertyValue(`--w-${column}`);
const header = (column: string, tanda: number) =>
  within(screen.getByRole("table", { name: `Tanda ${tanda} tracks` }))
    .getAllByRole("columnheader")
    .find((th) => th.textContent === column)!;

describe("resizing a track column", () => {
  beforeEach(() => usePreferencesStore.setState(initialPreferencesState));

  it("resizes it in every tanda as its edge is dragged, saved once let go", async () => {
    const { saved } = setup();
    // 🎧 is its button's width: no divider to drag.
    expect(screen.queryByRole("separator", { name: "Preview column width" })).toBeNull();

    const edge = strip("Orchestra");
    fireEvent.pointerDown(edge, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 260, buttons: 1 });
    // Live, in both tandas.
    // Live, in every tanda; the divider stays under the pointer: the
    // column after it (Singer) gives way as much.
    expect(width("orchestra")).toBe("160px");
    expect(width("singer")).toBe("40px");
    // And the tables' least width, where every tanda (and its box) reads it.
    expect(
      document.querySelector<HTMLElement>(".milonga-scroll")!.style.getPropertyValue("--table-min"),
    ).toMatch(/^\d+px$/);
    expect(saved()).toEqual([]);
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    expect(saved()).toEqual([{ orchestra: 160, singer: 40 }]);
    expect(width("orchestra")).toBe("160px");
  });

  it("resizes without moving the column, and doesn't save a click", async () => {
    const { saved } = setup();
    const edge = strip("Orchestra");
    // A click: nothing saved.
    fireEvent.pointerDown(edge, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 201, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    expect(saved()).toEqual([]);
    // A drag far enough to move a column: it resizes instead.
    fireEvent.pointerDown(edge, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 150, buttons: 1 });
    expect(header("Orchestra", 1)).not.toHaveClass("dragging-item");
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    expect(saved()).toEqual([{ orchestra: 50, singer: 150 }]);
    expect(header("Orchestra", 1).textContent).toBe("Orchestra");
  });

  it("resizes with ←/→ when focused (Shift: further), within 30 to 800 px", async () => {
    const user = userEvent.setup();
    const { saved } = setup();
    strip("Year").focus();
    // From the 100 px every header has here; Genre, after it, gives way.
    await user.keyboard("{ArrowRight}{Shift>}{ArrowLeft}{/Shift}");
    expect(saved()).toEqual([
      { year: 110, genre: 90 },
      { year: 50, genre: 150 },
    ]);
    // Neither below 30 px.
    await user.keyboard("{Shift>}{ArrowLeft}{ArrowLeft}{/Shift}");
    expect(saved().slice(-1)).toEqual([{ year: 50, genre: 150 }]);
    // Space or Enter on the strip doesn't pick the column up.
    await user.keyboard(" ");
    expect(screen.queryByRole("status", { name: /picked up/i })).toBeNull();
  });

  it("has the title give way when it's next, and grows to the left when nothing can", async () => {
    usePreferencesStore.setState((s) => ({
      preferences: {
        ...s.preferences,
        trackColumns: ["orchestra", "title", "singer", "year", "genre", "time", "preview"],
      },
    }));
    const { saved } = setup();
    // Orchestra, then Title: only Orchestra's width (the title takes the rest).
    const edge = strip("Orchestra");
    fireEvent.pointerDown(edge, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 230, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    // Time, then 🎧 (which can't change): Time alone.
    const time = strip("Time");
    fireEvent.pointerDown(time, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(time, { clientX: 220, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(time);
    });
    expect(saved()).toEqual([{ orchestra: 130 }, { orchestra: 130, time: 120 }]);
  });

  it("drags the title's divider by resizing the column after it", async () => {
    const { saved } = setup();
    const edge = strip("Title");
    fireEvent.pointerDown(edge, { button: 0, clientX: 300, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 340, buttons: 1 });
    // Orchestra gives way; the title takes the difference (no width of its own).
    expect(width("orchestra")).toBe("60px");
    expect(width("title")).toBe("");
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    expect(saved()).toEqual([{ orchestra: 60 }]);
  });

  it("saves whole pixels, as measured widths have fractions", async () => {
    const { saved } = setup();
    for (const th of screen.getAllByRole("columnheader")) {
      th.getBoundingClientRect = () => ({ width: 100.4 }) as DOMRect;
    }
    const edge = strip("Orchestra");
    fireEvent.pointerDown(edge, { button: 0, clientX: 200.3, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 230.9, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(edge);
    });
    expect(saved()).toEqual([{ orchestra: 131, singer: 69 }]);
  });

  it("leaves no dragged widths behind if the divider goes mid-drag", () => {
    setup();
    const edge = strip("Orchestra");
    fireEvent.pointerDown(edge, { button: 0, clientX: 200, pointerId: 1 });
    fireEvent.pointerMove(edge, { clientX: 260, buttons: 1 });
    expect(TANDA_COLUMNS.live.getState()).toEqual({ orchestra: 160, singer: 40 });
    cleanup();
    expect(TANDA_COLUMNS.live.getState()).toBeNull();
  });

  it("lets Delete and Escape through to the milonga", () => {
    setup();
    const keys: string[] = [];
    window.addEventListener("keydown", (event) => keys.push(event.key), { once: false });
    fireEvent.keyDown(strip("Year"), { key: "Escape" });
    fireEvent.keyDown(strip("Year"), { key: "Delete" });
    expect(keys).toEqual(["Escape", "Delete"]);
  });

  it("goes back to its usual width on a double-click, keeping the others'", async () => {
    const user = userEvent.setup();
    const { saved } = setup();
    await act(() =>
      usePreferencesStore.getState().change({ trackColumnWidths: { genre: 90, singer: 140 } }),
    );
    expect(width("genre")).toBe("90px");
    await user.dblClick(strip("Genre"));
    expect(saved().slice(-1)).toEqual([{ singer: 140 }]);
    expect(width("genre")).toBe("");
  });
});
