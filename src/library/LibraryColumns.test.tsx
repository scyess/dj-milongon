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
  makeLibraryTrack({ title: "Nada", year: 1944 }),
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
const headers = () =>
  within(grid())
    .getAllByRole("columnheader")
    .map((th) => th.textContent);
const titles = () =>
  within(grid())
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.querySelector(".title-text")?.textContent);
const saved = (calls: Awaited<ReturnType<typeof setup>>) =>
  calls.filter((c) => c.cmd === "preferences_set").map((c) => c.args.preferences as Preferences);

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
    await user.click(screen.getByRole("button", { name: "Columns ▾" }));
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
    // Its width, as the tandas', a variable library.css reads.
    expect(grid().style.getPropertyValue("--w-year")).toBe("90px");
    await user.click(screen.getByRole("button", { name: "Columns ▾" }));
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

  it("closes its columns' list with Escape, back to its button", async () => {
    const user = userEvent.setup();
    await setup();
    await user.click(screen.getByRole("button", { name: "Columns ▾" }));
    expect(screen.getByRole("checkbox", { name: "Orchestra" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Columns ▾" })).toHaveFocus();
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

  it("shows the newer columns when asked: album, bit rate, file, and sorts by rating", async () => {
    const user = userEvent.setup();
    const calls = await setup({
      libraryColumns: ["title", "album", "bitRate", "path", "rating", "comments"],
    });
    expect(headers()).toEqual(["Title", "Album", "Bit rate", "File", "Rating", "◅📄▻Comments"]);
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
      "Drag to move this column",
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
