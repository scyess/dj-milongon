import { useEffect, useRef, useState } from "react";
import type { GenreColor } from "../ipc/bindings/GenreColor";
import { genreLook } from "../shared/genreColors";
import { GenreList } from "../shared/GenreList";

/** What a genre added with "+" starts with: a green. */
const NEW_COLOR = "#2e8b57";

/** How long the picker's color rests before it's kept (each change would be a save). */
const SETTLE_MS = 300;

/**
 * Settings' "Genre colors" (milestone 21, item 4; the owner's, 2026-12-28):
 * the library's tracks of each genre named drawn in its color, any other
 * genre in the text's (a `GenreList`). One color for both themes: the
 * library keeps it legible on each, as each genre's name here shows it.
 */
export function GenreColors({
  colors,
  onChange,
}: {
  colors: readonly GenreColor[];
  onChange: (colors: GenreColor[]) => void;
}) {
  return (
    <GenreList
      title="Genre colors"
      items={colors}
      fresh={() => ({ genre: "", color: NEW_COLOR })}
      note="Any other genre: the text’s color."
      onChange={onChange}
      genreLook={({ genre, color }) =>
        genre ? { className: "genre-colored", style: genreLook(color) } : undefined
      }
      value={(item, set) => (
        <ColorField
          color={item.color}
          label={item.genre ? `Color of ${item.genre}` : "Color of the new genre"}
          onChange={(color) => set({ ...item, color })}
        />
      )}
    />
  );
}

/**
 * The system's color picker. Its swatch follows the picker at once; the
 * color is kept once it rests a moment, or the field is left (dragging in
 * the picker changes it many times a second). Closed within that moment,
 * the color isn't kept.
 */
function ColorField({
  color,
  label,
  onChange,
}: {
  color: string;
  label: string;
  onChange: (color: string) => void;
}) {
  const [draft, setDraft] = useState(color);
  // The color changed from outside: shown (React's way to follow a prop
  // without an effect, during the render).
  const [shown, setShown] = useState(color);
  if (color !== shown) {
    setShown(color);
    setDraft(color);
  }
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const waiting = useRef<string | null>(null);
  const keep = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const next = waiting.current;
    waiting.current = null;
    if (next !== null && next !== color) onChange(next);
  };
  // The timer keeps it with this render's `onChange` (the list as it is now).
  const keepRef = useRef(keep);
  useEffect(() => {
    keepRef.current = keep;
  });
  // Its row now another genre's (one above removed), or its color changed
  // from outside, or gone: a color still waiting is dropped, never given to
  // another genre, nor the list as it was (bringing a removed genre back).
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
      timer.current = null;
      waiting.current = null;
    },
    [color, label],
  );
  return (
    <input
      type="color"
      aria-label={label}
      value={draft}
      onChange={(e) => {
        setDraft(e.target.value);
        waiting.current = e.target.value;
        if (timer.current) clearTimeout(timer.current);
        timer.current = setTimeout(() => keepRef.current(), SETTLE_MS);
      }}
      onBlur={keep}
    />
  );
}
