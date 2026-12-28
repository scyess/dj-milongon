import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WaveformCanvas } from "./WaveformCanvas";

/** What was drawn: each rectangle, in the color it was filled with. */
type Drawn = { color: string; alpha: number; x: number; y: number; w: number; h: number };

function fakeContext(drawn: Drawn[]) {
  const context = {
    fillStyle: "",
    globalAlpha: 1,
    setTransform: () => {},
    clearRect: () => drawn.splice(0),
    fillRect(x: number, y: number, w: number, h: number) {
      drawn.push({ color: context.fillStyle, alpha: context.globalAlpha, x, y, w, h });
    },
  };
  return context;
}

/** The canvas is 300 × 30: a ResizeObserver that says so at once. */
class FixedSize {
  constructor(private report: ResizeObserverCallback) {}
  observe(node: Element) {
    this.report(
      [{ borderBoxSize: [{ inlineSize: 300, blockSize: 30 }] } as unknown as ResizeObserverEntry],
      this as unknown as ResizeObserver,
    );
    void node;
  }
  disconnect() {}
}

const waveform = {
  peaks: Array.from({ length: 1000 }, () => 200),
  levels: Array.from({ length: 1000 }, () => 100),
};

describe("a waveform, drawn", () => {
  let drawn: Drawn[];
  beforeEach(() => {
    drawn = [];
    vi.stubGlobal("ResizeObserver", FixedSize);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
      () => fakeContext(drawn) as unknown as CanvasRenderingContext2D,
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it("has its played part in the played color, then the rest, and the playhead", () => {
    render(
      <WaveformCanvas
        waveform={waveform}
        positionMs={30_000}
        durationMs={120_000}
        playing={false}
      />,
    );
    // A bar every 3 px: 100 across; each its peak (faint) and its level.
    const bars = drawn.filter((d) => d.w === 2 && d.color !== "#1c1c1e");
    expect(bars).toHaveLength(200);
    // A quarter played: up to x = 75.
    const levels = bars.filter((d) => d.alpha === 1);
    expect(levels[0].color).toBe("#2563eb");
    expect(levels[24].color).toBe("#2563eb");
    expect(levels[25].color).toBe("#a1a1aa");
    // As loud as the loudest: full height; its level half of that.
    expect(bars[0]).toMatchObject({ h: 30, alpha: 0.45 });
    expect(levels[0].h).toBe(15);
    const playhead = drawn.filter((d) => d.h === 30 && d.color === "#1c1c1e");
    expect(playhead).toEqual([expect.objectContaining({ x: 74, w: 2 })]);
  });

  it("without a waveform, is a line split at the playhead; with no playhead, none", () => {
    const { rerender } = render(
      <WaveformCanvas waveform={null} positionMs={60_000} durationMs={120_000} playing={false} />,
    );
    expect(drawn.filter((d) => d.h === 4)).toEqual([
      expect.objectContaining({ color: "#a1a1aa", x: 0, w: 300 }),
      expect.objectContaining({ color: "#2563eb", x: 0, w: 150 }),
    ]);
    rerender(
      <WaveformCanvas waveform={waveform} positionMs={null} durationMs={120_000} playing={false} />,
    );
    expect(drawn.some((d) => d.color === "#2563eb")).toBe(false);
    expect(drawn.some((d) => d.color === "#1c1c1e")).toBe(false);
  });

  it("shows a cortina's fade from the playhead, and dims the music past it", () => {
    const { rerender } = render(
      <WaveformCanvas
        waveform={waveform}
        positionMs={30_000}
        durationMs={120_000}
        playing={false}
        fade={{ ms: 12_000, span: null }}
      />,
    );
    // From 30 s to 42 s of 120: x = 75 to 105, faint, then its end.
    const band = () => drawn.filter((d) => d.color === "#f59e0b");
    expect(band()).toEqual([
      expect.objectContaining({ x: 75, w: 30, h: 30, alpha: 0.25 }),
      expect.objectContaining({ x: 105, w: 1, alpha: 1 }),
    ]);
    // Each bar's level is half its height: 15.
    const level = (x: number) => drawn.find((d) => d.x === x && d.w === 2 && d.h === 15);
    expect(level(102)?.alpha).toBe(1);
    expect(level(105)?.alpha).toBe(0.35);

    // Pressed: fixed where the music ends, whatever the playhead.
    rerender(
      <WaveformCanvas
        waveform={waveform}
        positionMs={36_000}
        durationMs={120_000}
        playing={false}
        fade={{ ms: 12_000, span: { fromMs: 30_000, toMs: 42_000 } }}
      />,
    );
    expect(band()).toEqual([
      expect.objectContaining({ x: 75, w: 30 }),
      expect.objectContaining({ x: 105, w: 1 }),
    ]);
    expect(level(102)?.alpha).toBe(1);
    expect(level(105)?.alpha).toBe(0.35);

    // Of a track of unknown length: none, and nothing dimmed.
    rerender(
      <WaveformCanvas
        waveform={waveform}
        positionMs={36_000}
        durationMs={null}
        playing={false}
        fade={{ ms: 12_000, span: null }}
      />,
    );
    expect(band()).toEqual([]);
    expect(level(105)?.alpha).toBe(1);
  });

  it("shows a cortina's fade where it begins by itself, until the playhead passes it", () => {
    const band = () => drawn.filter((d) => d.color === "#f59e0b");
    const { rerender } = render(
      <WaveformCanvas
        waveform={waveform}
        positionMs={6_000}
        durationMs={120_000}
        playing={false}
        fade={{ ms: 12_000, span: null, at: 40_000 }}
      />,
    );
    // From 40 s to 52 s of 120: x = 100 to 130.
    expect(band()).toEqual([
      expect.objectContaining({ x: 100, w: 30, alpha: 0.25 }),
      expect.objectContaining({ x: 130, w: 1 }),
    ]);
    // Past it (not begun yet: a quarter second late): from the playhead.
    rerender(
      <WaveformCanvas
        waveform={waveform}
        positionMs={44_000}
        durationMs={120_000}
        playing={false}
        fade={{ ms: 12_000, span: null, at: 40_000 }}
      />,
    );
    expect(band()[0]?.x).toBeCloseTo(110);
    expect(band()[0]?.w).toBeCloseTo(30);
  });

  it("a fade past the track's end has no end mark", () => {
    render(
      <WaveformCanvas
        waveform={waveform}
        positionMs={110_000}
        durationMs={120_000}
        playing={false}
        fade={{ ms: 12_000, span: null }}
      />,
    );
    expect(drawn.filter((d) => d.color === "#f59e0b")).toEqual([
      expect.objectContaining({ x: 275, w: 25 }),
    ]);
  });

  it("moves the playhead on between Rust's reports while playing", () => {
    let frame: FrameRequestCallback | null = null;
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((step) => {
      frame = step;
      return 1;
    });
    const cancel = vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    vi.spyOn(performance, "now").mockReturnValue(1000);
    const { unmount } = render(
      <WaveformCanvas waveform={waveform} positionMs={30_000} durationMs={120_000} playing />,
    );
    // 12 s after the report: at 42 s of 120, x = 105.
    act(() => frame?.(13_000));
    const playhead = drawn.filter((d) => d.color === "#1c1c1e");
    expect(playhead).toEqual([expect.objectContaining({ x: 104 })]);
    unmount();
    expect(cancel).toHaveBeenCalled();
  });

  it("resumed after a pause, moves on from where it paused, not by the pause", () => {
    let frame: FrameRequestCallback | null = null;
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((step) => {
      frame = step;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    const now = vi.spyOn(performance, "now").mockReturnValue(1000);
    const { rerender } = render(
      <WaveformCanvas
        waveform={waveform}
        positionMs={30_000}
        durationMs={120_000}
        playing={false}
      />,
    );
    // Paused for a minute, then playing again, Rust's report unchanged.
    now.mockReturnValue(61_000);
    rerender(
      <WaveformCanvas waveform={waveform} positionMs={30_000} durationMs={120_000} playing />,
    );
    // 12 s on: at 42 s of 120 (x = 105), not 102 s.
    act(() => frame?.(73_000));
    const playhead = drawn.filter((d) => d.color === "#1c1c1e");
    expect(playhead).toEqual([expect.objectContaining({ x: 104 })]);
  });
});
