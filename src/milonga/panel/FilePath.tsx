import { useId, useState } from "react";
import { fileName } from "../../shared/path";

/**
 * A file's name, its whole path as a tooltip; the ▸ before it shows the
 * whole path instead (no tooltip then), ▾ the name again (the owner's,
 * 2026-12-25). The text itself can be selected and copied. In a cortina's
 * tab and a track's; kept from one cortina slot to the next, or one track
 * to the next, while the tab stays open.
 */
export function FilePath({ path }: { path: string }) {
  const [whole, setWhole] = useState(false);
  const id = useId();
  return (
    <span className="file-path">
      <button
        type="button"
        className="file-path-toggle"
        aria-label="Whole path"
        aria-pressed={whole}
        aria-controls={id}
        title={whole ? "Show the file's name" : "Show the whole path"}
        onClick={() => setWhole((shown) => !shown)}
      >
        {whole ? "▾" : "▸"}
      </button>
      <span id={id} className="file-path-text" title={whole ? undefined : path}>
        {whole ? path : fileName(path)}
      </span>
    </span>
  );
}
