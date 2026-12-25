/**
 * The fonts that ship with the app (see `fonts.css`), so they work at a
 * milonga with no internet, on any computer. The display can also use any
 * font installed on the computer (`useSystemFonts`), by its family name.
 * Rust stores only the name.
 */
export interface DisplayFont {
  name: string;
  /** The CSS `font-family` value, with fallbacks. */
  stack: string;
}

export const DISPLAY_FONTS: readonly DisplayFont[] = [
  { name: "Lobster", stack: '"Lobster", cursive' },
  { name: "Great Vibes", stack: '"Great Vibes", cursive' },
  { name: "Playfair Display", stack: '"Playfair Display", Georgia, serif' },
  { name: "Cormorant Garamond", stack: '"Cormorant Garamond", Georgia, serif' },
  { name: "Cinzel", stack: '"Cinzel", Georgia, serif' },
  { name: "Josefin Sans", stack: '"Josefin Sans", sans-serif' },
  {
    name: "System",
    stack: '-apple-system, BlinkMacSystemFont, "Segoe UI", Inter, sans-serif',
  },
];

/** Whether `name` is one of the fonts that ship with the app. */
export function isBundled(name: string): boolean {
  return DISPLAY_FONTS.some((font) => font.name === name);
}

/**
 * The CSS font stack for a font name: a bundled font's own, or an installed
 * font's name, then the first bundled font's, which the page falls back to
 * if the font isn't on this computer (a milonga made on another).
 */
export function fontStack(name: string): string {
  const bundled = DISPLAY_FONTS.find((font) => font.name === name);
  if (bundled) return bundled.stack;
  return `${cssString(name)}, ${DISPLAY_FONTS[0].stack}`;
}

/** `text` as a CSS string, quoted, so a font's name can't end the value. */
function cssString(text: string): string {
  return `"${text.replace(/["\\]/g, "\\$&").replace(/[\n\r\f]/g, " ")}"`;
}
