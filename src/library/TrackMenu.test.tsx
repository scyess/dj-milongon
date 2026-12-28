import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BpmProgress } from "../ipc/bindings/BpmProgress";
import type { TrackMetadata } from "../ipc/bindings/TrackMetadata";
import type { TrackMenuActions, TrackMenuChoices } from "../ipc/contextMenu";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { fakeBackend, makeView } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { LibraryPanel } from "./LibraryPanel";
import { initialBpmState, useBpmStore } from "./bpmStore";
import { initialLibraryState, useLibraryStore, whenMilongaChanges } from "./libraryStore";

// The system's menu needs a real window: the test stands in for it.
type Shown = {
  choices: TrackMenuChoices;
  actions: TrackMenuActions;
  at?: { x: number; y: number };
};
const menu = vi.hoisted(() => ({ shown: [] as Shown[] }));
vi.mock("../ipc/contextMenu", () => ({
  showTrackMenu: async (
    choices: TrackMenuChoices,
    actions: TrackMenuActions,
    at?: { x: number; y: number },
  ) => {
    menu.shown.push({ choices, actions, at });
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
    useBpmStore.setState(initialBpmState);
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
    expect(menu.shown[0].choices).toEqual({ metadata: true, findBpm: true });
    // A missing track's: offered, greyed out.
    fireEvent.contextMenu(row("La yumba"));
    await waitFor(() =>
      expect(menu.shown[1]?.choices).toEqual({ metadata: false, findBpm: false }),
    );

    menu.shown[0].actions.onMetadata();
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
    menu.shown[0].actions.onMetadata();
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
    expect(menu.shown[0].choices.metadata).toBe(false);
    expect(menu.shown[0].at).toBeDefined();
    expect(row("La yumba")).toHaveAttribute("aria-selected", "true");
  });
  it("keeps the selection when a selected track is right-clicked: Find BpM asks, then measures them", async () => {
    const user = userEvent.setup();
    const tracks = [
      makeLibraryTrack({ title: "Recuerdo", bpm: 128 }),
      makeLibraryTrack({ title: "Gallo ciego" }),
      makeLibraryTrack({ title: "La yumba", missing: true }),
      makeLibraryTrack({ title: "Patético" }),
    ];
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers(tracks),
      library_find_bpm: () => null,
      library_find_bpm_cancel: () => null,
      "plugin:dialog|message": () => "Find BpM",
    });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Recuerdo");
    const { click } = useLibraryStore.getState();
    act(() => {
      click("/music/Recuerdo.mp3", "only");
      click("/music/Gallo ciego.mp3", "toggle");
      click("/music/La yumba.mp3", "toggle");
    });

    fireEvent.contextMenu(row("Gallo ciego"));
    await waitFor(() => expect(menu.shown).toHaveLength(1));
    for (const title of ["Recuerdo", "Gallo ciego", "La yumba"]) {
      expect(row(title)).toHaveAttribute("aria-selected", "true");
    }
    expect(menu.shown[0].choices).toEqual({ metadata: true, findBpm: true });
    await act(async () => menu.shown[0].actions.onFindBpm());

    const asked = calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
    expect(asked?.message).toBe(
      "Find the BpM of 2 tracks and write it into their tags? 1 has a BPM already, which will be replaced. This changes each of these audio files itself.",
    );
    expect(calls.find((c) => c.cmd === "library_find_bpm")?.args).toEqual({
      paths: ["/music/Recuerdo.mp3", "/music/Gallo ciego.mp3"],
    });

    // Rust says how it goes.
    const going: BpmProgress = {
      seq: 2,
      total: 2,
      done: 1,
      written: 1,
      failed: [],
      finished: false,
      cancelled: false,
    };
    await act(() => emit("find-bpm", going));
    expect(screen.getByText("Finding BpM: 1 of 2")).toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: "Finding BpM" })).toHaveAttribute("value", "1");
    // Meanwhile, another track's menu offers no second run; a track not
    // selected is selected alone.
    fireEvent.contextMenu(row("Patético"));
    await waitFor(() => expect(menu.shown).toHaveLength(2));
    expect(menu.shown[1].choices).toEqual({ metadata: true, findBpm: false });
    expect(row("Recuerdo")).toHaveAttribute("aria-selected", "false");
    expect(row("Patético")).toHaveAttribute("aria-selected", "true");

    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(calls.some((c) => c.cmd === "library_find_bpm_cancel")).toBe(true);
    expect(screen.getByRole("button", { name: "Stopping…" })).toBeDisabled();
    await act(() =>
      emit("find-bpm", {
        ...going,
        seq: 3,
        finished: true,
        cancelled: true,
        failed: [],
      } satisfies BpmProgress),
    );
    expect(
      screen.getByText("Stopped after 1 of 2 tracks. Wrote the BpM of 1 track."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByText(/Stopped after/)).not.toBeInTheDocument();
  });

  it("writes nothing when the question is cancelled, and says why a run couldn't start", async () => {
    let answer = "Cancel";
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers(TRACKS),
      library_find_bpm: () => {
        throw new Error("Find BpM is at work already: wait for it, or cancel it");
      },
      "plugin:dialog|message": () => answer,
    });
    render(<LibraryPanel id="library" />);
    await screen.findByText("Recuerdo");
    fireEvent.contextMenu(row("Recuerdo"));
    await waitFor(() => expect(menu.shown).toHaveLength(1));
    await act(async () => menu.shown[0].actions.onFindBpm());
    expect(calls.some((c) => c.cmd === "library_find_bpm")).toBe(false);

    answer = "Find BpM";
    await act(async () => menu.shown[0].actions.onFindBpm());
    expect(await screen.findByRole("alert")).toHaveTextContent("Find BpM is at work already");
    await userEvent.setup().click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows a run going on when the library opens meanwhile", async () => {
    fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers(TRACKS),
      library_find_bpm_progress: (): BpmProgress => ({
        seq: 7,
        total: 40,
        done: 12,
        written: 12,
        failed: [],
        finished: false,
        cancelled: false,
      }),
    });
    render(<LibraryPanel id="library" />);
    expect(await screen.findByText("Finding BpM: 12 of 40")).toBeInTheDocument();
  });
});
