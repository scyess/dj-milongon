import { useEffect, useState } from "react";
import type { FoundTag } from "../ipc/bindings/FoundTag";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import type { TrackView } from "../ipc/bindings/TrackView";
import { getTrackTags } from "../ipc/settings";
import { message } from "../shared/message";
import { TRACK_FIELDS, sameTag, tagName } from "./tagFields";

type Read = { path: string; tags: FoundTag[] } | { path: string; error: string };

/**
 * Every tag in the selected track's file, so the DJ can see where their
 * files keep things, and which track fields read each tag (or add it to one).
 */
export function TrackTags({
  file,
  mapping,
  onChange,
}: {
  /** The selected file in the milonga, if any. */
  file: TrackView | null;
  mapping: TagMapping;
  onChange: (mapping: TagMapping) => void;
}) {
  const path = file && !file.missing ? file.tags.path : null;
  const [read, setRead] = useState<Read | null>(null);

  useEffect(() => {
    if (!path) return;
    let current = true;
    getTrackTags(path).then(
      (tags) => current && setRead({ path, tags }),
      (err: unknown) => current && setRead({ path, error: message(err) }),
    );
    return () => {
      current = false;
    };
  }, [path]);

  if (!file) {
    return (
      <p className="setting-hint under-field">
        Select a track in the milonga to see the tags in its file here.
      </p>
    );
  }
  const title = file.tags.title;
  if (file.missing) {
    return (
      <p className="setting-hint under-field">“{title}” is missing, so it has no tags to show.</p>
    );
  }
  const shown = read?.path === path ? read : null;
  return (
    <div className="track-tags">
      <h4 id="track-tags-title">Tags in “{title}”</h4>
      {!shown && <p className="setting-hint under-field">Reading…</p>}
      {shown && "error" in shown && (
        <p className="panel-error" role="alert">
          Can't read its tags: {shown.error}
        </p>
      )}
      {shown && "tags" in shown && shown.tags.length === 0 && (
        <p className="setting-hint under-field">The file has no tags.</p>
      )}
      {shown && "tags" in shown && shown.tags.length > 0 && (
        <table aria-labelledby="track-tags-title">
          <thead>
            <tr>
              <th scope="col">Tag</th>
              <th scope="col">Value</th>
              <th scope="col">Read for</th>
            </tr>
          </thead>
          <tbody>
            {shown.tags.map((found, i) => (
              <TagRow key={i} found={found} mapping={mapping} onChange={onChange} />
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

function TagRow({
  found,
  mapping,
  onChange,
}: {
  found: FoundTag;
  mapping: TagMapping;
  onChange: (mapping: TagMapping) => void;
}) {
  const name = tagName(found.field);
  const has = (key: keyof TagMapping) => mapping[key].some((tag) => sameTag(tag, found.field));
  const readFor = TRACK_FIELDS.filter(({ key }) => has(key));
  const others = TRACK_FIELDS.filter(({ key }) => !has(key));
  return (
    <tr>
      <th scope="row" className={found.field.kind === "custom" ? "tag-custom" : undefined}>
        {name}
      </th>
      <td className="track-tag-value" title={found.value}>
        {found.value}
      </td>
      <td>
        <span className="track-tag-uses">{readFor.map((f) => f.label).join(", ")}</span>
        {others.length > 0 && (
          <select
            className="tag-add"
            aria-label={`Read ${name} for…`}
            value=""
            onChange={(e) => {
              const field = others.find(({ key }) => key === e.target.value);
              if (field)
                onChange({ ...mapping, [field.key]: [...mapping[field.key], found.field] });
            }}
          >
            <option value="" disabled>
              Add…
            </option>
            {others.map(({ key, label }) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        )}
      </td>
    </tr>
  );
}
