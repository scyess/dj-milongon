import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryRepaired } from "../ipc/bindings/LibraryRepaired";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { libraryHandlers, makeLibraryTrack } from "../test/library";
import { createFakeDrop, fakeBackend } from "../test/milonga";
import { settingsHandlers } from "../test/settings";
import { useRepairStore } from "../shared/repair";
import { LibraryPanel } from "./LibraryPanel";
import { initialLibraryState, useLibraryStore, whenMilongaChanges } from "./libraryStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const RECUERDO = makeLibraryTrack({ title: "Recuerdo" });
const YUMBA = makeLibraryTrack({ title: "La yumba", missing: true });
const FOUND = makeLibraryTrack({ title: "La yumba", path: "/Volumes/Tango/La yumba.mp3" });

function repaired(change: Partial<LibraryRepaired> = {}): LibraryRepaired {
  return {
    missing: 1,
    found: 1,
    notFound: [],
    unclear: [],
    inMilonga: 0,
    milongaChanged: false,
    ...change,
  };
}

/** The library panel, listing `tracks`, Rust answering as `handlers` say. */
function setup(
  handlers: Parameters<typeof fakeBackend>[0],
  tracks: LibraryTrack[] = [RECUERDO, YUMBA],
) {
  const user = userEvent.setup();
  const calls = fakeBackend({
    ...settingsHandlers(),
    ...libraryHandlers(tracks),
    repair_folder: () => "/Volumes/Tango",
    "plugin:dialog|open": () => "/Volumes/Tango",
    ...handlers,
  });
  render(<LibraryPanel id="library" />);
  return { user, calls };
}

const repairAll = () => screen.getByRole("button", { name: "Repair library" });
const notice = () => document.querySelector(".library-notice")!;

describe("Repair in the library", () => {
  beforeEach(() => {
    useLibraryStore.setState(initialLibraryState);
    usePreferencesStore.setState(initialPreferencesState);
    whenMilongaChanges(() => {});
    useRepairStore.setState({ repairing: null });
  });

  it("looks for every missing track, each found in its place", async () => {
    let tracks = [RECUERDO, YUMBA];
    const { user, calls } = setup({
      library_view: () => ({ tracks }),
      library_repair: () => {
        tracks = [RECUERDO, FOUND];
        return repaired();
      },
    });
    await screen.findByText("Recuerdo");
    expect(repairAll()).toBeEnabled();
    expect(repairAll()).toHaveAttribute("title", "Try to find missing files");
    await user.click(repairAll());

    await waitFor(() => expect(notice()).toHaveTextContent("Repaired 1 of 1 missing file."));
    const dialog = calls.find((c) => c.cmd === "plugin:dialog|open");
    expect(dialog?.args.options).toMatchObject({ directory: true, defaultPath: "/Volumes/Tango" });
    expect(calls.find((c) => c.cmd === "library_repair")?.args).toEqual({
      folder: "/Volumes/Tango",
      only: null,
    });
    // In the missing one's place: nothing missing now, so off, the
    // keyboard on the list.
    await waitFor(() => expect(repairAll()).toBeDisabled());
    await waitFor(() => expect(screen.getByRole("grid", { name: "Tracks" })).toHaveFocus());
    const rows = within(screen.getByRole("grid", { name: "Tracks" })).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(screen.queryByText("missing")).not.toBeInTheDocument();
  });

  it("is off while no track is missing", async () => {
    setup({}, [RECUERDO]);
    await screen.findByText("Recuerdo");
    expect(repairAll()).toBeDisabled();
    expect(repairAll()).toHaveAttribute("title", "No files are missing");
    expect(screen.queryByRole("button", { name: /^Repair Recuerdo/ })).not.toBeInTheDocument();
  });

  it("repairs only its own row, without selecting it, and the milonga follows", async () => {
    const milonga = vi.fn();
    whenMilongaChanges(milonga);
    let answer: (result: LibraryRepaired) => void = () => {};
    const { user, calls } = setup({
      library_repair: () => new Promise((resolve) => (answer = resolve)),
    });
    const row = await screen.findByRole("button", { name: "Repair La yumba" });
    expect(row).toHaveAttribute("title", "Try to find this file");
    await user.click(row);
    // Searching: its spinner, every Repair button off.
    await waitFor(() => expect(row).toHaveAttribute("aria-busy", "true"));
    expect(row.querySelector(".working")).not.toBeNull();
    expect(repairAll()).toBeDisabled();
    expect(calls.find((c) => c.cmd === "library_repair")?.args).toEqual({
      folder: "/Volumes/Tango",
      only: YUMBA.path,
    });
    await act(async () => answer(repaired({ inMilonga: 1, milongaChanged: true })));

    await waitFor(() =>
      expect(notice()).toHaveTextContent(
        "Repaired 1 of 1 missing file. 1 was repaired in the milonga too.",
      ),
    );
    expect(milonga).toHaveBeenCalledOnce();
    expect(screen.getByText("La yumba").closest("tr")).toHaveAttribute("aria-selected", "false");
    expect(repairAll()).toBeEnabled();
  });

  it("does nothing if no folder is chosen, and says why when it can't look", async () => {
    let folder: string | null = null;
    const { user, calls } = setup({
      "plugin:dialog|open": () => folder,
      library_repair: () => Promise.reject("that folder isn't there any more"),
    });
    await screen.findByText("Recuerdo");
    await user.click(repairAll());
    await waitFor(() => expect(repairAll()).toBeEnabled());
    expect(calls.some((c) => c.cmd === "library_repair")).toBe(false);

    folder = "/Volumes/Gone";
    await user.click(repairAll());
    expect(await screen.findByRole("alert")).toHaveTextContent("that folder isn't there any more");
    expect(repairAll()).toBeEnabled();
  });
});
