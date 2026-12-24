import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { initialCortinaFolderState, useCortinaFolderStore } from "./milonga/cortinaFolderStore";
import { initialMilongaState, useMilongaStore } from "./milonga/milongaStore";
import { initialExportState, useExportStore } from "./milonga/ExportPlaylist";
import { initialTagMappingState, useTagMappingStore } from "./settings/tagMappingStore";
import { fakeBackend, makeTanda, makeView, sameItems } from "./test/milonga";
import { displayHandlers } from "./test/display";
import { playerHandlers } from "./test/player";
import { settingsHandlers } from "./test/settings";
import { libraryHandlers, makeLibraryTrack } from "./test/library";

// Native drag and drop and window events need a real Tauri window.
vi.mock("./ipc/fileDrop", () => ({
  onFileDrop: async () => () => {},
}));
const closeGuard = vi.hoisted(() => ({ shouldClose: null as null | (() => Promise<boolean>) }));
vi.mock("./ipc/window", () => ({
  onCloseRequested: async (shouldClose: () => Promise<boolean>) => {
    closeGuard.shouldClose = shouldClose;
    return () => {};
  },
}));

const saturday = makeView({
  name: "Saturday",
  path: "/m/Saturday.milonga",
  tandas: [makeTanda(["A"])],
});

