import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SavedTandaView } from "../ipc/bindings/SavedTandaView";
import { initialNotesState, useNotesStore } from "../notes/notesStore";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import type { FileDropHandlers } from "../ipc/fileDrop";
import { fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { forgetFocusTold } from "./focus";
import { LibraryApp } from "./LibraryApp";
import { initialLibraryState, useLibraryStore } from "./libraryStore";
import { initialLibraryWindowState, useLibraryWindowStore } from "./libraryWindowStore";
import { dragImage, isOwnDrag, markOwnWindow } from "./ownWindow";
import { initialSavedTandasState, useSavedTandasStore } from "./savedTandasStore";
import { WithLibrary } from "./WithLibrary";

// Drops from the system, as the panel hears them: the test lets them go.
const dropped = vi.hoisted(() => ({ handlers: [] as FileDropHandlers[] }));
vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: async (handlers: FileDropHandlers) => {
    dropped.handlers.push(handlers);
    return () => {
      dropped.handlers = dropped.handlers.filter((h) => h !== handlers);
    };
  },
}));

const TRACKS = [makeLibraryTrack({ title: "Recuerdo" }), makeLibraryTrack({ title: "Mandria" })];
const SAVED: SavedTandaView = {
  id: "s1",
  name: "Pugliese 44",
  orchestra: "Osvaldo Pugliese",
  genre: "Tango",
  tracks: [{ title: "Recuerdo", path: "/music/Recuerdo.mp3", missing: false }],
  time: { ms: 180_000, unknown: 0 },
};

function backend(handlers: Parameters<typeof fakeBackend>[0] = {}) {
  return fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(TRACKS),
    saved_tandas: () => [SAVED],
    preview_view: () => null,
    library_window_open: () => null,
    library_window_close: () => null,
    saved_tanda_drag_file: () => "/tmp/dragged/Pugliese 44.savedtanda",
    "plugin:drag|start_drag": () => null,
    ...handlers,
  });
}

const called = (calls: ReturnType<typeof backend>, cmd: string) =>
  calls.filter((c) => c.cmd === cmd);

beforeEach(() => {
  useLibraryStore.setState(initialLibraryState);
  useSavedTandasStore.setState(initialSavedTandasState);
  useLibraryWindowStore.setState(initialLibraryWindowState);
  usePreferencesStore.setState(initialPreferencesState);
  useNotesStore.setState(initialNotesState);
  usePlayerStore.setState(initialPlayerState);
  forgetFocusTold();
});

afterEach(() => {
  markOwnWindow(false);
  vi.restoreAllMocks();
});

