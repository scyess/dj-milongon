import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
} from "react";
import { classNames } from "../shared/classNames";
import {
  choices,
  keyOf,
  MAX_LISTED,
  narrow,
  pickedKeys,
  shownValue,
  spellingOf,
  type FilterField,
} from "./filter";
import { useLibraryStore } from "./libraryStore";

type Props = {
  field: FilterField;
  /** "Orchestra". */
  label: string;
  /** A field to type in, narrowing the list (orchestras and singers: long lists). */
  typeahead?: boolean;
};

/**
 * One list of the filter: a button saying what's picked, opening the
 * library's values (each with how many tracks it would show) to check one
 * or several, those picked first; with `typeahead`, a field above narrows
 * them as the DJ types (any part of a word, case and accents ignored).
 * Escape, Tab out of it or a press elsewhere closes it.
 */
export function FilterPicker({ field, label, typeahead = false }: Props) {
  const tracks = useLibraryStore((s) => s.tracks);
  const filter = useLibraryStore((s) => s.filter);
  const picked = filter[field];
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState("");
  const picker = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const popupId = useId();

  const keys = useMemo(() => pickedKeys(filter, field), [filter, field]);
  const isPicked = (value: string) => keys.has(keyOf(field, value));
  const all = useMemo(
    () => (open ? choices(tracks ?? [], filter, field) : []),
    [open, tracks, filter, field],
  );
  // Those picked first, so they're never past the ones listed.
  const listed = useMemo(() => {
    const found = narrow(all, typed);
    const first = found.filter((choice) => keys.has(keyOf(field, choice.value)));
    const rest = found.filter((choice) => !keys.has(keyOf(field, choice.value)));
    return { shown: [...first, ...rest].slice(0, MAX_LISTED), more: found.length - MAX_LISTED };
  }, [all, typed, keys, field]);

  // Opened: the keyboard goes to its field (or its first box).
  useEffect(() => {
    if (!open) return;
    (search.current ?? popup.current?.querySelector<HTMLElement>("input, .filter-none"))?.focus();
  }, [open]);

  /** Closes it; the keyboard back to its button if asked (Escape). */
  const close = (focusButton: boolean) => {
    setOpen(false);
    setTyped("");
    if (focusButton) button.current?.focus();
  };

  // A press anywhere else closes it.
  useEffect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (!picker.current?.contains(event.target as Node | null)) {
        setOpen(false);
        setTyped("");
      }
    };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [open]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Escape" || !open) return;
    event.preventDefault();
    event.stopPropagation();
    close(true);
  };

  /** The keyboard left it (Tab): it closes. */
  const onBlur = (event: FocusEvent<HTMLDivElement>) => {
    const to = event.relatedTarget;
    if (open && to instanceof Node && !event.currentTarget.contains(to)) close(false);
  };

  /** Picks `value`, or takes it out (every spelling of it). */
  const toggle = (value: string) => {
    const key = keyOf(field, value);
    const next = isPicked(value)
      ? picked.filter((v) => keyOf(field, v) !== key)
      : [...picked, value];
    useLibraryStore.getState().setFilter({ [field]: next });
  };

  /** "Any genre": nothing picked; the keyboard stays in the list (its button goes). */
  const pickNone = () => {
    useLibraryStore.getState().setFilter({ [field]: [] });
    (search.current ?? popup.current?.querySelector<HTMLElement>("input, .filter-none"))?.focus();
  };

  // The one picked, spelled as its list spells it (a genre's capitals).
  const one = useMemo(
    () => (picked.length === 1 ? spellingOf(tracks ?? [], field, picked[0]) : null),
    [tracks, field, picked],
  );
  const summary =
    one !== null
      ? `${label}: ${shownValue(field, one)}`
      : picked.length === 0
        ? label
        : `${label}: ${picked.length}`;

  return (
    <div className="filter-picker" ref={picker} onKeyDown={onKeyDown} onBlur={onBlur}>
      <button
        ref={button}
        type="button"
        className={classNames("filter-button", picked.length > 0 && "active")}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? popupId : undefined}
        title={picked.length > 0 ? picked.map((v) => shownValue(field, v)).join(", ") : undefined}
        onClick={() => (open ? close(true) : setOpen(true))}
      >
        <span className="filter-button-text">{summary}</span> ▾
      </button>
      {open && (
        <div
          ref={popup}
          id={popupId}
          className="filter-popup"
          role="dialog"
          aria-label={`${label} filter`}
        >
          {typeahead && (
            <input
              ref={search}
              type="search"
              className="filter-search"
              aria-label={`Find ${field === "orchestra" ? "an orchestra" : `a ${field}`}`}
              placeholder="Type to narrow"
              value={typed}
              onChange={(event) => setTyped(event.target.value)}
            />
          )}
          {listed.shown.length === 0 ? (
            <p className="filter-none" tabIndex={-1}>
              {typed ? "None match." : "None in the library."}
            </p>
          ) : (
            <ul className="filter-choices">
              {listed.shown.map(({ value, count }) => (
                <li key={value}>
                  <label>
                    <input
                      type="checkbox"
                      checked={isPicked(value)}
                      onChange={() => toggle(value)}
                    />
                    <span className="filter-value">{shownValue(field, value)}</span>{" "}
                    <span className="filter-count">{count}</span>
                  </label>
                </li>
              ))}
            </ul>
          )}
          {listed.more > 0 && (
            <p className="filter-more">{listed.more} more: type to narrow the list.</p>
          )}
          {picked.length > 0 && (
            <button type="button" className="filter-clear" onClick={pickNone}>
              Any {field}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
