import { useRef, useState } from "react";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { classNames } from "../shared/classNames";
import { formatDuration } from "../shared/duration";
import { useSize } from "../shared/useSize";
import "../shared/trackCells.css";

/** Every row's height, in CSS pixels (library.css sets it): only the rows in view are made. */
export const ROW_HEIGHT = 26;
/** Rows made beyond those in view, above and below, so scrolling shows no gap. */
const OVERSCAN = 12;
/** The height assumed before it's known (and in the tests). */
const UNKNOWN_HEIGHT = 800;

/**
 * The rows to make, `first` up to (not including) `last`, for a list
 * scrolled to `top`, `height` high: below the header row, which scrolls
 * with them (until it sticks).
 */
export function rowsInView(
  count: number,
  top: number,
  height: number,
): { first: number; last: number } {
  const below = Math.max(0, top - ROW_HEIGHT);
  const first = Math.max(0, Math.floor(below / ROW_HEIGHT) - OVERSCAN);
  const last = Math.min(count, Math.ceil((below + height) / ROW_HEIGHT) + OVERSCAN);
  return { first, last };
}

const COLUMNS = 6;

/**
 * The Tracks tab's list: a table that makes only the rows in view (20,000
 * rows would be slow to make all at once), with spacers standing for the
 * rest so the scroll bar is true.
 */
export function LibraryTracks({ tracks }: { tracks: LibraryTrack[] }) {
  const scroller = useRef<HTMLDivElement>(null);
  const height = useSize(scroller).height || UNKNOWN_HEIGHT;
  const [top, setTop] = useState(0);
  const { first, last } = rowsInView(tracks.length, top, height);

  return (
    <div
      className="library-scroll"
      ref={scroller}
      // Reachable by the keyboard, to scroll with the arrow keys.
      tabIndex={0}
      role="region"
      aria-label="Library tracks"
      onScroll={(event) => setTop(event.currentTarget.scrollTop)}
    >
      <table className="library-tracks" aria-label="Tracks" aria-rowcount={tracks.length + 1}>
        <thead>
          <tr aria-rowindex={1}>
            <th className="col-title">Title</th>
            <th className="col-orchestra">Orchestra</th>
            <th className="col-singer">Singer</th>
            <th className="col-year">Year</th>
            <th className="col-genre">Genre</th>
            <th className="col-duration">Time</th>
          </tr>
        </thead>
        <tbody>
          {first > 0 && <Spacer rows={first} />}
          {tracks.slice(first, last).map((track, i) => (
            <tr
              key={track.path}
              aria-rowindex={first + i + 2}
              className={classNames(
                (first + i) % 2 === 1 && "row-alt",
                track.missing && "track-missing",
              )}
              title={track.missing ? `File not found: ${track.path}` : track.path}
            >
              <td className="col-title">
                <span className="title-cell">
                  <span className="title-text">{track.title}</span>
                  {track.missing && <span className="badge-missing">missing</span>}
                </span>
              </td>
              <td className="col-orchestra">{track.orchestra}</td>
              <td className="col-singer">{track.singer}</td>
              <td className="col-year">{track.year}</td>
              <td className="col-genre">{track.genre}</td>
              <td className="col-duration">{formatDuration(track.durationMs)}</td>
            </tr>
          ))}
          {last < tracks.length && <Spacer rows={tracks.length - last} />}
        </tbody>
      </table>
    </div>
  );
}

/** Stands for `rows` rows not made. */
function Spacer({ rows }: { rows: number }) {
  return (
    <tr className="library-spacer" aria-hidden="true" style={{ height: rows * ROW_HEIGHT }}>
      <td colSpan={COLUMNS} />
    </tr>
  );
}
