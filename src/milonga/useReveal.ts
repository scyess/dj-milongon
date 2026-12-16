import { useEffect } from "react";
import { useMilongaStore } from "./milongaStore";
import { reveal } from "./reveal";

/**
 * After an undo or redo, brings the change into view, once the page shows
 * the milonga, selection and tab as they are then (the next frame).
 */
export function useReveal() {
  const request = useMilongaStore((s) => s.reveal);
  useEffect(() => {
    if (!request) return;
    const frame = requestAnimationFrame(() => reveal(request.focus));
    return () => cancelAnimationFrame(frame);
  }, [request]);
}
