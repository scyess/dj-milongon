import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { LibraryDivider } from "./LibraryDivider";
import { LibraryPanel } from "./LibraryPanel";
import { ROW_HEIGHT, rowsInView } from "./LibraryTracks";
import { describeAdded, initialLibraryState, NOTICE_MS, useLibraryStore } from "./libraryStore";
import { libraryColumns } from "./libraryWidth";

/** The library's notice ("Added 2 tracks…"), not dnd-kit's announcements. */
const notice = () => document.querySelector(".library-notice")!;

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

function setup(tracks: LibraryTrack[] = [], view: () => unknown = () => ({ tracks })) {
  const calls = fakeBackend({ ...settingsHandlers(), ...libraryHandlers(), library_view: view });
  render(<LibraryPanel id="library" />);
  return calls;
}

const table = () => screen.getByRole("grid", { name: "Tracks" });
const last = <T,>(items: T[]) => items[items.length - 1];

describe("the library panel", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });
  afterEach(() => vi.useRealTimers());

  it("lists the library's tracks, a missing one tagged", async () => {
    setup([
      makeLibraryTrack({ title: "Recuerdo" }),
      makeLibraryTrack({ title: "La yumba", year: null, singer: null, missing: true }),
    ]);
    expect(await screen.findByText("Recuerdo")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Tracks 2" })).toBeInTheDocument();
    const rows = within(table()).getAllByRole("row");
    expect(rows.map((row) => row.textContent)).toEqual([
      "TitleOrchestraSingerYearGenreTime◅🎧▻Preview",
      // ➡ at each row's right.
      "RecuerdoOsvaldo PuglieseAlberto Morán1944Tango3:01🎧➡",
      "La yumbamissingRepairOsvaldo PuglieseTango3:01🎧➡",
    ]);
    // A missing file can't be previewed, nor put into the milonga.
    expect(within(rows[2]).getByRole("button", { name: "Preview La yumba" })).toBeDisabled();
    expect(
      within(rows[2]).getByRole("button", { name: "Put “La yumba” into the milonga" }),
    ).toBeDisabled();
    expect(within(rows[1]).getByRole("button", { name: "Preview Recuerdo" })).toBeEnabled();
    expect(rows[2]).toHaveAttribute("title", "File not found: /music/La yumba.mp3");
    expect(rows[1]).toHaveAttribute("title", "/music/Recuerdo.mp3");
  });

  it("says how to fill it while it's empty, and why it can't be shown", async () => {
    setup();
    expect(await screen.findByText(/No tracks yet/)).toBeInTheDocument();
    useLibraryStore.setState(initialLibraryState);
    fakeBackend({
      ...settingsHandlers(),
      library_view: () => Promise.reject("the library is locked"),
    });
    await act(() => useLibraryStore.getState().load());
    expect(screen.getByRole("alert")).toHaveTextContent("the library is locked");
  });

  it("shows the tracks a milonga added, saying how many for a few seconds", async () => {
    let tracks = [makeLibraryTrack({ title: "Recuerdo" })];
    setup([], () => ({ tracks }));
    expect(await screen.findByText("Recuerdo")).toBeInTheDocument();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    tracks = [...tracks, makeLibraryTrack({ title: "Mandria" })];
    await act(() => emit("library", { added: 1 }));
    expect(await screen.findByText("Mandria")).toBeInTheDocument();
    expect(notice()).toHaveTextContent("Added 1 track to the library.");
    await act(async () => {
      vi.advanceTimersByTime(NOTICE_MS);
    });
    expect(notice()).toBeEmptyDOMElement();

    // Tags read again: shown, with nothing said.
    tracks = [makeLibraryTrack({ title: "Recuerdo (1944)" }), tracks[1]];
    await act(() => emit("library", { added: 0 }));
    expect(await screen.findByText("Recuerdo (1944)")).toBeInTheDocument();
    expect(notice()).toBeEmptyDOMElement();
  });

  it("marks the tracks the open milonga has, following its changes", async () => {
    const recuerdo = makeLibraryTrack({ title: "Recuerdo" });
    const yumba = makeLibraryTrack({ title: "La yumba" });
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers([recuerdo, yumba]),
      library_milonga_files: () => [yumba.path],
    });
    render(<LibraryPanel id="library" />);
    const row = (title: string) => screen.getByText(title).closest("tr")!;
    await waitFor(() => expect(row("La yumba")).toHaveClass("in-milonga"));
    expect(row("La yumba")).toHaveAttribute("aria-description", "In the open milonga");
    expect(row("La yumba").title).toBe(`${yumba.path}\nIn the open milonga`);
    expect(row("Recuerdo")).not.toHaveClass("in-milonga");
    expect(row("Recuerdo")).not.toHaveAttribute("aria-description");

    // The milonga changed: Rust says which files it has now.
    await act(() => emit("milonga-files", [recuerdo.path]));
    expect(row("Recuerdo")).toHaveClass("in-milonga");
    expect(row("La yumba")).not.toHaveClass("in-milonga");
    // The same files again (any other edit): the list isn't drawn anew.
    const marked = useLibraryStore.getState().inMilonga;
    await act(() => emit("milonga-files", [recuerdo.path]));
    expect(useLibraryStore.getState().inMilonga).toBe(marked);
    expect(calls.some((c) => c.cmd === "library_milonga_files")).toBe(true);
  });

  it("says a missing track is in the milonga too, and an answer older than an event loses", async () => {
    const gone = makeLibraryTrack({ title: "La yumba", missing: true });
    let answer: (paths: string[]) => void = () => {};
    fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers([gone]),
      library_milonga_files: () => new Promise((resolve) => (answer = resolve)),
    });
    render(<LibraryPanel id="library" />);
    const row = () => screen.getByText("La yumba").closest("tr")!;
    await screen.findByText("La yumba");
    // The milonga changed while the panel's question was on its way.
    await act(() => emit("milonga-files", [gone.path]));
    await act(async () => answer([]));
    expect(row()).toHaveClass("in-milonga");
    expect(row().title).toBe(`File not found: ${gone.path}\nIn the open milonga`);
  });

  it("says why changes to it aren't saved", async () => {
    setup([], () => ({ tracks: [], problem: "Another copy of the app is using the library." }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Another copy of the app");
  });

  it("says it for one or many", () => {
    expect(describeAdded(1)).toBe("Added 1 track to the library.");
    expect(describeAdded(14)).toBe("Added 14 tracks to the library.");
  });

  it("folds away to a strip and opens again, the keyboard's place following", async () => {
    const user = userEvent.setup();
    const calls = setup([makeLibraryTrack()]);
    await screen.findByText("Recuerdo");
    await user.click(screen.getByRole("button", { name: "Hide the library" }));
    const open = screen.getByRole("button", { name: "Show the library" });
    expect(open).toHaveAttribute("aria-expanded", "false");
    expect(open).toHaveFocus();
    expect(screen.queryByRole("grid")).not.toBeInTheDocument();
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1]?.args.preferences).toMatchObject({ libraryCollapsed: true });

    await user.click(open);
    expect(screen.getByRole("button", { name: "Hide the library" })).toHaveFocus();
    expect(screen.getByRole("grid", { name: "Tracks" })).toBeInTheDocument();
  });

  it("makes only the rows in view, with spacers for the rest", async () => {
    const many = Array.from({ length: 2000 }, (_, i) =>
      makeLibraryTrack({ title: `Track ${String(i).padStart(4, "0")}` }),
    );
    setup(many);
    await screen.findByText("Track 0000");
    expect(table()).toHaveAttribute("aria-rowcount", "2001");
    const made = () => within(table()).getAllByRole("row").length - 1;
    expect(made()).toBeLessThan(100);
    expect(screen.queryByText("Track 1999")).not.toBeInTheDocument();

    const scroller = table().parentElement!;
    scroller.scrollTop = 1990 * ROW_HEIGHT;
    fireEvent.scroll(scroller);
    expect(screen.getByText("Track 1999")).toBeInTheDocument();
    expect(screen.queryByText("Track 0000")).not.toBeInTheDocument();
    const row = (title: string) => screen.getByText(title).closest("tr");
    expect(row("Track 1999")).toHaveAttribute("aria-rowindex", "2001");
    // Striped by each row's place in the whole list, not among those made.
    expect(row("Track 1999")).toHaveClass("row-alt");
    expect(row("Track 1998")).not.toHaveClass("row-alt");
    // The spacer above stands for the 1,977 rows not made.
    const spacer = table().querySelector<HTMLElement>("tbody > tr.library-spacer");
    expect(spacer?.style.height).toBe(`${1977 * ROW_HEIGHT}px`);
    expect(spacer).toHaveAttribute("aria-hidden", "true");
  });

  it("works out which rows are in view", () => {
    expect(rowsInView(10, 0, 100)).toEqual({ first: 0, last: 10 });
    // Below the header row, which scrolls with them.
    expect(rowsInView(1000, 26 * 100, 260)).toEqual({ first: 87, last: 121 });
    expect(rowsInView(1000, 26 * 995, 260)).toEqual({ first: 982, last: 1000 });
    // Scrolled far past the end of a list a filter just shortened.
    expect(rowsInView(50, 400_000, 800)).toEqual({ first: 50, last: 50 });
  });
});

