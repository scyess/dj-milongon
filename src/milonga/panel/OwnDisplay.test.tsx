import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Edit } from "../../ipc/bindings/Edit";
import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { OwnLook } from "../../ipc/bindings/OwnLook";
import type { PlayPos } from "../../ipc/bindings/PlayPos";
import { LOOK, displayHandlers } from "../../test/display";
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
    tandas: [makeTanda(["Recuerdo", "Pensalo bien"]), makeTanda(["Bahía Blanca"])],
    cortinas: [makeTrackView({ title: "Fly me to the moon" })],
  });
  const choose = (own: OwnLook, useMilonga: boolean): OwnLook => ({
    useMilonga,
    look: own.look ?? (useMilonga ? null : view.display),
  });
  const calls = fakeBackend({
    ...displayHandlers(),
    // As Rust's `display_view` would show the tanda or cortina.
    display_preview: ({ at }) => {
      const pos = at as PlayPos;
      return pos.kind === "track"
        ? {
            kind: "tanda",
            info: {
              orchestra: "Real Orchestra",
              singer: null,
              years: null,
              genre: null,
              style: null,
            },
            tracks: view.tandas[pos.tanda].tracks.map((t) => ({
              title: t.track.title,
              orchestra: null,
            })),
            current: pos.index,
            previous: null,
            next: null,
          }
        : {
            kind: "cortina",
            title: "Fly me to the moon",
            artist: null,
            previous: null,
            next: null,
          };
    },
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
  const previewed = () => calls.filter((c) => c.cmd === "display_preview").map((c) => c.args.at);
  return { user, edits, previewed };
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

  it("previews the tanda's own screen as it plays, with no example to switch to", async () => {
    const { user, previewed } = await setup();
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    await user.click(box());
    const preview = section().getByRole("img", { name: /^Display preview/ });
    await waitFor(() => expect(preview).toHaveTextContent("Real Orchestra"));
    // Its only track, playing.
    expect(previewed()).toContainEqual({ kind: "track", tanda: 1, index: 0 });
    expect(preview.querySelector(".current")).toHaveTextContent("Bahía Blanca");
    expect(section().queryByRole("group", { name: "Preview shows" })).not.toBeInTheDocument();
  });

  it("previews a longer tanda at its second track, and each tanda its own", async () => {
    const { user, previewed } = await setup();
    await user.click(screen.getByRole("heading", { name: "Tanda 1" }));
    await user.click(box());
    const preview = () => section().getByRole("img", { name: /^Display preview/ });
    await waitFor(() =>
      expect(preview().querySelector(".current")).toHaveTextContent("Pensalo bien"),
    );
    expect(previewed()).toContainEqual({ kind: "track", tanda: 0, index: 1 });
    expect(preview().querySelector("li:not(.current)")).toHaveTextContent("Recuerdo");

    // Another tanda: never the last one's tracks meanwhile.
    await user.click(screen.getByRole("heading", { name: "Tanda 2" }));
    await user.click(box());
    expect(preview()).not.toHaveTextContent("Recuerdo");
    await waitFor(() => expect(preview()).toHaveTextContent("Bahía Blanca"));
  });

  it("previews a cortina slot's own screen", async () => {
    const { user, previewed } = await setup();
    await user.click(screen.getByRole("group", { name: "Cortina 1" }));
    await user.click(box());
    const preview = section().getByRole("img", { name: /^Display preview/ });
    await waitFor(() => expect(preview).toHaveTextContent("Fly me to the moon"));
    expect(previewed()).toContainEqual({ kind: "cortina", slot: 0 });
    expect(section().queryByRole("group", { name: "Preview shows" })).not.toBeInTheDocument();
  });
});
