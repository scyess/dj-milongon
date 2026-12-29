import { describeFindBpm } from "./findBpm";
import { findingBpm, useBpmStore } from "./bpmStore";
import { WorkStrip } from "./WorkStrip";

/**
 * How "Find BpM" goes, in the library's Tracks tab: while it runs, how
 * many tracks are done, a bar, and Cancel; once it's over, what it did
 * (for a few seconds; with a track that failed, until closed with ×);
 * or why it couldn't start (until closed).
 */
export function FindBpmStatus() {
  const progress = useBpmStore((s) => s.progress);
  const cancelling = useBpmStore((s) => s.cancelling);
  const error = useBpmStore((s) => s.error);
  const store = useBpmStore.getState();
  if (error) {
    // The progress again, once closed, if a run goes on.
    return <WorkStrip text={error} alert onClose={() => useBpmStore.setState({ error: null })} />;
  }
  if (!progress) return null;
  if (findingBpm(progress)) {
    const { done, total } = progress;
    return (
      <WorkStrip
        text={`Finding BpM: ${done} of ${total}`}
        label="Finding BpM"
        value={done}
        max={total}
        action={{
          text: cancelling ? "Stopping…" : "Cancel",
          title: "Stop finding BpM (the tracks done so far keep theirs)",
          disabled: cancelling,
          onClick: () => void store.cancel(),
        }}
      />
    );
  }
  return <WorkStrip text={describeFindBpm(progress)} onClose={store.close} />;
}
