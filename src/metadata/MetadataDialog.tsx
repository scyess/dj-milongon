import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import type { MappedField } from "../ipc/bindings/MappedField";
import type { MetadataTag } from "../ipc/bindings/MetadataTag";
import type { TagChange } from "../ipc/bindings/TagChange";
import type { TrackMetadata } from "../ipc/bindings/TrackMetadata";
import { getTrackMetadata } from "../ipc/metadata";
import { confirmWriteTags } from "../ipc/milonga";
import { formatDuration } from "../shared/duration";
import { ModalDialog } from "../shared/ModalDialog";
import { fileName } from "../shared/path";
import { changesOf } from "./changes";
import "./metadata.css";

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * What a tag maps to, in words: `the "Singer" field`, `the "Orchestra" and
 * "Singer" fields` (the owner's wording, 2026-12-26).
 */
function mapsTo(fields: readonly MappedField[]): string {
  const quoted = fields.map((field) => `“${field}”`);
  if (quoted.length === 1) return `the ${quoted[0]} field`;
  return `the ${quoted.slice(0, -1).join(", ")} and ${quoted[quoted.length - 1]} fields`;
}

/** A tag's values to edit: its own, or one blank line for a tag the file lacks. */
function linesOf(tag: MetadataTag): string[] {
  return tag.values.length > 0 ? [...tag.values] : [""];
}

/**
 * A track's file's metadata, all of it (milestone 15, step 9): every tag
 * the file has, and the standard ones it lacks, blank, each editable (a
 * value cleared removes it; "+" adds another, where a tag can hold
 * several). A tag the milonga reads (the tag mapping) has a 🗺️ saying what
 * it changes there. "Write changes back to original file" asks first, then
 * `onWrite` writes them (its failure, if any, shown here).
 */
export function MetadataDialog({
  path,
  onWrite,
  onClose,
}: {
  path: string;
  onWrite: (changes: TagChange[]) => Promise<string | null>;
  onClose: () => void;
}) {
  const id = useId();
  const [metadata, setMetadata] = useState<TrackMetadata | null>(null);
  /** Each tag's values as edited, by the tags' order. */
  const [edited, setEdited] = useState<string[][]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** `busy`, for the modal's guard (the same function every render). */
  const busyRef = useRef(false);
  const keepOpen = useCallback(() => busyRef.current, []);
  /** The line "+" just added, which takes the focus. */
  const [added, setAdded] = useState<{ tag: number; line: number } | null>(null);

  useEffect(() => {
    let on = true;
    getTrackMetadata(path).then(
      (read) => {
        if (!on) return;
        setMetadata(read);
        setEdited(read.tags.map(linesOf));
      },
      (err: unknown) => {
        if (on) setError(message(err));
      },
    );
    return () => {
      on = false;
    };
  }, [path]);

  const { changes, count } = metadata
    ? changesOf(metadata.tags, edited)
    : { changes: [], count: 0 };

  const setValue = (tag: number, line: number, value: string) =>
    setEdited((all) =>
      all.map((values, i) => (i === tag ? values.map((v, j) => (j === line ? value : v)) : values)),
    );
  const addLine = (tag: number) => {
    setAdded({ tag, line: edited[tag]?.length ?? 0 });
    setEdited((all) => all.map((values, i) => (i === tag ? [...values, ""] : values)));
  };

  // Enter writes, as the button does (asking first).
  const write = async (event?: FormEvent) => {
    event?.preventDefault();
    if (count === 0 || busyRef.current) return;
    if (!(await confirmWriteTags(fileName(path), count))) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    let failure: string | null;
    try {
      failure = await onWrite(changes);
    } catch (err) {
      failure = message(err);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
    if (failure === null) onClose();
    else setError(failure);
  };

  const sound = metadata
    ? [
        metadata.format,
        metadata.durationMs != null ? formatDuration(metadata.durationMs) : null,
        metadata.bitrateKbps != null ? `${metadata.bitrateKbps} kbps` : null,
      ]
        .filter(Boolean)
        .join(" · ")
    : "";

  return (
    <ModalDialog
      labelledBy={`${id}-title`}
      onClose={onClose}
      keepOpen={keepOpen}
      className="metadata-dialog"
    >
      <form onSubmit={(event) => void write(event)}>
        <h2 id={`${id}-title`}>Track Metadata</h2>
        {/* Its whole path (the owner's, 2026-12-26), to select and copy. */}
        <p className="metadata-file">{path}</p>
        {metadata === null ? (
          !error && <p className="metadata-reading">Reading the file…</p>
        ) : (
          <>
            <p className="metadata-sound">{sound}</p>
            <div className="metadata-tags">
              {metadata.tags.map((tag, i) => (
                <TagRow
                  key={`${tag.key.kind}:${tag.key.name}`}
                  id={`${id}-tag-${i}`}
                  tag={tag}
                  values={edited[i] ?? []}
                  // The first field takes the focus as the tags appear; a line
                  // "+" added, as it appears.
                  focusLine={i === 0 && added === null ? 0 : added?.tag === i ? added.line : null}
                  onChange={(line, value) => setValue(i, line, value)}
                  onAdd={() => addLine(i)}
                />
              ))}
            </div>
          </>
        )}
        {error && (
          <p className="metadata-error" role="alert">
            {error}
          </p>
        )}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button
            type="submit"
            disabled={count === 0 || busy}
            title="Save these changes into the audio file's own tags"
          >
            Write changes back to original file
          </button>
        </div>
      </form>
    </ModalDialog>
  );
}

/** One tag: its name (with 🗺️ if the milonga reads it), its values, and "+". */
function TagRow({
  id,
  tag,
  values,
  focusLine,
  onChange,
  onAdd,
}: {
  id: string;
  tag: MetadataTag;
  values: string[];
  focusLine: number | null;
  onChange: (line: number, value: string) => void;
  onAdd: () => void;
}) {
  const mapped = tag.mapped.length > 0 ? mapsTo(tag.mapped) : "";
  return (
    <>
      <div className="metadata-name">
        <label htmlFor={`${id}-0`}>{tag.label}</label>
        {mapped && (
          <>
            <span
              className="metadata-mapped"
              aria-hidden="true"
              title={`This tag maps to ${mapped}. (See the tag mapping in Settings.)`}
            >
              🗺️
            </span>
            {/* Its words, for screen readers, with each of its fields. */}
            <span id={`${id}-mapped`} className="visually-hidden">
              Maps to {mapped}
            </span>
          </>
        )}
      </div>
      <div className="metadata-values">
        {values.map((value, line) => (
          <input
            key={line}
            id={`${id}-${line}`}
            type="text"
            value={value}
            aria-label={line === 0 ? undefined : `${tag.label}, value ${line + 1}`}
            // What it maps to, read with the field (the 🗺️ is never tabbed to).
            aria-describedby={mapped ? `${id}-mapped` : undefined}
            autoFocus={line === focusLine}
            onChange={(e) => onChange(line, e.target.value)}
          />
        ))}
        {tag.multiple && (
          <button
            type="button"
            className="metadata-add"
            aria-label={`Add a value to ${tag.label}`}
            title="Add another value"
            onClick={onAdd}
          >
            +
          </button>
        )}
      </div>
    </>
  );
}
