import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { initialPreferencesState, usePreferencesStore } from "../settings/preferencesStore";
import { createFakeDrop, fakeBackend, makeTanda, makeView } from "../test/milonga";
import { initialCortinaFolderState, useCortinaFolderStore } from "./cortinaFolderStore";
import { MilongaPane } from "./MilongaPane";
import { initialMilongaState, useMilongaStore } from "./milongaStore";
import { selectedId } from "./tellSelection";

vi.mock("../ipc/fileDrop", () => ({
  onFileDrop: (...args: Parameters<ReturnType<typeof createFakeDrop>["onFileDrop"]>) =>
    createFakeDrop().onFileDrop(...args),
}));

const view = makeView({
  tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Gallo ciego"])],
});

describe("the milonga's selection, as Rust is told it (for the library's ➡)", () => {
  beforeEach(() => {
    useMilongaStore.setState(initialMilongaState);
    useCortinaFolderStore.setState(initialCortinaFolderState);
    usePreferencesStore.setState(initialPreferencesState);
  });

  it("is one item's id: a tanda's, a track's, a cortina slot's; none for several rows", () => {
    const [tanda, track] = [view.tandas[1].id, view.tandas[0].tracks[1].id];
    expect(selectedId(view, { kind: "tanda", index: 1 })).toBe(tanda);
    expect(selectedId(view, { kind: "track", at: { tanda: 0, index: 1 } })).toBe(track);
    expect(selectedId(view, { kind: "cortina", slot: 0 })).toBe(view.cortinaIds[0]);
    const rows = [
      { kind: "track", at: { tanda: 0, index: 0 } },
      { kind: "track", at: { tanda: 0, index: 1 } },
    ] as const;
    expect(selectedId(view, { kind: "rows", rows: [...rows] })).toBeNull();
    expect(selectedId(view, null)).toBeNull();
    expect(selectedId(null, { kind: "tanda", index: 0 })).toBeNull();
    expect(selectedId(view, { kind: "tanda", index: 9 })).toBeNull();
  });

  it("is told as it changes, only then", async () => {
    const user = userEvent.setup();
    const calls = fakeBackend({ milonga_view: () => view, milonga_select: () => null });
    render(<MilongaPane belowDetails={null} />);
    const told = () => calls.filter((c) => c.cmd === "milonga_select").map((c) => c.args.id);
    const heading = await screen.findByRole("heading", { name: "Tanda 2" });
    await user.click(heading);
    await waitFor(() => expect(told()).toContain(view.tandas[1].id));
    // The same again: nothing to tell.
    await user.click(heading);
    act(() => useMilongaStore.getState().select(null));
    await waitFor(() => expect(told()[told().length - 1]).toBeNull());
    expect(told().filter((id) => id === view.tandas[1].id)).toHaveLength(1);
  });
});
