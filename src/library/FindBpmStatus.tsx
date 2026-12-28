import { describeFindBpm } from "./findBpm";
import { findingBpm, useBpmStore } from "./bpmStore";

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
    return (
      <div className="find-bpm library-error" role="alert">
        <span className="find-bpm-text">{error}</span>
        {/* The progress again, if a run goes on. */}
        <CloseButton onClose={() => useBpmStore.setState({ error: null })} />
      </div>
    );
  }
  if (!progress) return null;
  if (findingBpm(progress)) {
    const { done, total } = progress;
    return (
      <div className="find-bpm" role="status">
        <span className="find-bpm-text">
          Finding BpM: {done} of {total}
        </span>
        <progress value={done} max={total} aria-label="Finding BpM" />
        <button
          type="button"
          disabled={cancelling}
          title="Stop finding BpM (the tracks done so far keep theirs)"
          onClick={() => void store.cancel()}
        >
          {cancelling ? "Stopping…" : "Cancel"}
        </button>
      </div>
    );
  }
  return (
    <div className="find-bpm" role="status">
      <span className="find-bpm-text">{describeFindBpm(progress)}</span>
      <CloseButton onClose={store.close} />
    </div>
  );
}

function CloseButton({ onClose }: { onClose: () => void }) {
  return (
    <button
      type="button"
      className="find-bpm-close"
      aria-label="Close"
      title="Close"
      onClick={onClose}
    >
      ×
    </button>
  );
}
