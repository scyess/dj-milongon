import { useEffect, useState } from "react";
import type { SystemFonts } from "../ipc/bindings/SystemFonts";
import { getSystemFonts } from "../ipc/display";

/**
 * The fonts installed on this computer (null until Rust answers, or if the
 * system couldn't be asked), asked each time a look editor appears, so one
 * installed meanwhile shows. Without them, only the bundled fonts are
 * offered, and no font is said to be missing.
 */
export function useSystemFonts(): SystemFonts | null {
  const [fonts, setFonts] = useState<SystemFonts | null>(null);
  useEffect(() => {
    let on = true;
    getSystemFonts().then(
      (answer) => {
        if (on) setFonts(answer);
      },
      // Rust records why the system couldn't be asked; a refused command
      // would be caught by the permissions and integration tests.
      () => {},
    );
    return () => {
      on = false;
    };
  }, []);
  return fonts;
}
