import { describe, expect, it, vi } from "vitest";
import { fakeBackend } from "../test/milonga";
import { showTrackMenu } from "./contextMenu";

type Item = { text: string; enabled: boolean; handler?: { onmessage?: () => void } };

describe("a library track's right-click menu", () => {
  it("is made once (on and off) and shown for each track, off for a missing file", async () => {
    let rid = 0;
    const calls = fakeBackend({
      "plugin:menu|new": () => [++rid, `menu-${rid}`],
      "plugin:menu|popup": () => null,
    });
    const first = vi.fn();
    const second = vi.fn();
    await showTrackMenu(false, first);
    await showTrackMenu(true, second, { x: 40, y: 120 });

    const made = calls.filter((c) => c.cmd === "plugin:menu|new");
    expect(made).toHaveLength(2);
    const items = made.map((c) => (c.args.options as { items: Item[] }).items[0]);
    expect(items.map((item) => [item.text, item.enabled])).toEqual([
      ["Track Metadata", true],
      ["Track Metadata", false],
    ]);
    const shown = calls.filter((c) => c.cmd === "plugin:menu|popup").map((c) => c.args);
    expect(shown.map((args) => args.rid)).toEqual([1, 2]);
    expect(shown[0].at).toBeNull();
    expect(shown[1].at).not.toBeNull();

    // Chosen: it opens the dialog for the track it was last shown for.
    items[0].handler?.onmessage?.();
    expect(second).toHaveBeenCalledOnce();
    expect(first).not.toHaveBeenCalled();
  });
});
