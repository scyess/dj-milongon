import { render, screen, waitFor, within } from "@testing-library/react";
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
import metadataState from "../../src-tauri/src/commands/metadata_state.rs?raw";
import { EDITABLE } from "./CellEditor";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

type Handlers = Parameters<typeof fakeBackend>[0];

const TRACKS = [
  makeLibraryTrack({ title: "Recuerdo" }),
  makeLibraryTrack({ title: "La yumba" }),
  makeLibraryTrack({ title: "Gone", missing: true }),
];

/** The columns shown: the usual ones, and the BpM. */
const COLUMNS: Preferences["libraryColumns"] = [...DEFAULT_PREFERENCES.libraryColumns, "bpm"];

async function setup(handlers: Handlers = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    ...settingsHandlers({ ...DEFAULT_PREFERENCES, libraryColumns: COLUMNS }),
    ...libraryHandlers(TRACKS),
    track_write_cell: () => null,
    "plugin:dialog|message": () => "Write",
    ...handlers,
  });
  render(<LibraryPanel id="library" />);
  await usePreferencesStore.getState().load();
  await screen.findByText("Recuerdo");
  return { user, calls };
}

const grid = () => screen.getByRole("grid", { name: "Tracks" });
/** `title`'s row's cell in `column` (its class: `col-genre`). */
const cell = (title: string, column: string) =>
  within(grid()).getByText(title).closest("tr")!.querySelector(`.col-${column}`)!;
const editor = () => screen.queryByRole("textbox", { name: /of “/ });
const writes = (calls: Awaited<ReturnType<typeof setup>>["calls"]) =>
  calls.filter((c) => c.cmd === "track_write_cell").map((c) => c.args);

describe("a library cell's double-click", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("edits its tag in place, written after the usual question", async () => {
    const { user, calls } = await setup();
    await user.dblClick(cell("Recuerdo", "genre"));
    const field = screen.getByRole("textbox", { name: "Genre of “Recuerdo”" });
    expect(field).toHaveValue("Tango");
    expect(field).toHaveFocus();
    await user.clear(field);
    await user.type(field, "Vals{Enter}");
    await waitFor(() => expect(writes(calls)).toHaveLength(1));
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args.message).toBe(
      "Write 1 change into the tags of “Recuerdo.mp3”? This changes the audio file itself.",
    );
    expect(writes(calls)[0]).toEqual({
      path: "/music/Recuerdo.mp3",
      column: "genre",
      value: "Vals",
    });
    expect(editor()).toBeNull();
    expect(grid()).toHaveFocus();
    expect(document.querySelector(".library-notice")).toHaveTextContent(
      "Written to the tags of “Recuerdo.mp3”.",
    );
  });

  it("writes a number column too, a blank one clearing its tag", async () => {
    const { user, calls } = await setup();
    await user.dblClick(cell("La yumba", "bpm"));
    await user.type(screen.getByRole("textbox", { name: "BpM of “La yumba”" }), "126{Enter}");
    await user.dblClick(cell("La yumba", "year"));
    await user.clear(screen.getByRole("textbox", { name: "Year of “La yumba”" }));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(writes(calls)).toHaveLength(2));
    expect(writes(calls).map((w) => [w.column, w.value])).toEqual([
      ["bpm", "126"],
      ["year", ""],
    ]);
  });

  it("keeps the file as it is on Escape, leaving it, or no change", async () => {
    const { user, calls } = await setup();
    await user.dblClick(cell("Recuerdo", "orchestra"));
    await user.type(editor()!, " y su Orquesta{Escape}");
    expect(editor()).toBeNull();
    await user.dblClick(cell("Recuerdo", "orchestra"));
    await user.type(editor()!, "!");
    await user.click(screen.getByRole("tab", { name: /Tracks/ }));
    expect(editor()).toBeNull();
    await user.dblClick(cell("Recuerdo", "singer"));
    await user.keyboard("{Enter}");
    expect(editor()).toBeNull();
    expect(writes(calls)).toEqual([]);
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
  });

  it("stays, with what was typed, when the question is answered Cancel or the write refused", async () => {
    let answer = "Cancel";
    const { user, calls } = await setup({
      "plugin:dialog|message": () => answer,
      track_write_cell: () => Promise.reject("BPM must be from 1 to 999"),
    });
    await user.dblClick(cell("Recuerdo", "bpm"));
    await user.type(editor()!, "1200{Enter}");
    await waitFor(() => expect(editor()).toHaveFocus());
    expect(editor()).toHaveValue("1200");
    expect(writes(calls)).toEqual([]);

    answer = "Write";
    await user.keyboard("{Enter}");
    await waitFor(() => expect(writes(calls)).toHaveLength(1));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Couldn't write the tag of “Recuerdo.mp3”: BPM must be from 1 to 999",
    );
    expect(editor()).toHaveValue("1200");
  });

  it("edits only a file's tags: not the audio's columns, nor a missing file", async () => {
    const { user } = await setup();
    await user.dblClick(cell("Recuerdo", "time"));
    expect(editor()).toBeNull();
    await user.dblClick(cell("Gone", "genre"));
    expect(editor()).toBeNull();
  });

  it("keeps its keys and clicks from the list (Delete removes no track, a click selects none)", async () => {
    const { user, calls } = await setup();
    await user.click(within(grid()).getByText("La yumba"));
    await user.dblClick(cell("Recuerdo", "genre"));
    await user.keyboard("{Backspace}{Delete} ");
    await user.click(editor()!);
    expect(calls.some((c) => c.cmd === "library_remove")).toBe(false);
    expect(calls.some((c) => c.cmd === "preview_play")).toBe(false);
    expect(editor()).toHaveValue(" ");
  });

  it("edits the columns Rust writes, no more, no fewer", () => {
    // Rust's `CellTag::of`: "TrackColumn::BitRate => Self::…" for each it writes.
    const written = [...metadataState.matchAll(/TrackColumn::(\w+) => Self::/g)].map(
      ([, name]) => name.charAt(0).toLowerCase() + name.slice(1),
    );
    const edited = Object.entries(EDITABLE)
      .filter(([, edits]) => edits)
      .map(([column]) => column);
    expect(written.length).toBeGreaterThan(0);
    expect(new Set(edited)).toEqual(new Set(written));
  });

  it("leaves the keyboard where a click took it, but back in the list on Enter or Escape", async () => {
    const { user } = await setup();
    await user.dblClick(cell("Recuerdo", "genre"));
    await user.keyboard("{Escape}");
    expect(grid()).toHaveFocus();
    await user.dblClick(cell("Recuerdo", "genre"));
    const filter = screen.getByPlaceholderText(/1938/);
    await user.click(filter);
    expect(editor()).toBeNull();
    expect(filter).toHaveFocus();
  });
});
