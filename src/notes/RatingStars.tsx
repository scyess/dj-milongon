import { useNotesStore } from "./notesStore";
import "./notes.css";

const STARS = [1, 2, 3, 4, 5];

/**
 * A track's rating: five stars, those up to the rating filled. A click sets
 * it; the same star again clears it. Its presses stay its own (it's in a
 * selectable, draggable row).
 */
export function RatingStars({ path, name }: { path: string; name: string }) {
  const rating = useNotesStore((s) => s.notes[path]?.rating ?? null);
  return (
    <span className="rating" role="group" aria-label={`Rating of ${name}`}>
      {STARS.map((stars) => (
        <button
          key={stars}
          type="button"
          className={stars <= (rating ?? 0) ? "star on" : "star"}
          aria-label={`${stars} ${stars === 1 ? "star" : "stars"}`}
          aria-pressed={rating === stars}
          title={rating === stars ? "Clear the rating" : `Rate ${stars} of 5`}
          tabIndex={-1}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            void useNotesStore.getState().setRating(path, rating === stars ? null : stars);
          }}
        >
          {stars <= (rating ?? 0) ? "★" : "☆"}
        </button>
      ))}
    </span>
  );
}
