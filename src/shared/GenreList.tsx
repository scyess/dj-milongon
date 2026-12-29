import { useId, useState, type CSSProperties, type ReactNode } from "react";

/** Two genres are one, case and surrounding spaces aside (as Rust compares them: `same_genre`). */
export function sameGenre(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

/** How a genre's name is drawn: a class and a style. */
type Look = { className?: string; style?: CSSProperties };

/**
 * A genre added with "+": its row, and whether it's been named (sent
 * then). `sentFrom`: the list it was sent with, so it shows until the list
 * it's in arrives (any newer list).
 */
type Adding<T> = { item: T; named: boolean; sentFrom: readonly T[] | null };

/**
 * A list of genres, each with something of its own (a tanda's size, a
 * color: `value`), any genre the DJ names, added with "+": "Tanda size by
 * genre" (the milonga's and Settings') and Settings' "Genre colors". Each
 * change is the whole list, `onChange`. A genre added has its own row
 * until it's named (Rust keeps no blank one); a name already listed, or
 * blank, goes back, and says why. The rows keep their place (and the
 * keyboard's) while the list comes back from Rust. In Java terms, a
 * generic component over `T`, a record with a `genre`.
 */
export function GenreList<T extends { genre: string }>({
  title,
  items,
  fresh,
  value,
  genreLook,
  note,
  onChange,
}: {
  title: string;
  items: readonly T[];
  /** What a genre added with "+" starts with (its genre blank). */
  fresh: () => T;
  /** A row's own control: `item`'s value, and `set` to change it (its genre kept). */
  value: (item: T, set: (item: T) => void) => ReactNode;
  /** How a genre's name is drawn (Settings' colors: in its color), if not as text is. */
  genreLook?: (item: T) => Look | undefined;
  /** Under the list, beside "+". */
  note?: string;
  onChange: (items: T[]) => void;
}) {
  const id = useId();
  const [adding, setAdding] = useState<Adding<T> | null>(null);
  const [error, setError] = useState<string | null>(null);
  /**
   * The list as last sent, or as it came: each change is made to it, so
   * two quick ones (a rename, then a ×) don't undo each other while Rust
   * answers. A new list from outside replaces it (React's way to follow a
   * prop without an effect, during the render).
   */
  const [latest, setLatest] = useState(items);
  const [came, setCame] = useState(items);
  if (items !== came) {
    setCame(items);
    setLatest(items);
  }
  const send = (next: T[]) => {
    setLatest(next);
    onChange(next);
  };

  // A genre added shows until the list it went into arrives.
  const pending = adding && (adding.sentFrom === null || adding.sentFrom === items) ? adding : null;

  const rename = (index: number, genre: string): boolean => {
    const name = genre.trim();
    const list = latest;
    if (name === "") {
      setError("A genre needs a name.");
      return false;
    }
    if (list.some((item, i) => i !== index && sameGenre(item.genre, name))) {
      setError(`${name} is listed already.`);
      return false;
    }
    setError(null);
    if (index >= list.length) {
      const added = { ...(pending?.item ?? fresh()), genre: name };
      setAdding({ item: added, named: true, sentFrom: items });
      send([...list, added]);
    } else if (name !== list[index]?.genre) {
      send(list.map((item, i) => (i === index ? { ...item, genre: name } : item)));
    }
    return true;
  };

  const rows = pending ? [...items, pending.item] : items;
  const errorId = `${id}-error`;
  return (
    <div className="panel-field genre-list" role="group" aria-labelledby={`${id}-label`}>
      <h4 className="panel-field-label genre-list-title" id={`${id}-label`}>
        {title}
      </h4>
      <ul aria-labelledby={`${id}-label`}>
        {rows.map((item, i) => {
          const isNew = i >= items.length;
          return (
            // By place: a row keeps its fields (and the keyboard) as its genre changes.
            <li key={i}>
              <GenreField
                genre={item.genre}
                label={item.genre ? `Genre ${item.genre}` : "New genre"}
                autoFocus={isNew && pending?.named === false}
                describedBy={error ? errorId : undefined}
                look={genreLook?.(item)}
                onCommit={(genre) => rename(i, genre)}
              />
              {value(item, (next) => {
                if (isNew) setAdding((now) => now && { ...now, item: next });
                else send(latest.map((other, j) => (j === i ? next : other)));
              })}
              <button
                type="button"
                className="genre-list-remove"
                aria-label={item.genre ? `Remove ${item.genre}` : "Remove the new genre"}
                title="Remove"
                onClick={() => {
                  setError(null);
                  if (isNew) setAdding(null);
                  else send(latest.filter((_, j) => j !== i));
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
      <div className="genre-list-foot">
        <button
          type="button"
          className="genre-list-add"
          aria-label="Add a genre"
          title="Add a genre"
          disabled={pending !== null}
          onClick={() => setAdding({ item: fresh(), named: false, sentFrom: null })}
        >
          +
        </button>
        {note && <span className="panel-note">{note}</span>}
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
  look,
  onCommit,
}: {
  genre: string;
  label: string;
  autoFocus: boolean;
  describedBy: string | undefined;
  look: Look | undefined;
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
      className={look?.className}
      style={look?.style}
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
