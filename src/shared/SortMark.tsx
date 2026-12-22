import "./sortMark.css";

/** ▲ or ▼ after a sorted column's name (nothing for the others); screen readers get the words elsewhere. */
export function SortMark({ word }: { word: "ascending" | "descending" | null }) {
  if (word === null) return null;
  return (
    <span className="sort-mark" aria-hidden="true">
      {word === "descending" ? " ▼" : " ▲"}
    </span>
  );
}
