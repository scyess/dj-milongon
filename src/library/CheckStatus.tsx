import { checking, useCheckStore } from "./checkStore";
import { WorkStrip } from "./WorkStrip";

/**
 * Looking at the library's files again, in its Tracks tab, once it has
 * gone on a moment (most starts are over sooner, unseen): how many are
 * done, a bar, and Cancel. Cancelled, it says how far it got, with Resume
 * (and × to close it: the next start looks at every file anyway).
 */
export function CheckStatus() {
  const progress = useCheckStore((s) => (s.shown ? s.progress : null));
  const cancelling = useCheckStore((s) => s.cancelling);
  if (!progress) return null;
  const store = useCheckStore.getState();
  const { done, total, reading } = progress;
  const how = `${done.toLocaleString()} of ${total.toLocaleString()}`;
  if (checking(progress)) {
    return (
      <WorkStrip
        text={
          reading
            ? `Reading the library's tags again: ${how}`
            : `Looking at the library's files: ${how}`
        }
        label="Looking at the library's files"
        value={done}
        max={total}
        action={{
          text: cancelling ? "Stopping…" : "Cancel",
          title: "Stop looking at the library's files for now (Resume goes on)",
          disabled: cancelling,
          onClick: () => void store.cancel(),
        }}
      />
    );
  }
  return (
    <WorkStrip
      text={`Stopped looking at the library's files: ${how}`}
      action={{
        text: "Resume",
        title: "Look at the rest of the library's files",
        onClick: () => void store.resume(),
      }}
      onClose={store.close}
    />
  );
}