/** The main window's columns, 1000 px wide from x = 0, as App has them. */
function Panes() {
  const body = useRef<HTMLDivElement>(null);
  const width = usePreferencesStore((s) => s.preferences.libraryWidth);
  return (
    <div
      ref={(node) => {
        body.current = node;
        if (node) {
          node.getBoundingClientRect = () => ({ left: 0, right: 1000, width: 1000 }) as DOMRect;
        }
      }}
    >
      <LibraryDivider body={body} width={width} onDrag={() => {}} controls="library" />
    </div>
  );
}

describe("the border beside the library", () => {
  beforeEach(() => usePreferencesStore.setState(initialPreferencesState));

  it("resizes it from the left: dragged, by the arrow keys, back to usual", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend(settingsHandlers());
    render(<Panes />);
    const divider = screen.getByRole("separator", { name: "Library width" });
    const saved = () =>
      calls
        .filter((c) => c.cmd === "preferences_set")
        .map((c) => (c.args.preferences as { libraryWidth: number }).libraryWidth);
    expect(divider).toHaveAttribute("aria-valuenow", "380");

    fireEvent.pointerDown(divider, { button: 0, pointerId: 1, clientX: 385 });
    fireEvent.pointerMove(divider, { clientX: 305, buttons: 1 });
    await act(async () => {
      fireEvent.pointerUp(divider);
    });
    expect(saved()).toEqual([300]);

    divider.focus();
    await user.keyboard("{ArrowRight}");
    expect(last(saved())).toBe(310);
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(last(saved())).toBe(260);
    await user.dblClick(divider);
    expect(last(saved())).toBe(380);
  });

  it("lays out the library, its border and the milonga, or the strip and the milonga", () => {
    expect(libraryColumns(380, false)).toBe("max(220px, min(380px, 70%)) 10px minmax(0, 1fr)");
    expect(libraryColumns(380, true)).toBe("34px minmax(0, 1fr)");
  });
});
