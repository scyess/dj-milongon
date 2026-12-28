import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TandaView } from "../ipc/bindings/TandaView";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { createFakeDrop, fakeBackend, makeTanda, makeView } from "../test/milonga";
import { initialCortinaFolderState, useCortinaFolderStore } from "./cortinaFolderStore";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

// The system's menus need a real window: the test stands in for them.
type Shown = { on: Record<string, boolean>; actions: Record<string, () => void> };
const menus = vi.hoisted(() => ({ shown: [] as Shown[] }));
vi.mock("../ipc/contextMenu", () => ({
  showTandaMenu: async (on: Record<string, boolean>, actions: Record<string, () => void>) => {
    menus.shown.push({ on, actions });
  },
  showMilongaTrackMenu: async () => {},
}));

/** One tanda, as `change` makes it (saved to the library, a name...). */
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

/** The tanda's right-click menu, from its header: what it offers, and its actions. */
async function tandaMenu(label: string): Promise<Shown> {
  const before = menus.shown.length;
  fireEvent.contextMenu(screen.getByRole("region", { name: label }).querySelector("header")!);
  await waitFor(() => expect(menus.shown).toHaveLength(before + 1));
  return menus.shown[before];
}

describe("saving a tanda to the library", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
    menus.shown = [];
  });

  it("confirms its name, orchestra and genre in a dialog first, then saves it", async () => {
    const view = milonga();
    const tanda = view.tandas[0];
    const saved = {
      ...view,
      tandas: [
        {
          ...tanda,
          name: "Pugliese 1944",
          label: "Pugliese 1944",
          libraryLink: { name: "Pugliese 1944", changed: false },
        },
      ],
    };
    const { user, calls } = await setup(view, {
      tanda_to_library: () => ({ kind: "done", view: saved }),
    });
    const menu = await tandaMenu(tanda.label);
    // Not saved yet: nothing to update.
    expect(menu.on).toEqual({ addNew: true, update: false });
    act(() => menu.actions.addNew());
    const dialog = within(screen.getByRole("dialog", { name: "Add New to Library" }));
    // Never named: its orchestra and years suggested.
    expect(dialog.getByLabelText("Name")).toHaveValue("Osvaldo Pugliese 1944");
    expect(dialog.getByLabelText("Orchestra")).toHaveValue("Osvaldo Pugliese");
    expect(dialog.getByLabelText("Genre")).toHaveValue("Tango");
    await user.clear(dialog.getByLabelText("Name"));
    expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
    await user.type(dialog.getByLabelText("Name"), "  Pugliese 1944 ");
    await user.clear(dialog.getByLabelText("Genre"));
    await user.type(dialog.getByLabelText("Genre"), "Milonga");
    await user.click(dialog.getByRole("button", { name: "Save" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await screen.findByText("Saved “Pugliese 1944” to the library.")).toBeInTheDocument();
    // The orchestra as the tracks have it is no override; the genre typed is.
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args).toEqual({
      tanda: tanda.id,
      name: "Pugliese 1944",
      orchestra: null,
      genre: "Milonga",
      replace: false,
      // New: for a tanda not linked yet, Rust makes one either way.
      asNew: true,
    });
    // Saved and unchanged: still nothing to update.
    expect((await tandaMenu("Pugliese 1944")).on).toEqual({ addNew: true, update: false });
  });

  it("asks before replacing another saved tanda of the same name", async () => {
    const view = milonga({ name: "Pugliese 1944" });
    let answer = "Cancel";
    const { user, calls } = await setup(view, {
      tanda_to_library: (args) =>
        args.replace ? { kind: "done", view } : { kind: "ask", name: "Pugliese 1944" },
      "plugin:dialog|message": () => answer,
    });
    const menu = await tandaMenu(view.tandas[0].label);
    act(() => menu.actions.addNew());
    const dialog = within(screen.getByRole("dialog", { name: "Add New to Library" }));
    await user.clear(dialog.getByLabelText("Genre"));
    await user.type(dialog.getByLabelText("Genre"), "Vals");
    await user.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args.message).toBe(
      "Replace Pugliese 1944?",
    );
    expect(calls.filter((c) => c.cmd === "tanda_to_library")).toHaveLength(1);
    // No: the dialog stays, with what was typed.
    await waitFor(() => expect(dialog.getByRole("button", { name: "Save" })).toBeEnabled());
    expect(dialog.getByLabelText("Genre")).toHaveValue("Vals");

    answer = "Replace";
    await user.click(dialog.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved “Pugliese 1944” to the library.");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const sent = calls.filter((c) => c.cmd === "tanda_to_library").map((c) => c.args.replace);
    expect(sent).toEqual([false, false, true]);
  });

  it("writes a changed tanda back with Update in Library, asking first", async () => {
    const changed = milonga({
      name: "Pugliese 1944",
      overrides: { genre: "Vals" },
      libraryLink: { name: "Pugliese 44", changed: true },
    });
    let answer = "Cancel";
    const { calls } = await setup(changed, {
      tanda_to_library: () => ({ kind: "done", view: changed }),
      "plugin:dialog|message": () => answer,
    });
    const menu = await tandaMenu("Pugliese 1944");
    expect(menu.on).toEqual({ addNew: true, update: true });
    await act(async () => menu.actions.update());
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args.message).toBe(
      // By the saved tanda's name: what's replaced.
      "Replace Pugliese 44 in the library with this tanda?",
    );
    expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(false);

    answer = "Replace";
    await act(async () => menu.actions.update());
    await waitFor(() => expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(true));
    // No dialog: as it is.
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args).toMatchObject({
      name: "Pugliese 1944",
      orchestra: null,
      genre: "Vals",
      replace: false,
    });
  });

  it("writes back an unnamed tanda under its saved copy's name", async () => {
    const changed = milonga({ libraryLink: { name: "Pugliese 44", changed: true } });
    const { calls } = await setup(changed, {
      tanda_to_library: () => ({ kind: "done", view: changed }),
      "plugin:dialog|message": () => "Replace",
    });
    const menu = await tandaMenu(changed.tandas[0].label);
    await act(async () => menu.actions.update());
    await waitFor(() => expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(true));
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args.name).toBe("Pugliese 44");
  });

  it("marks a saved tanda's header 📚, with ● once changed since", async () => {
    const view = makeView({
      tandas: [
        { ...makeTanda(["Recuerdo"]), libraryLink: { name: "Pugliese 44", changed: false } },
        { ...makeTanda(["La yumba"]), libraryLink: { name: "Pugliese 46", changed: true } },
        makeTanda(["Gallo ciego"]),
      ],
    });
    await setup(view);
    const header = (label: string) =>
      within(screen.getByRole("region", { name: label }).querySelector("header")!);
    const saved = header(view.tandas[0].label).getByRole("img", { name: /library/ });
    expect(saved).toHaveAccessibleName("Saved in the library as “Pugliese 44”");
    expect(saved).toHaveTextContent(/^📚$/);
    const changed = header(view.tandas[1].label).getByRole("img", { name: /library/ });
    expect(changed).toHaveAccessibleName("Saved in the library as “Pugliese 46”, changed since");
    expect(changed).toHaveTextContent("📚●");
    expect(changed.title).toMatch(/right-click this header and choose Update in Library/);
    expect(header(view.tandas[2].label).queryByRole("img", { name: /library/ })).toBeNull();
  });

  it("can't save an empty tanda", async () => {
    const view = makeView({ tandas: [makeTanda([])] });
    await setup(view);
    expect((await tandaMenu(view.tandas[0].label)).on).toEqual({ addNew: false, update: false });
  });

  it("leaves the dialog's clicks and right-clicks to it, not the tanda", async () => {
    const view = milonga();
    const { user } = await setup(view);
    const menu = await tandaMenu(view.tandas[0].label);
    act(() => useMilongaStore.setState({ selection: null }));
    act(() => menu.actions.addNew());
    const dialog = within(screen.getByRole("dialog", { name: "Add New to Library" }));
    // A field's own menu, not the tanda's.
    fireEvent.contextMenu(dialog.getByLabelText("Name"));
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(menus.shown).toHaveLength(1);
    expect(useMilongaStore.getState().selection).toBeNull();
  });
});
