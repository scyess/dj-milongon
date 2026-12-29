import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { addsInBackground, libraryHandlers, makeLibraryTrack } from "../test/library";
import { aimAt, createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { forgetFocusTold, libraryHasFocus } from "./focus";
import { LibraryPanel } from "./LibraryPanel";
import {
  describeAdd,
  describeRemoval,
  describeStep,
  initialLibraryState,
  useLibraryStore,
  whenMilongaChanges,
} from "./libraryStore";
import {
  askSubfolders,
  AUDIO_EXTENSIONS,
  removalQuestion,
  subfolderQuestion,
} from "../ipc/library";
import scanRs from "../../src-tauri/src/tracks/scan.rs?raw";

/** The library's notice ("Added 2 tracks…"), not dnd-kit's announcements. */
const notice = () => document.querySelector(".library-notice")!;

const drops = vi.hoisted(() => ({ current: null as null | ReturnType<typeof createFakeDrop> }));

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    drops.current!.onFileDrop(...args),
}));

type Handlers = Parameters<typeof fakeBackend>[0];

const TRACKS = ["Recuerdo", "La yumba", "Mandria", "Gallo ciego"].map((title) =>
  makeLibraryTrack({ title }),
);

function setup(handlers: Handlers = {}, tracks: LibraryTrack[] = TRACKS) {
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(tracks),
    ...handlers,
  });
  render(<LibraryPanel id="library" />);
  return calls;
}

const grid = () => screen.getByRole("grid", { name: "Tracks" });
const row = (title: string) => within(grid()).getByText(title).closest("tr")!;
const selected = () =>
  within(grid())
    .getAllByRole("row")
    .filter((r) => r.getAttribute("aria-selected") === "true")
    .map((r) => r.querySelector(".title-text")?.textContent);

