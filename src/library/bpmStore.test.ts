import { beforeEach, describe, expect, it } from "vitest";
import type { BpmProgress } from "../ipc/bindings/BpmProgress";
import { fakeBackend } from "../test/milonga";
import { initialBpmState, useBpmStore } from "./bpmStore";

const progress = (over: Partial<BpmProgress>): BpmProgress => ({
  seq: 1,
  total: 12,
  done: 3,
  written: 3,
  failed: [],
  finished: false,
  cancelled: false,
  ...over,
});

describe("Find BpM in a window", () => {
  beforeEach(() => useBpmStore.setState(initialBpmState));

  it("shows a run going on when asked, but not the summary of one it didn't see", async () => {
    fakeBackend({ library_find_bpm_progress: () => progress({}) });
    await useBpmStore.getState().load();
    expect(useBpmStore.getState().progress).toEqual(progress({}));

    useBpmStore.setState(initialBpmState);
    fakeBackend({ library_find_bpm_progress: () => progress({ done: 12, finished: true }) });
    await useBpmStore.getState().load();
    expect(useBpmStore.getState().progress).toBeNull();
  });

  it("catches up with a run that ended while its panel was away", async () => {
    useBpmStore.setState({ progress: progress({}), newest: 1 });
    const over = progress({ seq: 2, done: 12, written: 12, finished: true });
    fakeBackend({ library_find_bpm_progress: () => over });
    await useBpmStore.getState().load();
    expect(useBpmStore.getState().progress).toEqual(over);

    // None since the app started (it was restarted): nothing goes on.
    useBpmStore.setState({ progress: progress({}), newest: 1 });
    fakeBackend({ library_find_bpm_progress: () => null });
    await useBpmStore.getState().load();
    expect(useBpmStore.getState().progress).toBeNull();
  });

  it("keeps the newest progress, an older one arriving late left out", () => {
    const { take } = useBpmStore.getState();
    const over = progress({ seq: 5, done: 12, written: 12, finished: true });
    take(over);
    take(progress({ seq: 4, done: 11 }));
    expect(useBpmStore.getState().progress).toEqual(over);
    // Closed, still: an older one doesn't come back.
    useBpmStore.getState().close();
    take(progress({ seq: 4, done: 11 }));
    expect(useBpmStore.getState().progress).toBeNull();
    // The next run's.
    take(progress({ seq: 6, total: 3, done: 0, written: 0 }));
    expect(useBpmStore.getState().progress?.total).toBe(3);
  });
});
