import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Preferences } from "../ipc/bindings/Preferences";
import {
  DEFAULT_PREFERENCES,
  initialPreferencesState,
  usePreferencesStore,
} from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { hideColumn, showColumn } from "../shared/trackColumns";
import { initialNotesState, useNotesStore } from "../notes/notesStore";
import { forgetFocusTold } from "./focus";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const TRACKS = [
  makeLibraryTrack({ title: "Nada", year: 1944, bpm: 126 }),
  makeLibraryTrack({ title: "Bahía Blanca", year: 1957 }),
  makeLibraryTrack({ title: "Paciencia", year: 1937 }),
];

async function setup(preferences: Partial<Preferences> = {}) {
  const calls = fakeBackend({
    ...settingsHandlers({ ...DEFAULT_PREFERENCES, ...preferences }),
    ...libraryHandlers(TRACKS),
  });
  render(<LibraryPanel id="library" />);
  await usePreferencesStore.getState().load();
  await screen.findByText("Nada");
  return calls;
}

const grid = () => screen.getByRole("grid", { name: "Tracks" });
/** The columns' headers (not ➡'s, at the right, which isn't one of them). */
const headers = () =>
  within(grid())
    .getAllByRole("columnheader")
    .filter((th) => !th.classList.contains("col-send"))
    .map((th) => th.textContent);
const titles = () =>
  within(grid())
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.querySelector(".title-text")?.textContent);
const saved = (calls: Awaited<ReturnType<typeof setup>>) =>
  calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args.preferences as Preferences);

/** A right-click on a column header (the title's, unless said): the columns' menu. */
async function openColumns(user: ReturnType<typeof userEvent.setup>, header: RegExp = /^Title/) {
  const target = within(grid()).getByRole("columnheader", { name: header });
  await user.pointer({ keys: "[MouseRight]", target });
}

