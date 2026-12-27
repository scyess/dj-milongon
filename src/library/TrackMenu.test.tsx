import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { TrackMetadata } from "../ipc/bindings/TrackMetadata";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { fakeBackend, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore, whenMilongaChanges } from "./libraryStore";

// The system's menu needs a real window: the test stands in for it.
const menu = vi.hoisted(() => ({
  shown: [] as { missing: boolean; open: () => void; at?: { x: number; y: number } }[],
}));
vi.mock("../ipc/contextMenu", () => ({
  showTrackMenu: async (
    missing: boolean,
    onMetadata: () => void,
    at?: { x: number; y: number },
  ) => {
    menu.shown.push({ missing, open: onMetadata, at });
  },
}));
vi.mock("../ipc/fileDrop", () => ({ onFileDrop: async () => () => {} }));

const METADATA: TrackMetadata = {
  format: "MP3",
  durationMs: 181_000,
  bitrateKbps: 320,
  tags: [
    {
      key: { kind: "standard", name: "TrackTitle" },
      label: "Title",
      values: ["Recuerdo"],
      multiple: true,
      mapped: ["Title"],
    },
  ],
};

const TRACKS = [
  makeLibraryTrack({ title: "Recuerdo" }),
  makeLibraryTrack({ title: "La yumba", missing: true }),
];

const row = (title: string) =>
  within(screen.getByRole("grid", { name: "Tracks" }))
    .getByText(title)
    .closest("tr")!;

describe("a library track's right-click menu", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    menu.shown = [];
  });

  it("selects the track and offers Track Metadata, which writes its file and tells the milonga", async () => {
    const user = userEvent.setup();
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers(TRACKS),
      track_metadata: () => METADATA,
      track_metadata_write: () => makeView(),
      "plugin:dialog|message": () => "Write",
    });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Recuerdo");

    fireEvent.contextMenu(row("Recuerdo"));
    expect(row("Recuerdo")).toHaveAttribute("aria-selected", "true");
    await waitFor(() => expect(menu.shown).toHaveLength(1));
    expect(menu.shown[0].missing).toBe(false);
    // A missing track's: offered, greyed out.
    fireEvent.contextMenu(row("La yumba"));
    await waitFor(() => expect(menu.shown[1]?.missing).toBe(true));

    menu.shown[0].open();
    const dialog = within(await screen.findByRole("dialog", { name: "Track Metadata" }));
    const title = await dialog.findByLabelText("Title");
    await user.clear(title);
    await user.type(title, "Gallo ciego");
    await user.click(dialog.getByRole("button", { name: "Write changes back to original file" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls.find((c) => c.cmd === "track_metadata_write")?.args).toEqual({
      path: "/music/Recuerdo.mp3",
      changes: [{ key: { kind: "standard", name: "TrackTitle" }, values: ["Gallo ciego"] }],
    });
    expect(milonga).toHaveBeenCalledOnce();
    expect(document.querySelector(".library-notice")).toHaveTextContent(
      "Written to the tags of “Recuerdo.mp3”.",
    );
  });

  it("keeps the dialog open, saying why, when the write fails", async () => {
    const user = userEvent.setup();
    fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers(TRACKS),
      track_metadata: () => METADATA,
      track_metadata_write: () => {
        throw new Error("could not write the tags: the file is read-only");
      },
      "plugin:dialog|message": () => "Write",
    });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Recuerdo");
    fireEvent.contextMenu(row("Recuerdo"));
    await waitFor(() => expect(menu.shown).toHaveLength(1));
    menu.shown[0].open();
    const dialog = within(await screen.findByRole("dialog", { name: "Track Metadata" }));
    await user.type(await dialog.findByLabelText("Title"), "!");
    await user.click(dialog.getByRole("button", { name: "Write changes back to original file" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("read-only");
  });

  it("opens from the keyboard's menu key for the track the keyboard is on, at its row", async () => {
    const user = userEvent.setup();
    fakeBackend({ ...settingsHandlers(), ...libraryHandlers(TRACKS) });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Recuerdo");
    await user.click(row("Recuerdo"));
    await user.keyboard("{ArrowDown}");
    // Shift+F10 or the menu key: the event is the table's, the keyboard's place.
    fireEvent.contextMenu(screen.getByRole("grid", { name: "Tracks" }));
    await waitFor(() => expect(menu.shown).toHaveLength(1));
    expect(menu.shown[0].missing).toBe(true);
    expect(menu.shown[0].at).toBeDefined();
    expect(row("La yumba")).toHaveAttribute("aria-selected", "true");
  });
});
