import {
  DndContext,
  KeyboardSensor,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
  type Announcements,
  type DragEndEvent,
  type UniqueIdentifier,
} from "@dnd-kit/core";
import {
  SortableContext,
  rectSortingStrategy,
  sortableKeyboardCoordinates,
  useSortable,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { useId, useRef, useState } from "react";
import type { TagField } from "../ipc/bindings/TagField";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import { STANDARD_TAGS, TRACK_FIELDS, sameTag, tagKey, tagName } from "./tagFields";
import { moveOnto } from "../shared/arrays";

/**
 * Which tags each track field is read from: an ordered list per field, the
 * first tag with a value winning. Each change goes to `onChange` at once.
 */
export function TagMappingEditor({
  mapping,
  onChange,
}: {
  mapping: TagMapping;
  onChange: (mapping: TagMapping) => void;
}) {
  return (
    <div className="tag-mapping">
      {TRACK_FIELDS.map(({ key, label }) => (
        <TagList
          key={key}
          label={label}
          tags={mapping[key]}
          empty={key === "title" ? "The file's name" : "Nothing"}
          onChange={(tags) => onChange({ ...mapping, [key]: tags })}
        />
      ))}
    </div>
  );
}

/**
 * `tags` with the one whose key is `from` moved to where `to` is (a drop):
 * unchanged if either isn't there, or they're the same.
 */
export function reorder(tags: TagField[], from: UniqueIdentifier, to: UniqueIdentifier | null) {
  const keys = tags.map(tagKey);
  const moved = moveOnto(keys, String(from), to === null ? null : String(to));
  // By key, then back to the tags (each key once).
  return moved ? moved.map((key) => tags[keys.indexOf(key)]) : tags;
}

/**
 * One track field's tags, in order: dragged to reorder (or with the
 * keyboard: Space to pick one up, arrows, Space to drop), × to remove.
 */
function TagList({
  label,
  tags,
  empty,
  onChange,
}: {
  label: string;
  tags: TagField[];
  empty: string;
  onChange: (tags: TagField[]) => void;
}) {
  const labelId = useId();
  const row = useRef<HTMLDivElement>(null);
  const sensors = useSensors(
    // A small distance before dragging starts, so a click on × still removes.
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const keys = tags.map(tagKey);
  const nameOf = (key: UniqueIdentifier) => {
    const tag = tags[keys.indexOf(String(key))];
    return tag ? tagName(tag) : "";
  };
  const place = (key: UniqueIdentifier) => `${keys.indexOf(String(key)) + 1} of ${keys.length}`;
  // What screen readers hear while dragging (dnd-kit would read out the keys).
  const announcements: Announcements = {
    onDragStart: ({ active }) =>
      `Picked up ${nameOf(active.id)}, ${place(active.id)} for ${label}.`,
    onDragOver: ({ active, over }) =>
      over ? `${nameOf(active.id)} moved to ${place(over.id)}.` : undefined,
    onDragEnd: ({ active, over }) =>
      `Dropped ${nameOf(active.id)} at ${place(over ? over.id : active.id)}.`,
    onDragCancel: ({ active }) => `Cancelled: ${nameOf(active.id)} stays at ${place(active.id)}.`,
  };
  const onDragEnd = ({ active, over }: DragEndEvent) => {
    const next = reorder(tags, active.id, over ? over.id : null);
    if (next !== tags) onChange(next);
  };

  return (
    <div ref={row} className="tag-row" role="group" aria-labelledby={labelId}>
      <span id={labelId} className="tag-row-label">
        {label}
      </span>
      <div className="tag-row-tags">
        {tags.length === 0 ? (
          <span className="tag-none">{empty}</span>
        ) : (
          <DndContext
            sensors={sensors}
            collisionDetection={closestCenter}
            accessibility={{ announcements }}
            onDragEnd={onDragEnd}
          >
            <SortableContext items={keys} strategy={rectSortingStrategy}>
              <ol className="tag-list">
                {tags.map((tag, i) => (
                  <TagChip
                    key={keys[i]}
                    id={keys[i]}
                    tag={tag}
                    field={label}
                    onRemove={() => {
                      // × goes with its tag: the focus moves to "Add…" rather than the page.
                      row.current?.querySelector<HTMLElement>(".tag-add")?.focus();
                      onChange(tags.filter((_, j) => j !== i));
                    }}
                  />
                ))}
              </ol>
            </SortableContext>
          </DndContext>
        )}
        <AddTag label={label} tags={tags} onAdd={(tag) => onChange([...tags, tag])} />
      </div>
    </div>
  );
}

/** A tag in a field's list: its name is the drag handle. */
function TagChip({
  id,
  tag,
  field,
  onRemove,
}: {
  id: string;
  tag: TagField;
  field: string;
  onRemove: () => void;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id,
  });
  const name = tagName(tag);
  const classes = ["tag-chip", isDragging && "dragging"].filter(Boolean).join(" ");
  return (
    <li
      ref={setNodeRef}
      className={classes}
      style={{ transform: CSS.Translate.toString(transform), transition }}
    >
      <span
        className={tag.kind === "custom" ? "tag-handle tag-custom" : "tag-handle"}
        {...attributes}
        {...listeners}
        aria-label={`${name}, for ${field}`}
      >
        {name}
      </span>
      <button type="button" aria-label={`Remove ${name} from ${field}`} onClick={onRemove}>
        ×
      </button>
    </li>
  );
}

const CUSTOM = "custom";

/** Adds a tag to a field's list: one every format has, or a custom one by name. */
function AddTag({
  label,
  tags,
  onAdd,
}: {
  label: string;
  tags: TagField[];
  onAdd: (tag: TagField) => void;
}) {
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");
  const custom: TagField = { kind: "custom", name: name.trim() };
  const valid = custom.name !== "" && !tags.some((tag) => sameTag(tag, custom));
  const stopNaming = () => {
    setNaming(false);
    setName("");
  };

  if (naming) {
    return (
      <span className="tag-add-custom">
        <input
          type="text"
          aria-label={`Custom tag name for ${label}`}
          placeholder="Tag name"
          // Opened by choosing "Custom tag…": the DJ types next.
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && valid) {
              onAdd(custom);
              stopNaming();
            } else if (e.key === "Escape") {
              // Closes the name, not the Settings window.
              e.stopPropagation();
              stopNaming();
            }
          }}
        />
        <button
          type="button"
          disabled={!valid}
          onClick={() => {
            onAdd(custom);
            stopNaming();
          }}
        >
          Add
        </button>
        <button type="button" onClick={stopNaming}>
          Cancel
        </button>
      </span>
    );
  }

  const left = STANDARD_TAGS.filter((tag) => !tags.some((t) => sameTag(t, tag)));
  return (
    <select
      className="tag-add"
      aria-label={`Add a tag to ${label}`}
      value=""
      onChange={(e) => {
        const kind = e.target.value;
        if (kind === CUSTOM) setNaming(true);
        const tag = left.find((t) => t.kind === kind);
        if (tag) onAdd(tag);
      }}
    >
      <option value="" disabled>
        Add…
      </option>
      {left.map((tag) => (
        <option key={tag.kind} value={tag.kind}>
          {tagName(tag)}
        </option>
      ))}
      <option value={CUSTOM}>Custom tag…</option>
    </select>
  );
}
