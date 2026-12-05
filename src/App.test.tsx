import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { initialMilongaState, useMilongaStore } from "./milonga/milongaStore";
import { fakeBackend, makeTanda, makeView } from "./test/milonga";
import { displayHandlers } from "./test/display";
import { playerHandlers } from "./test/player";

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
      app_version: () => "0.0.0",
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
      app_version: () => "0.0.0",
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
      app_version: () => "1.2.3",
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
      app_version: () => "0.0.0",
      milonga_view: () => ({ ...saturday, dirty: true }),
      milonga_save: () => saturday,
    });
    render(<App />);
    await screen.findByRole("heading", { name: "Saturday, unsaved changes" });

    await user.keyboard("{Meta>}s{/Meta}");

    await waitFor(() => expect(calls.some((c) => c.cmd === "milonga_save")).toBe(true));
  });

  it("lets the window close freely when nothing is unsaved", async () => {
    fakeBackend({
      ...playerHandlers(),
      ...displayHandlers(),
      app_version: () => "0.0.0",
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
      app_version: () => "0.0.0",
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
