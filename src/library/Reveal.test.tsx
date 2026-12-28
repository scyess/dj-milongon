import { act, render, screen, waitFor, within } from "@testing-library/react";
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
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";
import { TANDA_DROP_ATTRIBUTE, useTandaDropStore } from "../shared/tandaDrop";
import { revealTrack, showSavedTandas } from "./reveal";
import { initialSavedTandasState, useSavedTandasStore } from "./savedTandasStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const TRACKS = [
  makeLibraryTrack({ title: "Recuerdo" }),
  makeLibraryTrack({ title: "Cuatro palabras", genre: "Vals" }),
  makeLibraryTrack({ title: "La yumba", missing: true }),
];

async function setup(preferences: Partial<Preferences> = {}) {
  const calls = fakeBackend({
    ...settingsHandlers({ ...DEFAULT_PREFERENCES, ...preferences }),
    ...libraryHandlers(TRACKS),
  });
  render(<LibraryPanel id="library" />);
  await usePreferencesStore.getState().load();
  return calls;
}

const grid = () => screen.getByRole("grid", { name: "Tracks" });
const row = (title: string) => within(grid()).getByText(title).closest("tr")!;
const notice = () => document.querySelector(".library-notice")!;

describe("Show in Library, in the library", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    useSavedTandasStore.setState(initialSavedTandasState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("opens the folded library on its Tracks tab, the track selected and the keyboard there", async () => {
    const calls = await setup({ libraryCollapsed: true });
    useSavedTandasStore.getState().showTab("tandas");
    await act(async () => revealTrack("/music/Cuatro palabras.mp3"));
    await waitFor(() => expect(grid()).toHaveFocus());
    expect(row("Cuatro palabras")).toHaveAttribute("aria-selected", "true");
    expect(row("Recuerdo")).toHaveAttribute("aria-selected", "false");
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1]?.args.preferences).toMatchObject({ libraryCollapsed: false });
    expect(useLibraryStore.getState().revealing).toBeNull();
    expect(notice()).toBeEmptyDOMElement();
  });

  it("clears the filter that hides it, saying so", async () => {
    await setup();
    await screen.findByText("Recuerdo");
    act(() => useLibraryStore.getState().setFilter({ genre: ["Vals"] }));
    expect(within(grid()).queryByText("Recuerdo")).toBeNull();
    await act(async () => revealTrack("/music/Recuerdo.mp3"));
    await waitFor(() => expect(row("Recuerdo")).toHaveAttribute("aria-selected", "true"));
    expect(useLibraryStore.getState().filter.genre).toEqual([]);
    expect(notice()).toHaveTextContent("To show “Recuerdo.mp3”, the filter was cleared.");
  });

  it("shows the missing tracks again when they hide it, saying so", async () => {
    const calls = await setup({ libraryHideMissing: true });
    await screen.findByText("Recuerdo");
    expect(within(grid()).queryByText("La yumba")).toBeNull();
    await act(async () => revealTrack("/music/La yumba.mp3"));
    await waitFor(() => expect(row("La yumba")).toHaveAttribute("aria-selected", "true"));
    await waitFor(() => expect(grid()).toHaveFocus());
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1]?.args.preferences).toMatchObject({
      libraryHideMissing: false,
    });
    expect(notice()).toHaveTextContent("To show “La yumba.mp3”, missing tracks are shown again.");
  });
});

describe("Show in Library, for a track the library hasn't", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    useSavedTandasStore.setState(initialSavedTandasState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("says so, and waits for nothing (removed since the menu opened)", async () => {
    await setup();
    await screen.findByText("Recuerdo");
    await act(async () => revealTrack("/music/Gone.mp3"));
    expect(notice()).toHaveTextContent("“Gone.mp3” isn't in the library.");
    expect(useLibraryStore.getState().revealing).toBeNull();
    expect(useLibraryStore.getState().selected).toEqual([]);
  });
});

describe("a tanda dragged from the milonga into the library", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    useSavedTandasStore.setState(initialSavedTandasState);
    usePreferencesStore.setState(initialPreferencesState);
    useTandaDropStore.setState({ over: false });
  });

  it("goes anywhere in the library, outlined while it's over it", async () => {
    await setup();
    await screen.findByText("Recuerdo");
    const panel = screen.getByRole("complementary", { name: "Library" });
    expect(panel).toHaveAttribute(TANDA_DROP_ATTRIBUTE);
    expect(panel).not.toHaveClass("drop-hover");
    act(() => useTandaDropStore.setState({ over: true }));
    expect(panel).toHaveClass("drop-hover");
  });

  it("goes into the folded library's strip too, which then opens on its Tandas tab", async () => {
    const calls = await setup({ libraryCollapsed: true });
    const strip = await screen.findByRole("complementary", { name: "Library" });
    expect(strip).toHaveClass("fold-strip");
    expect(strip).toHaveAttribute(TANDA_DROP_ATTRIBUTE);
    act(() => useTandaDropStore.setState({ over: true }));
    expect(strip).toHaveClass("drop-hover");

    await act(async () => showSavedTandas());
    await screen.findByRole("tab", { name: /Tandas/, selected: true });
    const saved = calls.filter((c) => c.cmd === "preferences_set");
    expect(saved[saved.length - 1]?.args.preferences).toMatchObject({ libraryCollapsed: false });
  });
});