describe("the library in the main window", () => {
  it("pops out into its own window, leaving a strip that brings it back", async () => {
    const user = userEvent.setup();
    let open = false;
    const calls = backend({
      library_window_is_open: () => open,
      library_window_open: () => {
        open = true;
        return null;
      },
    });
    render(
      <WithLibrary>
        <p>The milonga</p>
      </WithLibrary>,
    );
    await user.click(
      await screen.findByRole("button", { name: "Open the library in its own window" }),
    );
    expect(called(calls, "library_window_open")).toHaveLength(1);
    // Rust says it's open: the panel goes, a strip stays.
    await act(() => emit("library-window", true));
    expect(screen.queryByRole("grid", { name: "Tracks" })).not.toBeInTheDocument();
    // The panel gone, Rust is told the keyboard isn't in it.
    const strip = screen.getByRole("button", {
      name: "Put the library back in this window (it's in its own window)",
    });
    await user.click(strip);
    expect(called(calls, "library_window_close")).toHaveLength(1);
    await act(() => emit("library-window", false));
    expect(await screen.findByRole("grid", { name: "Tracks" })).toBeInTheDocument();
    expect(screen.getByText("The milonga")).toBeInTheDocument();
  });

  it("says on the strip why the library couldn't come back", async () => {
    const user = userEvent.setup();
    backend({
      library_window_is_open: () => true,
      library_window_close: () => Promise.reject("the window is busy"),
    });
    render(
      <WithLibrary>
        <p>The milonga</p>
      </WithLibrary>,
    );
    await user.click(await screen.findByRole("button", { name: /^Put the library back/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("the window is busy");
  });

  it("shows the strip at once if the library's window was open already", async () => {
    backend({ library_window_is_open: () => true });
    render(
      <WithLibrary>
        <p>The milonga</p>
      </WithLibrary>,
    );
    expect(
      await screen.findByRole("button", { name: /^Put the library back/ }),
    ).toBeInTheDocument();
  });
});

describe("the library's own window", () => {
  function setup(handlers: Parameters<typeof backend>[0] = {}) {
    markOwnWindow();
    const calls = backend(handlers);
    render(<LibraryApp />);
    return calls;
  }

  it("fills the window, goes back with its own button, and never tells Rust of the keyboard", async () => {
    const user = userEvent.setup();
    const calls = setup();
    await user.click(await screen.findByText("Recuerdo"));
    expect(screen.queryByRole("button", { name: "Hide the library" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Back to the main window/ }));
    expect(called(calls, "library_window_close")).toHaveLength(1);
    // Rust follows its window's keyboard itself.
    expect(called(calls, "library_focus")).toHaveLength(0);
  });

  it("undoes the library's changes with ⌘Z, and from the Edit menu", async () => {
    const user = userEvent.setup();
    const calls = setup({
      library_undo: () => ({
        action: "Add to Library",
        kept: 0,
        milongaChanged: false,
        notesChanged: false,
      }),
      library_redo: () => ({
        action: "Add to Library",
        kept: 0,
        milongaChanged: false,
        notesChanged: false,
      }),
    });
    await screen.findByText("Recuerdo");
    await user.keyboard("{Control>}z{/Control}{Meta>}z{/Meta}");
    await waitFor(() => expect(called(calls, "library_undo").length).toBeGreaterThan(0));
    await act(() => emit("edit-menu", "redo"));
    await waitFor(() => expect(called(calls, "library_redo")).toHaveLength(1));
  });

  it("follows the comments, ratings and preferences the main window changes, and the preview", async () => {
    let notes = {};
    const calls = setup({ library_notes: () => notes });
    await screen.findByText("Recuerdo");
    notes = { "/music/Recuerdo.mp3": { comment: "Lovely", rating: 4 } };
    await act(() => emit("notes"));
    await waitFor(() =>
      expect(useNotesStore.getState().notes["/music/Recuerdo.mp3"]?.rating).toBe(4),
    );
    const changed = { ...DEFAULT_PREFERENCES, appearance: "dark" as const };
    await act(() => emit("preferences", changed));
    expect(usePreferencesStore.getState().preferences.appearance).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    const preview = { path: "/music/Recuerdo.mp3", state: "playing" };
    await act(() => emit("preview", preview));
    expect(usePlayerStore.getState().preview).toEqual(preview);
    expect(called(calls, "preview_view")).toHaveLength(1);
  });

  it("starts with the main window's filter, follows it, and shares its own", async () => {
    const pugliese = { orchestra: ["Osvaldo Pugliese"], singer: [], genre: [], years: "" };
    const calls = setup({
      library_view: () => ({
        tracks: [
          makeLibraryTrack({ title: "Recuerdo", orchestra: "Osvaldo Pugliese" }),
          makeLibraryTrack({ title: "Bahía Blanca", orchestra: "Carlos Di Sarli" }),
        ],
      }),
      library_filter: () => pugliese,
    });
    await screen.findByText("Recuerdo");
    await waitFor(() => expect(screen.queryByText("Bahía Blanca")).not.toBeInTheDocument());
    // Changed in the main window: followed, not sent back.
    await act(() => emit("library-filter", { ...pugliese, orchestra: ["Carlos Di Sarli"] }));
    expect(await screen.findByText("Bahía Blanca")).toBeInTheDocument();
    expect(screen.queryByText("Recuerdo")).not.toBeInTheDocument();
    expect(called(calls, "library_filter_set")).toHaveLength(0);
    // Changed here: Rust keeps it (once: the same again sends nothing).
    act(() => useLibraryStore.getState().clearFilter());
    act(() => useLibraryStore.getState().clearFilter());
    await waitFor(() => expect(called(calls, "library_filter_set")).toHaveLength(1));
    expect(called(calls, "library_filter_set")[0].args).toEqual({
      filter: { orchestra: [], singer: [], genre: [], years: "" },
    });
    expect(screen.getByText("Recuerdo")).toBeInTheDocument();
  });

  it("drags tracks and saved tandas out by the system's drag, and ignores its own drop", async () => {
    const user = userEvent.setup();
    const calls = setup();
    const row = (await screen.findByText("Recuerdo")).closest("tr")!;
    fireEvent.pointerDown(row, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 200, clientY: 200, buttons: 1 });
    await waitFor(() => expect(called(calls, "plugin:drag|start_drag")).toHaveLength(1));
    const files = called(calls, "plugin:drag|start_drag")[0].args;
    expect(files.item).toEqual([TRACKS[0].path]);
    expect(String(files.image)).toMatch(/^data:image\/png;base64,/);
    // No label of the page's own follows the pointer: the system shows it.
    expect(document.querySelector(".library-drag-preview")).toBeNull();
    expect(isOwnDrag()).toBe(true);
    // Let go over itself: no drop to add, nothing lit.
    vi.spyOn(document, "elementFromPoint").mockReturnValue(row);
    act(() => dropped.handlers.forEach((h) => h.onOver({ x: 20, y: 20 })));
    expect(screen.getByRole("complementary", { name: "Library" })).not.toHaveClass("drop-hover");
    act(() => dropped.handlers.forEach((h) => h.onDrop([TRACKS[0].path], { x: 20, y: 20 })));
    expect(called(calls, "library_add")).toHaveLength(0);

    await user.click(screen.getByRole("tab", { name: /^Tandas/ }));
    const name = await screen.findByText("Pugliese 44");
    fireEvent.pointerDown(name, { button: 0, clientX: 10, clientY: 10 });
    // Its file asked for as it's pressed: the drag is then one call.
    await waitFor(() => expect(called(calls, "saved_tanda_drag_file")).toHaveLength(1));
    fireEvent.pointerMove(window, { clientX: 200, clientY: 200, buttons: 1 });
    await waitFor(() => expect(called(calls, "plugin:drag|start_drag")).toHaveLength(2));
    expect(called(calls, "saved_tanda_drag_file")).toEqual([
      expect.objectContaining({ args: { id: "s1" } }),
    ]);
    expect(called(calls, "plugin:drag|start_drag")[1].args.item).toEqual([
      "/tmp/dragged/Pugliese 44.savedtanda",
    ]);
  });

  it("says why a preview couldn't play (it has no player bar)", async () => {
    const user = userEvent.setup();
    setup({ preview_play: () => Promise.reject("that file isn't there any more") });
    const row = (await screen.findByText("Mandria")).closest("tr")!;
    await user.click(within(row).getByRole("button", { name: "Preview Mandria" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("that file isn't there any more");
  });

  it("says why a drag couldn't start", async () => {
    setup({ "plugin:drag|start_drag": () => Promise.reject("no window") });
    const row = (await screen.findByText("Mandria")).closest("tr")!;
    fireEvent.pointerDown(row, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 200, clientY: 200, buttons: 1 });
    expect(await screen.findByRole("alert")).toHaveTextContent("no window");
    expect(isOwnDrag()).toBe(false);
  });
});

describe("dragImage", () => {
  it("draws the label where the page can, else a blank pixel", () => {
    const context = {
      font: "",
      fillStyle: "",
      textBaseline: "",
      measureText: () => ({ width: 80 }),
      scale: vi.fn(),
      beginPath: vi.fn(),
      roundRect: vi.fn(),
      fill: vi.fn(),
      fillText: vi.fn(),
    };
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, "getContext");
    getContext.mockReturnValue(context as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue("data:image/png;base64,AAA");
    expect(dragImage("Recuerdo")).toBe("data:image/png;base64,AAA");
    expect(context.fillText).toHaveBeenCalledWith("Recuerdo", 10, 13, 80);
    getContext.mockReturnValue(null);
    expect(dragImage("Recuerdo")).toMatch(/^data:image\/png;base64,iVBOR/);
  });
});

describe("preferences changed in both windows", () => {
  it("keeps the other window's, not an older answer to its own change", async () => {
    let answer: ((kept: unknown) => void) | null = null;
    fakeBackend({
      preferences_set: (args) =>
        new Promise((resolve) => {
          answer = () => resolve(args.preferences);
        }),
    });
    const store = usePreferencesStore.getState();
    const change = store.change({ appearance: "light" });
    // The other window's change arrives before the answer to this one's.
    const theirs = { ...DEFAULT_PREFERENCES, appearance: "dark" as const };
    await waitFor(() => expect(answer).not.toBeNull());
    act(() => store.adopt(theirs));
    answer!(null);
    await change;
    expect(usePreferencesStore.getState().preferences.appearance).toBe("dark");
  });
});
