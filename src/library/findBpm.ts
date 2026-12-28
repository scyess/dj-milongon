import type { BpmProgress } from "../ipc/bindings/BpmProgress";

/** A track Find BpM is asked for: its file's name, and the BPM its tags have now. */
export type BpmTarget = { name: string; bpm: number | null };

function tracks(n: number): string {
  return n === 1 ? "1 track" : `${n} tracks`;
}

/**
 * The question before Find BpM writes into files: the usual warning, and
 * a BPM already there is replaced, saying so (the owner's, 2026-12-28;
 * for several, how many have one).
 */
export function findBpmQuestion(targets: BpmTarget[]): { title: string; text: string } {
  if (targets.length === 1) {
    const [{ name, bpm }] = targets;
    const replacing = bpm === null ? "" : `, replacing its BPM (${bpm})`;
    return {
      title: "Find BpM and write it to the file?",
      text: `Find the BpM of “${name}” and write it into its tags${replacing}? This changes the audio file itself.`,
    };
  }
  const having = targets.filter((target) => target.bpm !== null).length;
  const replacing =
    having === 0
      ? ""
      : having === targets.length
        ? " Each has a BPM already, which will be replaced."
        : ` ${having === 1 ? "1 has" : `${having} have`} a BPM already, which will be replaced.`;
  return {
    title: `Find BpM and write it to ${targets.length} files?`,
    text: `Find the BpM of ${tracks(targets.length)} and write it into their tags?${replacing} This changes each of these audio files itself.`,
  };
}

/** Some failures, the first few by name and why, then how many more. */
function someFailures(failed: BpmProgress["failed"], shown = 3): string {
  const listed = failed
    .slice(0, shown)
    .map(({ name, reason }) => `“${name}” (${reason})`)
    .join(", ");
  const more = failed.length - shown;
  return more > 0 ? `${listed} and ${more} more` : listed;
}

/** What a run of Find BpM did, once it's over. */
export function describeFindBpm({ total, done, written, failed, cancelled }: BpmProgress): string {
  const parts: string[] = [];
  if (cancelled) parts.push(`Stopped after ${done} of ${tracks(total)}.`);
  if (written > 0 || failed.length === 0) parts.push(`Wrote the BpM of ${tracks(written)}.`);
  if (failed.length === 1) {
    parts.push(`No BpM written for “${failed[0].name}”: ${failed[0].reason}.`);
  } else if (failed.length > 1) {
    parts.push(`No BpM written for ${tracks(failed.length)}: ${someFailures(failed)}.`);
  }
  return parts.join(" ");
}
