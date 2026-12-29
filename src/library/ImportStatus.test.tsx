import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ImportProgress } from "../ipc/bindings/ImportProgress";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { initialImportState, SHOW_AFTER_MS, useImportStore } from "./importStore";
import { LibraryPanel } from "./LibraryPanel";
import { describeAdd, initialLibraryState, useLibraryStore } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

let seq = 0;
/** How Rust says an add goes. */
const going = (change: Partial<ImportProgress>): ImportProgress => ({
  seq: ++seq,
  looking: false,
  total: 0,
  done: 0,
  added: 0,
  already: 0,
  skipped: 0,
  finished: false,
  cancelled: false,
  ...change,
});

async function setup(progress: ImportProgress | null = null) {
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers([makeLibraryTrack({ title: "Recuerdo" })]),
    library_add_progress: () => progress,
    library_add_cancel: () => null,
  });
  render(<LibraryPanel id="library" />);
  await screen.findByText("Recuerdo");
  return calls;
}

const strip = () => document.querySelector(".work-strip");
const bar = () => screen.queryByRole("progressbar", { name: "Adding tracks" });
const notice = () => document.querySelector(".library-notice")!;

describe("adding music, as it goes", () => {
  beforeEach(() => {
    useImportStore.setState(initialImportState);
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("shows once it has gone on a moment: the tracks found, then added, with Cancel", async () => {
    const user = userEvent.setup();
    const calls = await setup();
    await act(() => emit("library-import", going({ looking: true, total: 3200 })));
    // A moment first: a small add is over before its strip would show.
    expect(bar()).toBeNull();
    await waitFor(() => expect(bar()).not.toBeNull(), { timeout: SHOW_AFTER_MS + 500 });
    expect(screen.getByText("Looking for tracks… 3,200 found")).toBeInTheDocument();
    expect(bar()).not.toHaveAttribute("value");
    await act(() => emit("library-import", going({ total: 8000, done: 1200 })));
    expect(screen.getByText("Adding tracks: 1,200 of 8,000")).toBeInTheDocument();
    expect(bar()).toHaveAttribute("value", "1200");

    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(calls.some((c) => c.cmd === "library_add_cancel")).toBe(true);
    expect(screen.getByRole("button", { name: "Stopping…" })).toBeDisabled();
    await act(() =>
      emit(
        "library-import",
        going({
          total: 8000,
          done: 1300,
          added: 1290,
          already: 10,
          finished: true,
          cancelled: true,
        }),
      ),
    );
    expect(bar()).toBeNull();
    expect(notice()).toHaveTextContent(
      "Cancelled, after adding 1,290 tracks (of 8,000 found). 10 were in it already.",
    );
    expect(strip()).toBeNull();
  });

  it("shows nothing for an add over at once but its notice, and ignores a late progress", async () => {
    await setup();
    await act(() => emit("library-import", going({ total: 2, done: 2, added: 2, finished: true })));
    expect(notice()).toHaveTextContent("Added 2 tracks to the library.");
    // An older one, arriving after the end.
    await act(() => emit("library-import", { ...going({ total: 2, done: 1 }), seq: 1 }));
    await new Promise((done) => setTimeout(done, SHOW_AFTER_MS + 50));
    expect(bar()).toBeNull();
  });

  it("shows an add going on to a window opening meanwhile, at once", async () => {
    await setup(going({ total: 500, done: 20 }));
    expect(await screen.findByText("Adding tracks: 20 of 500")).toBeInTheDocument();
  });

  it("says how far a cancelled add got", () => {
    expect(describeAdd({ added: 0, already: 0, skipped: 0, cancelled: true, total: 12 })).toBe(
      "Cancelled, after adding 0 tracks (of 12 found).",
    );
  });
});
