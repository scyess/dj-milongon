import { useRef } from "react";
import { filtering, parseYears } from "./filter";
import { FilterPicker } from "./FilterPicker";
import { useLibraryStore } from "./libraryStore";

/**
 * The Tracks tab's filter: orchestras, singers and genres picked from the
 * library's own values (any of those picked in one list; every list), and a
 * year or a range of years.
 */
export function FilterBar() {
  const filter = useLibraryStore((s) => s.filter);
  const setFilter = useLibraryStore((s) => s.setFilter);
  const invalid = parseYears(filter.years) === "invalid";
  const years = useRef<HTMLInputElement>(null);

  return (
    <div className="filter-bar" role="group" aria-label="Filter">
      <FilterPicker field="orchestra" label="Orchestra" typeahead />
      <FilterPicker field="singer" label="Singer" typeahead />
      <FilterPicker field="genre" label="Genre" />
      <input
        ref={years}
        type="text"
        inputMode="numeric"
        className="filter-years"
        aria-label="Years"
        aria-invalid={invalid}
        placeholder="eg 1938–1945"
        title="A year (1942), a closed range (1938–1945), or an open range (1940– or –1945)"
        value={filter.years}
        onChange={(event) => setFilter({ years: event.target.value })}
      />
      {filtering(filter) && (
        <button
          type="button"
          className="filter-clear-all"
          onClick={() => {
            useLibraryStore.getState().clearFilter();
            // Its button goes: the keyboard stays in the bar.
            years.current?.focus();
          }}
        >
          Clear filter
        </button>
      )}
    </div>
  );
}