describe("adding to the library", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    drops.current = createFakeDrop();
    forgetFocusTold();
  });
  afterEach(() => vi.restoreAllMocks());

  it("adds files and folders dropped on it, saying how it went", async () => {
    const calls = setup({
      library_add: addsInBackground({ added: 12, already: 2, skipped: 1 }),
    });
    await screen.findByText("Recuerdo");
    aimAt(screen.getByRole("complementary", { name: "Library" }));
    await act(async () => drops.current!.drop(["/Music/Pugliese", "/Music/notes.pdf"]));
    // A drop adds the folders' subfolders too.
    expect(calls.find((c) => c.cmd === "library_add")?.args).toEqual({
      paths: ["/Music/Pugliese", "/Music/notes.pdf"],
      subfolders: true,
    });
    await waitFor(() =>
      expect(notice()).toHaveTextContent(
        "Added 12 tracks to the library. 2 were in it already. 1 item wasn't audio.",
      ),
    );
  });

  it("leaves drops elsewhere to the milonga, lit while they're over it", async () => {
    const calls = setup();
    await screen.findByText("Recuerdo");
    const panel = screen.getByRole("complementary", { name: "Library" });
    expect(panel).toHaveAttribute("data-own-drop");
    aimAt(panel);
    act(() => drops.current!.over());
    expect(panel).toHaveClass("drop-hover");
    aimAt(document.body);
    act(() => drops.current!.over());
    expect(panel).not.toHaveClass("drop-hover");
    await act(async () => drops.current!.drop(["/Music/a.mp3"]));
    expect(calls.some((c) => c.cmd === "library_add")).toBe(false);
  });

  it("adds the folders chosen with Add Folder, asking first about subfolders", async () => {
    const user = userEvent.setup();
    let answer = "Only This Folder";
    const calls = setup({
      "plugin:dialog|open": () => ["/Music/Pugliese", "/Music/Di Sarli"],
      library_nested_folders: () => ["/Music/Pugliese"],
      "plugin:dialog|message": () => answer,
      library_add: addsInBackground({ added: 30 }),
    });
    await user.click(await screen.findByRole("button", { name: "Add Folder" }));
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "library_add")?.args).toEqual({
        paths: ["/Music/Pugliese", "/Music/Di Sarli"],
        subfolders: false,
      }),
    );
    const dialog = calls.find((c) => c.cmd === "plugin:dialog|open");
    expect(dialog?.args.options).toMatchObject({ directory: true, multiple: true });
    const question = calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
    expect(question?.message).toBe(
      "“Pugliese” has tracks in subfolders. Add only the tracks in this folder, or those in its subfolders too?",
    );
    expect(question?.buttons).toEqual({
      YesNoCancelCustom: ["With Subfolders", "Only This Folder", "Cancel"],
    });
    expect(await screen.findByText("Added 30 tracks to the library.")).toBeInTheDocument();

    // With Subfolders: theirs too. Cancel: nothing.
    answer = "With Subfolders";
    await user.click(screen.getByRole("button", { name: "Add Folder" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "library_add").map((c) => c.args.subfolders)).toEqual([
        false,
        true,
      ]),
    );
    answer = "Cancel";
    await user.click(screen.getByRole("button", { name: "Add Folder" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "plugin:dialog|message")).toHaveLength(3),
    );
    expect(calls.filter((c) => c.cmd === "library_add")).toHaveLength(2);
  });

  it("asks nothing for folders without subfolders, and adds the tracks chosen with Add Tracks", async () => {
    const user = userEvent.setup();
    let chosen = ["/Music/Canaro"];
    const calls = setup({
      "plugin:dialog|open": () => chosen,
      library_add: addsInBackground({ added: 3 }),
    });
    await user.click(await screen.findByRole("button", { name: "Add Folder" }));
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "library_add")?.args).toEqual({
        paths: ["/Music/Canaro"],
        subfolders: true,
      }),
    );
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);

    chosen = ["/Music/a.mp3", "/Music/b.flac"];
    await user.click(screen.getByRole("button", { name: "Add Tracks" }));
    await waitFor(() => expect(calls.filter((c) => c.cmd === "library_add")).toHaveLength(2));
    const dialog = calls.filter((c) => c.cmd === "plugin:dialog|open")[1];
    expect(dialog?.args.options).toMatchObject({
      title: "Choose tracks to add to the library.",
      multiple: true,
      filters: [
        { name: "Audio", extensions: expect.arrayContaining([...AUDIO_EXTENSIONS, "MP3"]) },
      ],
    });
    expect(dialog?.args.options).not.toHaveProperty("directory", true);
    expect(calls.filter((c) => c.cmd === "library_add")[1]?.args.paths).toEqual(chosen);
  });

  it("does nothing when no folder is chosen", async () => {
    const user = userEvent.setup();
    const calls = setup({ "plugin:dialog|open": () => null });
    await user.click(await screen.findByRole("button", { name: "Add Folder" }));
    expect(calls.some((c) => c.cmd === "library_add")).toBe(false);
  });

  it("asks about subfolders in words that fit how many", async () => {
    expect(subfolderQuestion(["/Music/A", "/Music/B"])).toBe(
      "2 of the folders chosen have tracks in subfolders. Add only the tracks in those folders, or those in their subfolders too?",
    );
    const calls = fakeBackend({ "plugin:dialog|message": () => "Only These Folders" });
    expect(await askSubfolders(["/Music/A", "/Music/B"])).toBe(false);
    expect(calls[0]?.args.buttons).toEqual({
      YesNoCancelCustom: ["With Subfolders", "Only These Folders", "Cancel"],
    });
  });

  it("says why when the dialog can't open", async () => {
    const user = userEvent.setup();
    setup({
      "plugin:dialog|open": () => {
        throw new Error("no dialog");
      },
    });
    await user.click(await screen.findByRole("button", { name: "Add Folder" }));
    await waitFor(() => expect(useLibraryStore.getState().error).toMatch(/no dialog/));
  });

  it("reads the audio files Rust does", () => {
    const list = /AUDIO_EXTENSIONS: &\[&str\] = &\[([^\]]*)\]/.exec(scanRs)?.[1] ?? "";
    expect(list.split(",").map((ext) => ext.trim().replace(/"/g, ""))).toEqual(AUDIO_EXTENSIONS);
  });

  it("says what adding did, whatever it found", () => {
    expect(describeAdd({ added: 1, already: 0, skipped: 0 })).toBe("Added 1 track to the library.");
    expect(describeAdd({ added: 0, already: 1, skipped: 0 })).toBe(
      "That track is in the library already.",
    );
    expect(describeAdd({ added: 0, already: 3, skipped: 2 })).toBe(
      "Those tracks are in the library already. 2 items weren't audio.",
    );
    expect(describeAdd({ added: 0, already: 0, skipped: 0 })).toBe("No audio files to add.");
    expect(describeAdd({ added: 2, already: 1, skipped: 0 })).toBe(
      "Added 2 tracks to the library. 1 was in it already.",
    );
  });
});

