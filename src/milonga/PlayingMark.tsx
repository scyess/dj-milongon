import { usePlayerStore } from "../player/playerStore";
import playingImage from "./playing.png";
import stillImage from "./playing-still.png";

/**
 * The mark on what's playing, a playing track's number and a playing
 * cortina's label: the owner's animated picture (2026-12-27), in place of a
 * plain ▶, the same size, easier to see. Moving only while the music plays
 * (paused, moving bars would say it plays), and for a DJ whose system asks for less motion.
 */
export function PlayingMark() {
  const moving = usePlayerStore((s) => s.playback?.state === "playing");
  return (
    <picture>
      {moving && <source media="(prefers-reduced-motion: reduce)" srcSet={stillImage} />}
      <img
        className="playing-mark"
        src={moving ? playingImage : stillImage}
        alt={moving ? "Playing" : "Paused"}
        title={moving ? "Playing" : "Paused"}
      />
    </picture>
  );
}
