import { act } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { describe, expect, it } from "vitest";
import { fakeBackend } from "../test/milonga";
import { WAVEFORM } from "../test/player";
import { useWaveformsStore } from "./waveformStore";

const known = (path: string) => useWaveformsStore.getState().known[path];

describe("the waveforms asked for", () => {
  it("are asked once while measured, and kept when Rust says they're ready", async () => {
    const calls = fakeBackend({ waveform: () => ({ kind: "pending" }) });
    const stop = useWaveformsStore.getState().follow();
    const { want } = useWaveformsStore.getState();
    want("/a.flac");
    want("/a.flac");
    await act(async () => {});
    expect(calls.filter((c) => c.cmd === "waveform")).toHaveLength(1);
    expect(known("/a.flac")).toEqual({ kind: "pending" });
    await act(() =>
      emit("waveform", { path: "/a.flac", lookup: { kind: "ready", waveform: WAVEFORM } }),
    );
    expect(known("/a.flac")).toEqual({ kind: "ready", waveform: WAVEFORM });
    want("/a.flac");
    expect(calls.filter((c) => c.cmd === "waveform")).toHaveLength(1);
    stop();
  });

  it("keep Rust's news over an answer that arrives after it", async () => {
    let answer: (lookup: unknown) => void = () => {};
    fakeBackend({ waveform: () => new Promise((resolve) => (answer = resolve)) });
    const stop = useWaveformsStore.getState().follow();
    await act(async () => {});
    useWaveformsStore.getState().want("/a.flac");
    await act(() => emit("waveform", { path: "/a.flac", lookup: { kind: "unavailable" } }));
    await act(async () => answer({ kind: "pending" }));
    expect(known("/a.flac")).toEqual({ kind: "unavailable" });
    stop();
  });

  it("hear Rust's news of one asked for before the bar follows", async () => {
    fakeBackend({ waveform: () => ({ kind: "pending" }) });
    useWaveformsStore.getState().want("/c.flac");
    await act(async () => {});
    await act(() =>
      emit("waveform", { path: "/c.flac", lookup: { kind: "ready", waveform: WAVEFORM } }),
    );
    expect(known("/c.flac")?.kind).toBe("ready");
  });

  it("ask again for one unavailable, or refused, the next time", async () => {
    let answer: () => unknown = () => Promise.reject("not in the milonga");
    const calls = fakeBackend({ waveform: () => answer() });
    const { want } = useWaveformsStore.getState();
    want("/b.flac");
    await act(async () => {});
    expect(known("/b.flac")).toEqual({ kind: "unavailable" });
    answer = () => ({ kind: "ready", waveform: WAVEFORM });
    want("/b.flac");
    await act(async () => {});
    expect(known("/b.flac")?.kind).toBe("ready");
    expect(calls.filter((c) => c.cmd === "waveform")).toHaveLength(2);
  });
});
