import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Edit } from "../../ipc/bindings/Edit";
import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { OwnLook } from "../../ipc/bindings/OwnLook";
import { LOOK } from "../../test/display";
import {
  createFakeDrop,
  fakeBackend,
  makeTanda,
  makeTrackView,
  makeView,
} from "../../test/milonga";
import { initialCortinaFolderState, useCortinaFolderStore } from "../cortinaFolderStore";
import { MilongaPane } from "../MilongaPane";
import { initialMilongaState, useMilongaStore } from "../milongaStore";

vi.mock("../../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

/**
 * Two tandas and a cortina between them, with a backend that applies the
 * look edits as Rust does: its own look starts as a copy of the milonga's,
 * and is kept when the milonga's is used again.
 */
async function setup() {
  const user = userEvent.setup();
  let view: MilongaView = makeView({
    tandas: [makeTanda(["Recuerdo"]), makeTanda(["Bahía Blanca"])],
    cortinas: [makeTrackView({ title: "Fly me to the moon" })],
  });
  const choose = (own: OwnLook, useMilonga: boolean): OwnLook => ({
    useMilonga,
    look: own.look ?? (useMilonga ? null : view.display),
  });
  const calls = fakeBackend({
    milonga_view: () => view,
    milonga_edit: ({ edit }) => {
      const e = edit as Edit;
      const tandas = [...view.tandas];
      const cortinaLooks = [...view.cortinaLooks];
      if (e.kind === "setTandaUsesMilongaLook")
        tandas[e.index] = {
          ...tandas[e.index],
          display: choose(tandas[e.index].display, e.useMilonga),
        };
      if (e.kind === "setTandaLook")
        tandas[e.index] = {
          ...tandas[e.index],
          display: { ...tandas[e.index].display, look: e.look },
        };
      if (e.kind === "setCortinaUsesMilongaLook")
        cortinaLooks[e.slot] = choose(cortinaLooks[e.slot], e.useMilonga);
      view = { ...view, tandas, cortinaLooks };
      return view;
    },
  });
  render(<MilongaPane />);
  await screen.findByRole("region", { name: "Tanda 1" });
  const edits = () => calls.filter((c) => c.cmd === "milonga_edit").map((c) => c.args.edit);
  return { user, edits };
}

const details = () => within(screen.getByRole("complementary", { name: "Details" }));
const section = () => within(details().getByRole("region", { name: "Display" }));
const box = () => section().getByRole("checkbox", { name: "Use Milonga Display" });

describe("a tanda's or cortina's own display", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
  });

  it("uses the milonga's display until the box is unchecked", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    expect(box()).toBeChecked();
    expect(section().queryByLabelText("Font")).not.toBeInTheDocument();
  });

  it("starts from the milonga's look, saves changes, and keeps them while unused", async () => {
    const { user, edits } = await setup();
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    await user.click(box());
    expect(box()).not.toBeChecked();
    expect(section().getByLabelText("Font")).toHaveValue(LOOK.font);

    await user.selectOptions(section().getByLabelText("Font"), "Cinzel");
    expect(edits()).toEqual([
      { kind: "setTandaUsesMilongaLook", index: 1, useMilonga: false },
      { kind: "setTandaLook", index: 1, look: { ...LOOK, font: "Cinzel" } },
    ]);

    // Checked again, then unchecked: its own look is still there.
    await user.click(box());
    expect(section().queryByLabelText("Font")).not.toBeInTheDocument();
    await user.click(box());
    expect(section().getByLabelText("Font")).toHaveValue("Cinzel");
  });

  it("gives a cortina slot its own display too", async () => {
    const { user, edits } = await setup();
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.click(box());
    expect(edits()).toEqual([{ kind: "setCortinaUsesMilongaLook", slot: 0, useMilonga: false }]);
    expect(section().getByLabelText("Background Color")).toHaveValue(LOOK.backgroundColor);
  });
});