describe("the library's own columns", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    useNotesStore.setState(initialNotesState);
    forgetFocusTold();
  });

  it("shows and hides columns from its list, the title always, each back in its usual place", async () => {
    const user = userEvent.setup();
    const calls = await setup();
    await openColumns(user);
    const list = within(screen.getByRole("dialog", { name: "Library columns" }));
    expect(list.getByRole("checkbox", { name: "Title" })).toBeDisabled();
    await user.click(list.getByRole("checkbox", { name: "Singer" }));
    expect(headers()).not.toContain("Singer");
    expect(saved(calls).slice(-1)[0]?.libraryColumns).toEqual([
      "title",
      "orchestra",
      "year",
      "genre",
      "time",
      "preview",
    ]);
    // The keyboard stays where it was.
    expect(list.getByRole("checkbox", { name: "Singer" })).toHaveFocus();
    await user.click(list.getByRole("checkbox", { name: "Singer" }));
    expect(headers().slice(0, 4)).toEqual(["Title", "Orchestra", "Singer", "Year"]);
    // The tandas' columns are left as they were.
    expect(
      saved(calls).every((p) => p.trackColumns.join() === DEFAULT_PREFERENCES.trackColumns.join()),
    ).toBe(true);
  });

  it("puts them back as usual with Reset columns", async () => {
    const user = userEvent.setup();
    const calls = await setup({
      libraryColumns: ["year", "title"],
      libraryColumnWidths: { year: 90 },
    });
    expect(headers()).toEqual(["Year", "Title"]);
    // Its width, as the tandas', a variable library.css reads; and the
    // table's least width, so the title keeps its room in a narrow pane.
    expect(grid().style.getPropertyValue("--w-year")).toBe("90px");
    expect(grid().style.getPropertyValue("--table-min")).toBe("520px");
    await openColumns(user, /^Year/);
    await user.click(screen.getByRole("button", { name: "Reset columns" }));
    expect(saved(calls).slice(-1)[0]).toMatchObject({
      libraryColumns: DEFAULT_PREFERENCES.libraryColumns,
      libraryColumnWidths: {},
    });
    expect(screen.getByRole("button", { name: "Reset columns" })).toBeDisabled();
  });

  it("sorts by a header clicked, then the other way, then by file again", async () => {
    const user = userEvent.setup();
    const calls = await setup();
    const year = () => within(grid()).getByRole("columnheader", { name: /^Year/ });
    await user.click(year());
    await waitFor(() => expect(titles()).toEqual(["Paciencia", "Nada", "Bahía Blanca"]));
    expect(year()).toHaveAttribute("aria-sort", "ascending");
    expect(saved(calls).slice(-1)[0]?.librarySort).toEqual({ by: "year", descending: false });
    await user.click(year());
    await waitFor(() => expect(titles()).toEqual(["Bahía Blanca", "Nada", "Paciencia"]));
    expect(year()).toHaveAttribute("aria-sort", "descending");
    // Enter, on the keyboard: back to the files' order.
    year().focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(titles()).toEqual(["Nada", "Bahía Blanca", "Paciencia"]));
    expect(year()).not.toHaveAttribute("aria-sort");
    // 🎧 doesn't sort.
    await user.click(within(grid()).getByRole("columnheader", { name: /Preview/ }));
    expect(saved(calls).slice(-1)[0]?.librarySort).toBeNull();
  });

  it("resizes a column from its header's edge, kept for the library only", async () => {
    const user = userEvent.setup();
    const calls = await setup({ libraryColumnWidths: { year: 60 } });
    const divider = screen.getByRole("separator", { name: "Year column width" });
    divider.focus();
    await user.keyboard("{ArrowRight}");
    const widths = saved(calls).slice(-1)[0];
    // (jsdom measures nothing: what's saved, not how wide.)
    expect(widths?.libraryColumnWidths).toHaveProperty("year");
    expect(widths?.trackColumnWidths).toEqual({});
    // Double-clicked: back to its usual width.
    await user.dblClick(divider);
    expect(saved(calls).slice(-1)[0]?.libraryColumnWidths).not.toHaveProperty("year");
  });

  it("keeps the list's keys the list's: a header's are its own, a 🎧's aren't", async () => {
    const user = userEvent.setup();
    await setup();
    act(() => useLibraryStore.getState().click(TRACKS[0].path, "only"));
    // Arrow keys on a header (moving its column, with Space) leave the selection.
    within(grid()).getByRole("columnheader", { name: /^Year/ }).focus();
    await user.keyboard("{ArrowDown}{Delete}");
    expect(useLibraryStore.getState().selected).toEqual([TRACKS[0].path]);
    // From a row's 🎧 (a click focuses it on Windows): the list's.
    within(grid()).getByRole("button", { name: "Preview Nada" }).focus();
    await user.keyboard("{ArrowDown}");
    expect(useLibraryStore.getState().selected).toEqual([TRACKS[1].path]);
  });

  it("opens its columns' menu from the keyboard on a header, and closes it with Escape, back there", async () => {
    const user = userEvent.setup();
    await setup();
    const year = within(grid()).getByRole("columnheader", { name: /^Year/ });
    year.focus();
    // Shift+F10 or the menu key: the system's context menu event, at no point.
    fireEvent.contextMenu(year, { clientX: 0, clientY: 0 });
    expect(screen.getByRole("checkbox", { name: "Orchestra" })).toHaveFocus();
    // Space ticks a box, and stays the menu's (not the list's preview).
    await user.keyboard(" ");
    expect(screen.getByRole("checkbox", { name: "Orchestra" })).not.toBeChecked();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(year).toHaveFocus();
    // No "Columns ▾" any more (the owner's, 2026-12-28).
    expect(screen.queryByRole("button", { name: /Columns/ })).not.toBeInTheDocument();
  });

  it("opens no track's menu from a header, and closes with a press elsewhere", async () => {
    const user = userEvent.setup();
    const calls = await setup();
    // The keyboard on a track: a right-click on a header is still the columns'.
    await user.click(screen.getByText("Nada"));
    await openColumns(user);
    expect(screen.getByRole("dialog", { name: "Library columns" })).toBeInTheDocument();
    expect(calls.some((c) => c.cmd.startsWith("plugin:menu"))).toBe(false);
    await user.click(screen.getByText("Paciencia"));
    expect(screen.queryByRole("dialog", { name: "Library columns" })).not.toBeInTheDocument();
  });

  it("opens from Shift+F10 on a header, and Tab closes it, back there", async () => {
    const user = userEvent.setup();
    await setup();
    const year = within(grid()).getByRole("columnheader", { name: /^Year/ });
    year.focus();
    await user.keyboard("{Shift>}{F10}{/Shift}");
    expect(screen.getByRole("checkbox", { name: "Orchestra" })).toHaveFocus();
    await user.tab();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(year).toHaveFocus();
  });

  it("gives the keyboard to the list when the column it came from is hidden", async () => {
    const user = userEvent.setup();
    await setup();
    within(grid()).getByRole("columnheader", { name: /^Year/ }).focus();
    await user.keyboard("{Shift>}{F10}{/Shift}");
    await user.click(screen.getByRole("checkbox", { name: "Year" }));
    await user.keyboard("{Escape}");
    expect(grid()).toHaveFocus();
  });

  it("keeps the keyboard in it after Reset columns, so Escape still closes it", async () => {
    const user = userEvent.setup();
    await setup({ libraryColumns: ["year", "title"] });
    await openColumns(user);
    await user.click(screen.getByRole("button", { name: "Reset columns" }));
    expect(screen.getByRole("checkbox", { name: "Orchestra" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("counts as in the library, for ⌘Z", async () => {
    const user = userEvent.setup();
    await setup();
    await openColumns(user);
    expect(screen.getByRole("dialog", { name: "Library columns" })).toHaveAttribute("data-library");
  });

  it("sorts what the filter shows, keeping the filter and the selection", async () => {
    await setup();
    act(() => useLibraryStore.getState().setFilter({ years: "1940–1960" }));
    act(() => useLibraryStore.getState().selectAll());
    await act(() =>
      usePreferencesStore.getState().change({ librarySort: { by: "year", descending: true } }),
    );
    expect(titles()).toEqual(["Bahía Blanca", "Nada"]);
    expect(useLibraryStore.getState().filter.years).toBe("1940–1960");
    expect(useLibraryStore.getState().selected).toHaveLength(2);
  });

  it("sorts the tracks when the DJ's sort arrives after them (at startup)", async () => {
    fakeBackend({
      ...settingsHandlers({
        ...DEFAULT_PREFERENCES,
        librarySort: { by: "year", descending: false },
      }),
      ...libraryHandlers(TRACKS),
    });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Nada");
    expect(titles()).toEqual(["Nada", "Bahía Blanca", "Paciencia"]);
    await act(() => usePreferencesStore.getState().load());
    expect(titles()).toEqual(["Paciencia", "Nada", "Bahía Blanca"]);
  });

  it("offers a BpM column, hidden to start, showing and sorting by the file's BPM", async () => {
    const user = userEvent.setup();
    await setup();
    expect(headers()).not.toContain("BpM");
    await openColumns(user);
    await user.click(screen.getByRole("checkbox", { name: "BpM" }));
    // After the time (the usual order), before 🎧.
    expect(headers().slice(-3)).toEqual(["Time", "BpM", expect.stringContaining("Preview")]);
    expect(within(grid()).getByText("Nada").closest("tr")).toHaveTextContent("126");
    await user.keyboard("{Escape}");
    // Sorted by it: the tracks without one last.
    await user.click(within(grid()).getByRole("columnheader", { name: /^BpM/ }));
    await waitFor(() => expect(titles()[0]).toBe("Nada"));
  });

  it("shows the newer columns when asked: album, bit rate, file, and sorts by rating", async () => {
    const user = userEvent.setup();
    const calls = await setup({
      libraryColumns: ["title", "album", "bitRate", "path", "rating", "comments"],
    });
    expect(headers()).toEqual(["Title", "Album", "Bit rate", "File", "Rating", "◅📄▻Comments"]);
    // Wide enough for all of them, ➡'s 30 px and the title's 100 px (the
    // album's 18% of the whole): a narrower pane scrolls sideways, the
    // title kept.
    expect(grid().style.getPropertyValue("--table-min")).toBe(
      `${Math.ceil((30 + 100 + 64 + 250 + 92 + 44) / 0.82)}px`,
    );
    // A narrow header: an icon, its name on hover (and for screen readers).
    const comments = within(grid()).getByRole("columnheader", { name: /^Comments/ });
    expect(within(comments).getByText("◅📄▻")).toHaveAttribute("title", "Comments");
    const row = within(grid()).getByText("Nada").closest("tr")!;
    expect(row).toHaveTextContent("Ausencia");
    expect(row).toHaveTextContent("320");
    expect(within(row).getByText("/music/Nada.mp3")).toHaveAttribute("title", "/music/Nada.mp3");
    // Comments don't sort.
    expect(within(grid()).getByRole("columnheader", { name: /^Comments/ })).toHaveAttribute(
      "title",
      "Drag to move this column. Right-click to choose the columns.",
    );
    // By rating: the stars set it, and the list follows.
    await user.click(within(grid()).getByRole("columnheader", { name: /^Rating/ }));
    const stars = (title: string, n: number) =>
      within(within(grid()).getByText(title).closest("tr")!).getByRole("button", {
        name: `${n} stars`,
      });
    await user.click(stars("Paciencia", 2));
    await user.click(stars("Bahía Blanca", 5));
    // Not under the pointer: the rows stay put while it's in the list…
    expect(titles()).toEqual(["Nada", "Bahía Blanca", "Paciencia"]);
    // …and take their new places once it leaves.
    fireEvent.pointerLeave(grid().parentElement!);
    await waitFor(() => expect(titles()).toEqual(["Paciencia", "Bahía Blanca", "Nada"]));
    expect(calls.filter((c) => c.cmd === "library_set_rating")).toHaveLength(2);
  });

  it("works out where a column shown or hidden goes", () => {
    expect(showColumn(["title", "year"], "singer")).toEqual(["title", "singer", "year"]);
    expect(showColumn(["year", "title"], "orchestra")).toEqual(["year", "title", "orchestra"]);
    expect(showColumn(["genre"], "title")).toEqual(["title", "genre"]);
    expect(hideColumn(["title", "year"], "title")).toEqual(["title", "year"]);
    expect(hideColumn(["title", "year"], "year")).toEqual(["title"]);
    // As Rust's rule: after the nearest usual one before it that's shown.
    expect(showColumn(["singer", "title"], "year")).toEqual(["singer", "year", "title"]);
  });
});

describe("the library's tracks colored by genre", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("draws a track of a genre Settings colors in that color, others as text is", async () => {
    // "tango", as Settings names it: case aside.
    await setup({ genreColors: [{ genre: "tango ", color: "#1d4ed8" }] });
    const row = within(grid()).getByText("Nada").closest("tr")!;
    expect(row).toHaveClass("genre-colored");
    expect(row.style.getPropertyValue("--genre-light")).toBe("#1d4ed8");
    // Lighter on the dark theme, to be read there.
    expect(row.style.getPropertyValue("--genre-dark")).not.toBe("#1d4ed8");

    act(() =>
      usePreferencesStore.setState((s) => ({
        preferences: { ...s.preferences, genreColors: [{ genre: "Vals", color: "#1d4ed8" }] },
      })),
    );
    expect(within(grid()).getByText("Nada").closest("tr")).not.toHaveClass("genre-colored");
  });
});
