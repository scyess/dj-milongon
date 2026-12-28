import { useEffect, useState } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import {
  getDisplay,
  getDisplayLook,
  imageUrl,
  isDisplayFullscreen,
  leaveDisplayFullscreen,
  makeDisplayFullscreen,
  onDisplay,
  onDisplayLook,
} from "../ipc/display";
import { DisplayContent } from "./DisplayScreen";
import { lookStyle } from "./look";
import { listening } from "../shared/listening";
import "./display.css";

/**
 * Follows what Rust sends on `subscribe`, after asking once with `ask`.
 * Listens first, so nothing sent while asking is lost; an event that
 * arrives before the answer is newer, so the answer is then ignored.
 */
function useFromRust<T>(
  initial: T,
  ask: () => Promise<T>,
  subscribe: (handler: (value: T) => void) => Promise<() => void>,
): T {
  const [value, setValue] = useState(initial);
  useEffect(() => {
    let cancelled = false;
    let heard = false;
    const stop = listening(
      subscribe((next) => {
        heard = true;
        setValue(next);
      }),
    );
    ask()
      .then((current) => {
        if (!heard && !cancelled) setValue(current);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      stop();
    };
    // `ask` and `subscribe` are module functions: they never change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return value;
}

/** How long after the last resize to check again (macOS animates full screen). */
export const SETTLE_MS = 1000;

/**
 * Whether the window is full screen; re-checked whenever it resizes, and
 * again once resizing has settled. (Leaving full screen resizes the window
 * during macOS's animation, before the window says it isn't full screen.)
 */
function useFullscreen(): boolean | null {
  const [fullscreen, setFullscreen] = useState<boolean | null>(null);
  useEffect(() => {
    let cancelled = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const check = () => {
      isDisplayFullscreen()
        .then((now) => {
          if (!cancelled) setFullscreen(now);
        })
        .catch(() => {});
    };
    const onResize = () => {
      check();
      clearTimeout(settle);
      settle = setTimeout(check, SETTLE_MS);
    };
    check();
    window.addEventListener("resize", onResize);
    return () => {
      cancelled = true;
      clearTimeout(settle);
      window.removeEventListener("resize", onResize);
    };
  }, []);
  return fullscreen;
}

/**
 * How long after going in or out of full screen a double-click is ignored:
 * one on the Full screen button would otherwise take it straight back out,
 * and one that just switched mustn't switch back.
 */
export const DOUBLE_CLICK_GRACE_MS = 600;

/**
 * Esc takes the window out of full screen (as on macOS, where the page
 * handles it too, so the system doesn't act on it as well; Windows has no
 * key of its own for it). A double-click anywhere switches: out of full
 * screen, or into it from a window (the owner's, 2026-12-24). Not known
 * yet (`null`): neither.
 */
function useFullscreenGestures(fullscreen: boolean | null) {
  useEffect(() => {
    if (fullscreen === null) return;
    const since = Date.now();
    const onKeyDown = (event: KeyboardEvent) => {
      if (!fullscreen || event.key !== "Escape" || event.repeat) return;
      event.preventDefault();
      void leaveDisplayFullscreen().catch(() => {});
    };
    const onDoubleClick = (event: MouseEvent) => {
      if (Date.now() - since < DOUBLE_CLICK_GRACE_MS) return;
      // The Full screen button double-clicked: its first click did it.
      if (event.target instanceof Element && event.target.closest(".display-fullscreen")) return;
      const change = fullscreen ? leaveDisplayFullscreen : makeDisplayFullscreen;
      void change().catch(() => {});
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("dblclick", onDoubleClick);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("dblclick", onDoubleClick);
    };
  }, [fullscreen]);
}

/**
 * The display window, for the dancers: usually full screen on a second
 * monitor or a projector. It shows only what Rust sends it (see
 * `src-tauri/src/display.rs`): the playing tanda or cortina, with the
 * tandas around it, in the milonga's look.
 */
export function DisplayApp() {
  const view = useFromRust<DisplayView>({ kind: "idle" }, getDisplay, onDisplay);
  const look = useFromRust<DisplayLook | null>(null, getDisplayLook, onDisplayLook);
  const fullscreen = useFullscreen();
  useFullscreenGestures(fullscreen);

  const style = look ? lookStyle(look, look.image ? imageUrl(look.image) : null) : undefined;
  const windowed = fullscreen === false;
  return (
    <main className={`display display-${view.kind}${windowed ? " windowed" : ""}`} style={style}>
      <DisplayContent view={view} showNext={look?.showNextTanda ?? true} />
      {windowed && (
        <button
          type="button"
          className="display-fullscreen"
          onClick={() => void makeDisplayFullscreen().catch(() => {})}
        >
          Full screen
        </button>
      )}
    </main>
  );
}
