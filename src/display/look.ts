import type { CSSProperties } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { fontStack } from "./fonts";

type Rgb = [number, number, number];

function rgb(hex: string): Rgb {
  const n = Number.parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hex([r, g, b]: Rgb): string {
  return "#" + [r, g, b].map((c) => Math.round(c).toString(16).padStart(2, "0")).join("");
}

/** How light a color looks, from 0 (black) to 1 (white): WCAG relative luminance. */
export function luminance(color: string): number {
  const [r, g, b] = rgb(color).map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/**
 * A quieter shade of `color`, `amount` of the way (0–1) toward black, or
 * toward white if the color is dark (dark text sits on a light background).
 */
export function quieter(color: string, amount: number): string {
  const target = luminance(color) > 0.18 ? 0 : 255;
  return hex(rgb(color).map((c) => c + (target - c) * amount) as Rgb);
}

/**
 * The display's look as CSS custom properties on its root element (the
 * stylesheet uses them): the font, the text color with two quieter shades
 * (details, then played tracks), the highlight, the background color, the
 * image with how much of it shows (its fade), and the text's sizes (what's
 * playing, and the corners) as a fraction of their usual size.
 */
export function lookStyle(look: DisplayLook, imageUrl: string | null): CSSProperties {
  return {
    "--display-font": fontStack(look.font),
    "--display-text": look.textColor,
    "--display-muted": quieter(look.textColor, 0.35),
    "--display-dim": quieter(look.textColor, 0.55),
    "--display-accent": look.highlightColor,
    "--display-bg": look.backgroundColor,
    "--display-image": imageUrl ? `url("${imageUrl}")` : "none",
    "--display-image-opacity": String((100 - look.imageFade) / 100),
    "--display-main-size": String(look.mainTextSize / 100),
    "--display-corner-size": String(look.cornerTextSize / 100),
  } as CSSProperties;
}
