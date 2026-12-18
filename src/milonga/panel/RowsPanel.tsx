import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TrackChange } from "../../ipc/bindings/TrackChange";
import type { TrackField } from "../../ipc/bindings/TrackField";
import { MAC } from "../../shared/platform";
import { useMilongaStore } from "../milongaStore";
import { describeRows, type Row } from "../selection";
import {
  anyEdited,
  bulkChanges,
  bulkReset,
  canClearAll,
  selectedTracks,
  shared,
  writePlan,
} from "./bulk";
import { OverrideField } from "./fields";

/**
 * The side panel for several rows (`rows.ts`): their tracks' details,
 * edited together (milestone 10, item 2). A field shows a value only when
 * every track has the same one ("Mixed" otherwise); what's typed goes to all
 * of them, each against its own file (`bulk.ts`). Cortinas are left out
 * (shown as tagged).
 */
export function RowsPanel({ view, rows }: { view: MilongaView; rows: Row[] }) {
  const { edit, removeSelected, writeTracksTags } = useMilongaStore.getState();
  const tracks = selectedTracks(view, rows).map(({ track }) => track);
  const cortinas = rows.length - tracks.length;
  const setField = (field: TrackField, changes: TrackChange[]) =>
    void edit({ kind: "setTracksField", field, changes });
  // Fields re-mount when the tracks or their values change, discarding stale drafts.
  const key = tracks.map((track) => track.id).join(",");
  const plan = writePlan(view, rows);

  const field = (name: TrackField, label: string) => {
    const value = shared(tracks, name);
    const original = shared(tracks, name, "tags");
    // What's typed (or "" for ✕), for every track.
    const commit = (typed: string) => {
      const changes = bulkChanges(tracks, name, typed);
      if (changes !== "invalid") setField(name, changes);
    };
    return (
      <OverrideField
        key={`${key}:${name}:${value}`}
        label={label}
        shown={value ?? ""}
        placeholder={value === null ? "Mixed" : undefined}
        note={value === null ? "Mixed: the selected tracks differ" : undefined}
        original={original ?? "(they differ)"}
        overridden={anyEdited(tracks, name)}
        origin="Files"
        resetLabel={`Reset ${label} for all selected tracks`}
        validate={
          name === "year"
            ? (typed) =>
                bulkChanges(tracks, "year", typed) === "invalid" ? "Enter a four-digit year." : null
            : undefined
        }
        onCommit={commit}
        onReset={() => setField(name, bulkReset(tracks))}
        onClearAll={canClearAll(tracks, name) ? () => commit("") : undefined}
      />
    );
  };

  const files = plan.writes.length;
  return (
    <section className="rows-panel" aria-label="Selected rows">
      <h3 className="panel-title">{describeRows(rows)} selected</h3>
      {tracks.length > 0 && (
        <>
          <p className="panel-note">
            Typing in a field changes it for every selected track
            {cortinas === 0
              ? ""
              : cortinas === 1
                ? "; the cortina isn't changed"
                : "; the cortinas aren't changed"}
            .
          </p>
          {field("title", "Title")}
          {field("orchestra", "Orchestra")}
          {field("singer", "Singer")}
          {field("year", "Year")}
          {field("genre", "Genre")}
          <p className="panel-note">Edits are saved in this milonga only.</p>
          <div className="panel-actions">
            <button
              type="button"
              // The selection as it is when its turn comes (`writeTracksTags`).
              onClick={() => void writeTracksTags()}
              disabled={files === 0}
              title="Save these tracks' edits into their audio files' own tags"
            >
              Write changes back to {files === 1 ? "1 original file" : `${files} original files`}
            </button>
          </div>
        </>
      )}
      <div className="panel-actions">
        <button type="button" className="danger" onClick={() => void removeSelected()}>
          Remove from milonga
        </button>
      </div>
      <p className="panel-hint">
        Delete also removes them (their tandas stay, even emptied). {MAC ? "⌘-click" : "Ctrl-click"}{" "}
        adds or removes a row; Shift-click selects every row up to it.
      </p>
    </section>
  );
}
