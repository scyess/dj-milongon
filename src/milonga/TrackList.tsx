import type { Track } from "../ipc/bindings/Track";
import { formatDuration } from "./format";

type Props = {
  tracks: Track[];
};

/** The milonga's tracks, in play order. */
export function TrackList({ tracks }: Props) {
  return (
    <div className="track-list-scroll">
      <table className="track-list" aria-label="Tracks">
        <thead>
          <tr>
            <th className="col-index">#</th>
            <th>Title</th>
            <th className="col-orchestra">Orchestra</th>
            <th className="col-singer">Singer</th>
            <th className="col-year">Year</th>
            <th className="col-genre">Genre</th>
            <th className="col-style">Style</th>
            <th className="col-duration">Time</th>
          </tr>
        </thead>
        <tbody>
          {tracks.map((track, i) => (
            // The same file may be in the milonga twice, so the path alone isn't a unique key.
            <tr
              key={`${i}:${track.path}`}
              className={track.tagError ? "track-unreadable" : undefined}
              title={track.tagError ? `Could not read tags: ${track.tagError}` : track.path}
            >
              <td className="col-index">{i + 1}</td>
              <td>{track.title}</td>
              <td className="col-orchestra">{track.orchestra}</td>
              <td className="col-singer">{track.singer}</td>
              <td className="col-year">{track.year}</td>
              <td className="col-genre">{track.genre}</td>
              <td className="col-style">{track.style}</td>
              <td className="col-duration">{formatDuration(track.durationMs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
