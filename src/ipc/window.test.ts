import { describe, expect, it, vi } from "vitest";
import { onCloseRequested } from "./window";

type CloseEvent = { preventDefault: () => void };
const native = vi.hoisted(() => ({ handler: null as ((e: CloseEvent) => Promise<void>) | null }));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: async (handler: (e: CloseEvent) => Promise<void>) => {
      native.handler = handler;
      return () => {};
    },
  }),
}));

describe("onCloseRequested", () => {
  it("keeps the window open only when told not to close", async () => {
    let allow = false;
    await onCloseRequested(async () => allow);
    const event = { preventDefault: vi.fn() };

    await native.handler!(event);
    expect(event.preventDefault).toHaveBeenCalledTimes(1);

    allow = true;
    await native.handler!(event);
    expect(event.preventDefault).toHaveBeenCalledTimes(1);
  });
});
