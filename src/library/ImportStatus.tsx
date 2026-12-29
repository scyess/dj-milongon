import { useImportStore } from "./importStore";
import { WorkStrip } from "./WorkStrip";

/**
 * How adding music goes, in the library's Tracks tab, once it has gone on
 * a moment: first how many tracks the folders hold (as they're found),
 * then how many are added, a bar, and Cancel (the tracks read so far stay).
 * What it did is the library's notice, once it's over.
 */
export function ImportStatus() {
  const progress = useImportStore((s) => (s.shown ? s.progress : null));
  const cancelling = useImportStore((s) => s.cancelling);
  if (!progress) return null;
  const { looking, done, total } = progress;
  const counting = looking && done === 0;
  return (
    <WorkStrip
      text={
        counting
          ? `Looking for tracks… ${total.toLocaleString()} found`
          : `Adding tracks: ${done.toLocaleString()} of ${total.toLocaleString()}${looking ? " (looking for more…)" : ""}`
      }
      label="Adding tracks"
      value={counting ? undefined : done}
      max={total}
      action={{
        text: cancelling ? "Stopping…" : "Cancel",
        title: "Stop adding music (the tracks read so far stay in the library)",
        disabled: cancelling,
        onClick: () => void useImportStore.getState().cancel(),
      }}
    />
  );
}
