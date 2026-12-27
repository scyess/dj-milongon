import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TagField } from "../../ipc/bindings/TagField";
import type { TrackOverrides } from "../../ipc/bindings/TrackOverrides";
import type { TrackPos } from "../../ipc/bindings/TrackPos";
import { PreviewButton } from "../../player/PreviewButton";
import { usePlayerStore } from "../../player/playerStore";
import { tagName } from "../../settings/tagFields";
import { useMilongaStore } from "../milongaStore";
import { countOverrides, textOverride, titleOverride, yearOverride } from "../overrides";
import { OverrideField } from "./fields";
import { FilePath } from "./FilePath";
import { PanelTitle } from "./PanelTitle";
import { TrackMetadataButton } from "../../metadata/TrackMetadataButton";
import { useOverrideEditor } from "./useOverrideEditor";
import { RowRepairButton } from "../RepairButton";

type TextKey = "orchestra" | "singer" | "genre";

/**
 * Which tag the file's value is read from (the first in the tag mapping's
 * list with a value), for the ⓘ by a field's label. None when no tag has a
 * value (a title then comes from the file's name).
 */
export function sourceInfo(source: TagField | null | undefined): string | undefined {
  return source ? `From the ${tagName(source)} tag in the original file` : undefined;
}

/** A track: play or preview it, and edit its details (saved in the milonga, or written to the file). */
export function TrackPanel({ view, at }: { view: MilongaView; at: TrackPos }) {
  const { edit, writeTags } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const tanda = view.tandas[at.tanda];
  const item = tanda.tracks[at.index];
  const { track, tags, overrides, missing } = item;
  const setOverrides = useOverrideEditor(overrides, (next: TrackOverrides) =>
    edit({ kind: "setTrackOverrides", at, overrides: next }),
  );
  const changes = countOverrides(overrides);
  // Cut short if the tanda's name is long: whole in its tooltip.
  const subtitle = `${tanda.label}, track ${at.index + 1}`;
  // A file that couldn't be read has no tags to tell about.
  const sources = missing || tags.tagError ? null : tags.sources;
  // About the file's value, so it stays while the DJ's edit hides it.
  const info = (field: TextKey | "title" | "year") => sourceInfo(sources?.[field]);
  // Fields re-mount when the track or its values change, discarding stale drafts.
  const key = `${at.tanda}:${at.index}:${track.path}`;

  const textField = (field: TextKey, label: string) => (
    <OverrideField
      key={`${key}:${field}:${track[field]}`}
      label={label}
      shown={track[field] ?? ""}
      original={tags[field] ?? ""}
      overridden={overrides[field] != null}
      origin="File"
      info={info(field)}
      onCommit={(typed) =>
        setOverrides({ ...overrides, [field]: textOverride(typed, tags[field]) })
      }
      onReset={() => setOverrides({ ...overrides, [field]: null })}
    />
  );

  return (
    <>
      <PanelTitle
        remove={{
          label: "Remove track",
          title: "Remove this track from the tanda",
          // By id, so a quick second click can't take its neighbour, which
          // takes its place.
          onClick: () => void edit({ kind: "removeItems", ids: [item.id] }),
        }}
      >
        {track.title}
      </PanelTitle>
      <p className="panel-subtitle" title={subtitle}>
        {subtitle}
      </p>
      {missing && (
        <>
          <p className="panel-warning">The file is missing, so it can't be played or written to.</p>
          <RowRepairButton id={item.id} name={track.title} inPanel />
        </>
      )}
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => playFrom({ kind: "track", ...at })}
          disabled={missing}
          title="Play the milonga from this track, replacing what's playing"
        >
          ▶ Play from here
        </button>
        <PreviewButton path={track.path} name={track.title} disabled={missing} text="Preview" />
      </div>

      <OverrideField
        key={`${key}:title:${track.title}`}
        label="Title"
        shown={track.title}
        original={tags.title}
        overridden={overrides.title != null}
        origin="File"
        info={info("title")}
        onCommit={(typed) =>
          setOverrides({ ...overrides, title: titleOverride(typed, tags.title) })
        }
        onReset={() => setOverrides({ ...overrides, title: null })}
      />
      {textField("orchestra", "Orchestra")}
      {textField("singer", "Singer")}
      <OverrideField
        key={`${key}:year:${track.year}`}
        label="Year"
        shown={track.year?.toString() ?? ""}
        original={tags.year?.toString() ?? ""}
        overridden={overrides.year != null}
        origin="File"
        info={info("year")}
        validate={(typed) =>
          yearOverride(typed, tags.year) === "invalid" ? "Enter a four-digit year." : null
        }
        onCommit={(typed) => {
          const year = yearOverride(typed, tags.year);
          if (year !== "invalid") setOverrides({ ...overrides, year });
        }}
        onReset={() => setOverrides({ ...overrides, year: null })}
      />
      {textField("genre", "Genre")}

      <p className="panel-note">Edits are saved in this milonga only.</p>
      <dl className="panel-readonly">
        <dt>File</dt>
        <dd>
          <FilePath path={track.path} />
        </dd>
      </dl>
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => writeTags(at)}
          disabled={changes === 0 || missing}
          title="Save these edits into the audio file's own tags"
        >
          Write changes back to original file
        </button>
      </div>
      <div className="panel-actions">
        <TrackMetadataButton
          path={track.path}
          disabled={missing}
          onWrite={useMilongaStore.getState().writeMetadata}
        />
      </div>
    </>
  );
}
