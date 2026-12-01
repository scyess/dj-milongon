import type { TandaView } from "../ipc/bindings/TandaView";
import type { TrackView } from "../ipc/bindings/TrackView";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { formatDuration } from "./format";

type Props = {
  tanda: TandaView;
  index: number;
  /** Files are being dragged over this tanda. */
  hovered: boolean;
};

/** One tanda: its derived header, then its tracks in play order. */
export function TandaBlock({ tanda, index, hovered }: Props) {
  const { info } = tanda;
  const header = [info.orchestra, info.singer, info.years, info.genre, info.style].filter(Boolean);
  const label = `Tanda ${index + 1}`;

  return (
    <section
      className={`tanda${hovered ? " drop-hover" : ""}`}
      aria-label={label}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "tanda", index }) }}
    >
      <header className="tanda-header">
        <h3>{label}</h3>
        <span className="tanda-info">{header.join(" · ")}</span>
      </header>
      <table className="track-list" aria-label={`${label} tracks`}>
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
          {tanda.tracks.map((item, i) => (
            // The same file may be in a tanda twice, so the path alone isn't a unique key.
            <TrackRow key={`${i}:${item.track.path}`} item={item} position={i + 1} />
          ))}
        </tbody>
      </table>
    </section>
  );
}

function TrackRow({ item, position }: { item: TrackView; position: number }) {
  const { track, missing } = item;
  let className: string | undefined;
  let tooltip = track.path;
  if (missing) {
    className = "track-missing";
    tooltip = `File not found: ${track.path}`;
  } else if (track.tagError) {
    className = "track-unreadable";
    tooltip = `Could not read tags: ${track.tagError}`;
  }

  return (
    <tr className={className} title={tooltip}>
      <td className="col-index">{position}</td>
      <td>
        {track.title}
        {missing && <span className="badge-missing">missing</span>}
      </td>
      <td className="col-orchestra">{track.orchestra}</td>
      <td className="col-singer">{track.singer}</td>
      <td className="col-year">{track.year}</td>
      <td className="col-genre">{track.genre}</td>
      <td className="col-style">{track.style}</td>
      <td className="col-duration">{formatDuration(track.durationMs)}</td>
    </tr>
  );
}
