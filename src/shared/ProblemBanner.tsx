import { useEffect, useState } from "react";
import { onProblem } from "../ipc/problems";
import { showProblemLog } from "../ipc/settings";

/**
 * Across the top of the window when something went wrong inside the app,
 * saying what to do about it and where the details are:
 * - `behind`: Rust couldn't handle an event from the audio
 *   (`PlaybackView.behind`). The music should play on, but what's shown may
 *   not match it, and the next track may not start by itself.
 * - a command failed inside the app (Rust's `problem` event).
 *
 * Hide hides it until there's news: a playback warning stays hidden until
 * the app is restarted (Rust keeps saying so until then); a new command
 * failure shows it again.
 */
export function ProblemBanner({ behind }: { behind: boolean }) {
  const [failures, setFailures] = useState(0);
  const [hidden, setHidden] = useState({ behind: false, failures: 0 });

  useEffect(() => {
    // Subscribing is async: unsubscribe even if unmounted before it's done.
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onProblem(() => setFailures((n) => n + 1)).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const showBehind = behind && !hidden.behind;
  const showFailure = failures > hidden.failures;
  if (!showBehind && !showFailure) return null;
  return (
    <div className="problem-banner" role="alert">
      <p>
        <span aria-hidden="true">⚠ </span>
        {behind ? (
          <>
            <strong>Something went wrong inside DJ Milongón.</strong> The music should keep playing,
            but what&apos;s shown may not match it, and the next track may not start on its own: if
            it doesn&apos;t, press Play. When there&apos;s a break, save your milonga and restart
            the app.
          </>
        ) : (
          <>
            <strong>
              Something went wrong inside DJ Milongón, and what you just did may not have worked.
            </strong>{" "}
            Save your milonga if you can, then restart the app.
          </>
        )}
      </p>
      <div className="problem-banner-actions">
        <button type="button" onClick={() => void showProblemLog().catch(() => {})}>
          Where&apos;s the log?
        </button>
        <button type="button" onClick={() => setHidden({ behind, failures })}>
          Hide
        </button>
      </div>
    </div>
  );
}
