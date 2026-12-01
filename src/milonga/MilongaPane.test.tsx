import { act, render, screen, within } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DroppedTracks } from "../ipc/bindings/DroppedTracks";
import { createFakeDrop, makeDropped, makeTrack } from "../test/tracks";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

// vi.mock is hoisted above the imports, so the fake must be created with vi.hoisted.
const fakeDrop = vi.hoisted(() => ({ current: null as ReturnType<typeof createFakeDrop> | null }));
vi.mock("../ipc/tracks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../ipc/tracks")>()),
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    fakeDrop.current!.onFileDrop(...args),
}));

const recuerdo = makeTrack({ title: "Recuerdo" });
const bahia = makeTrack({ title: "Bahía Blanca", orchestra: "Carlos Di Sarli" });
const yumba = makeTrack({ title: "La yumba" });

/**
 * A fake Rust `read_tracks` command. `respond` maps the dropped paths to the
 * result, and may return a promise to control timing.
 */
function mockReadTracks(respond: (paths: string[]) => DroppedTracks | Promise<DroppedTracks>) {
  const calls: string[][] = [];
  mockIPC(async (cmd, args) => {
    if (cmd !== "read_tracks") throw new Error(`unexpected command ${cmd}`);
    const { paths } = args as { paths: string[] };
    calls.push(paths);
    return respond(paths);
  });
  return calls;
}

function titles(): string[] {
  const [, ...rows] = within(screen.getByRole("table", { name: "Tracks" })).getAllByRole("row");
  return rows.map((row) => within(row).getAllByRole("cell")[1].textContent ?? "");
}

/** Renders the pane and waits until it's listening for drops. */
async function renderPane() {
  render(<MilongaPane />);
  await vi.waitFor(() => expect(fakeDrop.current!.onFileDrop).toHaveBeenCalled());
}

describe("MilongaPane", () => {
  beforeEach(() => {
    fakeDrop.current = createFakeDrop();
    // The store is a module-level singleton; reset it so tests don't leak state.
    useMilongaStore.setState(initialMilongaState);
  });

  it("invites the DJ to drag tracks in", async () => {
    mockReadTracks(() => makeDropped([]));
    await renderPane();
    expect(screen.getByText("Drag tracks or folders from Finder here.")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("0 tracks");
  });

  it("adds dropped tracks in order, numbered", async () => {
    const calls = mockReadTracks(() => makeDropped([recuerdo, bahia]));
    await renderPane();

    act(() => fakeDrop.current!.drop(["/music/Pugliese"]));

    expect(await screen.findByText("Bahía Blanca")).toBeInTheDocument();
    expect(calls).toEqual([["/music/Pugliese"]]);
    expect(titles()).toEqual(["Recuerdo", "Bahía Blanca"]);
    const firstRow = screen.getAllByRole("row")[1];
    expect(within(firstRow).getByText("1")).toBeInTheDocument();
    expect(within(firstRow).getByText("Osvaldo Pugliese")).toBeInTheDocument();
    expect(within(firstRow).getByText("3:01")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("2 tracks");
  });

  it("appends later drops after earlier ones", async () => {
    mockReadTracks((paths) => makeDropped(paths[0] === "/first" ? [recuerdo] : [bahia]));
    await renderPane();

    act(() => fakeDrop.current!.drop(["/first"]));
    await screen.findByText("Recuerdo");
    act(() => fakeDrop.current!.drop(["/second"]));
    await screen.findByText("Bahía Blanca");

    expect(titles()).toEqual(["Recuerdo", "Bahía Blanca"]);
  });

  it("keeps drop order even when an earlier drop takes longer to read", async () => {
    let finishBigFolder: () => void = () => {};
    const calls = mockReadTracks((paths) =>
      paths[0] === "/big-folder"
        ? new Promise(
            (resolve) => (finishBigFolder = () => resolve(makeDropped([recuerdo, bahia]))),
          )
        : makeDropped([yumba]),
    );
    await renderPane();

    act(() => fakeDrop.current!.drop(["/big-folder"]));
    act(() => fakeDrop.current!.drop(["/one-file.mp3"]));
    expect(screen.getByRole("status")).toHaveTextContent("Reading tracks…");
    // The big folder's read must have reached the fake backend before we finish it.
    await vi.waitFor(() => expect(calls).toEqual([["/big-folder"]]));
    await act(async () => finishBigFolder());

    await screen.findByText("La yumba");
    expect(titles()).toEqual(["Recuerdo", "Bahía Blanca", "La yumba"]);
    expect(screen.getByRole("status")).toHaveTextContent("3 tracks");
  });

  it("highlights the window while files are dragged over it", async () => {
    mockReadTracks(() => makeDropped([recuerdo]));
    await renderPane();
    const pane = screen.getByRole("region", { name: "Milonga" });

    act(() => fakeDrop.current!.enter());
    expect(pane).toHaveClass("dragging");
    act(() => fakeDrop.current!.leave());
    expect(pane).not.toHaveClass("dragging");

    act(() => fakeDrop.current!.enter());
    act(() => fakeDrop.current!.drop(["/music/a.mp3"]));
    expect(pane).not.toHaveClass("dragging");
    await screen.findByText("Recuerdo");
  });

  it("tells the DJ when dropped items were skipped", async () => {
    mockReadTracks(() => makeDropped([recuerdo], 2));
    await renderPane();
    act(() => fakeDrop.current!.drop(["/music/a.mp3", "/notes.pdf", "/cover.jpg"]));
    expect(await screen.findByText("Skipped 2 items that aren't audio.")).toBeInTheDocument();
  });

  it("marks tracks whose tags could not be read", async () => {
    mockReadTracks(() =>
      makeDropped([makeTrack({ title: "broken", tagError: "not a recognized audio file" })]),
    );
    await renderPane();
    act(() => fakeDrop.current!.drop(["/music/broken.mp3"]));
    const cell = await screen.findByText("broken");
    const row = cell.closest("tr");
    expect(row).toHaveClass("track-unreadable");
    expect(row).toHaveAttribute("title", "Could not read tags: not a recognized audio file");
  });

  it("shows errors from the Rust side", async () => {
    mockReadTracks(() => Promise.reject("internal error: background task failed"));
    await renderPane();
    act(() => fakeDrop.current!.drop(["/music"]));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "internal error: background task failed",
    );
  });

  it("stops listening for drops when unmounted", async () => {
    mockReadTracks(() => makeDropped([recuerdo]));
    const { unmount } = render(<MilongaPane />);
    await vi.waitFor(() => expect(fakeDrop.current!.onFileDrop).toHaveBeenCalled());
    unmount();
    await act(async () => fakeDrop.current!.drop(["/music/a.mp3"]));
    expect(useMilongaStore.getState().tracks).toEqual([]);
  });
});
