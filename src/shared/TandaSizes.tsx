import { useEffect, useId, useRef, useState } from "react";
import type { TandaSize } from "../ipc/bindings/TandaSize";

/** How few and how many tracks a genre's tandas may have (Rust's `TANDA_SIZES`). */
const SIZES = Array.from({ length: 12 }, (_, i) => i + 1);

/** What a genre added with "+" starts with. */
const NEW_SIZE = 4;

/** Two genres are one, case and surrounding spaces aside (as Rust compares them). */
function sameGenre(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

/**
 * A genre added with "+": its number, and its name once given (sent then).
 * `sentFrom`: the list it was sent with, so it shows until the list it's
 * in arrives (any newer list).
 */
type Adding = { genre: string | null; tracks: number; sentFrom: readonly TandaSize[] | null };

/**
 * How many tracks each genre's tandas should have (milestone 18, item 5),
 * "Tango: 4", "Milonga: 3", any genre the DJ names, added with "+". A
 * tanda of a genre not listed should have 3 or 4. The milonga's own (its
 * Milonga tab), and Settings' for new milongas: each change is the whole
 * list, `onChange`. A genre added has its own row until it's named (Rust
 * keeps no blank one); a name already listed, or blank, goes back, and
 * says why. The rows keep their place (and the keyboard's) while the list
 * comes back from Rust.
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
  const id = useId();
  const [adding, setAdding] = useState<Adding | null>(null);
  const [error, setError] = useState<string | null>(null);
  /**
   * The list as last sent, or as it came: each change is made to it, so
   * two quick ones (a rename, then a ×) don't undo each other while Rust
   * answers.
   */
  const latest = useRef(sizes);
  useEffect(() => {
    latest.current = sizes;
  }, [sizes]);
  const send = (next: TandaSize[]) => {
    latest.current = next;
    onChange(next);
  };

  // A genre added shows until the list it went into arrives.
  const pending = adding && (adding.sentFrom === null || adding.sentFrom === sizes) ? adding : null;

  const rename = (index: number, genre: string): boolean => {
    const name = genre.trim();
    const list = latest.current;
    if (name === "") {
      setError("A genre needs a name.");
      return false;
    }
    if (list.some((size, i) => i !== index && sameGenre(size.genre, name))) {
      setError(`${name} is listed already.`);
      return false;
    }
    setError(null);
    if (index >= list.length) {
      setAdding({ genre: name, tracks: pending?.tracks ?? NEW_SIZE, sentFrom: sizes });
      send([...list, { genre: name, tracks: pending?.tracks ?? NEW_SIZE }]);
    } else if (name !== list[index]?.genre) {
      send(list.map((size, i) => (i === index ? { ...size, genre: name } : size)));
    }
    return true;
  };

  const rows = pending ? [...sizes, { genre: pending.genre ?? "", tracks: pending.tracks }] : sizes;
  const errorId = `${id}-error`;
  return (
    <div className="panel-field tanda-sizes">
      <h4 className="panel-field-label tanda-sizes-title" id={`${id}-label`}>
        {title}
      </h4>
      <ul aria-labelledby={`${id}-label`}>
        {rows.map((size, i) => {
          const isNew = i >= sizes.length;
          return (
            // By place: a row keeps its fields (and the keyboard) as its genre changes.
            <li key={i}>
              <GenreField
                genre={size.genre}
                label={size.genre ? `Genre ${size.genre}` : "New genre"}
                autoFocus={isNew && pending?.genre === null}
                describedBy={error ? errorId : undefined}
                onCommit={(genre) => rename(i, genre)}
              />
              <select
                aria-label={size.genre ? `Tracks in a ${size.genre} tanda` : "Tracks in its tandas"}
                value={size.tracks}
                onChange={(e) => {
                  const tracks = Number(e.target.value);
                  if (isNew) setAdding((now) => now && { ...now, tracks });
                  else send(latest.current.map((s, j) => (j === i ? { ...s, tracks } : s)));
                }}
              >
                {SIZES.map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="tanda-size-remove"
                aria-label={size.genre ? `Remove ${size.genre}` : "Remove the new genre"}
                title="Remove"
                onClick={() => {
                  setError(null);
                  if (isNew) setAdding(null);
                  else send(latest.current.filter((_, j) => j !== i));
                }}
              >
                ×
              </button>
            </li>
          );
        })}
      </ul>
      {error && (
        <p id={errorId} className="panel-error" role="alert">
          {error}
        </p>
      )}
      <div className="tanda-sizes-foot">
        <button
          type="button"
          className="tanda-size-add"
          aria-label="Add a genre"
          title="Add a genre"
          disabled={pending !== null}
          onClick={() => setAdding({ genre: null, tracks: NEW_SIZE, sentFrom: null })}
        >
          +
        </button>
        <span className="panel-note">Any other genre: 3 or 4 tracks.</span>
      </div>
    </div>
  );
}

/**
 * A genre's name, committed on Enter or leaving it; a refused one (blank,
 * or listed already) goes back. A new genre's row stays, blank, until it's
 * named or removed. Follows its genre as the list changes (a row removed
 * above moves the next one into its place).
 */
function GenreField({
  genre,
  label,
  autoFocus,
  describedBy,
  onCommit,
}: {
  genre: string;
  label: string;
  autoFocus: boolean;
  describedBy: string | undefined;
  onCommit: (genre: string) => boolean;
}) {
  const [draft, setDraft] = useState(genre);
  // The genre changed from outside: shown (React's way to follow a prop
  // without an effect, during the render).
  const [shown, setShown] = useState(genre);
  if (genre !== shown) {
    setShown(genre);
    setDraft(genre);
  }
  const commit = () => {
    if (draft.trim() === genre) return;
    // A new row left blank stays, to be named.
    if (genre === "" && draft.trim() === "") return;
    if (!onCommit(draft)) setDraft(genre);
  };
  return (
    <input
      type="text"
      aria-label={label}
      aria-describedby={describedBy}
      placeholder="Genre"
      value={draft}
      autoFocus={autoFocus}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.nativeEvent.isComposing) {
          e.preventDefault();
          commit();
        }
      }}
    />
  );
}
