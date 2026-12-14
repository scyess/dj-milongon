import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { initialCortinaFolderState, useCortinaFolderStore } from "./milonga/cortinaFolderStore";
import { initialMilongaState, useMilongaStore } from "./milonga/milongaStore";
import { initialTagMappingState, useTagMappingStore } from "./settings/tagMappingStore";
import { fakeBackend, makeTanda, makeView, sameItems } from "./test/milonga";
import { displayHandlers } from "./test/display";
import { playerHandlers } from "./test/player";
import { settingsHandlers } from "./test/settings";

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
    closeGuard.shouldClose = null;
  });

  it("shows the milonga, ready for tracks", async () => {
    fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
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

  it("leaves the milonga alone while Settings is open", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      ...settingsHandlers(),
      app_version: () => "0.0.0",
      recovery_offer: () => null,
      milonga_view: () => saturday,
    });
    render(<App />);
    await user.click(await screen.findByText("A"));
    const details = screen.getByRole("complementary", { name: "Details" });
    expect(within(details).getByRole("heading", { name: "A" })).toBeInTheDocument();

    await act(() => emit("open-settings"));
    // Clicking the dialog's text keeps the focus in it, but the keys must
    // leave the selection alone wherever the focus is.
    await user.click(screen.getByText(/Plays the milonga from that track/));
    await user.keyboard("{Backspace}{Delete}");
    (document.activeElement as HTMLElement).blur();
    await user.keyboard("{Backspace}{Meta>}n{/Meta}{Meta>}o{/Meta}");
    const cmds = calls.map((c) => c.cmd);
    expect(cmds).not.toContain("milonga_edit");
    expect(cmds).not.toContain("milonga_new");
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
    await user.click(await screen.findByText("A"));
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
