import { beforeEach, describe, expect, it, vi } from "vitest";
import { onFileDrop, toCssPixels } from "./fileDrop";

/** The fake native webview: its height, and the drag handler the code registers. */
const native = vi.hoisted(() => ({
  height: 0,
  scale: 2,
  failSize: false,
  handler: null as ((event: { payload: unknown }) => void) | null,
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    size: async () => {
      if (native.failSize) throw new Error("no webview");
      return { height: native.height };
    },
    onDragDropEvent: async (handler: (event: { payload: unknown }) => void) => {
      native.handler = handler;
      return () => {};
    },
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ scaleFactor: async () => native.scale }),
}));

describe("toCssPixels", () => {
  const mac = { windows: false, scale: 2 };

  it("uses macOS positions in points, minus the inset above the page, even on Retina", () => {
    expect(toCssPixels({ x: 300, y: 120 }, { ...mac, topInset: 30 })).toEqual({ x: 300, y: 90 });
  });

  it("needs no correction when the page fills the webview (full screen)", () => {
    expect(toCssPixels({ x: 300, y: 120 }, { ...mac, topInset: 0 })).toEqual({ x: 300, y: 120 });
  });

  it("scales Windows positions, which are physical pixels", () => {
    const windows = { windows: true, scale: 1.5, topInset: 0 };
    expect(toCssPixels({ x: 300, y: 120 }, windows)).toEqual({ x: 200, y: 80 });
  });
});

describe("onFileDrop", () => {
  const handlers = { onOver: vi.fn(), onLeave: vi.fn(), onDrop: vi.fn() };
  const send = (payload: unknown) => native.handler!({ payload });
  /** Lets the async size measurement finish. */
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

  beforeEach(() => {
    vi.clearAllMocks();
    native.handler = null;
    native.failSize = false;
    // The webview is 30 points taller than the page: the title bar it covers.
    native.height = (window.innerHeight + 30) * native.scale;
  });

  it("passes each drag event on, in page coordinates", async () => {
    await onFileDrop(handlers);
    await settle();

    send({ type: "enter", position: { x: 10, y: 130 }, paths: ["/a.mp3"] });
    await settle();
    send({ type: "over", position: { x: 20, y: 140 } });
    send({ type: "drop", position: { x: 20, y: 140 }, paths: ["/a.mp3", "/b.mp3"] });
    send({ type: "leave" });

    expect(handlers.onOver).toHaveBeenNthCalledWith(1, { x: 10, y: 100 });
    expect(handlers.onOver).toHaveBeenNthCalledWith(2, { x: 20, y: 110 });
    expect(handlers.onDrop).toHaveBeenCalledWith(["/a.mp3", "/b.mp3"], { x: 20, y: 110 });
    expect(handlers.onLeave).toHaveBeenCalledTimes(1);
  });

  it("re-measures on each drag, so resizing or full screen is followed", async () => {
    await onFileDrop(handlers);
    await settle();
    native.height = window.innerHeight * native.scale; // full screen: no inset

    send({ type: "enter", position: { x: 0, y: 130 }, paths: [] });
    await settle();
    send({ type: "over", position: { x: 0, y: 130 } });
    expect(handlers.onOver).toHaveBeenLastCalledWith({ x: 0, y: 130 });
  });

  it("keeps the last measurement if measuring fails", async () => {
    native.failSize = true;
    await onFileDrop(handlers);
    await settle();
    send({ type: "drop", position: { x: 5, y: 50 }, paths: ["/a.mp3"] });
    expect(handlers.onDrop).toHaveBeenCalledWith(["/a.mp3"], { x: 5, y: 50 });
  });
});
