import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { CommentButton } from "./CommentButton";
import { RatingStars } from "./RatingStars";

/** The columns added in milestone 11 (and BpM, 21), drawn the same in a tanda and the library. */
export type ExtraColumn = Extract<
  TrackColumn,
  "album" | "bitRate" | "bpm" | "path" | "rating" | "comments"
>;

/** What a track shows in one of the newer columns. */
export function ExtraCell({
  column,
  track,
}: {
  column: ExtraColumn;
  track: {
    path: string;
    title: string;
    album: string | null;
    bitrateKbps: number | null;
    bpm: number | null;
  };
}) {
  switch (column) {
    case "album":
      return track.album;
    case "bitRate":
      return track.bitrateKbps ?? null;
    case "bpm":
      return track.bpm;
    case "path":
      // Read only; its tooltip shows all of it.
      return (
        <span className="path-text" title={track.path}>
          {track.path}
        </span>
      );
    case "rating":
      return <RatingStars path={track.path} name={track.title} />;
    case "comments":
      return <CommentButton path={track.path} name={track.title} />;
  }
}
