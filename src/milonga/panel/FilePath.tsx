import { useState } from "react";
import { fileName } from "../../shared/path";

/**
 * A file's name, its whole path as a tooltip; a click shows the whole path
 * instead (no tooltip then), another the name again (the owner's,
 * 2026-12-25). In a cortina's tab and a track's; kept from one cortina slot
 * to the next, or one track to the next, while the tab stays open.
 */
export function FilePath({ path }: { path: string }) {
  const [whole, setWhole] = useState(false);
  return (
    <button
      type="button"
      className="panel-path"
      aria-expanded={whole}
      title={whole ? undefined : path}
      onClick={() => setWhole((shown) => !shown)}
    >
      {whole ? path : fileName(path)}
    </button>
  );
}
