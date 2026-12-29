import type { TandaSize } from "../ipc/bindings/TandaSize";
import { GenreList } from "./GenreList";

/** How few and how many tracks a genre's tandas may have (Rust's `TANDA_SIZES`). */
const SIZES = Array.from({ length: 12 }, (_, i) => i + 1);

/** What a genre added with "+" starts with. */
const NEW_SIZE = 4;

/**
 * How many tracks each genre's tandas should have (milestone 18, item 5),
 * "Tango: 4", "Milonga: 3", any genre the DJ names, added with "+" (a
 * `GenreList`). A tanda of a genre not listed should have 3 or 4. The
 * milonga's own (its Milonga tab), and Settings' for new milongas: each
 * change is the whole list, `onChange`.
 */
export function TandaSizes({
  title,
  sizes,
  onChange,
}: {
  /** Its heading: "Tanda size by genre", or Settings' "Default tanda size by genre" (the owner's). */
  title: string;
  sizes: readonly TandaSize[];
  onChange: (sizes: TandaSize[]) => void;
}) {
  return (
    <GenreList
      title={title}
      items={sizes}
      fresh={() => ({ genre: "", tracks: NEW_SIZE })}
      note="Any other genre: 3 or 4 tracks."
      onChange={onChange}
      value={(size, set) => (
        <select
          aria-label={size.genre ? `Tracks in a ${size.genre} tanda` : "Tracks in its tandas"}
          value={size.tracks}
          onChange={(e) => set({ ...size, tracks: Number(e.target.value) })}
        >
          {SIZES.map((n) => (
            <option key={n} value={n}>
              {n}
            </option>
          ))}
        </select>
      )}
    />
  );
}
