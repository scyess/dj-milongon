import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TandaView } from "../ipc/bindings/TandaView";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { whenShownHere } from "../shared/showInLibrary";
import { createFakeDrop, fakeBackend, makeTanda, makeView } from "../test/milonga";
import { initialCortinaFolderState, useCortinaFolderStore } from "./cortinaFolderStore";
import { dropIntoLibrary } from "./libraryDrop";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

// The system's menus need a real window: the test stands in for them.
type Shown = {
  menu: string;
  on: Record<string, boolean>;
  actions: Record<string, () => void>;
  at?: { x: number; y: number };
};
const menus = vi.hoisted(() => ({ shown: [] as Shown[] }));
vi.mock("../ipc/contextMenu", () => {
  const menu =
    (name: string) =>
    async (
      on: Record<string, boolean>,
      actions: Record<string, () => void>,
      at?: { x: number; y: number },
    ) => {
      menus.shown.push({ menu: name, on, actions, at });
    };
  return { showTandaMenu: menu("tanda"), showMilongaTrackMenu: menu("track") };
});

/** One tanda, as `change` makes it (saved to the library...). */
function milonga(change: Partial<TandaView> = {}): MilongaView {
  return makeView({ tandas: [{ ...makeTanda(["Recuerdo", "La yumba"]), ...change }] });
}

async function setup(view: MilongaView, handlers: Parameters<typeof fakeBackend>[0] = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({ milonga_view: () => view, ...handlers });
  render(<MilongaPane belowDetails={null} />);
  await screen.findByRole("heading", { name: view.tandas[0].label });
  return { user, calls };
}

const header = (label: string) =>
  screen.getByRole("region", { name: label }).querySelector("header")!;
const row = (title: string) => screen.getByText(title).closest("tr")!;

describe("the milonga's right-click menus", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
    menus.shown = [];
  });

  it("offers a tanda's Add New to Library from its header, the dialog saving a new one", async () => {
    const view = milonga({ libraryLink: { name: "Pugliese 44", changed: false } });
    const { user, calls } = await setup(view, {
      tanda_to_library: () => ({ kind: "done", view }),
    });
    fireEvent.contextMenu(header(view.tandas[0].label));
    await waitFor(() => expect(menus.shown).toHaveLength(1));
    // Linked, unchanged: nothing to update.
    expect(menus.shown[0]).toMatchObject({ menu: "tanda", on: { addNew: true, update: false } });
    // The tanda right-clicked is selected.
    expect(useMilongaStore.getState().selection).toEqual({ kind: "tanda", index: 0 });

    act(() => menus.shown[0].actions.addNew());
    const dialog = within(await screen.findByRole("dialog", { name: "Add New to Library" }));
    await user.clear(dialog.getByLabelText("Name"));
    await user.type(dialog.getByLabelText("Name"), "Pugliese 44 (II)");
    await user.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(true));
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args).toMatchObject({
      name: "Pugliese 44 (II)",
      asNew: true,
      replace: false,
    });
  });

  it("offers Update in Library for a changed linked tanda, asking first", async () => {
    const view = milonga({ libraryLink: { name: "Pugliese 44", changed: true } });
    const { calls } = await setup(view, {
      tanda_to_library: () => ({ kind: "done", view }),
      "plugin:dialog|message": () => "Replace",
    });
    fireEvent.contextMenu(header(view.tandas[0].label));
    await waitFor(() => expect(menus.shown).toHaveLength(1));
    expect(menus.shown[0].on).toEqual({ addNew: true, update: true });
    await act(async () => menus.shown[0].actions.update());
    await waitFor(() => expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(true));
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args.message).toBe(
      "Replace Pugliese 44 in the library with this tanda?",
    );
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args).toMatchObject({
      name: "Pugliese 44",
      asNew: false,
    });
  });

  it("offers Show in Library on a track the library has, shown beside the milonga", async () => {
    const shown = vi.fn();
    whenShownHere(shown);
    const view = milonga();
    const { calls } = await setup(view, {
      library_has: (args) => args.path === "/music/Recuerdo.mp3",
      library_reveal: () => "here",
    });
    fireEvent.contextMenu(row("Recuerdo"));
    await waitFor(() => expect(menus.shown).toHaveLength(1));
    expect(menus.shown[0]).toMatchObject({ menu: "track", on: { show: true } });
    await act(async () => menus.shown[0].actions.show());
    await waitFor(() => expect(shown).toHaveBeenCalledWith("/music/Recuerdo.mp3"));
    expect(calls.find((c) => c.cmd === "library_reveal")?.args).toEqual({
      path: "/music/Recuerdo.mp3",
    });

    // One the library hasn't: off. In the library's own window: told there.
    fireEvent.contextMenu(row("La yumba"));
    await waitFor(() => expect(menus.shown).toHaveLength(2));
    expect(menus.shown[1].on).toEqual({ show: false });
  });

  it("leaves the main window alone when the library's own window shows the track", async () => {
    const shown = vi.fn();
    whenShownHere(shown);
    await setup(milonga(), { library_has: () => true, library_reveal: () => "inItsWindow" });
    fireEvent.contextMenu(row("Recuerdo"));
    await waitFor(() => expect(menus.shown).toHaveLength(1));
    await act(async () => menus.shown[0].actions.show());
    expect(shown).not.toHaveBeenCalled();
  });
});

describe("a tanda dropped into the library", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("opens the dialog for one not saved yet", async () => {
    const view = milonga();
    await setup(view);
    await act(() => dropIntoLibrary(view.tandas[0]));
    expect(await screen.findByRole("dialog", { name: "Add New to Library" })).toBeInTheDocument();
  });

  it("asks for one saved already: Update Existing Tanda writes it over, Add New opens the dialog", async () => {
    const view = milonga({ libraryLink: { name: "Pugliese 44", changed: true } });
    let answer = "Update Existing Tanda";
    const { calls } = await setup(view, {
      "plugin:dialog|message": () => answer,
      tanda_to_library: () => ({ kind: "done", view }),
    });
    await act(() => dropIntoLibrary(view.tandas[0]));
    expect(calls.filter((c) => c.cmd === "plugin:dialog|message")).toHaveLength(1);
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args).toMatchObject({
      name: "Pugliese 44",
      asNew: false,
    });

    answer = "Add New Tanda";
    await act(() => dropIntoLibrary(view.tandas[0]));
    expect(await screen.findByRole("dialog", { name: "Add New to Library" })).toBeInTheDocument();
  });

  it("does nothing for an empty tanda, or when cancelled", async () => {
    const view = milonga({ libraryLink: { name: "Pugliese 44", changed: true } });
    const { calls } = await setup(view, { "plugin:dialog|message": () => "Cancel" });
    await act(() => dropIntoLibrary({ ...view.tandas[0], tracks: [] }));
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
    await act(() => dropIntoLibrary(view.tandas[0]));
    expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(false);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
