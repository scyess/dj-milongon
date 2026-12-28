import { useEffect, useMemo, useRef, useState } from "react";
import type { FadeSpan } from "../ipc/bindings/FadeSpan";
import type { Waveform } from "../ipc/bindings/Waveform";
import { useSize } from "../shared/useSize";
import { toBars, xOf } from "./bars";

/** Each bar's width and the gap after it, in CSS pixels. */
const BAR = 2;
const GAP = 1;

/**
 * A track's waveform, drawn: the played part in the accent, the rest grey,
 * each bar's loudest sample lighter around its loudness, and the playhead
 * (`positionMs`; null: none, as for the track Play would start with).
 * Without a waveform (not measured yet, or a file that can't be), a thin
 * line, split at the playhead as the slider was. Playing, the playhead
 * moves smoothly between Rust's reports (four a second). Only drawn: the
 * slider over it (`SeekSlider`) takes the clicks and keys.
 *
 * `fade` (a cortina playing): a pale amber band where its fade would go,
 * `ms` long: from the playhead on, moving with it; once Fade cortina was
 * pressed, where Rust says it is (`span`: up to where the music ends).
 * What's after the band won't be heard: dimmed.
 */
export function WaveformCanvas({
  waveform,
  positionMs,
  durationMs,
  playing,
  fade = null,
}: {
  waveform: Waveform | null;
  positionMs: number | null;
  durationMs: number | null;
  playing: boolean;
  fade?: Fade | null;
}) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height } = useSize(box);
  const theme = useThemeChanges();
  const ratio = usePixelRatio();
  // As plain values, so a new object each render doesn't start drawing anew.
  const fadeMs = fade?.ms ?? null;
  const fadeFrom = fade?.span?.fromMs ?? null;
  const fadeTo = fade?.span?.toMs ?? null;
  const fadeAt = fade?.at ?? null;
  const bars = useMemo(
    () => (waveform ? toBars(waveform, Math.floor(width / (BAR + GAP))) : null),
    [waveform, width],
  );
  // Where Rust last said the playhead was, and when the page heard it (or
  // playing started again: a pause's time doesn't count).
  const heard = useRef({ ms: positionMs ?? 0, at: 0 });
  useEffect(() => {
    heard.current = { ms: positionMs ?? 0, at: performance.now() };
  }, [positionMs, playing]);

  // Its pixels: the box's size in the screen's (sharp on a Retina screen,
  // and after the window moves to another). Cleared, so painted again below.
  useEffect(() => {
    const node = canvas.current;
    if (!node) return;
    node.width = Math.round(width * ratio);
    node.height = Math.round(height * ratio);
    node.getContext("2d")?.setTransform(ratio, 0, 0, ratio, 0, 0);
  }, [width, height, ratio]);

  useEffect(() => {
    const node = canvas.current;
    const context = node?.getContext("2d");
    if (!node || !context || width === 0 || height === 0) return;
    const colors = colorsOf(node);
    const draw = (now: number) => {
      const at = heard.current;
      const ms = playing ? at.ms + (now - at.at) : at.ms;
      paint(
        context,
        { width, height, bars, colors },
        positionMs === null ? null : ms,
        durationMs,
        fadeMs === null
          ? null
          : {
              ms: fadeMs,
              span:
                fadeFrom === null || fadeTo === null ? null : { fromMs: fadeFrom, toMs: fadeTo },
              at: fadeAt,
            },
      );
    };
    if (!playing) {
      draw(performance.now());
      return;
    }
    let frame = requestAnimationFrame(function step(now) {
      draw(now);
      frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  }, [
    width,
    height,
    ratio,
    bars,
    playing,
    positionMs,
    durationMs,
    fadeMs,
    fadeFrom,
    fadeTo,
    fadeAt,
    theme,
  ]);

  return (
    <div ref={box} className="waveform" aria-hidden="true">
      <canvas ref={canvas} />
    </div>
  );
}

/**
 * A cortina's fade: how long; once pressed (or begun by itself), where it
 * is (else null); and when it begins by itself, if it does (`at`, ms from
 * the start; the milonga's setting).
 */
export type Fade = { ms: number; span: FadeSpan | null; at?: number | null };

type Colors = { played: string; rest: string; playhead: string; fade: string };

/** The colors the stylesheet gives (they follow light and dark). */
function colorsOf(node: HTMLElement): Colors {
  const style = getComputedStyle(node);
  const color = (name: string, fallback: string) => style.getPropertyValue(name).trim() || fallback;
  return {
    played: color("--wave-played", "#2563eb"),
    rest: color("--wave-rest", "#a1a1aa"),
    playhead: color("--wave-playhead", "#1c1c1e"),
    fade: color("--wave-fade", "#f59e0b"),
  };
}

/**
 * Paints the fade's band, the waveform (or the line), the played part up
 * to `ms`, and the playhead.
 */
function paint(
  context: CanvasRenderingContext2D,
  {
    width,
    height,
    bars,
    colors,
  }: { width: number; height: number; bars: ReturnType<typeof toBars> | null; colors: Colors },
  ms: number | null,
  durationMs: number | null,
  fade: Fade | null,
) {
  context.clearRect(0, 0, width, height);
  const playedTo = ms === null ? 0 : xOf(ms, durationMs, width);
  const middle = height / 2;
  // The fade's band, behind the bars; past it, the music is silent.
  let silentFrom = width;
  // (Not for a track of unknown length: nowhere to put it.)
  if (fade && ms !== null && durationMs) {
    // Not begun: from the playhead (a press now), or where it begins by itself.
    const start = Math.max(ms, fade.at ?? ms);
    const { fromMs, toMs } = fade.span ?? { fromMs: start, toMs: start + fade.ms };
    const from = xOf(fromMs, durationMs, width);
    silentFrom = xOf(toMs, durationMs, width);
    context.fillStyle = colors.fade;
    context.globalAlpha = 0.25;
    context.fillRect(from, 0, silentFrom - from, height);
    context.globalAlpha = 1;
    // Its end, unless that's the track's own.
    if (silentFrom < width) context.fillRect(silentFrom, 0, 1, height);
  }
  if (bars) {
    bars.forEach((bar, i) => {
      const x = i * (BAR + GAP);
      context.fillStyle = x < playedTo ? colors.played : colors.rest;
      const dim = x >= silentFrom ? 0.35 : 1;
      const peak = Math.max(1, bar.peak * height);
      const level = Math.max(1, bar.level * height);
      context.globalAlpha = 0.45 * dim;
      context.fillRect(x, middle - peak / 2, BAR, peak);
      context.globalAlpha = dim;
      context.fillRect(x, middle - level / 2, BAR, level);
    });
    context.globalAlpha = 1;
  } else {
    const line = Math.min(4, height);
    context.fillStyle = colors.rest;
    context.fillRect(0, middle - line / 2, width, line);
    context.fillStyle = colors.played;
    context.fillRect(0, middle - line / 2, playedTo, line);
  }
  if (ms !== null) {
    context.fillStyle = colors.playhead;
    context.fillRect(Math.min(width - 2, Math.max(0, playedTo - 1)), 0, 2, height);
  }
}

/**
 * The screen's pixels per CSS pixel, followed as it changes (the window
 * moved between a Retina screen and another, or zoomed).
 */
function usePixelRatio(): number {
  const [ratio, setRatio] = useState(() => window.devicePixelRatio || 1);
  useEffect(() => {
    // Matches until the ratio changes; then asked again for the new one.
    const query = window.matchMedia?.(`(resolution: ${ratio}dppx)`);
    const changed = () => setRatio(window.devicePixelRatio || 1);
    query?.addEventListener("change", changed);
    return () => query?.removeEventListener("change", changed);
  }, [ratio]);
  return ratio;
}

/**
 * Counts the appearance's changes (the system's light or dark, or the DJ's
 * choice: `data-theme`), so a waveform that isn't moving is drawn again in
 * the new colors.
 */
function useThemeChanges(): number {
  const [changes, setChanges] = useState(0);
  useEffect(() => {
    const bump = () => setChanges((n) => n + 1);
    const system = window.matchMedia?.("(prefers-color-scheme: dark)");
    system?.addEventListener("change", bump);
    const chosen = new MutationObserver(bump);
    chosen.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => {
      system?.removeEventListener("change", bump);
      chosen.disconnect();
    };
  }, []);
  return changes;
}
