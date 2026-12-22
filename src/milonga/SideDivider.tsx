import { type RefObject } from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import { PanelDivider } from "../shared/PanelDivider";
import { SIDE_LIMITS } from "./sideWidth";

type Props = {
  /** The grid holding the milonga, this border and the side panel. */
  body: RefObject<HTMLDivElement | null>;
  /** The side panel's width now (while dragging, the dragged one). */
  width: number;
  /** Shows a width while the border is dragged (null: back to the saved one). */
  onDrag: (width: number | null) => void;
  /** The side panel's id, which the border resizes. */
  controls?: string;
};

/**
 * The border between the milonga and the side panel: drag it to resize the
 * panel (saved for the app once let go), double-click it to go back to the
 * default width, or move it with the arrow keys (Shift: further).
 */
export function SideDivider({ body, width, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  return (
    <PanelDivider
      body={body}
      edge="right"
      limits={SIDE_LIMITS}
      width={width}
      onDrag={onDrag}
      onSave={(next) => void change({ sidePanelWidth: next })}
      className="side-divider"
      label="Side panel width"
      title="Drag to resize the side panel (double-click: back to its usual width)"
      controls={controls}
    />
  );
}
