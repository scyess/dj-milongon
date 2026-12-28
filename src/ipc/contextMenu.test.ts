import { describe, expect, it, vi } from "vitest";
import { fakeBackend } from "../test/milonga";
import { showTrackMenu } from "./contextMenu";

type Item = { text: string; enabled?: boolean; handler?: { onmessage?: () => void } };

const actions = () => ({ onMetadata: vi.fn(), onCopyPath: vi.fn(), onFindBpm: vi.fn() });

describe("a library track's right-click menu", () => {
  it("is made once for each set of items on, and acts for the track it was last shown for", async () => {
    let rid = 0;
    const calls = fakeBackend({
      "plugin:menu|new": () => [++rid, `menu-${rid}`],
      "plugin:menu|popup": () => null,
    });
    const [first, second, third] = [actions(), actions(), actions()];
    await showTrackMenu({ metadata: true, findBpm: true }, first);
    await showTrackMenu({ metadata: false, findBpm: false }, second, { x: 40, y: 120 });
    await showTrackMenu({ metadata: true, findBpm: true }, third);

    const made = calls.filter((c) => c.cmd === "plugin:menu|new");
    expect(made).toHaveLength(2);
    const items = made.map((c) => (c.args.options as { items: Item[] }).items);
    expect(items.map((menu) => menu.map((item) => [item.text, item.enabled ?? true]))).toEqual([
      [
        ["Track Metadata", true],
        ["Copy File Path", true],
        ["Find BpM", true],
      ],
      [
        ["Track Metadata", false],
        ["Copy File Path", true],
        ["Find BpM", false],
      ],
    ]);
    const shown = calls.filter((c) => c.cmd === "plugin:menu|popup").map((c) => c.args);
    expect(shown.map((args) => args.rid)).toEqual([1, 2, 1]);
    expect(shown[0].at).toBeNull();
    expect(shown[1].at).not.toBeNull();

    // Chosen: for the track (and selection) it was last shown for.
    for (const item of items[0]) item.handler?.onmessage?.();
    expect(third.onMetadata).toHaveBeenCalledOnce();
    expect(third.onCopyPath).toHaveBeenCalledOnce();
    expect(third.onFindBpm).toHaveBeenCalledOnce();
    expect(first.onMetadata).not.toHaveBeenCalled();
    expect(first.onFindBpm).not.toHaveBeenCalled();
  });
});
