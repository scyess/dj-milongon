import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TandaView } from "../../ipc/bindings/TandaView";
import { initialPreferencesState, usePreferencesStore } from "../../settings/preferencesStore";
import { createFakeDrop, fakeBackend, makeTanda, makeView } from "../../test/milonga";
import { initialCortinaFolderState, useCortinaFolderStore } from "../cortinaFolderStore";
import { MilongaPane } from "../MilongaPane";
import { initialMilongaState, useMilongaStore } from "../milongaStore";

vi.mock("../../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/** One tanda, as `change` makes it (saved to the library, a name...). */
function milonga(change: Partial<TandaView> = {}): MilongaView {
  return makeView({ tandas: [{ ...makeTanda(["Recuerdo", "La yumba"]), ...change }] });
}

async function setup(view: MilongaView, handlers: Parameters<typeof fakeBackend>[0] = {}) {
  const user = userEvent.setup();
  const calls = fakeBackend({ milonga_view: () => view, ...handlers });
  render(<MilongaPane belowDetails={null} />);
  const heading = await screen.findByRole("heading", { name: view.tandas[0].label });
  // Its tab opened.
  await user.click(heading);
  return { user, calls };
}

const details = () => within(screen.getByRole("complementary", { name: "Details" }));
/** 💾→📚, named by what it does now. */
const SAVE = /^(Save to Library|Write changes back to library|Saved in the library)/;
const saveButton = () => details().getByRole("button", { name: SAVE });

describe("saving a tanda to the library", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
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
    expect(saveButton()).toHaveAttribute("title", "Save to Library");
    await user.click(saveButton());
    const dialog = within(screen.getByRole("dialog", { name: "Save to Library" }));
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
    });
    // Saved and unchanged: off.
    expect(saveButton()).toBeDisabled();
    expect(saveButton()).toHaveAttribute("title", "Saved in the library, unchanged");
  });

  it("asks before replacing another saved tanda of the same name", async () => {
    const view = milonga({ name: "Pugliese 1944" });
    let answer = "Cancel";
    const { user, calls } = await setup(view, {
      tanda_to_library: (args) =>
        args.replace ? { kind: "done", view } : { kind: "ask", name: "Pugliese 1944" },
      "plugin:dialog|message": () => answer,
    });
    await user.click(saveButton());
    const dialog = within(screen.getByRole("dialog", { name: "Save to Library" }));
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

  it("writes a changed tanda back, asking first, marked ● on its card", async () => {
    const changed = milonga({
      name: "Pugliese 1944",
      overrides: { genre: "Vals" },
      libraryLink: { name: "Pugliese 44", changed: true },
    });
    let answer = "Cancel";
    const { user, calls } = await setup(changed, {
      tanda_to_library: () => ({ kind: "done", view: changed }),
      "plugin:dialog|message": () => answer,
    });
    // On its card too, marked ● there.
    const card = within(screen.getByRole("region", { name: "Pugliese 1944" }));
    expect(card.getByRole("button", { name: SAVE })).toHaveClass("changed");
    expect(card.getByRole("button", { name: SAVE })).toHaveTextContent("●");
    expect(saveButton()).toHaveAttribute("title", "Write changes back to library");
    expect(saveButton()).toHaveClass("changed");
    await user.click(saveButton());
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    expect(calls.find((c) => c.cmd === "plugin:dialog|message")?.args.message).toBe(
      // By the saved tanda's name: what's replaced.
      "Replace Pugliese 44 in the library with this tanda?",
    );
    expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(false);

    answer = "Replace";
    await user.click(saveButton());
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
    const { user, calls } = await setup(changed, {
      tanda_to_library: () => ({ kind: "done", view: changed }),
      "plugin:dialog|message": () => "Replace",
    });
    await user.click(saveButton());
    await waitFor(() => expect(calls.some((c) => c.cmd === "tanda_to_library")).toBe(true));
    expect(calls.find((c) => c.cmd === "tanda_to_library")?.args.name).toBe("Pugliese 44");
  });

  it("can't save an empty tanda", async () => {
    await setup(makeView({ tandas: [makeTanda([])] }));
    expect(saveButton()).toBeDisabled();
    expect(saveButton()).toHaveAccessibleName("Save to Library (an empty tanda can't be saved)");
  });

  it("saves from the tanda's card too, without selecting the tanda", async () => {
    const view = milonga();
    const user = userEvent.setup();
    fakeBackend({ milonga_view: () => view });
    render(<MilongaPane belowDetails={null} />);
    const card = within(await screen.findByRole("region", { name: view.tandas[0].label }));
    await user.click(card.getByRole("button", { name: SAVE }));
    const dialog = screen.getByRole("dialog", { name: "Save to Library" });
    expect(within(dialog).getByLabelText("Name")).toHaveValue("Osvaldo Pugliese 1944");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(useMilongaStore.getState().selection).toBeNull();
  });
});