describe("App", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useExportStore.setState(initialExportState);
    closeGuard.shouldClose = null;
  });

  it("shows the milonga, ready for tracks", async () => {
    fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => makeView(),
    });
    render(<App />);
    expect(screen.getByRole("heading", { name: "DJ Milongón" })).toBeInTheDocument();
    expect(await screen.findByText(/Drag tracks or folders from Finder here/)).toBeInTheDocument();
  });

  it("saves the display's look in the milonga", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_edit: ({ edit }) => ({
        ...saturday,
        dirty: true,
        display: (edit as { look: typeof saturday.display }).look,
      }),
    });
    render(<App />);
    const font = await screen.findByLabelText("Font");
    await user.selectOptions(font, "Cinzel");
    expect(calls.filter((c) => c.cmd === "milonga_edit").map((c) => c.args.edit)).toEqual([
      { kind: "setDisplayLook", look: { ...saturday.display, font: "Cinzel" } },
    ]);
    await waitFor(() => expect(useMilongaStore.getState().view?.display.font).toBe("Cinzel"));
    expect(font).toHaveValue("Cinzel");
  });

  it("shows the version reported by the Rust core", async () => {
    fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "1.2.3",
      recovery_offer: () => null,
      milonga_view: () => makeView(),
    });
    render(<App />);
    expect(await screen.findByText("v1.2.3")).toBeInTheDocument();
  });

  it("saves with ⌘S", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => ({ ...saturday, dirty: true }),
      milonga_save: () => saturday,
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Saturday, unsaved changes" });

    await user.keyboard("{Meta>}s{/Meta}");

    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_save")).toBe(true));
  });

  it("keeps a name being typed when ⌘S saves, and asks about it on ⌘N", async () => {
    const user = userEvent.setup();
    const renamed = { ...saturday, name: "Domingo", dirty: true };
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_edit: () => renamed,
      milonga_save: () => ({ ...renamed, dirty: false }),
      "plugin:dialog|message": () => "Cancel",
    });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Saturday" }));
    await user.clear(screen.getByRole("textbox", { name: "Milonga name" }));
    await user.type(screen.getByRole("textbox", { name: "Milonga name" }), "Domingo");

    await user.keyboard("{Meta>}s{/Meta}");
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_save")).toBe(true));
    const order = calls.map((c) => c.cmd).filter((cmd) => cmd.startsWith("milonga_"));
    expect(order).toEqual(["milonga_view", "milonga_edit", "milonga_save"]);

    // Typed but not yet kept when ⌘N comes: it counts as unsaved.
    act(() => useMilongaStore.setState({ view: saturday }));
    await user.click(screen.getByRole("button", { name: "Saturday" }));
    await user.type(screen.getByRole("textbox", { name: "Milonga name" }), "x");
    await user.keyboard("{Meta>}n{/Meta}");
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "plugin:dialog|message")).toHaveLength(1),
    );
  });

  it("opens a milonga when the File menu asks: Open Recent's, or one chosen (Open…)", async () => {
    const friday = makeView({
      name: "Friday",
      path: "/m/Friday.milonga",
      tandas: [makeTanda(["B"])],
    });
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_open: () => ({ kind: "done", view: friday }),
      "plugin:dialog|open": () => "/m/Chosen.milonga",
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });

    // Open Recent → Friday.
    await act(() => emit("file-menu", { kind: "open", path: "/m/Friday.milonga" }));
    await screen.findByRole("button", { name: "Friday" });
    // Open…: the file dialog first.
    await act(() => emit("file-menu", { kind: "open" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "milonga_open").map((c) => c.args.path)).toEqual([
        "/m/Friday.milonga",
        "/m/Chosen.milonga",
      ]),
    );
    expect(calls.some((c) => c.cmd === "plugin:dialog|open")).toBe(true);
  });

  it("saves, saves as and starts a new milonga when the File menu asks", async () => {
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_save: () => saturday,
      milonga_new: () => ({ kind: "done", view: makeView() }),
      "plugin:dialog|save": () => "/m/Copy.milonga",
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });
    await act(() => emit("file-menu", { kind: "save" }));
    await act(() => emit("file-menu", { kind: "saveAs" }));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "milonga_save").map((c) => c.args.path)).toEqual([
        null,
        "/m/Copy.milonga",
      ]),
    );
    await act(() => emit("file-menu", { kind: "new" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_new")).toBe(true));
  });

  it("exports a playlist when the File menu asks: how, then where", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      "plugin:dialog|save": () => "/Playlists/Saturday.m3u",
      milonga_export: (args) => ({ path: args.path, files: 12, leftOut: 0 }),
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });
    await act(() => emit("file-menu", { kind: "export" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Export Playlist" }));
    // M3U8 and full paths to start with.
    expect(dialog.getByRole("radio", { name: /^M3U8/ })).toBeChecked();
    expect(dialog.getByRole("radio", { name: /^Full paths/ })).toBeChecked();
    await user.click(dialog.getByRole("radio", { name: /^M3U \(/ }));
    await user.click(dialog.getByRole("radio", { name: /^Relative to the playlist/ }));
    await user.click(dialog.getByRole("button", { name: "Export…" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_export")).toBe(true));
    const { options } = calls.find((c) => c.cmd === "plugin:dialog|save")!.args as {
      options: { defaultPath: string; filters: { extensions: string[] }[] };
    };
    expect(options.defaultPath).toBe("Saturday.m3u");
    expect(options.filters[0].extensions).toEqual(["m3u"]);
    expect(calls.find((c) => c.cmd === "milonga_export")?.args).toEqual({
      path: "/Playlists/Saturday.m3u",
      format: "m3u",
      relative: true,
    });
    expect(await screen.findByText("Exported 12 files to “Saturday.m3u”.")).toBeInTheDocument();

    // Asked again: the last choices offered; cancelled, nothing written.
    await act(() => emit("file-menu", { kind: "export" }));
    const again = within(await screen.findByRole("dialog", { name: "Export Playlist" }));
    expect(again.getByRole("radio", { name: /^M3U \(/ })).toBeChecked();
    expect(again.getByRole("radio", { name: /^Relative/ })).toBeChecked();
    await user.click(again.getByRole("button", { name: "Cancel" }));
    expect(calls.filter((c) => c.cmd === "milonga_export")).toHaveLength(1);
    // Escape closes it too.
    await act(() => emit("file-menu", { kind: "export" }));
    await screen.findByRole("dialog", { name: "Export Playlist" });
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("imports a playlist as a new milonga when the File menu asks, saying what it made", async () => {
    const imported = makeView({ name: "Friday", tandas: [makeTanda(["Recuerdo", "La yumba"])] });
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      "plugin:dialog|open": () => "/Playlists/Friday.m3u8",
      milonga_import: () => ({
        replaced: { kind: "done", view: imported },
        counts: { tracks: 2, tandas: 1, cortinas: 0, missing: 0, skipped: 0 },
      }),
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });
    await act(() => emit("file-menu", { kind: "import" }));
    await screen.findByRole("button", { name: "Friday" });
    expect(screen.getByText("Imported 2 files: 1 tanda and 0 cortinas.")).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "milonga_import")?.args).toEqual({
      path: "/Playlists/Friday.m3u8",
      stop: false,
    });
    const dialog = calls.find((c) => c.cmd === "plugin:dialog|open")?.args as {
      options: { filters: { extensions: string[] }[] };
    };
    expect(dialog.options.filters[0].extensions).toEqual(["m3u8", "m3u"]);
  });

  it("writes nothing when the Save dialog is cancelled, and says why an export failed", async () => {
    const user = userEvent.setup();
    let where: string | null = null;
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      "plugin:dialog|save": () => where,
      milonga_export: () => Promise.reject("the playlist couldn't be written: disk full"),
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });
    const exportVia = async () => {
      await act(() => emit("file-menu", { kind: "export" }));
      const dialog = within(await screen.findByRole("dialog", { name: "Export Playlist" }));
      await user.click(dialog.getByRole("button", { name: "Export…" }));
    };
    await exportVia();
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|save")).toBe(true));
    expect(calls.some((c) => c.cmd === "milonga_export")).toBe(false);

    where = "/Playlists/Saturday.m3u8";
    await exportVia();
    expect(await screen.findByText(/disk full/)).toBeInTheDocument();
  });

  it("undoes and redoes the library's changes while the keyboard is in it", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers([makeLibraryTrack()]),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_undo: () => ({ view: saturday, action: null }),
      library_undo: () => ({
        action: "Add to Library",
        kept: 0,
        milongaChanged: false,
        notesChanged: false,
      }),
    });
    render(<App />);
    (await screen.findByRole("grid", { name: "Tracks" })).focus();
    await user.keyboard("{Meta>}z{/Meta}");
    expect(await screen.findByText("Undone: Add to Library.")).toBeInTheDocument();
    await act(() => emit("edit-menu", "redo"));
    await waitFor(() => expect(calls.some((c) => c.cmd === "library_redo")).toBe(true));
    expect(calls.some((c) => c.cmd === "milonga_undo" || c.cmd === "milonga_redo")).toBe(false);
  });

  it("gives ⌘Z to the milonga on the library's Tandas tab", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers([makeLibraryTrack()]),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_undo: () => ({ view: saturday, action: "Add Saved Tanda" }),
    });
    render(<App />);
    await screen.findByRole("grid", { name: "Tracks" });
    await user.click(screen.getByRole("tab", { name: /^Tandas/ }));
    await user.keyboard("{Meta>}z{/Meta}");
    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_undo")).toBe(true));
    expect(calls.some((c) => c.cmd === "library_undo")).toBe(false);
  });

  it("asks for the milonga again when the library's own window changed it", async () => {
    let view = saturday;
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => view,
    });
    render(<App />);
    await screen.findByRole("region", { name: "Tanda 1" });
    const asked = calls.filter((c) => c.cmd === "milonga_view").length;
    view = makeView({ name: "Saturday", path: "/m/Saturday.milonga", tandas: [] });
    await act(() => emit("milonga-changed"));
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "milonga_view").length).toBe(asked + 1),
    );
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Tanda 1" })).not.toBeInTheDocument(),
    );
  });

  it("undoes and redoes with the keys and the Edit menu, saying what", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
      milonga_undo: () => ({ view: saturday, action: "Move Track" }),
      milonga_redo: () => ({ view: saturday, action: "Move Track" }),
    });
    render(<App />);
    await screen.findByRole("button", { name: "Saturday" });
    await user.keyboard("{Meta>}z{/Meta}");
    expect(await screen.findByText("Undone: Move Track")).toBeInTheDocument();
    await user.keyboard("{Meta>}{Shift>}z{/Shift}{/Meta}");
    expect(await screen.findByText("Redone: Move Track")).toBeInTheDocument();
    await user.keyboard("{Control>}y{/Control}");
    await act(() => emit("edit-menu", "undo"));
    await act(() => emit("edit-menu", "redo"));
    await waitFor(() =>
      expect(
        calls.map((c) => c.cmd).filter((cmd) => cmd === "milonga_undo" || cmd === "milonga_redo"),
      ).toEqual(["milonga_undo", "milonga_redo", "milonga_redo", "milonga_undo", "milonga_redo"]),
    );

    // In a text field, its typing is undone instead.
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
    await user.click(screen.getByRole("button", { name: "Saturday" }));
    await user.keyboard("{Meta>}z{/Meta}");
    expect(execCommand).toHaveBeenCalledWith("undo");
    expect(calls.filter((c) => c.cmd === "milonga_undo")).toHaveLength(2);
  });

  it("leaves the milonga alone while Settings is open", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
    });
    render(<App />);
    await user.click(within(await screen.findByRole("region", { name: "Tanda 1" })).getByText("A"));
    const details = screen.getByRole("complementary", { name: "Details" });
    expect(within(details).getByRole("heading", { name: "A" })).toBeInTheDocument();

    await act(() => emit("open-settings"));
    // Clicking the dialog's text keeps the focus in it, but the keys must
    // leave the selection alone wherever the focus is.
    await user.click(screen.getByText(/Plays the milonga from there/));
    await user.keyboard("{Backspace}{Delete}");
    (document.activeElement as HTMLElement).blur();
    await user.keyboard("{Backspace}{Meta>}n{/Meta}{Meta>}o{/Meta}{Meta>}z{/Meta}");
    // Nor the File menu's Open… (⌘O on macOS goes through the menu), nor Undo.
    await act(() => emit("edit-menu", "undo"));
    await act(() => emit("file-menu", { kind: "open" }));
    await act(() => emit("file-menu", { kind: "open", path: "/m/Friday.milonga" }));
    const cmds = calls.map((c) => c.cmd);
    expect(cmds).not.toContain("milonga_open");
    expect(cmds).not.toContain("milonga_edit");
    expect(cmds).not.toContain("milonga_new");
    expect(cmds).not.toContain("milonga_undo");
    expect(cmds.filter((cmd) => cmd.startsWith("plugin:dialog"))).toEqual([]);

    // Escape closes Settings, and only that.
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(within(details).getByRole("heading", { name: "A" })).toBeInTheDocument();
  });

  it("shows the selected track's tags in Settings, and the milonga as read again", async () => {
    const user = userEvent.setup();
    useTagMappingStore.setState(initialTagMappingState);
    useCortinaFolderStore.setState({
      ...initialCortinaFolderState,
      folder: "/Cortinas",
      listing: { folder: "/Cortinas", missing: false, error: null, tracks: [] },
    });
    let reread = false;
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(undefined, undefined, [
        { field: { kind: "grouping" }, value: "Traditional" },
      ]),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () =>
        reread
          ? sameItems(saturday, { ...saturday, tandas: [makeTanda(["A, read again"])] })
          : saturday,
    });
    render(<App />);
    await user.click(within(await screen.findByRole("region", { name: "Tanda 1" })).getByText("A"));
    await act(() => emit("open-settings"));
    const tags = await screen.findByRole("table", { name: "Tags in “A”" });
    expect(within(tags).getByText("Traditional")).toBeInTheDocument();

    reread = true;
    await user.click(
      within(screen.getByRole("group", { name: "Singer" })).getByRole("button", {
        name: "Remove Grouping from Singer",
      }),
    );
    // Shown read again, with the selection still on the track.
    const details = screen.getByRole("complementary", { name: "Details", hidden: true });
    await waitFor(() =>
      expect(
        within(details).getByRole("heading", { name: "A, read again", hidden: true }),
      ).toBeInTheDocument(),
    );
    expect(calls.filter((c) => c.cmd === "cortina_folder").map((c) => c.args)).toEqual([
      { folder: "/Cortinas" },
    ]);
  });

  it("lets the window close freely when nothing is unsaved", async () => {
    fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Saturday" });
    await waitFor(() => expect(closeGuard.shouldClose).not.toBeNull());
    expect(await closeGuard.shouldClose!()).toBe(true);
  });

  it("asks before closing with unsaved changes", async () => {
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      ...libraryHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => ({ ...saturday, dirty: true }),
      "plugin:dialog|message": () => "Cancel",
    });
    render(<App />);
    await screen.findByRole("heading", { name: /Saturday/ });
    await waitFor(() => expect(closeGuard.shouldClose).not.toBeNull());

    expect(await closeGuard.shouldClose!()).toBe(false);
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true);
  });
});
