import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { MAX_LISTED } from "./filter";
import { forgetFocusTold } from "./focus";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const TRACKS = [
  makeLibraryTrack({
    title: "Recuerdo",
    orchestra: "Osvaldo Pugliese",
    singer: "Alberto Morán",
    year: 1944,
  }),
  makeLibraryTrack({
    title: "Bahía Blanca",
    orchestra: "Carlos Di Sarli",
    singer: null,
    year: 1957,
  }),
  makeLibraryTrack({
    title: "Nada",
    orchestra: "Carlos Di Sarli",
    singer: "Alberto Podestá",
    year: 1944,
  }),
  makeLibraryTrack({
    title: "Paciencia",
    orchestra: "Juan D'Arienzo",
    singer: "Enrique Carbel",
    year: 1937,
  }),
  makeLibraryTrack({
    title: "Desde el alma",
    orchestra: "Francisco Canaro",
    genre: "Vals",
    year: 1935,
  }),
];

async function setup(tracks = TRACKS) {
  fakeBackend({ ...settingsHandlers(), ...libraryHandlers(tracks) });
  render(<LibraryPanel id="library" />);
  await screen.findByText(tracks[0].title);
}

const listed = () =>
  within(screen.getByRole("grid", { name: "Tracks" }))
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.querySelector(".title-text")?.textContent);
const heading = () => screen.getByRole("tab", { name: /^Tracks/ });
const popup = (name: string) => within(screen.getByRole("dialog", { name: `${name} filter` }));

