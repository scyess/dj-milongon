import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { initialPlayerState, usePlayerStore } from "../player/playerStore";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { onPageDrag, type PageDragHandlers } from "../shared/pageDrag";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { forgetFocusTold } from "./focus";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";
import { draggedTracks } from "./useRowDrag";
import { started } from "../test/player";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const TRACKS = [
  makeLibraryTrack({ title: "Recuerdo" }),
  makeLibraryTrack({ title: "La yumba", missing: true }),
  makeLibraryTrack({ title: "Mandria" }),
];

function setup(handlers: Parameters<typeof fakeBackend>[0] = {}) {
  const calls = fakeBackend({ ...settingsHandlers(), ...libraryHandlers(TRACKS), ...handlers });
  render(<LibraryPanel id="library" />);
  return calls;
}

const row = (title: string) =>
  within(screen.getByRole("grid", { name: "Tracks" }))
    .getByText(title)
    .closest("tr")!;

/** Listens as the milonga does: what each call got. */
function listen() {
  const heard: string[] = [];
  const handlers: PageDragHandlers = {
    onOver: (point) => heard.push(`over ${point.x},${point.y}`),
    onLeave: () => heard.push("leave"),
    onDrop: (dragged, point) =>
      heard.push(
        `drop ${dragged.kind === "files" ? dragged.paths.join("|") : dragged.id} at ${point.x},${point.y}`,
      ),
  };
  return { heard, stop: onPageDrag(handlers) };
}

