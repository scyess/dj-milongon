import { useEffect, useRef, useState } from "react";
import { usePopup } from "../shared/usePopup";
import { commentPreview, useNotesStore } from "./notesStore";
import "./notes.css";

/** Keeps a press, click or key in the comments to themselves (they're in a selectable, draggable row). */
const own = (event: { stopPropagation: () => void }) => event.stopPropagation();

/**
 * 📄: a track's comments. Faint with none; its tooltip their first 30
 * characters. Clicked, a box to read and edit them, kept when it closes
 * (Escape, Tab out, a press elsewhere: one step of the library's undo),
 * or when it goes while open (its row scrolled away, another milonga).
 */
export function CommentButton({ path, name }: { path: string; name: string }) {
  const comment = useNotesStore((s) => s.notes[path]?.comment ?? "");
  const [text, setText] = useState(comment);
  /** What's typed, and whether the box is open: for when it goes while open. */
  const typed = useRef(text);
  const openNow = useRef(false);
  const save = () => void useNotesStore.getState().setComment(path, typed.current);
  const { open, areaProps, buttonProps, popupProps } = usePopup({
    focusFirst: "textarea",
    onClose: save,
  });

  useEffect(() => {
    typed.current = text;
    openNow.current = open;
  });
  // Gone while open (unmounted): what was typed is kept all the same.
  useEffect(
    () => () => {
      if (openNow.current) void useNotesStore.getState().setComment(path, typed.current);
    },
    [path],
  );

  const preview = commentPreview(comment);
  return (
    <span
      className="comment-area"
      {...areaProps}
      onPointerDown={own}
      onMouseDown={own}
      onClick={own}
      onDoubleClick={own}
      onKeyDown={(event) => {
        areaProps.onKeyDown(event);
        own(event);
      }}
    >
      <button
        {...buttonProps}
        type="button"
        className={comment ? "comment-button" : "comment-button empty"}
        aria-label={comment ? `Comments on ${name}` : `Add comments on ${name}`}
        title={preview ?? "No comments: click to add some"}
        tabIndex={-1}
        onClick={() => {
          if (!open) setText(comment);
          buttonProps.onClick();
        }}
      >
        📄
      </button>
      {open && (
        <span {...popupProps} className="comment-popup" aria-label={`Comments on ${name}`}>
          <textarea
            className="comment-text"
            aria-label={`Comments on ${name}`}
            value={text}
            rows={5}
            onChange={(event) => setText(event.target.value)}
          />
        </span>
      )}
    </span>
  );
}