describe("filtering the library's tracks", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    forgetFocusTold();
  });

  it("picks orchestras from a list narrowed by typing, any of them matching", async () => {
    const user = userEvent.setup();
    await setup();
    await user.click(screen.getByRole("button", { name: "Orchestra ▾" }));
    // The field to type in has the keyboard; each orchestra with its tracks.
    const find = popup("Orchestra").getByRole("searchbox", { name: "Find an orchestra" });
    expect(find).toHaveFocus();
    expect(
      popup("Orchestra").getByRole("checkbox", { name: "Carlos Di Sarli 2" }),
    ).toBeInTheDocument();
    await user.type(find, "sarl");
    expect(popup("Orchestra").getAllByRole("checkbox")).toHaveLength(1);
    await user.click(popup("Orchestra").getByRole("checkbox", { name: "Carlos Di Sarli 2" }));
    await user.clear(find);
    await user.click(popup("Orchestra").getByRole("checkbox", { name: "Juan D'Arienzo 1" }));
    expect(listed()).toEqual(["Bahía Blanca", "Nada", "Paciencia"]);
    expect(heading()).toHaveTextContent("Tracks 3 of 5");

    // Escape closes it, back to its button, which says what's picked.
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const button = screen.getByRole("button", { name: "Orchestra: 2 ▾" });
    expect(button).toHaveFocus();
    expect(button).toHaveAttribute("title", "Carlos Di Sarli, Juan D'Arienzo");
  });

  it("matches every list, and says when nothing does", async () => {
    const user = userEvent.setup();
    await setup();
    await user.click(screen.getByRole("button", { name: "Singer ▾" }));
    // Accents ignored, any part of a word.
    await user.type(popup("Singer").getByRole("searchbox"), "podesta");
    await user.click(popup("Singer").getByRole("checkbox", { name: "Alberto Podestá 1" }));
    await user.click(document.body);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Singer: Alberto Podestá ▾" })).toBeInTheDocument();
    expect(listed()).toEqual(["Nada"]);

    await user.type(screen.getByRole("textbox", { name: "Years" }), "1957");
    expect(screen.getByText("No tracks match the filter.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Clear filter" }));
    expect(listed()).toHaveLength(5);
    expect(screen.getByRole("textbox", { name: "Years" })).toHaveValue("");
    expect(screen.queryByRole("button", { name: "Clear filter" })).not.toBeInTheDocument();
  });

  it("takes a year or a range, and marks what it can't read", async () => {
    const user = userEvent.setup();
    await setup();
    const years = screen.getByRole("textbox", { name: "Years" });
    await user.type(years, "1935–1940");
    expect(listed()).toEqual(["Paciencia", "Desde el alma"]);
    expect(years).toHaveAttribute("aria-invalid", "false");
    await user.clear(years);
    await user.type(years, "late forties");
    expect(years).toHaveAttribute("aria-invalid", "true");
  });

  it("lists genres without a field to type in, and an instrumental's singer as none", async () => {
    const user = userEvent.setup();
    await setup();
    await user.click(screen.getByRole("button", { name: "Genre ▾" }));
    expect(popup("Genre").queryByRole("searchbox")).not.toBeInTheDocument();
    await user.click(popup("Genre").getByRole("checkbox", { name: "Vals 1" }));
    expect(listed()).toEqual(["Desde el alma"]);
    await user.click(popup("Genre").getByRole("button", { name: "Any genre" }));
    expect(listed()).toHaveLength(5);
    await user.click(screen.getByRole("button", { name: "Singer ▾" }));
    expect(popup("Singer").getByRole("checkbox", { name: "(no singer) 1" })).toBeInTheDocument();
  });

  it("lists a genre once, whatever its capitalization, and picks every spelling", async () => {
    const user = userEvent.setup();
    await setup([
      ...TRACKS,
      makeLibraryTrack({ title: "Corazón de oro", genre: "vals" }),
      makeLibraryTrack({ title: "Pabellón de las rosas", genre: "VALS" }),
    ]);
    await user.click(screen.getByRole("button", { name: "Genre ▾" }));
    expect(
      popup("Genre")
        .getAllByRole("checkbox")
        .map((box) => box.parentElement?.textContent),
    ).toEqual(["Tango 4", "Vals 3"]);
    await user.click(popup("Genre").getByRole("checkbox", { name: "Vals 3" }));
    expect(listed()).toEqual(["Desde el alma", "Corazón de oro", "Pabellón de las rosas"]);
    expect(popup("Genre").getByRole("checkbox", { name: "Vals 3" })).toBeChecked();
    await user.click(popup("Genre").getByRole("checkbox", { name: "Vals 3" }));
    expect(listed()).toHaveLength(7);
  });

  it("keeps only shown tracks selected, so Delete never removes a hidden one", async () => {
    const user = userEvent.setup();
    await setup();
    act(() => useLibraryStore.getState().selectAll());
    await user.type(screen.getByRole("textbox", { name: "Years" }), "1944");
    expect(useLibraryStore.getState().selected).toEqual([TRACKS[0].path, TRACKS[2].path]);
    // ⌘A in the years field is its text's, not the tracks'.
    act(() => useLibraryStore.getState().clearSelection());
    screen.getByRole("textbox", { name: "Years" }).focus();
    await user.keyboard("{Control>}a{/Control}");
    expect(useLibraryStore.getState().selected).toEqual([]);
  });

  it("keeps the keyboard in the bar when Any and Clear filter go, and closes by Escape or Tab", async () => {
    const user = userEvent.setup();
    await setup();
    await user.click(screen.getByRole("button", { name: "Genre ▾" }));
    await user.click(popup("Genre").getByRole("checkbox", { name: "Vals 1" }));
    popup("Genre").getByRole("button", { name: "Any genre" }).focus();
    await user.keyboard(" ");
    // Still in its list, which stays open.
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true);
    expect(popup("Genre").getByRole("checkbox", { name: "Vals 1" })).not.toBeChecked();
    // Escape from its button too.
    screen.getByRole("button", { name: "Genre ▾" }).focus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Singer ▾" }));
    expect(popup("Singer").getByRole("searchbox")).toHaveFocus();
    // Cmd-A in its field is the field's.
    await user.type(popup("Singer").getByRole("searchbox"), "al");
    await user.keyboard("{Control>}a{/Control}");
    expect(useLibraryStore.getState().selected).toEqual([]);
    await user.tab();
    await user.tab();
    await user.tab();
    await user.tab();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.type(screen.getByRole("textbox", { name: "Years" }), "1944");
    await user.click(screen.getByRole("button", { name: "Clear filter" }));
    expect(screen.getByRole("textbox", { name: "Years" })).toHaveFocus();
  });

  it("lists the values picked first, never past those shown", async () => {
    const user = userEvent.setup();
    const many = Array.from({ length: MAX_LISTED + 20 }, (_, i) =>
      makeLibraryTrack({ title: `T${i}`, singer: `Singer ${String(i).padStart(3, "0")}` }),
    );
    await setup(many);
    await user.click(screen.getByRole("button", { name: "Singer ▾" }));
    await user.type(popup("Singer").getByRole("searchbox"), "315");
    await user.click(popup("Singer").getByRole("checkbox", { name: "Singer 315 1" }));
    await user.clear(popup("Singer").getByRole("searchbox"));
    const boxes = popup("Singer").getAllByRole("checkbox");
    expect(boxes[0]).toHaveAccessibleName("Singer 315 1");
    expect(boxes[0]).toBeChecked();
  });

  it("names a picked genre as its list spells it", async () => {
    const user = userEvent.setup();
    await setup([...TRACKS, makeLibraryTrack({ title: "Corazón de oro", genre: "vals" })]);
    act(() => useLibraryStore.getState().setFilter({ genre: ["vals"] }));
    expect(screen.getByRole("button", { name: "Genre: Vals ▾" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Genre: Vals ▾" }));
    expect(popup("Genre").getByRole("checkbox", { name: "Vals 2" })).toBeChecked();
  });

  it("lists so many values at once, and says to type for the rest", async () => {
    const user = userEvent.setup();
    const many = Array.from({ length: MAX_LISTED + 20 }, (_, i) =>
      makeLibraryTrack({ title: `T${i}`, singer: `Singer ${String(i).padStart(3, "0")}` }),
    );
    await setup(many);
    await user.click(screen.getByRole("button", { name: "Singer ▾" }));
    expect(popup("Singer").getAllByRole("checkbox")).toHaveLength(MAX_LISTED);
    expect(popup("Singer").getByText("20 more: type to narrow the list.")).toBeInTheDocument();
    await user.type(popup("Singer").getByRole("searchbox"), "nobody");
    expect(popup("Singer").getByText("None match.")).toBeInTheDocument();
  });
});