describe("previewing and dragging library tracks", () => {
  let listener: ReturnType<typeof listen>;
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    usePlayerStore.setState(initialPlayerState);
    forgetFocusTold();
    listener = listen();
  });
  afterEach(() => listener.stop());

  it("previews a track on the headphones with its 🎧, which doesn't select it", async () => {
    const user = userEvent.setup();
    const calls = setup({
      preview_play: (args) =>
        started({
          path: args.path as string,
          positionMs: 0,
          durationMs: 1000,
          paused: false,
          notice: null,
        }),
    });
    await screen.findByText("Recuerdo");
    await user.click(within(row("Mandria")).getByRole("button", { name: "Preview Mandria" }));
    expect(calls.find((c) => c.cmd === "preview_play")?.args).toEqual({
      path: "/music/Mandria.mp3",
      allowSameAsMain: false,
    });
    expect(useLibraryStore.getState().selected).toEqual([]);
  });

  it("drags a track to the milonga once moved, dropped where it's let go", async () => {
    setup();
    await screen.findByText("Recuerdo");
    fireEvent.pointerDown(row("Recuerdo"), { button: 0, clientX: 10, clientY: 10 });
    // A few pixels: still a click.
    fireEvent.pointerMove(window, { clientX: 12, clientY: 11, buttons: 1 });
    expect(listener.heard).toEqual([]);
    fireEvent.pointerMove(window, { clientX: 300, clientY: 200, buttons: 1 });
    expect(listener.heard).toEqual(["over 300,200"]);
    expect(screen.getByText("Recuerdo", { selector: ".library-drag-preview" })).toBeInTheDocument();
    expect(document.body).toHaveClass("dragging-tracks");
    // No text is selected on the way.
    const selecting = new Event("selectstart", { bubbles: true, cancelable: true });
    document.body.dispatchEvent(selecting);
    expect(selecting.defaultPrevented).toBe(true);
    fireEvent.pointerUp(window, { clientX: 320, clientY: 210 });
    expect(listener.heard.slice(1)).toEqual(["drop /music/Recuerdo.mp3 at 320,210"]);
    // Afterwards, text can be selected again.
    const after = new Event("selectstart", { bubbles: true, cancelable: true });
    document.body.dispatchEvent(after);
    expect(after.defaultPrevented).toBe(false);
    expect(document.querySelector(".library-drag-preview")).toBeNull();
    expect(document.body).not.toHaveClass("dragging-tracks");
  });

  it("drags the selected tracks together, never a missing one, and Escape cancels", async () => {
    setup();
    await screen.findByText("Recuerdo");
    act(() => useLibraryStore.getState().selectAll());
    fireEvent.pointerDown(row("Mandria"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 100, clientY: 100, buttons: 1 });
    expect(screen.getByText("2 tracks")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(listener.heard).toEqual(["over 100,100", "leave"]);
    fireEvent.pointerUp(window, { clientX: 100, clientY: 100 });
    expect(listener.heard).toHaveLength(2);

    // A missing track alone isn't dragged at all.
    act(() => useLibraryStore.getState().clearSelection());
    fireEvent.pointerDown(row("La yumba"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 100, clientY: 100, buttons: 1 });
    fireEvent.pointerUp(window, { clientX: 100, clientY: 100 });
    expect(listener.heard).toHaveLength(2);
  });

  it("cancels when the button's release is lost, a touch is cancelled, or it leaves the window", async () => {
    setup();
    await screen.findByText("Recuerdo");
    // Pressed, then moved with no button held (its release went to a menu).
    fireEvent.pointerDown(row("Recuerdo"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 300, clientY: 200, buttons: 0 });
    fireEvent.pointerMove(window, { clientX: 310, clientY: 210, buttons: 1 });
    expect(listener.heard).toEqual([]);

    fireEvent.pointerDown(row("Recuerdo"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 300, clientY: 200, buttons: 1 });
    fireEvent.pointerCancel(window);
    expect(listener.heard).toEqual(["over 300,200", "leave"]);
    expect(document.querySelector(".library-drag-preview")).toBeNull();

    // Out of the window: let go there, nothing is dropped.
    fireEvent.pointerDown(row("Recuerdo"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 300, clientY: 200, buttons: 1 });
    fireEvent.pointerMove(window, { clientX: -5, clientY: 200, buttons: 1 });
    fireEvent.pointerUp(window, { clientX: -5, clientY: 200 });
    expect(listener.heard.slice(2)).toEqual(["over 300,200", "leave", "leave"]);

    // A right-click never drags.
    fireEvent.pointerDown(row("Recuerdo"), { button: 2, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 300, clientY: 200, buttons: 2 });
    expect(listener.heard).toHaveLength(5);
  });

  it("keeps the selection when Escape cancels, or the drag ends on its own row", async () => {
    setup();
    await screen.findByText("Recuerdo");
    act(() => useLibraryStore.getState().selectAll());
    const grid = screen.getByRole("grid", { name: "Tracks" });
    grid.focus();
    fireEvent.pointerDown(row("Mandria"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 100, clientY: 100, buttons: 1 });
    fireEvent.keyDown(grid, { key: "Escape" });
    expect(useLibraryStore.getState().selected).toHaveLength(3);
    // The click the drag ends with isn't one.
    fireEvent.pointerUp(window, { clientX: 10, clientY: 10 });
    fireEvent.click(row("Mandria"));
    expect(useLibraryStore.getState().selected).toHaveLength(3);
    // The next click is.
    fireEvent.pointerDown(row("Mandria"), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerUp(window, { clientX: 10, clientY: 10 });
    fireEvent.click(row("Mandria"));
    expect(useLibraryStore.getState().selected).toEqual(["/music/Mandria.mp3"]);
  });

  it("previews the keyboard's row with Space, its 🎧 not a Tab stop", async () => {
    const user = userEvent.setup();
    const calls = setup({
      preview_play: (args) =>
        started({
          path: args.path as string,
          positionMs: 0,
          durationMs: 1000,
          paused: false,
          notice: null,
        }),
    });
    await screen.findByText("Recuerdo");
    expect(
      within(row("Recuerdo")).getByRole("button", { name: "Preview Recuerdo" }),
    ).toHaveAttribute("tabindex", "-1");
    screen.getByRole("grid", { name: "Tracks" }).focus();
    await user.keyboard("{ArrowDown} ");
    expect(calls.find((c) => c.cmd === "preview_play")?.args).toEqual({
      path: "/music/Recuerdo.mp3",
      allowSameAsMain: false,
    });
    // A missing track isn't previewed.
    await user.keyboard("{ArrowDown} ");
    expect(calls.filter((c) => c.cmd === "preview_play")).toHaveLength(1);
  });

  it("works out which tracks a drag takes", () => {
    const [recuerdo, yumba, mandria] = TRACKS;
    expect(draggedTracks(mandria, TRACKS, [])).toEqual([mandria]);
    // Selected: all of them shown, in order, but the missing one.
    const all = TRACKS.map((t) => t.path);
    expect(draggedTracks(mandria, TRACKS, [mandria.path, recuerdo.path])).toEqual([
      recuerdo,
      mandria,
    ]);
    expect(draggedTracks(recuerdo, TRACKS, all)).toEqual([recuerdo, mandria]);
    // Not among the selected: just it.
    expect(draggedTracks(recuerdo, TRACKS, [mandria.path])).toEqual([recuerdo]);
    expect(draggedTracks(yumba, TRACKS, [])).toEqual([]);
  });
});
