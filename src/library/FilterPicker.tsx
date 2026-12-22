import { useMemo, useState } from "react";
import { classNames } from "../shared/classNames";
import { usePopup } from "../shared/usePopup";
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
  const [typed, setTyped] = useState("");
  // Its field to type in first, else its first box (or what says there's none).
  const { open, focusInside, areaProps, buttonProps, popupProps } = usePopup({
    focusFirst: "input, .filter-none",
    onClose: () => setTyped(""),
  });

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
    focusInside();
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
    <div className="filter-picker" {...areaProps}>
      <button
        {...buttonProps}
        type="button"
        className={classNames("filter-button", picked.length > 0 && "active")}
        title={picked.length > 0 ? picked.map((v) => shownValue(field, v)).join(", ") : undefined}
      >
        <span className="filter-button-text">{summary}</span> ▾
      </button>
      {open && (
        <div {...popupProps} className="popup filter-popup" aria-label={`${label} filter`}>
          {typeahead && (
            <input
              type="search"
              className="filter-search"
              aria-label={`Find ${field === "orchestra" ? "an orchestra" : `a ${field}`}`}
              placeholder="Type to narrow"
              value={typed}
              onChange={(event) => setTyped(event.target.value)}
            />
          )}
          {listed.shown.length === 0 ? (
            <p className="popup-note filter-none" tabIndex={-1}>
              {typed ? "None match." : "None in the library."}
            </p>
          ) : (
            <ul className="popup-choices">
              {listed.shown.map(({ value, count }) => (
                <li key={value}>
                  <label>
                    <input
                      type="checkbox"
                      checked={isPicked(value)}
                      onChange={() => toggle(value)}
                    />
                    <span className="popup-value">{shownValue(field, value)}</span>{" "}
                    <span className="popup-count">{count}</span>
                  </label>
                </li>
              ))}
            </ul>
          )}
          {listed.more > 0 && (
            <p className="popup-note">{listed.more} more: type to narrow the list.</p>
          )}
          {picked.length > 0 && (
            <button type="button" className="popup-clear" onClick={pickNone}>
              Any {field}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
