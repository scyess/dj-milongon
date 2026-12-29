/**
 * A color the DJ chose, kept legible as text on a theme's background
 * (the library's genre colors, milestone 21): its lightness moved in
 * OKLCH, a color space where lightness is as the eye sees it, until it
 * contrasts enough with the background (WCAG's ratio), its hue kept and
 * its chroma only as far as the screen can show. So a yellow stays a
 * yellow, darker on white; a navy, lighter on the dark theme.
 */

/** sRGB, each channel 0 to 1 (gamma-encoded, as `#rrggbb` writes it). */
type Rgb = [number, number, number];

/** WCAG's least contrast for body text (AA). */
export const TEXT_CONTRAST = 4.5;

function parseHex(hex: string): Rgb | null {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!match) return null;
  return [match[1], match[2], match[3]].map((h) => parseInt(h, 16) / 255) as Rgb;
}

function toHex(rgb: Rgb): string {
  return `#${rgb
    .map((c) =>
      Math.round(Math.min(Math.max(c, 0), 1) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGamma = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

/** WCAG's relative luminance. */
function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG's contrast ratio of two colors, 1 to 21. */
export function contrast(a: string, b: string): number {
  const [x, y] = [parseHex(a), parseHex(b)];
  if (!x || !y) return 1;
  const [high, low] = [luminance(x), luminance(y)].sort((p, q) => q - p);
  return (high + 0.05) / (low + 0.05);
}

/** OKLCH: lightness 0 to 1, chroma, hue in radians (Björn Ottosson's OKLab, in polar form). */
type Lch = { l: number; c: number; h: number };

function toLch(rgb: Rgb): Lch {
  const [r, g, b] = rgb.map(toLinear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { l: lightness, c: Math.hypot(a, bb), h: Math.atan2(bb, a) };
}

/** The sRGB color for `lch`, its channels perhaps outside 0 to 1 (off the screen's gamut). */
function fromLch({ l, c, h }: Lch): Rgb {
  const [a, b] = [c * Math.cos(h), c * Math.sin(h)];
  const l3 = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m3 = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s3 = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
  ].map(toGamma) as Rgb;
}

const EPSILON = 1e-4;
const inGamut = (rgb: Rgb) => rgb.every((c) => c >= -EPSILON && c <= 1 + EPSILON);

/** `lch` on the screen: its chroma lowered, as little as needed, its lightness and hue kept. */
function onScreen(lch: Lch): Rgb {
  if (inGamut(fromLch(lch))) return fromLch(lch);
  let [low, high] = [0, lch.c];
  for (let i = 0; i < 24; i++) {
    const c = (low + high) / 2;
    if (inGamut(fromLch({ ...lch, c }))) low = c;
    else high = c;
  }
  return fromLch({ ...lch, c: low });
}

/**
 * `color` (`#rrggbb`) as text on every one of `backgrounds` (a theme's:
 * its pane and its alternate rows): as it is if it contrasts enough with
 * each, else its lightness moved (darker on a light theme, lighter on a
 * dark one) just far enough. A color that can't be read is returned as
 * it came.
 */
export function legibleOn(
  color: string,
  backgrounds: readonly string[],
  least = TEXT_CONTRAST,
): string {
  const rgb = parseHex(color);
  if (!rgb) return color;
  const enough = (hex: string) => backgrounds.every((bg) => contrast(hex, bg) >= least);
  const hex = toHex(rgb);
  if (enough(hex)) return hex;
  const bgs = backgrounds.map(parseHex).filter((bg): bg is Rgb => bg !== null);
  const light = bgs.reduce((sum, bg) => sum + luminance(bg), 0) / Math.max(bgs.length, 1) > 0.5;
  const lch = toLch(rgb);
  // Towards black on a light theme, white on a dark one, where it's sure
  // to contrast; the lightness nearest the chosen one that's enough.
  let [near, far] = [lch.l, light ? 0 : 1];
  for (let i = 0; i < 24; i++) {
    const l = (near + far) / 2;
    if (enough(toHex(onScreen({ ...lch, l })))) far = l;
    else near = l;
  }
  return toHex(onScreen({ ...lch, l: far }));
}