describe("selecting and removing", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    drops.current = createFakeDrop();
    forgetFocusTold();
  });

  it("selects by click, Ctrl-click and Shift-click, as a tanda's rows", async () => {
    const user = userEvent.setup();
    setup();
    await screen.findByText("Recuerdo");
    await user.click(row("La yumba"));
    expect(selected()).toEqual(["La yumba"]);
    await user.keyboard("{Shift>}");
    await user.click(row("Gallo ciego"));
    await user.keyboard("{/Shift}");
    expect(selected()).toEqual(["La yumba", "Mandria", "Gallo ciego"]);
    await user.keyboard("{Control>}");
    await user.click(row("Mandria"));
    await user.click(row("Recuerdo"));
    await user.keyboard("{/Control}");
    expect(selected()).toEqual(["Recuerdo", "La yumba", "Gallo ciego"]);
  });

  it("moves with the arrow keys, Shift extending, and selects all with Ctrl+A", async () => {
    const user = userEvent.setup();
    setup();
    await screen.findByText("Recuerdo");
    grid().focus();
    await user.keyboard("{ArrowDown}");
    expect(selected()).toEqual(["Recuerdo"]);
    expect(grid()).toHaveAttribute("aria-activedescendant", row("Recuerdo").id);
    await user.keyboard("{ArrowDown}{Shift>}{ArrowDown}{/Shift}");
    expect(selected()).toEqual(["La yumba", "Mandria"]);
    await user.keyboard("{End}");
    expect(selected()).toEqual(["Gallo ciego"]);
    await user.keyboard("{ArrowDown}");
    // Held at the end.
    expect(selected()).toEqual(["Gallo ciego"]);
    await user.keyboard("{Home}{ArrowUp}");
    expect(selected()).toEqual(["Recuerdo"]);
    await user.keyboard("{Control>}a{/Control}");
    expect(selected()).toHaveLength(4);
    await user.keyboard("{Escape}");
    expect(selected()).toEqual([]);
  });

  it("removes the selection with Delete (there's no button), not asking if the milonga hasn't them", async () => {
    const user = userEvent.setup();
    let tracks = TRACKS;
    const calls = setup({
      library_view: () => ({ tracks }),
      library_remove: () => {
        tracks = TRACKS.slice(2);
        return { kind: "done", removed: 2, fromMilonga: 0, kept: 0 };
      },
    });
    await screen.findByText("Recuerdo");
    expect(screen.queryByRole("button", { name: "Remove" })).not.toBeInTheDocument();
    await user.click(row("Recuerdo"));
    await user.keyboard("{Shift>}");
    await user.click(row("La yumba"));
    await user.keyboard("{/Shift}");
    expect(grid()).toHaveFocus();
    await user.keyboard("{Delete}");

    expect(await screen.findByText("Removed 2 tracks from the library.")).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "library_remove")?.args).toEqual({
      paths: ["/music/Recuerdo.mp3", "/music/La yumba.mp3"],
      mode: "ask",
    });
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
    await waitFor(() => expect(screen.queryByText("Recuerdo")).not.toBeInTheDocument());
    // Nothing selected now: Backspace removes nothing.
    await user.keyboard("{Backspace}");
    expect(calls.filter((c) => c.cmd === "library_remove")).toHaveLength(1);
  });

  it("asks first when the milonga has them, and tells the milonga after", async () => {
    const user = userEvent.setup();
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    let answer = "Cancel";
    const calls = setup({
      library_remove: (args) =>
        args.mode === "all"
          ? { kind: "done", removed: 1, fromMilonga: 1, kept: 0 }
          : { kind: "ask", inMilonga: 1 },
      "plugin:dialog|message": () => answer,
    });
    await user.click(await screen.findByText("Mandria"));
    await user.keyboard("{Backspace}");
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    const question = calls.find((c) => c.cmd === "plugin:dialog|message");
    expect(question?.args.message).toBe(
      "Removing this track will remove it from the milonga. Proceed?",
    );
    expect(calls.filter((c) => c.cmd === "library_remove")).toHaveLength(1);
    expect(milonga).not.toHaveBeenCalled();

    answer = "Remove";
    grid().focus();
    await user.keyboard("{Delete}");
    expect(
      await screen.findByText("Removed 1 track from the library and the milonga."),
    ).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "library_remove").reverse()[0]?.args.mode).toBe("all");
    expect(milonga).toHaveBeenCalledOnce();
  });

  it("offers to remove only those the milonga hasn't, leaving it as it is", async () => {
    const user = userEvent.setup();
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    let answer = "Remove Unused";
    const calls = setup({
      library_remove: (args) => {
        const paths = args.paths as string[];
        if (args.mode === "ask") return { kind: "ask", inMilonga: 1 };
        return args.mode === "all"
          ? { kind: "done", removed: paths.length, fromMilonga: 1, kept: 0 }
          : { kind: "done", removed: paths.length - 1, fromMilonga: 0, kept: 1 };
      },
      "plugin:dialog|message": () => answer,
    });
    await user.click(await screen.findByText("Recuerdo"));
    await user.keyboard("{Shift>}");
    await user.click(row("Mandria"));
    await user.keyboard("{/Shift}");
    await user.keyboard("{Delete}");

    expect(
      await screen.findByText("Removed 2 tracks from the library. 1 kept: the milonga has it."),
    ).toBeInTheDocument();
    const question = calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
    // As the dialog plugin sends them (shown right to left: Remove Unused, the
    // default, then Remove All, then Cancel).
    expect(question?.buttons).toEqual({
      YesNoCancelCustom: ["Remove Unused", "Remove All", "Cancel"],
    });
    // Rust decides which the milonga has: the whole selection, "unused".
    const three = ["/music/Recuerdo.mp3", "/music/La yumba.mp3", "/music/Mandria.mp3"];
    expect(calls.filter((c) => c.cmd === "library_remove").map((c) => c.args)).toEqual([
      { paths: three, mode: "ask" },
      { paths: three, mode: "unused" },
    ]);
    expect(milonga).not.toHaveBeenCalled();

    // Remove All: every one, from the milonga too.
    answer = "Remove All";
    await user.click(row("Recuerdo"));
    await user.keyboard("{Shift>}");
    await user.click(row("Mandria"));
    await user.keyboard("{/Shift}");
    await user.keyboard("{Delete}");
    await waitFor(() => expect(milonga).toHaveBeenCalledOnce());
    expect(calls.filter((c) => c.cmd === "library_remove").reverse()[0]?.args).toEqual({
      paths: three,
      mode: "all",
    });
  });

  it("removes nothing when asked and cancelled, and offers one track two buttons", async () => {
    const user = userEvent.setup();
    const calls = setup({
      library_remove: () => ({ kind: "ask", inMilonga: 1 }),
      "plugin:dialog|message": () => "Cancel",
    });
    await user.click(await screen.findByText("Mandria"));
    await user.keyboard("{Delete}");
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    const question = calls.find((c) => c.cmd === "plugin:dialog|message")?.args;
    expect(question?.buttons).toEqual({ OkCancelCustom: ["Remove", "Cancel"] });
    await waitFor(() => expect(useLibraryStore.getState().busy).toBe(false));
    expect(calls.filter((c) => c.cmd === "library_remove")).toHaveLength(1);
    expect(screen.queryByText(/Removed/)).not.toBeInTheDocument();
  });

  it("asks in words that fit how many", () => {
    expect(removalQuestion(3, 3)).toBe(
      "Removing these tracks will remove them from the milonga. Proceed?",
    );
    expect(removalQuestion(3, 1)).toBe(
      "1 of these 3 tracks is in the milonga. Remove All removes it from the milonga too; " +
        "Remove Unused removes only the other 2, leaving the milonga as it is.",
    );
    expect(removalQuestion(4, 3)).toBe(
      "3 of these 4 tracks are in the milonga. Remove All removes them from the milonga too; " +
        "Remove Unused removes only the other one, leaving the milonga as it is.",
    );
    expect(describeRemoval(3, 1)).toBe(
      "Removed 3 tracks from the library (1 from the milonga too).",
    );
  });
});

