import { type RefObject } from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import { PanelDivider } from "../shared/PanelDivider";
import { LIBRARY_LIMITS } from "./libraryWidth";

type Props = {
  /** The grid holding the library, this border and the milonga. */
  body: RefObject<HTMLElement | null>;
  /** The library's width now (while dragging, the dragged one). */
  width: number;
  /** Shows a width while the border is dragged (null: back to the saved one). */
  onDrag: (width: number | null) => void;
  /** The library panel's id. */
  controls: string;
};

/** The border between the library and the milonga: as the side panel's. */
export function LibraryDivider({ body, width, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  return (
    <PanelDivider
      body={body}
      edge="left"
      limits={LIBRARY_LIMITS}
      width={width}
      onDrag={onDrag}
      onSave={(next) => void change({ libraryWidth: next })}
      className="library-divider"
      label="Library width"
      title="Drag to resize the library (double-click: back to its usual width)"
      controls={controls}
    />
  );
}
