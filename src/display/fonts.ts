/**
 * The fonts the display can use. They ship with the app (see `fonts.css`),
 * so they work at a milonga with no internet. Rust stores only the name.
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

/** The CSS font stack for a font name; the first font for a name it doesn't know. */
export function fontStack(name: string): string {
  return (DISPLAY_FONTS.find((font) => font.name === name) ?? DISPLAY_FONTS[0]).stack;
}
