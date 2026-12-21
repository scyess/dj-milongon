import { describe, expect, it, vi } from "vitest";
import { listening } from "./listening";

/** A listener started, ready when `ready` is called. */
function started() {
  const unlisten = vi.fn();
  let ready: () => void = () => {};
  const promise = new Promise<() => void>((resolve) => {
    ready = () => resolve(unlisten);
  });
  return { promise, unlisten, ready: () => ready() };
}

describe("listening", () => {
  it("stops a listener once it's ready", async () => {
    const { promise, unlisten, ready } = started();
    const stop = listening(promise);
    ready();
    await promise;
    expect(unlisten).not.toHaveBeenCalled();
    stop();
    stop();
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("stops one stopped before it was ready, as soon as it is", async () => {
    const { promise, unlisten, ready } = started();
    const stop = listening(promise);
    stop();
    expect(unlisten).not.toHaveBeenCalled();
    ready();
    await promise;
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("stops one stopped twice before it was ready, once", async () => {
    const { promise, unlisten, ready } = started();
    const stop = listening(promise);
    stop();
    stop();
    ready();
    await promise;
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("says when it couldn't start listening, with nothing to stop", async () => {
    const logged = vi.spyOn(console, "error").mockImplementation(() => {});
    const failed = Promise.reject(new Error("no"));
    const stop = listening(failed);
    await failed.catch(() => {});
    await Promise.resolve();
    expect(logged).toHaveBeenCalledWith("Listening to the app failed:", expect.any(Error));
    expect(() => stop()).not.toThrow();
  });
});
