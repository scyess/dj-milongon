import { beforeEach, describe, expect, it } from "vitest";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import { fakeBackend } from "../test/milonga";
import { DEFAULT_TAG_MAPPING } from "../test/settings";
import { initialTagMappingState, useTagMappingStore } from "./tagMappingStore";

const withSinger = (...names: string[]): TagMapping => ({
  ...DEFAULT_TAG_MAPPING,
  singer: names.map((name) => ({ kind: "custom", name })),
});

describe("the tag mapping store", () => {
  beforeEach(() => useTagMappingStore.setState(initialTagMappingState));

  it("sends only the last of changes waiting their turn, and rereads once", async () => {
    const answers: (() => void)[] = [];
    const calls = fakeBackend({
      tag_mapping_set: (args) =>
        new Promise((resolve) => answers.push(() => resolve(args.mapping))),
    });
    const store = useTagMappingStore.getState();
    let rereads = 0;
    const reread = () => rereads++;
    const first = store.change(withSinger("A"), reread);
    await new Promise((resolve) => setTimeout(resolve));
    // A is on its way; B and C wait behind it, and only C will go.
    void store.change(withSinger("B"), reread);
    const last = store.change(withSinger("C"), reread);
    answers[0]();
    await first;
    await new Promise((resolve) => setTimeout(resolve));
    answers[1]();
    await last;
    const sent = calls
      .filter((c) => c.cmd === "tag_mapping_set")
      .map((c) => (c.args.mapping as TagMapping).singer);
    expect(sent).toEqual([withSinger("A").singer, withSinger("C").singer]);
    expect(useTagMappingStore.getState().mapping).toEqual(withSinger("C"));
    expect(rereads).toBe(1);
  });

  it("doesn't let a reload undo a change still on its way", async () => {
    let answer: () => void = () => {};
    fakeBackend({
      tag_mapping: () => DEFAULT_TAG_MAPPING,
      tag_mapping_set: (args) => new Promise((resolve) => (answer = () => resolve(args.mapping))),
    });
    const store = useTagMappingStore.getState();
    const change = store.change(withSinger("A"));
    await store.load();
    expect(useTagMappingStore.getState().mapping).toEqual(withSinger("A"));
    answer();
    await change;
    await store.load();
    expect(useTagMappingStore.getState().mapping).toEqual(DEFAULT_TAG_MAPPING);
  });

  it("goes on with later changes when the reread fails", async () => {
    const calls = fakeBackend({ tag_mapping_set: (args) => args.mapping });
    const store = useTagMappingStore.getState();
    await store.change(withSinger("A"), () => {
      throw new Error("the milonga is gone");
    });
    await store.change(withSinger("B"));
    expect(calls.filter((c) => c.cmd === "tag_mapping_set")).toHaveLength(2);
    expect(useTagMappingStore.getState().mapping).toEqual(withSinger("B"));
  });
});