describe("the library's own undo", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    drops.current = createFakeDrop();
    forgetFocusTold();
  });

  /** What Rust has been told of where the keyboard is, in order, each numbered higher than the last. */
  const told = (calls: ReturnType<typeof fakeBackend>) => {
    const sent = calls.filter((c) => c.cmd === "library_focus").map((c) => c.args);
    const seqs = sent.map((args) => args.seq as number);
    expect(seqs).toEqual([...seqs].sort((a, b) => a - b));
    return sent.map((args) => args.focused);
  };

  it("is the library's while the keyboard is in it, and Rust's Edit menu is told", async () => {
    const user = userEvent.setup();
    const calls = setup();
    render(<button type="button">Elsewhere</button>);
    await screen.findByText("Recuerdo");
    await waitFor(() => expect(told(calls)).toEqual([false]));
    grid().focus();
    expect(libraryHasFocus()).toBe(true);
    await waitFor(() => expect(told(calls)).toEqual([false, true]));
    // Moving within it tells nothing more.
    screen.getByRole("button", { name: "Add Folder" }).focus();
    await user.click(screen.getByRole("button", { name: "Elsewhere" }));
    expect(libraryHasFocus()).toBe(false);
    await waitFor(() => expect(told(calls)).toEqual([false, true, false]));
  });

  it("keeps the keyboard in it when its last tracks go, and leaves it when it folds", async () => {
    const user = userEvent.setup();
    let tracks = TRACKS.slice(0, 1);
    const calls = setup({
      library_view: () => ({ tracks }),
      library_remove: () => {
        tracks = [];
        return { kind: "done", removed: 1, fromMilonga: 0 };
      },
    });
    await user.click(await screen.findByText("Recuerdo"));
    await user.keyboard("{Delete}");
    const note = await screen.findByText(/No tracks yet/);
    await waitFor(() => expect(note).toHaveFocus());
    expect(told(calls)).toEqual([false, true]);

    await user.click(screen.getByRole("button", { name: "Hide the library" }));
    // The strip isn't the library: ⌘Z is the milonga's again.
    expect(screen.getByRole("button", { name: "Show the library" })).toHaveFocus();
    expect(libraryHasFocus()).toBe(false);
    await waitFor(() => expect(told(calls)).toEqual([false, true, false]));
  });

  it("brings the track an arrow key moves to into view, but not one moved by a change", async () => {
    const user = userEvent.setup();
    const many = Array.from({ length: 200 }, (_, i) =>
      makeLibraryTrack({ title: `Track ${String(i).padStart(3, "0")}` }),
    );
    setup({}, many);
    await screen.findByText("Track 000");
    const scroller = grid().parentElement!;
    Object.defineProperty(scroller, "clientHeight", { value: 260 });
    grid().focus();
    await user.keyboard("{End}");
    // Row 199 is 200 rows below the header: its bottom at the view's.
    expect(scroller.scrollTop).toBe(201 * 26 - 260);
    await user.keyboard("{Home}");
    expect(scroller.scrollTop).toBe(0);
  });

  it("selects every track with Ctrl+A from its buttons too, not the page's text", async () => {
    const user = userEvent.setup();
    setup();
    await screen.findByText("Recuerdo");
    screen.getByRole("button", { name: "Add Folder" }).focus();
    await user.keyboard("{Control>}a{/Control}");
    expect(selected()).toHaveLength(4);
  });

  it("selects ranges and moves over the tracks the filter shows only", async () => {
    const user = userEvent.setup();
    setup({}, [
      makeLibraryTrack({ title: "A", year: 1940 }),
      makeLibraryTrack({ title: "B", year: 1950 }),
      makeLibraryTrack({ title: "C", year: 1940 }),
    ]);
    await user.click(await screen.findByText("A"));
    act(() => useLibraryStore.getState().setFilter({ years: "1940" }));
    await user.keyboard("{Shift>}");
    await user.click(row("C"));
    await user.keyboard("{/Shift}");
    expect(useLibraryStore.getState().selected).toEqual(["/music/A.mp3", "/music/C.mp3"]);
    // The anchor hidden by the filter: a Shift-click starts afresh.
    act(() => useLibraryStore.getState().setFilter({ years: "1950" }));
    expect(useLibraryStore.getState().anchor).toBeNull();
    expect(useLibraryStore.getState().selected).toEqual([]);
  });

  it("says when the filter may hide tracks just added", async () => {
    setup({ library_add: addsInBackground({ added: 2 }) });
    await screen.findByText("Recuerdo");
    act(() => useLibraryStore.getState().setFilter({ years: "1999" }));
    await act(() => useLibraryStore.getState().add(["/Music/New"]));
    await waitFor(() =>
      expect(notice()).toHaveTextContent(
        "Added 2 tracks to the library. The filter may hide some.",
      ),
    );
  });

  it("forgets selected tracks that are gone when it changes", async () => {
    let tracks = TRACKS;
    setup({ library_view: () => ({ tracks }) });
    await screen.findByText("Recuerdo");
    act(() => useLibraryStore.getState().selectAll());
    tracks = TRACKS.slice(1);
    await act(() => useLibraryStore.getState().changed(0));
    expect(useLibraryStore.getState().selected).toEqual(TRACKS.slice(1).map((t) => t.path));
  });

  it("says what it undid and redid, and what stayed, telling the milonga", async () => {
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    const calls = setup({
      library_undo: () => ({
        action: "Remove from Library",
        kept: 0,
        milongaChanged: true,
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
    const before = calls.filter((c) => c.cmd === "library_notes").length;
    await act(() => useLibraryStore.getState().undo());
    expect(notice()).toHaveTextContent("Undone: Remove from Library.");
    // The comments as they are now (an Edit Comment undone, say).
    expect(calls.filter((c) => c.cmd === "library_notes").length).toBe(before + 1);
    expect(milonga).toHaveBeenCalledOnce();
    await act(() => useLibraryStore.getState().redo());
    expect(notice()).toHaveTextContent("Redone: Add to Library.");
    expect(milonga).toHaveBeenCalledOnce();
    expect(
      describeStep("Undone", {
        action: "Add to Library",
        kept: 2,
        milongaChanged: false,
        notesChanged: false,
      }),
    ).toBe("Undone: Add to Library. 2 tracks stayed: the milonga has them.");
  });

  it("says nothing when there's nothing to undo", async () => {
    setup();
    await screen.findByText("Recuerdo");
    await act(() => useLibraryStore.getState().undo());
    expect(notice()).toBeEmptyDOMElement();
  });
});
