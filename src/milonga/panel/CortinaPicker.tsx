import { useEffect, useId } from "react";
import type { Track } from "../../ipc/bindings/Track";
import { PreviewButton } from "../../player/PreviewButton";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { formatDuration } from "../../shared/duration";
import { useCortinaFolderStore } from "../cortinaFolderStore";
import { useMilongaStore } from "../milongaStore";

/** A track's name for buttons: its title, and its artist when it has one. */
function trackName(track: Track): string {
  return track.orchestra ? `${track.title} by ${track.orchestra}` : track.title;
}

/**
 * The cortina folder's files (set in Settings), to fill this slot from:
 * 🎧 previews one, "Use" puts it in the slot (as dragging it from Finder
 * would). The folder is read once and kept (see `useCortinaFolderStore`);
 * ↻ Refresh reads it again, for files added in Finder.
 */
export function CortinaPicker({ slot, current }: { slot: number; current: string | null }) {
  const folderSetting = usePreferencesStore((s) => s.preferences.cortinaFolder ?? null);
  const { folder, listing, reading, error, load } = useCortinaFolderStore();
  const headingId = useId();

  useEffect(() => {
    void load(folderSetting);
  }, [folderSetting, load]);

  const use = (path: string) => useMilongaStore.getState().drop([path], { kind: "cortina", slot });

  // Until the folder now chosen is listed, nothing can be picked.
  const shown = folder === folderSetting ? listing : null;
  let body;
  if (error && folder === folderSetting) {
    body = (
      <p className="panel-error" role="alert">
        {error}
      </p>
    );
  } else if (!shown) {
    body = <p className="panel-hint">Reading the cortina folder…</p>;
  } else if (!shown.folder) {
    body = (
      <p className="panel-hint">
        Choose a cortina folder in Settings (DJ Milongón → Settings…) to pick cortinas here.
      </p>
    );
  } else if (shown.missing) {
    body = <p className="panel-warning">The cortina folder isn't there: {shown.folder}</p>;
  } else if (shown.error) {
    body = (
      <p className="panel-warning" role="alert">
        Can't read the cortina folder: {shown.error}
      </p>
    );
  } else if (shown.tracks.length === 0) {
    body = <p className="panel-hint">No audio files in {shown.folder}.</p>;
  } else {
    body = (
      <ul className="cortina-picker" aria-labelledby={headingId}>
        {shown.tracks.map((track) => {
          const inSlot = track.path === current;
          const name = trackName(track);
          return (
            <li
              key={track.path}
              className={inSlot ? "in-slot" : undefined}
              aria-current={inSlot || undefined}
              title={track.path}
            >
              <span className="cortina-picker-name">
                <span className="cortina-picker-title">{track.title}</span>
                {track.orchestra && (
                  <span className="cortina-picker-artist">{track.orchestra}</span>
                )}
              </span>
              <span className="cortina-picker-time">{formatDuration(track.durationMs)}</span>
              <PreviewButton path={track.path} name={name} />
              <button
                type="button"
                onClick={() => void use(track.path)}
                disabled={inSlot}
                aria-label={inSlot ? `${name} is selected` : `Use ${name}`}
              >
                {inSlot ? "Selected" : "Use"}
              </button>
            </li>
          );
        })}
      </ul>
    );
  }

  return (
    <section className="cortina-picker-section" aria-labelledby={headingId}>
      <div className="cortina-picker-heading">
        <h4 id={headingId} className="panel-field-label">
          From the cortina folder
        </h4>
        {folderSetting && (
          <button
            type="button"
            onClick={() => void load(folderSetting, true)}
            disabled={reading}
            title="Read the cortina folder again, for files added in Finder"
          >
            ↻ Refresh
          </button>
        )}
      </div>
      {body}
    </section>
  );
}
