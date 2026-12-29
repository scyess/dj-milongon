import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { addsInBackground, libraryHandlers, makeLibraryTrack } from "../test/library";
import { fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { initialLibraryState, useLibraryStore } from "./libraryStore";
import { LibraryPanel } from "./LibraryPanel";

// On a Mac.
vi.mock("../shared/platform", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../shared/platform")>()),
  MAC: true,
}));
vi.mock("../ipc/fileDrop", () => ({ onFileDrop: async () => () => {} }));

describe("adding music on a Mac", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("chooses folders and tracks together with Add Music, asking first about subfolders", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers([makeLibraryTrack({ title: "Recuerdo" })]),
      library_choose_music: () => ["/Music/Pugliese", "/Music/Canaro/Poema.mp3"],
      library_nested_folders: () => ["/Music/Pugliese"],
      "plugin:dialog|message": () => "With Subfolders",
      library_add: addsInBackground({ added: 20 }),
    });
    render(<LibraryPanel id="library" />);
    const add = await screen.findByRole("button", { name: "Add Music" });
    expect(add).toHaveAttribute(
      "title",
      "Choose entire folders, folders with subfolders, or individual tracks to add to the library",
    );
    expect(screen.queryByRole("button", { name: "Add Folder" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Add Tracks" })).not.toBeInTheDocument();
    await user.click(add);
    await waitFor(() =>
      expect(calls.find((c) => c.cmd === "library_add")?.args).toEqual({
        paths: ["/Music/Pugliese", "/Music/Canaro/Poema.mp3"],
        subfolders: true,
      }),
    );
    expect(calls.find((c) => c.cmd === "library_nested_folders")?.args).toEqual({
      paths: ["/Music/Pugliese", "/Music/Canaro/Poema.mp3"],
    });
    expect(await screen.findByText("Added 20 tracks to the library.")).toBeInTheDocument();
  });

  it("adds nothing if the Open panel is cancelled", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({
      ...settingsHandlers(),
      ...libraryHandlers([makeLibraryTrack({ title: "Recuerdo" })]),
    });
    render(<LibraryPanel id="library" />);
    await user.click(await screen.findByRole("button", { name: "Add Music" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "library_choose_music")).toBe(true));
    expect(calls.some((c) => c.cmd === "library_add")).toBe(false);
  });
});
