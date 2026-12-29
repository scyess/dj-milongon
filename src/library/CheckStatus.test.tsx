import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CheckProgress } from "../ipc/bindings/CheckProgress";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { CHECK_SHOW_AFTER_MS, initialCheckState, useCheckStore } from "./checkStore";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

let seq = 0;
/** How Rust says a look at the files goes. */
const going = (change: Partial<CheckProgress>): CheckProgress => ({
  seq: ++seq,
  total: 0,
  done: 0,
  reading: false,
  finished: false,
  cancelled: false,
  ...change,
});

const TRACKS = [makeLibraryTrack({ title: "Recuerdo" }), makeLibraryTrack({ title: "Mandria" })];

async function setup(progress: CheckProgress | null = null, tracks = () => TRACKS) {
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(TRACKS),
    library_view: () => ({ tracks: tracks() }),
    library_check_progress: () => progress,
    library_check_cancel: () => null,
    library_check_resume: () => true,
  });
  render(<LibraryPanel id="library" />);
  await screen.findByText("Recuerdo");
  return calls;
}

const bar = () => screen.queryByRole("progressbar", { name: "Looking at the library's files" });

describe("looking at the library's files again", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    useCheckStore.setState(initialCheckState);
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });
  afterEach(() => vi.useRealTimers());

  it("shows only past two seconds, with Cancel, then how far it got with Resume", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const calls = await setup();
    await act(() => emit("library-check", going({ total: 40000, done: 400 })));
    expect(bar()).toBeNull();
    act(() => vi.advanceTimersByTime(CHECK_SHOW_AFTER_MS));
    expect(screen.getByText("Looking at the library's files: 400 of 40,000")).toBeInTheDocument();
    // The rows in view are looked at first (told once the list rests).
    act(() => vi.advanceTimersByTime(200));
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "library_check_first")?.args.paths).toEqual(
        TRACKS.map((t) => t.path),
      ),
    );

    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(calls.some((c) => c.cmd === "library_check_cancel")).toBe(true);
    await act(() =>
      emit("library-check", going({ total: 40000, done: 12000, finished: true, cancelled: true })),
    );
    expect(
      screen.getByText("Stopped looking at the library's files: 12,000 of 40,000"),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(calls.some((c) => c.cmd === "library_check_resume")).toBe(true);
    // Resumed: shown at once (asked for).
    await act(() => emit("library-check", going({ total: 40000, done: 12200 })));
    expect(
      screen.getByText("Looking at the library's files: 12,200 of 40,000"),
    ).toBeInTheDocument();
    await act(() => emit("library-check", going({ total: 40000, done: 40000, finished: true })));
    expect(document.querySelector(".work-strip")).toBeNull();
  });

  it("says when every file's tags are read again, and a cancelled one closes with ×", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await setup(going({ total: 50, done: 5, reading: true }));
    expect(
      await screen.findByText("Reading the library's tags again: 5 of 50"),
    ).toBeInTheDocument();
    await act(() =>
      emit("library-check", going({ total: 50, done: 9, finished: true, cancelled: true })),
    );
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(document.querySelector(".work-strip")).toBeNull();
  });

  it("holds the list still under the pointer: its rows updated in place, new ones once it leaves", async () => {
    let tracks: LibraryTrack[] = TRACKS;
    await setup(null, () => tracks);
    const list = screen.getByRole("grid", { name: "Tracks" }).parentElement!;
    fireEvent.pointerEnter(list);
    // Looked at: Recuerdo's file is gone; and a track added.
    tracks = [
      { ...TRACKS[0], missing: true },
      TRACKS[1],
      makeLibraryTrack({ title: "Gallo ciego" }),
    ];
    await act(() => emit("library", { added: 0, background: true }));
    const row = () => within(list).getByText("Recuerdo").closest("tr")!;
    await waitFor(() => expect(row()).toHaveClass("track-missing"));
    expect(screen.queryByText("Gallo ciego")).toBeNull();
    fireEvent.pointerLeave(list);
    expect(await within(list).findByText("Gallo ciego")).toBeInTheDocument();
    // A change of the DJ's own isn't held.
    fireEvent.pointerEnter(list);
    tracks = TRACKS;
    await act(() => emit("library", { added: 0, background: false }));
    await waitFor(() => expect(screen.queryByText("Gallo ciego")).toBeNull());
  });
});
