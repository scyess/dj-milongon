import { beforeEach, describe, expect, it } from "vitest";
import { LOOK } from "../test/display";
import { fakeBackend, makeView } from "../test/milonga";
import { initialMilongaState, useMilongaStore } from "./milongaStore";

describe("the milonga store", () => {
  beforeEach(() => useMilongaStore.setState(initialMilongaState));

  it("drops an edit made in a milonga that has since been replaced", async () => {
    const calls = fakeBackend({
      milonga_view: () => makeView(),
      milonga_open: () => makeView({ name: "Saturday", path: "/m/Saturday.milonga" }),
      milonga_edit: () => makeView({ name: "Saturday", dirty: true }),
    });
    const store = useMilongaStore.getState();
    await store.load();
    const first = useMilongaStore.getState().generation;

    const look = { ...LOOK, font: "Cinzel" };
    await Promise.all([
      store.open("/m/Saturday.milonga"),
      store.edit({ kind: "setDisplayLook", look }, first),
    ]);
    expect(useMilongaStore.getState().generation).toBe(first + 1);
    expect(calls.filter((c) => c.cmd === "milonga_edit")).toEqual([]);

    await store.edit({ kind: "setDisplayLook", look }, first + 1);
    expect(calls.filter((c) => c.cmd === "milonga_edit")).toHaveLength(1);
  });

  it("applies an edit made before Open to the milonga it was made in", async () => {
    const order: string[] = [];
    fakeBackend({
      milonga_view: () => makeView(),
      milonga_edit: () => {
        order.push("edit");
        return makeView({ dirty: false });
      },
      milonga_new: () => {
        order.push("new");
        return makeView();
      },
    });
    const store = useMilongaStore.getState();
    await store.load();
    const first = useMilongaStore.getState().generation;
    useMilongaStore.setState({ selection: { kind: "tanda", index: 0 }, notice: "Added 1 track" });

    await Promise.all([
      store.edit({ kind: "setDisplayLook", look: LOOK }, first),
      store.newMilonga(),
    ]);
    expect(order).toEqual(["edit", "new"]);
    const after = useMilongaStore.getState();
    expect(after.generation).toBe(first + 1);
    expect(after.selection).toBeNull();
    expect(after.notice).toBeNull();
  });
});
